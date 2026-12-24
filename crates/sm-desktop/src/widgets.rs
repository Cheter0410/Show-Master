//! Widgets used by more than one view: GO and PANIC.

use crate::app::App;
use crate::btn::{self, Icon};
use crate::theme;
use egui::{Color32, Vec2};

/// The big green GO button. Fires on press (not release) for minimum latency.
pub fn go_button(app: &mut App, ui: &mut egui::Ui, size: Vec2) {
    let locked = app.go_locked();
    let fill = if locked {
        Color32::from_rgb(20, 83, 45)
    } else {
        theme::GO
    };
    let release = app.go_release();
    let standing_by = app
        .current_list()
        .and_then(|l| app.client.state.playhead(l))
        .is_some();
    // Big buttons say what a GO does instead: the loop it releases, or nothing.
    let below = match &release {
        _ if size.y < 48.0 => None,
        Some(r) => Some(r.as_str()),
        None if !standing_by => Some("no cue standing by"),
        None => None,
    };
    let word = (size.y * 0.5).clamp(16.0, 84.0);
    let resp = btn::big(ui, size, Icon::Play, "GO", word, fill, below);
    if resp.is_pointer_button_down_on() && !locked && ui.input(|i| i.pointer.any_pressed()) {
        app.go();
    }
    match release {
        Some(r) => resp.on_hover_text(format!(
            "GO: {} (Space) - the next cue starts with the next GO",
            r.to_lowercase()
        )),
        None => resp.on_hover_text("GO: fire the next cue (Space)"),
    };
}

/// PANIC: stops everything (double tap when that safety is on).
pub fn panic_button(app: &mut App, ui: &mut egui::Ui, size: Vec2) {
    let armed = app.panic_armed();
    let label = if armed { "PANIC: press again" } else { "PANIC" };
    let fill = if armed { theme::LIVE } else { theme::PANIC };
    let word = (size.y * 0.36).clamp(14.0, 30.0);
    if btn::big(ui, size, Icon::Stop, label, word, fill, None)
        .on_hover_text("Stop everything immediately (Esc)")
        .clicked()
    {
        app.panic();
    }
}
