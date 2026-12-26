//! The Checks tab of Rehearsal mode, next to the cue lists: what is tried out
//! before a rehearsal or show and has no place in Live - the output test and
//! the light buttons.

use super::light;
use crate::app::App;
use crate::btn::{button, Icon};
use crate::theme;
use egui::RichText;
use serde_json::json;
use sm_core::model::CueKind;

pub fn show(app: &mut App, ui: &mut egui::Ui) {
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let h = if app.screen.touch { 56.0 } else { 44.0 };
            ui.add_space(6.0);
            outputs(app, ui, h);
            ui.add_space(18.0);
            lights(app, ui, h);
        });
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
        "Every output says its name. The front outputs add a subwoofer test: 5 s of noise below 100 Hz.",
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
                (n, true) => format!("Output {n}: {} · Subwoofer", t.name),
            };
            ui.label(RichText::new(now).size(18.0).strong());
        }
    });
    if let Some(on) = on {
        send(app, json!({ "cmd": "channel_test", "on": on }), None);
    }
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
