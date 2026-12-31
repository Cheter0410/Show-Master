//! Output test and light buttons of Rehearsal mode: only there, and never in Live.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{json, Value};
use sm_core::model::*;
use sm_server::runtime::{self, parse_command, Config, Handle, Role};
use std::time::{Duration, Instant};

fn start(layout: &str) -> (Handle, tempfile::TempDir, u64) {
    let dir = tempfile::tempdir().unwrap();
    let mut show = Show::default();
    show.settings.audio.backend = Some("null".into());
    show.settings.go_debounce_ms = 0;
    show.patch = OutputPatch::from_layout(layout).unwrap();
    show.fit_audio_channels();
    let id = show.alloc_id();
    // Long enough to be playing while the test looks.
    show.cue_lists[0].cues.push(Cue {
        id,
        pre_wait: 60.0,
        ..Cue::default()
    });
    // No folder for the speech: beeps, so the test does not depend on a voice.
    let (handle, _thread) = runtime::spawn(Config {
        show: Some(show),
        midi_backend: Some(Box::new(sm_io::midi::NoMidi)),
        ..Config::default()
    });
    (handle, dir, id)
}

async fn cmd(h: &Handle, v: Value) -> Result<Value, String> {
    h.command(parse_command(v).unwrap(), Role::Control, "test")
        .await
}

async fn wait(h: &Handle, what: &str, pred: impl Fn(&Value) -> bool) -> Value {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let t = h.tick();
        if pred(&t["channel_test"]) {
            return t;
        }
        assert!(Instant::now() < end, "{what}: {}", t["channel_test"]);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

fn loud(t: &Value, channel: usize) -> bool {
    t["meters"]["peak"][channel].as_f64().unwrap_or(0.0) > 0.02
}

#[tokio::test(flavor = "multi_thread")]
async fn the_output_test_plays_in_rehearsal_only() {
    let (h, _dir, cue) = start("stereo");
    let on = json!({ "cmd": "channel_test", "on": true });
    // Edit: no.
    assert!(cmd(&h, on.clone()).await.is_err());
    cmd(&h, json!({ "cmd": "set_mode", "mode": "rehearsal" }))
        .await
        .unwrap();
    cmd(&h, on.clone()).await.unwrap();
    wait(&h, "left", |t| t["name"] == "Front Left").await;
    // Heard on the left output, and on no other.
    let end = Instant::now() + Duration::from_secs(10);
    let mut t = h.tick();
    while !loud(&t, 0) {
        assert!(Instant::now() < end, "silent: {}", t["meters"]);
        tokio::time::sleep(Duration::from_millis(10)).await;
        t = h.tick();
    }
    assert!(!loud(&t, 1), "{}", t["meters"]);
    wait(&h, "right", |t| {
        t["name"] == "Front Right" && t["sub"] == false
    })
    .await;
    // Last the subwoofers, on both at the same time.
    wait(&h, "subwoofer", |t| {
        t["sub"] == true && t["name"] == "Front Left + Front Right"
    })
    .await;
    let end = Instant::now() + Duration::from_secs(10);
    while !(loud(&h.tick(), 0) && loud(&h.tick(), 1)) {
        assert!(Instant::now() < end, "not on both: {}", h.tick()["meters"]);
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    // Live ends it at once and refuses it.
    cmd(&h, json!({ "cmd": "set_mode", "mode": "live" }))
        .await
        .unwrap();
    wait(&h, "stopped by Live", Value::is_null).await;
    let e = cmd(&h, on.clone()).await.unwrap_err();
    assert!(e.contains("Rehearsal"), "{e}");
    assert!(cmd(&h, json!({ "cmd": "channel_test" })).await.is_err());
    // Asked for just before Live: it must not start afterwards.
    cmd(
        &h,
        json!({ "cmd": "set_mode", "mode": "rehearsal", "force": true }),
    )
    .await
    .unwrap();
    cmd(&h, on.clone()).await.unwrap();
    cmd(&h, json!({ "cmd": "set_mode", "mode": "live" }))
        .await
        .unwrap();
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(h.tick()["channel_test"].is_null());
    }
    // A cue that runs is not disturbed; PANIC and the button stop the test.
    cmd(
        &h,
        json!({ "cmd": "set_mode", "mode": "rehearsal", "force": true }),
    )
    .await
    .unwrap();
    cmd(&h, json!({ "cmd": "start_cue", "cue": cue }))
        .await
        .unwrap();
    assert!(cmd(&h, on.clone()).await.is_err());
    for stop in [json!({ "cmd": "panic" }), json!({ "cmd": "channel_test" })] {
        cmd(&h, json!({ "cmd": "stop_all" })).await.unwrap();
        cmd(&h, on.clone()).await.unwrap();
        wait(&h, "again", |t| t["output"] == 1).await;
        cmd(&h, stop).await.unwrap();
        wait(&h, "stopped", Value::is_null).await;
    }
    h.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn light_buttons_are_blocked_in_live() {
    let (h, _dir, _) = start("stereo");
    // Any port of this computer: nobody has to listen.
    let kind = json!({ "type": "osc", "host": "127.0.0.1", "port": 9, "address": "/cmd", "args": ["Go+ Sequence 101"] });
    let add = json!({ "cmd": "add_light_button", "name": "Work light", "kind": kind });
    let admin = |v: Value| h.command(parse_command(v).unwrap(), Role::Admin, "test");
    let first = admin(add.clone()).await.unwrap();
    let second = admin(add.clone()).await.unwrap();
    assert_eq!(first["list"], second["list"], "one light list");
    // Only what a console understands.
    let memo = json!({ "cmd": "add_light_button", "name": "x", "kind": { "type": "memo" } });
    assert!(admin(memo).await.is_err());
    let press = json!({ "cmd": "start_cue", "cue": first["cue"] });
    let set = |m: &str| json!({ "cmd": "set_mode", "mode": m, "force": true });
    cmd(&h, set("rehearsal")).await.unwrap();
    cmd(&h, press.clone()).await.unwrap();
    // The show itself is not edited in Rehearsal.
    assert!(admin(add).await.is_err());
    cmd(&h, set("live")).await.unwrap();
    assert!(cmd(&h, press).await.is_err());
    h.shutdown();
}

#[tokio::test(flavor = "multi_thread")]
async fn one_output_checks_timecode_and_test_pictures() {
    let (h, _dir, cue) = start("5.1");
    let set = |m: &str| json!({ "cmd": "set_mode", "mode": m, "force": true });
    // A "Lantern" on this computer that notes what it is told.
    let lantern = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    lantern
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let port = lantern.local_addr().unwrap().port();
    let told = |on: u8| loop {
        let mut buf = [0u8; 256];
        let n = lantern.recv(&mut buf).expect("nothing came");
        // The show check knocks with an empty packet.
        if n > 0 {
            assert!(buf.starts_with(b"/lantern/testpicture\0"));
            assert_eq!(buf[n - 1], on);
            break;
        }
    };
    let kind =
        json!({ "type": "osc", "host": "127.0.0.1", "port": port, "address": "/lantern/go" });
    let add = json!({ "cmd": "add_light_button", "name": "x", "kind": kind });
    h.command(parse_command(add).unwrap(), Role::Admin, "test")
        .await
        .unwrap();
    let picture = |on: bool| json!({ "cmd": "test_picture", "app": "Lantern", "target": format!("127.0.0.1:{port}"), "on": on });
    let tc = json!({ "cmd": "timecode_test", "on": true });
    let checks = json!({ "cmd": "run_checks" });
    // Neither in Edit nor in Live.
    for mode in ["edit", "live"] {
        cmd(&h, set(mode)).await.unwrap();
        for c in [picture(true), tc.clone(), checks.clone()] {
            let e = cmd(&h, c).await.unwrap_err();
            assert!(e.contains("Rehearsal"), "{e}");
        }
    }
    cmd(&h, set("rehearsal")).await.unwrap();

    // One output only.
    let one = |n: usize| json!({ "cmd": "channel_test", "output": n });
    assert!(cmd(&h, one(7)).await.is_err());
    cmd(&h, one(3)).await.unwrap();
    wait(&h, "center", |t| t["output"] == 3 && t["name"] == "Center").await;
    let end = Instant::now() + Duration::from_secs(10);
    while !loud(&h.tick(), 2) {
        assert!(Instant::now() < end, "silent");
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(!loud(&h.tick(), 0));
    cmd(&h, json!({ "cmd": "channel_test", "on": false }))
        .await
        .unwrap();

    // The show check: this show has a silent output and one device that is there.
    cmd(&h, checks).await.unwrap();
    let end = Instant::now() + Duration::from_secs(10);
    loop {
        let s = h.state();
        if s["checks"]["busy"] == false {
            assert_eq!(s["checks"]["show"][0]["status"], "error", "null output");
            assert_eq!(s["checks"]["network"][0]["name"], "Lantern");
            assert_eq!(s["checks"]["network"][0]["status"], "ok");
            break;
        }
        assert!(Instant::now() < end, "{}", s["checks"]);
        tokio::time::sleep(Duration::from_millis(20)).await;
    }

    // Timecode: needs an output; a cue ends it.
    let e = cmd(&h, tc.clone()).await.unwrap_err();
    assert!(e.contains("off"), "{e}");
    cmd(&h, set("edit")).await.unwrap();
    let on = json!({ "cmd": "update_show", "patch": { "timecode": { "ltc_enabled": true, "ltc_channel": 5 } } });
    h.command(parse_command(on).unwrap(), Role::Admin, "test")
        .await
        .unwrap();
    cmd(&h, set("rehearsal")).await.unwrap();
    cmd(&h, tc.clone()).await.unwrap();
    wait_tick(&h, |t| {
        t["tc_test"] == true
            && t["tc"]["position"]
                .as_str()
                .is_some_and(|p| p.starts_with("23:50"))
    })
    .await;
    cmd(&h, json!({ "cmd": "start_cue", "cue": cue }))
        .await
        .unwrap();
    wait_tick(&h, |t| t["tc_test"] == false && t["tc"]["running"] == false).await;
    cmd(&h, json!({ "cmd": "stop_all" })).await.unwrap();

    // The test picture: only where the show or the network knows a Lantern; off with Live.
    let other =
        json!({ "cmd": "test_picture", "app": "Lantern", "target": "127.0.0.1:1", "on": true });
    assert!(cmd(&h, other).await.is_err());
    cmd(&h, picture(true)).await.unwrap();
    told(1);
    cmd(&h, picture(false)).await.unwrap();
    told(0);
    cmd(&h, picture(true)).await.unwrap();
    told(1);
    cmd(&h, set("live")).await.unwrap();
    told(0);
    h.shutdown();
}

async fn wait_tick(h: &Handle, pred: impl Fn(&Value) -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !pred(&h.tick()) {
        assert!(Instant::now() < end, "{}", h.tick());
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}
