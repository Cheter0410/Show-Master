//! Saving during a show, to other places and to places that fail; what survives a change of the
//! audio settings; who is trusted without a login.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{json, Value};
use sm_core::model::*;
use sm_server::runtime::{self, parse_command, Config, Handle, Role};
use std::path::Path;
use std::time::{Duration, Instant};

async fn cmd(h: &Handle, v: Value) -> Result<Value, String> {
    h.command(parse_command(v).unwrap(), Role::Admin, "test")
        .await
}

/// A show in `<dir>/show/Show.smshow` with one song (`media/a.wav`) and two memos.
fn open(dir: &Path) -> (Handle, std::thread::JoinHandle<()>) {
    let folder = dir.join("show");
    std::fs::create_dir_all(folder.join("media")).unwrap();
    std::fs::write(folder.join("media/a.wav"), b"not really audio").unwrap();
    let mut show = Show {
        name: "Tour".into(),
        ..Show::default()
    };
    show.settings.audio.backend = Some("null".into());
    show.settings.go_debounce_ms = 0;
    for n in 0..3 {
        let id = show.alloc_id();
        show.cue_lists[0].cues.push(Cue {
            id,
            number: (n + 1).to_string(),
            kind: if n == 2 {
                CueKind::Audio(AudioCue {
                    file: "media/a.wav".into(),
                    ..AudioCue::default()
                })
            } else {
                CueKind::Memo
            },
            ..Cue::default()
        });
    }
    let path = folder.join("Show.smshow");
    sm_core::showfile::save(&show, &path).unwrap();
    runtime::spawn(Config {
        show_path: Some(path),
        midi_backend: Some(Box::new(sm_io::midi::NoMidi)),
        ..Config::default()
    })
}

/// Where the song's file is, as the program would open it.
fn song(h: &Handle) -> std::path::PathBuf {
    let s = h.state();
    let file = s["show"]["cue_lists"][0]["cues"][2]["kind"]["file"]
        .as_str()
        .unwrap()
        .to_string();
    let show = s["show_path"].as_str().unwrap().to_string();
    sm_core::showfile::resolve_media(Path::new(&show).parent(), &file)
}

async fn wait(what: &str, f: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn rename_first(h: &Handle, name: &str) {
    let id = h.state()["show"]["cue_lists"][0]["cues"][0]["id"].clone();
    let patch = json!({ "cmd": "update_cue", "cue": id, "patch": { "name": name } });
    cmd(h, patch).await.unwrap();
}

/// The disk hangs (a pipe nobody reads in place of the temporary file): GO still works, and the
/// show counts as saved only when it is.
#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_slow_disk_does_not_hold_up_the_show() {
    let dir = tempfile::tempdir().unwrap();
    let (h, _t) = open(dir.path());
    rename_first(&h, "Changed").await;
    let tmp = dir
        .path()
        .join("show")
        .join(format!(".Show.smshow.tmp-{}", std::process::id()));
    assert!(std::process::Command::new("mkfifo")
        .arg(&tmp)
        .status()
        .unwrap()
        .success());
    let h2 = h.clone();
    let saving = tokio::spawn(async move { cmd(&h2, json!({ "cmd": "save_show" })).await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    let go = tokio::time::timeout(Duration::from_secs(2), cmd(&h, json!({ "cmd": "go" }))).await;
    // Let the writer go before judging, or the test would hang.
    let reader = std::thread::spawn(move || {
        let mut f = std::fs::File::open(&tmp).unwrap();
        let _ = std::fs::remove_file(&tmp);
        std::io::copy(&mut f, &mut std::io::sink())
    });
    go.expect("GO waits for the disk").unwrap();
    assert_eq!(h.state()["dirty"], true);
    // A pipe cannot be flushed to a disk: this save fails and says so, the next one is fine.
    let r = saving.await.unwrap();
    let _ = reader.join();
    if r.is_err() {
        assert_eq!(h.state()["dirty"], true);
        cmd(&h, json!({ "cmd": "save_show" })).await.unwrap();
    }
    wait("saved", || h.state()["dirty"] == false).await;
    let saved = sm_core::showfile::load(&dir.path().join("show/Show.smshow")).unwrap();
    assert_eq!(saved.cue_lists[0].cues[0].name, "Changed");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_failed_save_as_leaves_the_show_playable() {
    let dir = tempfile::tempdir().unwrap();
    let (h, _t) = open(dir.path());
    // The parent folder: there the song would be "show/media/a.wav". The target is a folder.
    std::fs::create_dir_all(dir.path().join("Taken.smshow/x")).unwrap();
    let to = dir.path().join("Taken.smshow");
    let r = cmd(&h, json!({ "cmd": "save_show", "path": to })).await;
    assert!(r.is_err());
    tokio::time::sleep(Duration::from_millis(150)).await;
    assert!(song(&h).exists(), "{:?}", song(&h));
    assert_eq!(h.state()["show"]["name"], "Tour");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn undo_after_save_as_and_moving_media_finds_the_audio() {
    let dir = tempfile::tempdir().unwrap();
    let (h, _t) = open(dir.path());
    rename_first(&h, "One").await;
    let to = dir.path().join("other/Show.smshow");
    cmd(&h, json!({ "cmd": "save_show", "path": to }))
        .await
        .unwrap();
    cmd(&h, json!({ "cmd": "undo" })).await.unwrap();
    wait("undone", || {
        h.state()["show"]["cue_lists"][0]["cues"][0]["name"] == ""
    })
    .await;
    assert!(song(&h).exists(), "after save as: {:?}", song(&h));
    rename_first(&h, "Two").await;
    wait("renamed", || {
        h.state()["show"]["cue_lists"][0]["cues"][0]["name"] == "Two"
    })
    .await;
    let to = dir.path().join("third/Show.smshow");
    cmd(
        &h,
        json!({ "cmd": "save_show", "path": to, "media": "move" }),
    )
    .await
    .unwrap();
    cmd(&h, json!({ "cmd": "undo" })).await.unwrap();
    wait("undone", || {
        h.state()["show"]["cue_lists"][0]["cues"][0]["name"] == ""
    })
    .await;
    assert!(song(&h).exists(), "after moving: {:?}", song(&h));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_crash_leaves_an_autosave_and_a_clean_save_none() {
    let dir = tempfile::tempdir().unwrap();
    let (h, t) = open(dir.path());
    rename_first(&h, "Unsaved").await;
    h.shutdown();
    t.join().unwrap();
    let path = dir.path().join("show/Show.smshow");
    let found = sm_core::showfile::recoverable(&path).expect("autosave");
    assert_eq!(found.cue_lists[0].cues[0].name, "Unsaved");
    let (h, t) = runtime::spawn(Config {
        show_path: Some(path.clone()),
        midi_backend: Some(Box::new(sm_io::midi::NoMidi)),
        ..Config::default()
    });
    assert_eq!(h.state()["recovery_available"], true);
    cmd(&h, json!({ "cmd": "recover", "accept": true }))
        .await
        .unwrap();
    cmd(&h, json!({ "cmd": "save_show" })).await.unwrap();
    h.shutdown();
    t.join().unwrap();
    assert!(sm_core::showfile::recoverable(&path).is_none());
    let saved = sm_core::showfile::load(&path).unwrap();
    assert_eq!(saved.cue_lists[0].cues[0].name, "Unsaved");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_new_sample_rate_keeps_playhead_and_master() {
    let dir = tempfile::tempdir().unwrap();
    let (h, _t) = open(dir.path());
    cmd(&h, json!({ "cmd": "set_master", "db": -12.0 }))
        .await
        .unwrap();
    cmd(&h, json!({ "cmd": "go" })).await.unwrap();
    let second = h.state()["show"]["cue_lists"][0]["cues"][1]["id"].clone();
    let list = h.state()["show"]["cue_lists"][0]["id"].to_string();
    wait("playhead", || h.state()["playheads"][&list] == second).await;
    let patch = json!({ "settings": { "audio": { "sample_rate": 44_100 } } });
    cmd(&h, json!({ "cmd": "update_show", "patch": patch }))
        .await
        .unwrap();
    wait("new rate", || h.state()["audio"]["sample_rate"] == 44_100).await;
    assert_eq!(h.state()["playheads"][&list], second);
    assert_eq!(h.state()["master_db"], -12.0);
    // The master level stays with another show too: what is shown is what plays.
    cmd(&h, json!({ "cmd": "new_show", "force": true }))
        .await
        .unwrap();
    wait("new show", || h.state()["show"]["name"] != "Tour").await;
    assert_eq!(h.state()["master_db"], -12.0);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_web_page_from_elsewhere_has_no_say() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let dir = tempfile::tempdir().unwrap();
    let (h, _t) = open(dir.path());
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    tokio::spawn(sm_server::http::serve(h, listener));
    for (site, path, want) in [
        ("", "/api/v1/cmd/panic", "200"),
        ("Sec-Fetch-Site: same-origin\r\n", "/api/v1/state", "200"),
        ("Sec-Fetch-Site: none\r\n", "/api/v1/state", "200"),
        ("Sec-Fetch-Site: cross-site\r\n", "/api/v1/cmd/panic", "401"),
        ("Sec-Fetch-Site: cross-site\r\n", "/api/v1/state", "401"),
        (
            "Sec-Fetch-Site: cross-site\r\n",
            "/api/v1/cmd/panic?token=pin:1234",
            "200",
        ),
    ] {
        let mut s = tokio::net::TcpStream::connect(("127.0.0.1", port))
            .await
            .unwrap();
        let req = format!("GET {path} HTTP/1.1\r\nHost: x\r\n{site}Connection: close\r\n\r\n");
        s.write_all(req.as_bytes()).await.unwrap();
        let mut buf = String::new();
        s.read_to_string(&mut buf).await.unwrap();
        assert_eq!(buf.split(' ').nth(1), Some(want), "{site}{path}");
    }
}
