//! Pulse's status page as a notice: a made-up Pulse on this machine turns red,
//! gets well and goes silent; Show Master's state and log follow, and a
//! tablet may not change the setting.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{json, Value};
use sm_core::model::Show;
use sm_server::runtime::{self, parse_command, Config, Handle, Role};
use std::io::{Read, Write};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Answers every request with `body`; an empty one closes without an answer.
fn fake_pulse(body: Arc<Mutex<String>>) -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).unwrap_or(0);
            assert!(
                buf[..n].starts_with(b"GET /api/status "),
                "Show Master only reads"
            );
            let b = body.lock().unwrap().clone();
            if !b.is_empty() {
                let _ = write!(
                    s,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{b}",
                    b.len()
                );
            }
        }
    });
    port
}

async fn wait(what: &str, h: &Handle, f: impl Fn(&Value) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !f(&h.state()["pulse"]) {
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {what}: {}",
            h.state()["pulse"]
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn logged(h: &Handle, text: &str) -> bool {
    let p = h.published.read().unwrap();
    p.log_tail.iter().any(|e| e.message.contains(text))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn follows_pulse() {
    let mut show = Show::default();
    show.settings.audio.backend = Some("null".into());
    let (h, _thread) = runtime::spawn(Config {
        show: Some(show),
        ..Config::default()
    });
    assert_eq!(h.state()["pulse"]["enabled"], false, "off by default");
    let red = r#"{"pulse":"1.3.0","profile":"Hall","light":"down","reasons":[{"name":"Stagebox","area":"Stage","status":"down","light":"down","cause":"not reachable","since":5}]}"#;
    let body = Arc::new(Mutex::new(red.to_string()));
    let port = fake_pulse(body.clone());
    let set = || {
        parse_command(
            json!({ "cmd": "set_pulse", "enabled": true, "address": format!("127.0.0.1:{port}") }),
        )
        .unwrap()
    };
    assert_eq!(
        h.command(set(), Role::Control, "test").await,
        Err("forbidden".into())
    );
    h.command(set(), Role::Admin, "test").await.unwrap();
    wait("the problem", &h, |p| {
        p["problems"][0]["name"] == "Stagebox"
    })
    .await;
    *body.lock().unwrap() =
        r#"{"pulse":"1.3.0","profile":"Hall","light":"ok","reasons":[]}"#.into();
    wait("all well", &h, |p| p["light"] == "ok").await;
    body.lock().unwrap().clear();
    wait("Pulse lost", &h, |p| {
        p["lost"] == true && p["connected"] == false
    })
    .await;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !logged(&h, "does not answer any more") {
        assert!(Instant::now() < deadline);
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(logged(&h, "Pulse: Stagebox - not reachable"));
    assert!(logged(&h, "Pulse: Stagebox - over"));
}
