//! Colours and visual style. Dark by default, optional high contrast.
//! The colour meaning is the same everywhere (and the same as the web UI):
//! next/playhead = green, running = blue, paused = amber, error = red,
//! loaded = cyan, disarmed = dimmed.

use egui::{Color32, CornerRadius, FontFamily, FontId, Stroke, TextStyle, Visuals};

pub const NEXT: Color32 = Color32::from_rgb(34, 197, 94);
pub const NEXT_BG: Color32 = Color32::from_rgb(20, 60, 36);
pub const RUNNING: Color32 = Color32::from_rgb(59, 130, 246);
pub const RUNNING_BG: Color32 = Color32::from_rgb(23, 42, 82);
pub const PAUSED: Color32 = Color32::from_rgb(245, 158, 11);
pub const ERROR: Color32 = crate::ui_kit::c::ERROR;
pub const ERROR_BG: Color32 = Color32::from_rgb(80, 22, 22);
pub const LOADED: Color32 = Color32::from_rgb(34, 211, 238);
pub const WARN: Color32 = crate::ui_kit::c::WARN;
pub const MUTED: Color32 = crate::ui_kit::c::TEXT2;
/// Darker than the "next" green, so white text (also the small loop name) reads on it (5 : 1).
pub const GO: Color32 = Color32::from_rgb(21, 128, 61);
pub const PANIC: Color32 = Color32::from_rgb(185, 28, 28);
pub const LIVE: Color32 = Color32::from_rgb(220, 38, 38);
/// The app's green as a background under white text (6 : 1).
pub const ACCENT_BG: Color32 = Color32::from_rgb(24, 100, 52);
/// Selected cues: neutral and light. Green rows are the cue standing by, blue ones run.
pub const SELECTED: Color32 = Color32::from_rgb(62, 70, 83);
pub const REHEARSAL: Color32 = Color32::from_rgb(245, 158, 11);

/// Cue colour names used in the show file -> swatch.
pub fn cue_color(name: &str) -> Option<Color32> {
    Some(match name {
        "red" => Color32::from_rgb(239, 68, 68),
        "orange" => Color32::from_rgb(249, 115, 22),
        "yellow" => Color32::from_rgb(234, 179, 8),
        "green" => Color32::from_rgb(34, 197, 94),
        "blue" => Color32::from_rgb(59, 130, 246),
        "purple" => Color32::from_rgb(168, 85, 247),
        _ => return None,
    })
}

pub const CUE_COLORS: [&str; 7] = ["", "red", "orange", "yellow", "green", "blue", "purple"];

/// Apply the style. `touch` = touch-friendly controls (44 px targets,
/// more spacing, slightly larger text).
pub fn apply(ctx: &egui::Context, high_contrast: bool, touch: bool) {
    if !high_contrast {
        // The suite's tokens (see `ui_kit`): surfaces, lines, text greys, widget states, motion.
        crate::ui_kit::apply(
            ctx,
            crate::ui_kit::Brand {
                color: GO,
                on: Color32::WHITE,
            },
        );
    }
    crate::ui_buttons::install(
        ctx,
        crate::ui_kit::Brand {
            color: NEXT,
            on: crate::ui_kit::c::INK,
        },
    );
    crate::btn::set_high_contrast(ctx, high_contrast);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut v = if high_contrast {
        Visuals::dark()
    } else {
        style.visuals.clone()
    };
    if high_contrast {
        v.panel_fill = Color32::BLACK;
        v.window_fill = Color32::BLACK;
        v.extreme_bg_color = Color32::BLACK;
        v.faint_bg_color = Color32::from_gray(20);
        v.override_text_color = Some(Color32::WHITE);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.5, Color32::from_gray(200));
        v.widgets.inactive.bg_stroke = Stroke::new(1.5, Color32::from_gray(220));
        v.widgets.inactive.weak_bg_fill = Color32::from_gray(30);
    }
    v.hyperlink_color = Color32::from_rgb(134, 239, 172);
    // Empty boxes and radio buttons: a frame that can be seen (3 : 1) on every surface.
    v.widgets.inactive.bg_fill = Color32::from_rgb(82, 91, 106);
    v.window_corner_radius = CornerRadius::same(crate::ui_kit::r::L);
    // Marked text, the filled part of sliders, chosen entries: the app's green, dark enough for
    // white text. (Selected cues have their own colour, see `SELECTED`.)
    v.selection.bg_fill = ACCENT_BG;
    // Also the frame of the field being typed in; 7 : 1 as text on `ACCENT_BG`.
    v.selection.stroke = Stroke::new(1.5, Color32::from_rgb(187, 247, 208));
    style.visuals = v;
    style.spacing.item_spacing = egui::vec2(8.0, 6.0);
    // Dialogs and menus: text does not touch the edge.
    style.spacing.menu_margin = egui::Margin::same(12);
    style.spacing.button_padding = egui::vec2(10.0, 5.0);
    style.spacing.interact_size.y = 26.0;
    // Dense: the setup's general page fits a 760 × 540 window without scrolling.
    style.spacing.window_margin = egui::Margin::same(crate::ui_kit::sp::S as i8);
    // Text sizes: body, small, heading, monospace.
    let (body, small, heading, mono) = if touch {
        (16.0, 13.0, 22.0, 15.0)
    } else {
        (14.0, 12.0, 20.0, 13.0)
    };
    if touch {
        let t = crate::responsive::TOUCH_TARGET;
        style.spacing.item_spacing = egui::vec2(10.0, 8.0);
        // 12 px above and below the text: 44 px buttons and text fields with
        // the text centred.
        style.spacing.button_padding = egui::vec2(14.0, 12.0);
        style.spacing.interact_size = egui::vec2(t, t);
        style.spacing.icon_width = 24.0;
        style.spacing.icon_width_inner = 14.0;
        style.spacing.icon_spacing = 8.0;
        style.spacing.combo_width = 120.0;
        style.spacing.menu_width = 260.0;
        style.spacing.slider_width = 140.0;
        // Solid, wide scroll bars that can be grabbed with a finger.
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.spacing.scroll.bar_width = 14.0;
    }
    style
        .text_styles
        .insert(TextStyle::Body, FontId::new(body, FontFamily::Proportional));
    style.text_styles.insert(
        TextStyle::Button,
        FontId::new(body, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Small,
        FontId::new(small, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Heading,
        FontId::new(heading, FontFamily::Proportional),
    );
    style.text_styles.insert(
        TextStyle::Monospace,
        FontId::new(mono, FontFamily::Monospace),
    );
    ctx.set_style_of(egui::Theme::Dark, style);
}

/// Large tabular digits for clocks.
pub fn clock_font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

/// The see-through row tint for a cue colour (lighter on a selected row so
/// the selection still shows).
pub fn cue_tint(c: Color32, selected: bool) -> Color32 {
    c.gamma_multiply(if selected { 0.16 } else { 0.30 })
}

/// Where a cue sits among groups, for drawing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupPlace {
    /// Its own colour, else that of the nearest coloured group around it.
    pub color: String,
    /// The colour of each enclosing group, outermost first ("" = none).
    pub chain: Vec<String>,
    /// Last cue inside its group (the bracket ends here).
    pub last: bool,
}

/// [`GroupPlace`] of every cue in `cues` (and inside its groups).
pub fn group_places(cues: &[sm_core::model::Cue]) -> std::collections::HashMap<u64, GroupPlace> {
    fn walk(
        cues: &[sm_core::model::Cue],
        inherited: &str,
        chain: &mut Vec<String>,
        out: &mut std::collections::HashMap<u64, GroupPlace>,
    ) {
        for (i, c) in cues.iter().enumerate() {
            let color = if c.color.is_empty() {
                inherited
            } else {
                c.color.as_str()
            };
            out.insert(
                c.id,
                GroupPlace {
                    color: color.to_string(),
                    chain: chain.clone(),
                    last: i + 1 == cues.len(),
                },
            );
            if let sm_core::model::CueKind::Group(g) = &c.kind {
                chain.push(c.color.clone());
                walk(&g.children, color, chain, out);
                chain.pop();
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    walk(cues, "", &mut Vec::new(), &mut out);
    out
}

/// Line colour of a group bracket.
pub fn bracket_color(group_color: &str) -> Color32 {
    cue_color(group_color).unwrap_or(Color32::from_gray(120))
}

#[cfg(test)]
mod group_tests {
    use super::*;
    use sm_core::model::{Cue, CueKind, GroupCue};

    #[test]
    fn children_take_the_group_colour() {
        let kid = |id, color: &str| Cue {
            id,
            color: color.into(),
            ..Cue::default()
        };
        let inner = Cue {
            id: 5,
            kind: CueKind::Group(GroupCue {
                children: vec![kid(6, "")],
                ..GroupCue::default()
            }),
            ..Cue::default()
        };
        let g = Cue {
            id: 1,
            color: "blue".into(),
            kind: CueKind::Group(GroupCue {
                children: vec![kid(2, ""), kid(3, "red"), inner],
                ..GroupCue::default()
            }),
            ..Cue::default()
        };
        let p = group_places(&[g, kid(9, "")]);
        assert_eq!(p[&2].color, "blue");
        assert_eq!(p[&3].color, "red", "own colour wins");
        assert_eq!(p[&6].color, "blue", "inherited through an uncoloured group");
        assert_eq!(p[&6].chain, vec!["blue".to_string(), String::new()]);
        assert!(p[&5].last && !p[&2].last);
        assert_eq!(p[&9].color, "");
    }
}
