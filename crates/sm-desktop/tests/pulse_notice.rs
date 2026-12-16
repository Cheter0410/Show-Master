//! Pulse's notice in the window: it must not move or cover GO and PANIC in
//! Live mode, at any size, and "Hide" puts it away.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{settle, shot, Env};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use sm_desktop::App;
use std::io::{Read, Write};

fn fake_pulse() -> u16 {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    let problem = |n: u32| {
        format!(
            r#"{{"name":"Stagebox {n}","area":"Stage","status":"down","light":"down","cause":"not reachable, and this is a long reason that does not fit","since":{n}}}"#
        )
    };
    let reasons: Vec<String> = (1..=6).map(problem).collect();
    let body = format!(
        r#"{{"pulse":"1.3.0","profile":"Hall","light":"down","reasons":[{}]}}"#,
        reasons.join(",")
    );
    std::thread::spawn(move || {
        for s in l.incoming() {
            let mut s = s.unwrap();
            let _ = s.read(&mut [0u8; 1024]);
            let _ = write!(s, "HTTP/1.1 200 OK\r\n\r\n{body}");
        }
    });
    port
}

fn places(h: &Harness<'static, App>) -> Vec<egui::Rect> {
    ["GO", "PANIC", "Stop all"]
        .iter()
        .map(|l| {
            h.get_by_role_and_label(egui::accesskit::Role::Button, l)
                .rect()
        })
        .collect()
}

#[test]
fn floats_clear_of_go_and_panic() {
    let port = fake_pulse();
    for (w, hgt) in [
        (760.0, 540.0),
        (960.0, 600.0),
        (1280.0, 720.0),
        (1920.0, 1080.0),
    ] {
        let env = Env::demo();
        let mut h = env.harness_sized(egui::vec2(w, hgt));
        h.get_by_label("LIVE").click();
        settle(&mut h);
        if h.query_by_label("Go live anyway").is_some() {
            h.get_by_label("Go live anyway").click();
        }
        env.wait(&mut h, "live mode", |s| s["mode"] == "live");
        let before = places(&h);
        h.state_mut().cmd(serde_json::json!({
            "cmd": "set_pulse", "enabled": true, "address": format!("127.0.0.1:{port}")
        }));
        env.wait(&mut h, "Pulse", |s| s["pulse"]["connected"] == true);
        settle(&mut h);
        shot(&mut h, &format!("pulse-{w}x{hgt}"));
        assert_eq!(before, places(&h), "{w}x{hgt}: nothing moves");
        let hide = h.get_by_label("Hide").rect();
        let title = h.get_by_label("Pulse").rect();
        let notice = title.union(hide).union(h.get_by_label("and 2 more").rect());
        for r in &before {
            assert!(!notice.intersects(*r), "{w}x{hgt}: {notice:?} covers {r:?}");
        }
        h.get_by_label("Hide").click();
        settle(&mut h);
        assert!(h.query_by_label("Hide").is_none());
    }
}
