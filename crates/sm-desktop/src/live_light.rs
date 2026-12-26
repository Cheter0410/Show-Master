//! The light buttons: what is programmed on the lighting console (work
//! light, a test run) called up from Show Master. The window here adds and
//! removes them in Edit; in Rehearsal they are on the Checks tab.
//! They are cues of the light list, so the inspector edits them further.

use crate::app::App;
use crate::btn::{button, Icon};
use crate::model::Mode;
use crate::theme;
use egui::RichText;
use serde_json::json;
use sm_core::light::Console;
use sm_core::model::{Cue, CueKind, CueList};

/// The button being written in Edit.
pub struct Draft {
    name: String,
    console: Console,
    value: String,
    host: String,
    port: u16,
    midi_port: String,
    error: Option<String>,
}

impl Default for Draft {
    fn default() -> Self {
        Self {
            name: String::new(),
            console: Console::default(),
            value: String::new(),
            host: String::new(),
            port: 8000,
            midi_port: String::new(),
            error: None,
        }
    }
}

pub fn buttons(lists: &[CueList]) -> Vec<Cue> {
    let light = lists.iter().filter(|l| l.light);
    light.flat_map(|l| l.cues.iter().cloned()).collect()
}

pub fn label(c: &Cue) -> String {
    match c.name.trim() {
        "" => sends(c),
        n => n.to_string(),
    }
}

/// What the button sends, in short.
pub fn sends(c: &Cue) -> String {
    match &c.kind {
        CueKind::Osc(m) => m.summary(),
        CueKind::Midi(m) => format!("MIDI to {}", m.port),
        CueKind::Timecode(_) => "Timecode".into(),
        CueKind::Http(r) => r.summary(),
        _ => String::new(),
    }
}

/// The window that adds and removes them (Edit only).
pub fn window(app: &mut App, ctx: &egui::Context) {
    if !app.live.light_window {
        return;
    }
    if app.mode() != Mode::Edit {
        app.live.light_window = false;
        return;
    }
    let list = buttons(&app.client.state.show.cue_lists);
    let mut open = true;
    egui::Window::new("Light buttons")
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            rows(app, ui, &list);
            ui.separator();
            add_form(app, ui);
        });
    if !open {
        app.live.light_window = false;
    }
}

/// Edit: the buttons there are.
fn rows(app: &mut App, ui: &mut egui::Ui, list: &[Cue]) {
    ui.label(
        RichText::new("Program the state or the test run on the console, then call it up here. The buttons are in Rehearsal on the Checks tab, never in Live.")
            .color(theme::MUTED),
    );
    ui.add_space(4.0);
    let mut cmd = None;
    for c in list {
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(button(Icon::Trash, "Delete").remove().small())
                    .accessible_name(format!("Delete light button {}", label(c)))
                    .clicked()
                {
                    cmd = Some(json!({ "cmd": "delete_cues", "cues": [c.id] }));
                }
                if ui
                    .add(button(Icon::Play, "Try").quiet().small())
                    .accessible_name(format!("Try light button {}", label(c)))
                    .on_hover_text("Send it now")
                    .clicked()
                {
                    cmd = Some(json!({ "cmd": "start_cue", "cue": c.id }));
                }
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.label(RichText::new(label(c)).strong());
                    let what = RichText::new(sends(c)).small().color(theme::MUTED);
                    ui.add(egui::Label::new(what).truncate());
                });
            });
        });
    }
    if let Some(c) = cmd {
        app.cmd_then(c, |app, r| {
            if let Err(e) = r {
                app.toast_error(App::error_text(&e));
            }
        });
    }
}

/// Edit: a new button.
fn add_form(app: &mut App, ui: &mut egui::Ui) {
    let mut d = std::mem::take(&mut app.live.light_draft);
    let state = &app.client.state;
    let aliases = state.show.midi_ports.iter().map(|p| p.name.clone());
    let ports: Vec<String> = aliases.chain(state.midi.ports.iter().cloned()).collect();
    let tc = &state.show.timecode;
    let tc_out = tc.ltc_enabled || (tc.mtc_enabled && !tc.mtc_port.is_empty());
    if d.host.is_empty() {
        // The console the other buttons talk to.
        let known = buttons(&state.show.cue_lists);
        if let Some(m) = known.iter().rev().find_map(|c| match &c.kind {
            CueKind::Osc(m) => Some(m),
            _ => None,
        }) {
            (d.host, d.port) = (m.host.clone(), m.port);
        }
    }
    egui::Grid::new("light_form")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let text = |ui: &mut egui::Ui, v: &mut String, hint: &str, name: &str| {
                ui.add(
                    egui::TextEdit::singleline(v)
                        .hint_text(hint)
                        .desired_width(280.0),
                )
                .accessible_name(name);
            };
            ui.label("Name");
            text(ui, &mut d.name, "Work light", "Light button name");
            ui.end_row();
            ui.label("Console");
            egui::ComboBox::from_id_salt("light_console")
                .width(280.0)
                .selected_text(d.console.label())
                .show_ui(ui, |ui| {
                    for c in Console::ALL {
                        ui.selectable_value(&mut d.console, c, c.label());
                    }
                });
            ui.end_row();
            ui.label(d.console.field());
            text(ui, &mut d.value, d.console.example(), "Light button value");
            ui.end_row();
            if d.console.uses_network() {
                ui.label("IP address");
                text(ui, &mut d.host, "192.168.1.10", "Console IP address");
                ui.end_row();
                ui.label("Port");
                ui.add(egui::DragValue::new(&mut d.port).range(1..=65_535))
                    .accessible_name("Console port");
                ui.end_row();
            }
            if d.console == Console::Msc {
                ui.label("MIDI output");
                let shown = match d.midi_port.as_str() {
                    "" => "(choose)",
                    p => p,
                };
                egui::ComboBox::from_id_salt("light_midi")
                    .width(280.0)
                    .selected_text(shown.to_string())
                    .show_ui(ui, |ui| {
                        for p in &ports {
                            ui.selectable_value(&mut d.midi_port, p.clone(), p);
                        }
                    });
                ui.end_row();
            }
        });
    ui.label(RichText::new(d.console.hint()).small().color(theme::MUTED));
    if d.console == Console::Timecode && !tc_out {
        ui.label(
            RichText::new("LTC and MTC are off: switch one on in Setup > Timecode.")
                .color(theme::WARN),
        );
    }
    if let Some(e) = &d.error {
        ui.label(RichText::new(e).color(theme::ERROR));
    }
    ui.add_space(4.0);
    if ui
        .add(button(Icon::Plus, "Add light button").primary())
        .clicked()
    {
        let made = if d.name.trim().is_empty() {
            Err("Name is missing".to_string())
        } else {
            d.console.cue(&d.value, &d.host, d.port, &d.midi_port)
        };
        match made {
            Ok(kind) => {
                let name = d.name.trim().to_string();
                app.cmd_then(
                    json!({ "cmd": "add_light_button", "name": name, "kind": kind }),
                    |app, r| match r {
                        Ok(_) => app.toast("Light button added"),
                        Err(e) => app.toast_error(App::error_text(&e)),
                    },
                );
                d.name.clear();
                d.value.clear();
                d.error = None;
            }
            Err(e) => d.error = Some(e),
        }
    }
    app.live.light_draft = d;
}
