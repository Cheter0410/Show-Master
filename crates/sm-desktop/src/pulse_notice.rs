//! Pulse's red problems as a notice at the bottom left of the window. It
//! floats: nothing moves under the finger in Live mode, and it stays clear of
//! GO and PANIC. "Hide" puts the shown problems away until a new one comes.

use crate::btn::{button, Icon};
use crate::model::{PulseInfo, PulseProblem};
use crate::theme;
use crate::ui_kit::{self, c, r, sp, ts};
use crate::App;
use egui::{Align2, Id, RichText};

/// Problems listed by name; the rest is a number.
const LINES: usize = 4;

#[derive(Default)]
pub struct PulseNotice {
    /// Hidden problems: name and since when ("" = Pulse itself is silent).
    hidden: Vec<(String, u64)>,
}

impl PulseNotice {
    /// Red problems nobody has hidden. Forgets hidden ones that are over, so
    /// they come up again when they come back.
    fn open(&mut self, p: &PulseInfo) -> Vec<PulseProblem> {
        if !p.enabled {
            self.hidden.clear();
            return Vec::new();
        }
        let mut now: Vec<PulseProblem> = p
            .problems
            .iter()
            .filter(|x| x.light == "down")
            .cloned()
            .collect();
        if p.lost {
            now.push(PulseProblem {
                cause: "Pulse does not answer - the devices are not watched".into(),
                ..PulseProblem::default()
            });
        }
        if p.connected || p.lost {
            self.hidden
                .retain(|h| p.lost && !h.0.is_empty() || now.iter().any(|x| key(x) == *h));
        }
        now.retain(|x| !self.hidden.contains(&key(x)));
        now
    }
}

fn key(p: &PulseProblem) -> (String, u64) {
    (p.name.clone(), p.since)
}

/// Short text for the status bar, and its colour.
pub fn status_item(p: &PulseInfo) -> Option<(String, egui::Color32)> {
    if !p.enabled {
        return None;
    }
    if !p.connected {
        return Some(("Pulse: not reachable".into(), theme::WARN));
    }
    let count = |light: &str| p.problems.iter().filter(|x| x.light == light).count();
    Some(match (count("down"), count("warn")) {
        (0, 0) if p.profile.is_empty() => ("Pulse: no profile open".into(), theme::MUTED),
        (0, 0) => ("Pulse: OK".into(), theme::NEXT),
        (0, n) => (format!("Pulse: {n} to look at"), theme::WARN),
        (n, _) => (format!("Pulse: {n} DOWN"), theme::ERROR),
    })
}

pub fn show(app: &mut App, ctx: &egui::Context) {
    let Some(p) = &app.client.state.pulse else {
        return;
    };
    let open = app.pulse_notice.open(p);
    if open.is_empty() {
        return;
    }
    let width = app.screen.dialog_width(400.0);
    let mut hide = false;
    egui::Area::new(Id::unique("pulse_notice"))
        .anchor(Align2::LEFT_BOTTOM, egui::vec2(sp::M, -40.0))
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(c::BG2)
                .stroke(egui::Stroke::new(2.0, theme::ERROR))
                .corner_radius(r::M)
                .inner_margin(sp::M)
                .show(ui, |ui| {
                    ui.set_width(width);
                    ui.horizontal(|ui| {
                        ui_kit::status(ui, ui_kit::Status::Error, "Pulse", ts::TITLE);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            hide = ui
                                .add(button(Icon::Close, "Hide").quiet())
                                .on_hover_text("Until there is a new problem")
                                .clicked();
                        });
                    });
                    for x in open.iter().take(LINES) {
                        let text = if x.name.is_empty() {
                            x.cause.clone()
                        } else {
                            format!("{}: {}", x.name, x.cause)
                        };
                        ui.add(
                            egui::Label::new(RichText::new(&text).color(c::TEXT_STRONG)).truncate(),
                        )
                        .on_hover_text(text);
                    }
                    if open.len() > LINES {
                        ui.label(
                            RichText::new(format!("and {} more", open.len() - LINES))
                                .color(theme::MUTED),
                        );
                    }
                });
        });
    if hide {
        app.pulse_notice.hidden.extend(open.iter().map(key));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn problem(name: &str, light: &str, since: u64) -> PulseProblem {
        PulseProblem {
            name: name.into(),
            light: light.into(),
            since,
            ..PulseProblem::default()
        }
    }

    #[test]
    fn hidden_until_something_new() {
        let mut n = PulseNotice::default();
        let mut p = PulseInfo {
            enabled: true,
            connected: true,
            problems: vec![problem("Stagebox", "down", 1), problem("Tablet", "warn", 2)],
            ..PulseInfo::default()
        };
        assert_eq!(n.open(&p).len(), 1, "yellow stays in the status bar");
        n.hidden.push(("Stagebox".into(), 1));
        assert!(n.open(&p).is_empty());
        p.problems.push(problem("Desk", "down", 3));
        assert_eq!(n.open(&p)[0].name, "Desk");
        // Pulse silent: says so, and forgets nothing that was hidden.
        let lost = PulseInfo {
            connected: false,
            lost: true,
            problems: Vec::new(),
            ..p.clone()
        };
        assert_eq!(n.open(&lost).len(), 1);
        assert_eq!(n.open(&p).len(), 1);
        // Over, and down again later: shown again.
        p.problems.clear();
        assert!(n.open(&p).is_empty());
        p.problems.push(problem("Stagebox", "down", 9));
        assert_eq!(n.open(&p).len(), 1);
        p.enabled = false;
        assert!(n.open(&p).is_empty());
    }
}
