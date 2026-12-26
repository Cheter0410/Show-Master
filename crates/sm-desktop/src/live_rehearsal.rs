//! Rehearsal mode: a bar above the live dashboard with the rehearsal
//! controls (jump back / ahead, markers, again, from the start, notes), the
//! note dialog and the list of rehearsal notes (also reachable in Edit).
//!
//! ```text
//! | REHEARSAL | -10 s  -5 s  +5 s  +10 s | Again  From start | Set marker | Verse  Bridge | Note…  Notes (3) |
//! ```

use crate::app::App;
use crate::btn::{button, Icon};
use crate::model::Phase;
use crate::theme;
use egui::{Color32, Rect, RichText, Vec2};
use serde_json::json;
use sm_core::model::CueKind;

/// Height of the bar (desktop / touch).
pub fn height(touch: bool) -> f32 {
    if touch {
        52.0
    } else {
        40.0
    }
}

/// The audio cue the controls act on: the one started last that still plays.
fn current(app: &App) -> Option<u64> {
    let s = &app.client.state;
    app.client
        .tick
        .active
        .iter()
        .rev()
        .find(|a| {
            a.phase == Phase::Running
                && matches!(s.show.cue(a.cue).map(|c| &c.kind), Some(CueKind::Audio(_)))
        })
        .map(|a| a.cue)
}

pub fn bar(app: &mut App, ui: &mut egui::Ui, rect: Rect) {
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 6.0, theme::REHEARSAL.gamma_multiply(0.18));
    painter.rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.5, theme::REHEARSAL),
        egui::StrokeKind::Inside,
    );
    let mut ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect.shrink2(Vec2::new(8.0, 4.0)))
            .layout(egui::Layout::left_to_right(egui::Align::Center))
            .id_salt("rehearsal_bar"),
    );
    let h = rect.height() - 10.0;
    let mut cmd = None;
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let open = app
            .client
            .state
            .show
            .rehearsal_notes
            .iter()
            .filter(|n| !n.done)
            .count();
        if ui
            .add(
                button(Icon::List, format!("Notes ({open})"))
                    .quiet()
                    .height(h),
            )
            .on_hover_text("The rehearsal notes, to work through")
            .clicked()
        {
            app.live.notes_window = true;
        }
        if ui
            .add(button(Icon::Edit, "Note…").quiet().height(h))
            .on_hover_text("Write down what to fix; the time, cue and position are kept with it")
            .clicked()
        {
            app.live.note_draft = Some(String::new());
        }
        // What is left of the row; a song with many markers scrolls.
        ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
            egui::ScrollArea::horizontal().show(ui, |ui| {
                cmd = controls(app, ui, h);
            });
        });
    });
    if let Some(c) = cmd {
        app.cmd(c);
    }
}

/// Jumps, again, markers: what they do with the playing song.
fn controls(app: &mut App, ui: &mut egui::Ui, h: f32) -> Option<serde_json::Value> {
    let cue = current(app);
    let playing = cue.is_some();
    let btn =
        |ui: &mut egui::Ui, icon: Icon, text: &str, name: &str, hint: &str, on: bool| -> bool {
            ui.add_enabled(on, button(icon, text).quiet().height(h))
                .on_hover_text(hint)
                .on_disabled_hover_text("Nothing is playing")
                .accessible_name(name)
                .clicked()
        };
    ui.label(
        RichText::new(" REHEARSAL ")
            .strong()
            .color(Color32::BLACK)
            .background_color(theme::REHEARSAL),
    );
    ui.separator();
    let mut cmd = None;
    for (secs, text) in [
        (-10.0, "-10 s"),
        (-5.0, "-5 s"),
        (5.0, "+5 s"),
        (10.0, "+10 s"),
    ] {
        let name = if secs < 0.0 {
            format!("Jump back {} seconds", -secs as i32)
        } else {
            format!("Jump ahead {} seconds", secs as i32)
        };
        if btn(
            ui,
            if secs < 0.0 { Icon::Left } else { Icon::Right },
            text,
            &name,
            "Move the playing song; the timecode jumps with it",
            playing,
        ) {
            cmd = Some(json!({ "cmd": "nudge", "seconds": secs }));
        }
    }
    ui.separator();
    if btn(
        ui,
        Icon::Refresh,
        "Again",
        "Again",
        "Play again from where you last jumped to (a marker, -10 s …), or from the start",
        true,
    ) {
        cmd = Some(json!({ "cmd": "again" }));
    }
    if btn(
        ui,
        Icon::Previous,
        "From start",
        "From start",
        "Play the song from its start",
        playing,
    ) {
        cmd = cue.map(|cue| json!({ "cmd": "seek_cue", "cue": cue, "time": 0.0 }));
    }
    ui.separator();
    if btn(
        ui,
        Icon::Flag,
        "Set marker",
        "Set marker",
        "A marker where the song plays now (rename it later in Edit)",
        playing,
    ) {
        app.cmd_then(json!({ "cmd": "add_marker" }), |app, r| match r {
            Ok(v) => app.toast(format!(
                "Marker set at {}",
                crate::edit::fmt_secs(v["time"].as_f64().unwrap_or(0.0))
            )),
            Err(e) => app.toast_error(App::error_text(&e)),
        });
    }
    // The markers of the playing song.
    if let Some(id) = cue {
        if let Some(CueKind::Audio(a)) = app.client.state.show.cue(id).map(|c| &c.kind) {
            for (i, m) in a.markers.iter().enumerate() {
                if ui
                    .add(button(Icon::Flag, &m.name).quiet().height(h))
                    .on_hover_text("Play from this marker (with the pre-roll)")
                    .accessible_name(format!("Jump to marker {}", i + 1))
                    .clicked()
                {
                    cmd = Some(json!({ "cmd": "jump_to_marker", "cue": id, "marker": i }));
                }
            }
        }
    }
    cmd
}

/// The note dialog and the notes window (drawn in every mode).
pub fn windows(app: &mut App, ctx: &egui::Context) {
    if let Some(mut text) = app.live.note_draft.take() {
        let mut keep = true;
        let mut send = false;
        egui::Modal::new(egui::Id::unique("rehearsal_note")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.heading("Rehearsal note");
            ui.label(
                RichText::new("Kept with the time, the cue playing and where it is")
                    .small()
                    .color(theme::MUTED),
            );
            let te = ui
                .add(
                    egui::TextEdit::multiline(&mut text)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY)
                        .hint_text("Light too late in the bridge")
                        .id(egui::Id::unique("rehearsal_note_text")),
                )
                .accessible_name("Note text");
            te.request_focus();
            let enter = ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
            ui.horizontal(|ui| {
                if ui.add(button(Icon::Close, "Cancel").quiet()).clicked() {
                    keep = false;
                }
                let ok = !text.trim().is_empty();
                if (ui
                    .add_enabled(ok, button(Icon::Check, "Save note").primary())
                    .clicked()
                    || enter)
                    && ok
                {
                    send = true;
                }
            });
        });
        if send {
            let t = text.trim().to_string();
            app.cmd_then(
                json!({ "cmd": "rehearsal_note", "text": t }),
                |app, r| match r {
                    Ok(_) => app.toast("Note saved"),
                    Err(e) => app.toast_error(App::error_text(&e)),
                },
            );
        } else if keep && !ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            app.live.note_draft = Some(text);
        }
    }
    if !app.live.notes_window {
        return;
    }
    let mut open = true;
    let notes = app.client.state.show.rehearsal_notes.clone();
    let mut cmds = Vec::new();
    egui::Window::new("Rehearsal notes")
        .open(&mut open)
        .default_width(560.0)
        .default_height(420.0)
        .show(ctx, |ui| {
            if notes.is_empty() {
                ui.label(
                    RichText::new("No notes yet. In Rehearsal mode, Note… writes one down.")
                        .color(theme::MUTED),
                );
                return;
            }
            let open = notes.iter().filter(|n| !n.done).count();
            ui.label(
                RichText::new(format!("{open} open, {} done", notes.len() - open))
                    .color(theme::MUTED),
            );
            egui::ScrollArea::vertical().show(ui, |ui| {
                for n in &notes {
                    ui.horizontal_top(|ui| {
                        let mut done = n.done;
                        if ui
                            .checkbox(&mut done, "")
                            .on_hover_text("Done")
                            .accessible_name(format!("Note {} done", n.text))
                            .changed()
                        {
                            cmds.push(json!({ "cmd": "update_note", "id": n.id, "done": done }));
                        }
                        ui.vertical(|ui| {
                            let text = RichText::new(&n.text);
                            ui.label(if n.done {
                                text.strikethrough().color(theme::MUTED)
                            } else {
                                text.strong()
                            });
                            let mut info = vec![n.time.clone()];
                            if !n.cue_label.is_empty() {
                                info.push(format!("Cue {}", n.cue_label));
                            }
                            if !n.position.is_empty() {
                                info.push(n.position.clone());
                            }
                            ui.label(RichText::new(info.join(" · ")).small().color(theme::MUTED));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                            if ui
                                .add(button(Icon::Trash, "Delete").remove().small())
                                .accessible_name(format!("Delete note {}", n.text))
                                .clicked()
                            {
                                cmds.push(json!({ "cmd": "delete_note", "id": n.id }));
                            }
                        });
                    });
                    ui.separator();
                }
            });
        });
    if !open {
        app.live.notes_window = false;
    }
    for c in cmds {
        app.cmd(c);
    }
}
