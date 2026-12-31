//! The Checks tab of Rehearsal mode, next to the cue lists: what is tried out
//! before a rehearsal or show and has no place in Live - the output test and
//! the light buttons.

use super::light;
use crate::app::App;
use crate::btn::{button, Icon};
use crate::model::{CheckLine, TestScreen};
use crate::theme;
use egui::RichText;
use serde_json::json;
use sm_core::model::CueKind;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let h = if app.screen.touch { 56.0 } else { 40.0 };
            ui.add_space(6.0);
            if ui.available_width() < 640.0 {
                for part in [show_check, outputs, lights, timecode, pictures] {
                    part(app, ui, h);
                    ui.add_space(GAP);
                }
                return;
            }
            ui.columns(2, |c| {
                show_check(app, &mut c[0], h);
                for part in [outputs, lights, timecode, pictures] {
                    part(app, &mut c[1], h);
                    c[1].add_space(GAP);
                }
            });
        });
}

const GAP: f32 = 18.0;

/// Is everything there: files, devices, the network.
fn show_check(app: &mut App, ui: &mut egui::Ui, h: f32) {
    head(ui, "Show", "Is everything there that the show needs?");
    let check = app.client.state.checks.clone();
    let busy = check.as_ref().is_some_and(|c| c.busy);
    let b = button(Icon::Refresh, if busy { "Checking…" } else { "Check now" });
    if ui
        .add_enabled(!busy, b.height(h).min_width(150.0))
        .on_hover_text("Files, sound, MIDI, backup, and a ping to every device of the show")
        .clicked()
    {
        send(app, json!({ "cmd": "run_checks" }), None);
    }
    let Some(check) = check else { return };
    ui.add_space(6.0);
    for l in &check.show {
        line(ui, l);
    }
    if !check.network.is_empty() {
        ui.add_space(4.0);
        ui.label(RichText::new("Network").color(theme::MUTED));
        for l in &check.network {
            line(ui, l);
        }
    }
}

fn line(ui: &mut egui::Ui, l: &CheckLine) {
    let (word, color) = match l.status.as_str() {
        "ok" => ("OK", theme::NEXT),
        "warn" => ("CHECK", theme::WARN),
        "error" => ("PROBLEM", theme::ERROR),
        "busy" => ("…", theme::MUTED),
        _ => ("–", theme::MUTED),
    };
    ui.horizontal_top(|ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(74.0, 18.0),
            egui::Layout::left_to_right(egui::Align::Min),
            |ui| {
                ui.set_min_width(74.0);
                ui.label(RichText::new(word).strong().color(color));
            },
        );
        ui.vertical(|ui| {
            ui.label(RichText::new(&l.name).strong());
            let text = RichText::new(&l.detail).size(12.0).color(theme::MUTED);
            ui.add(egui::Label::new(text).wrap());
        });
    });
    ui.add_space(4.0);
}

/// Timecode for a minute, to see it arrive on the console.
fn timecode(app: &mut App, ui: &mut egui::Ui, h: f32) {
    head(
        ui,
        "Timecode",
        "Sends timecode from 23:50:00:00 for a minute. No cue starts.",
    );
    let (test, tc) = (app.client.tick.tc_test, app.client.tick.tc.clone());
    let mut on = None;
    ui.horizontal_wrapped(|ui| {
        if test {
            let b = button(Icon::Stop, "Stop timecode test").selected(true);
            if ui.add(b.height(h)).clicked() {
                on = Some(false);
            }
            ui.label(RichText::new(&tc.position).size(18.0).monospace());
            return;
        }
        let why = if !tc.ltc && !tc.mtc {
            Some("LTC and MTC are off: Setup > Timecode")
        } else if tc.running {
            Some("The timecode is running")
        } else if !app.client.tick.active.is_empty() {
            Some("Stop the cues playing first")
        } else {
            None
        };
        let b = button(Icon::Clock, "Test timecode").height(h);
        if ui.add_enabled(why.is_none(), b).clicked() {
            on = Some(true);
        }
        if let Some(w) = why {
            ui.label(RichText::new(w).color(theme::MUTED));
        }
    });
    if let Some(on) = on {
        send(app, json!({ "cmd": "timecode_test", "on": on }), None);
    }
}

fn pictures(app: &mut App, ui: &mut egui::Ui, h: f32) {
    head(
        ui,
        "Test picture",
        "On the outputs of Lantern and Beamweave. It goes off when Rehearsal ends.",
    );
    let screens = app.client.state.screens.clone();
    if screens.is_empty() {
        ui.label("No Lantern or Beamweave in this show or on the network.");
        return;
    }
    ui.horizontal_wrapped(|ui| {
        for s in &screens {
            let name = format!("{} · {}", s.app, screen_name(s));
            let b = button(Icon::Image, &name).selected(s.on).height(h);
            if ui
                .add(b)
                .on_hover_text(format!(
                    "{} - click to switch the test picture {}",
                    s.target,
                    if s.on { "off" } else { "on" }
                ))
                .accessible_name(format!("Test picture {name}"))
                .clicked()
            {
                let c =
                    json!({ "cmd": "test_picture", "app": s.app, "target": s.target, "on": !s.on });
                send(app, c, None);
            }
        }
    });
}

fn screen_name(s: &TestScreen) -> &str {
    if s.target.starts_with("127.") || s.target.starts_with("localhost") {
        "this computer"
    } else if s.name.is_empty() {
        &s.target
    } else {
        &s.name
    }
}

fn head(ui: &mut egui::Ui, title: &str, text: &str) {
    ui.label(RichText::new(title).size(16.0).strong());
    ui.label(RichText::new(text).color(theme::MUTED));
    ui.add_space(6.0);
}

/// The output test: start it, or stop the one running.
fn outputs(app: &mut App, ui: &mut egui::Ui, h: f32) {
    head(
        ui,
        "Sound",
        "Every output says its name. Last comes a subwoofer test on the main outputs together: 5 s of noise below 100 Hz.",
    );
    let free = app.client.tick.active.is_empty();
    let mut on = None;
    ui.horizontal_wrapped(|ui| match &app.client.tick.channel_test {
        None => {
            let b = button(Icon::Sound, "Test outputs")
                .height(h)
                .min_width(170.0);
            if ui
                .add_enabled(free, b)
                .on_disabled_hover_text("Cues are playing - stop them first")
                .clicked()
            {
                on = Some(true);
            }
            if !free {
                ui.label(RichText::new("Stop the cues playing first").color(theme::MUTED));
            }
        }
        Some(t) => {
            let b = button(Icon::Stop, "Stop test").selected(true);
            if ui
                .add(b.height(h).min_width(170.0))
                .accessible_name("Stop output test")
                .clicked()
            {
                on = Some(false);
            }
            let now = match (t.output, t.sub) {
                (0, _) => "Preparing the voice…".to_string(),
                (n, false) => format!("Output {n}: {}", t.name),
                (_, true) => format!("Subwoofer test: {}", t.name),
            };
            ui.label(RichText::new(now).size(18.0).strong());
        }
    });
    if let Some(on) = on {
        send(app, json!({ "cmd": "channel_test", "on": on }), None);
    }
    // One at a time: it repeats, to find the speaker.
    let names = app.client.state.test_outputs.clone();
    let now = app
        .client
        .tick
        .channel_test
        .as_ref()
        .map_or(0, |t| t.output);
    ui.add_space(4.0);
    ui.label(RichText::new("One output, over and over:").color(theme::MUTED));
    ui.horizontal_wrapped(|ui| {
        for (i, name) in names.iter().enumerate() {
            let b = button(Icon::Sound, format!("{} {name}", i + 1));
            if ui
                .add_enabled(free, b.selected(now == i + 1).height(h * 0.8))
                .accessible_name(format!("Test output {}", i + 1))
                .clicked()
            {
                // The one that plays: stop it.
                let on = now != i + 1;
                let c = json!({ "cmd": "channel_test", "on": on, "output": i + 1 });
                send(app, c, None);
            }
        }
    });
}

fn lights(app: &mut App, ui: &mut egui::Ui, h: f32) {
    head(
        ui,
        "Light",
        "Work light and test runs, called up on the lighting console.",
    );
    let list = light::buttons(&app.client.state.show.cue_lists);
    if list.is_empty() {
        ui.label("No light buttons yet. Add them in Edit: Lists > Light buttons…");
        return;
    }
    let mut cmd = None;
    ui.horizontal_wrapped(|ui| {
        for c in &list {
            let name = light::label(c);
            let b = button(Icon::Light, &name).height(h).min_width(170.0);
            if ui.add(b).on_hover_text(light::sends(c)).clicked() {
                cmd = Some((json!({ "cmd": "start_cue", "cue": c.id }), name));
            }
        }
    });
    if let Some((c, name)) = cmd {
        send(app, c, Some(format!("{name} sent")));
    }
    if list.iter().any(|c| matches!(c.kind, CueKind::Timecode(_))) {
        ui.add_space(6.0);
        let running = app.client.tick.tc.running;
        if ui
            .add_enabled(running, button(Icon::Stop, "Stop timecode").quiet())
            .on_hover_text("Ends a test run that follows the timecode")
            .on_disabled_hover_text("The timecode is not running")
            .clicked()
        {
            send(app, json!({ "cmd": "tc_stop" }), None);
        }
    }
}

fn send(app: &mut App, cmd: serde_json::Value, done: Option<String>) {
    app.cmd_then(cmd, |app, r| match (r, done) {
        (Ok(_), Some(text)) => app.toast(text),
        (Ok(_), None) => {}
        (Err(e), _) => app.toast_error(App::error_text(&e)),
    });
}
