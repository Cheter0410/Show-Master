//! Every inspector tab, setup page and dialog opens at a normal and at the smallest window size,
//! with touch controls and in high contrast. With `SM_SHOTS=<folder>` there is a picture of each.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::{settle, shot, Env};
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use sm_desktop::App;

type H = Harness<'static, App>;

/// Click a control, which must lie inside the window.
fn click(h: &mut H, label: &str) {
    let r = h.get_by_label(label).rect();
    let window = h.ctx.content_rect().expand(0.5);
    assert!(window.contains_rect(r), "{label} at {r:?} is outside");
    h.get_by_label(label).click();
    settle(h);
}

fn windows() -> Vec<(&'static str, Env, H)> {
    let min = sm_desktop::responsive::MIN_SIZE;
    let small = egui::vec2(min[0], min[1]);
    let normal = egui::vec2(1280.0, 800.0);
    let mut out = Vec::new();
    for (name, size) in [
        ("normal", normal),
        ("small", small),
        ("touch", normal),
        ("touch-small", small),
        ("contrast", normal),
    ] {
        let env = Env::demo();
        let mut h = env.harness_sized(size);
        if name.starts_with("touch") {
            h.state_mut()
                .prefs
                .set_touch(sm_desktop::prefs::TouchPref::On);
        }
        if name == "contrast" {
            let v = serde_json::json!({ "cmd": "update_show",
                "patch": { "settings": { "high_contrast": true } } });
            let c = sm_server::runtime::parse_command(v).unwrap();
            env.rt
                .block_on(
                    env.handle
                        .command(c, sm_server::runtime::Role::Admin, "test"),
                )
                .unwrap();
        }
        settle(&mut h);
        out.push((name, env, h));
    }
    out
}

#[test]
fn every_inspector_tab_opens() {
    for (name, env, mut h) in windows() {
        for (cue, tabs) in [
            ("Cue 1 Intro", &["Basic", "Timing", "Audio", "Routing"][..]),
            ("Cue 2 Fade intro", &["Fade"]),
            ("Cue 3 Scene", &["Group"]),
            ("Cue 5 Start TC", &["Timecode"]),
        ] {
            // Selected directly: with the inspector open the row may be scrolled away.
            let id = env.state()["show"]["cue_lists"][0]["cues"]
                .as_array()
                .unwrap()
                .iter()
                .find(|c| {
                    format!(
                        "Cue {} {}",
                        c["number"].as_str().unwrap(),
                        c["name"].as_str().unwrap()
                    ) == cue
                })
                .and_then(|c| c["id"].as_u64())
                .unwrap();
            h.state_mut().view.selection = vec![id];
            settle(&mut h);
            for tab in tabs {
                click(&mut h, &format!("{tab} tab"));
                shot(&mut h, &format!("page-{name}-inspector-{tab}"));
            }
        }
    }
}

#[test]
fn every_setup_page_opens() {
    for (name, _env, mut h) in windows() {
        click(&mut h, "Setup");
        for page in [
            "Audio",
            "Outputs / Patch",
            "MIDI",
            "Timecode",
            "Remote",
            "Hotkeys",
            "About / Updates",
            "General",
        ] {
            click(&mut h, page);
            let file = page.split(' ').next().unwrap();
            shot(&mut h, &format!("page-{name}-setup-{file}"));
        }
    }
}

#[test]
fn dialogs_and_live_fit() {
    for (name, env, mut h) in windows() {
        click(&mut h, "Lists");
        shot(&mut h, &format!("page-{name}-menu-lists"));
        click(&mut h, "New cue list…");
        shot(&mut h, &format!("page-{name}-new-list"));
        click(&mut h, "Cancel");
        click(&mut h, "Add cue");
        shot(&mut h, &format!("page-{name}-menu-add"));
        h.key_press(egui::Key::Escape);
        settle(&mut h);
        click(&mut h, "LIVE");
        shot(&mut h, &format!("page-{name}-preflight"));
        click(&mut h, "Go live anyway");
        env.wait(&mut h, "live mode", |s| s["mode"] == "live");
        click(&mut h, "GO");
        shot(&mut h, &format!("page-{name}-live"));
        click(&mut h, "Reset");
        shot(&mut h, &format!("page-{name}-reset"));
        click(&mut h, "Cancel");
        click(&mut h, "Quit");
        shot(&mut h, &format!("page-{name}-quit"));
        click(&mut h, "Cancel");
        click(&mut h, "GO");
    }
}
