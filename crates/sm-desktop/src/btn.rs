//! Show Master's way to the suite's buttons (`ui_buttons.rs`, the same file in every app): they
//! follow touch mode (44 px) and high contrast (a white frame), open menus, and come as the big
//! tiles of the live view.
//!
//! Green has three meanings here, kept apart by size and form: the app's bright green on small
//! symbol blocks and selected tabs (accent), a green frame or row with the word NEXT (the cue
//! standing by), and the deep green GO, the only large green area. A state that is fine is always
//! written out.

use crate::ui_buttons::{self as kit, IconButton};
use crate::ui_kit::{c, mix, r, ts};
use egui::{
    pos2, vec2, Align2, Color32, CornerRadius, FontId, Id, Rect, Response, Role, Sense, Stroke,
    StrokeKind, Ui, Vec2, WidgetInfo,
};

pub use crate::ui_buttons::Icon;

fn contrast_id() -> Id {
    Id::unique("sm_high_contrast")
}

pub fn set_high_contrast(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(contrast_id(), on));
}

fn high_contrast(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(contrast_id())).unwrap_or(false)
}

#[must_use = "add it with ui.add()"]
pub struct Btn {
    inner: IconButton,
    h: f32,
}

/// A button with a symbol and a word.
pub fn button(icon: Icon, text: impl Into<String>) -> Btn {
    Btn {
        inner: kit::button(icon, text),
        h: kit::H,
    }
}

/// Only the symbol; `name` is its tooltip.
pub fn icon_only(icon: Icon, name: impl Into<String>) -> Btn {
    Btn {
        inner: kit::icon_only(icon, name),
        h: kit::H,
    }
}

impl Btn {
    fn with(self, f: impl FnOnce(IconButton) -> IconButton) -> Self {
        Btn {
            inner: f(self.inner),
            h: self.h,
        }
    }
    pub fn primary(self) -> Self {
        self.with(IconButton::primary)
    }
    pub fn danger(self) -> Self {
        self.with(IconButton::danger)
    }
    pub fn quiet(self) -> Self {
        self.with(IconButton::quiet)
    }
    /// Removes one row of a list: red, but quiet, as there are many of them.
    pub fn remove(self) -> Self {
        self.quiet().with(|b| b.color(c::ERROR))
    }
    pub fn selected(self, on: bool) -> Self {
        self.with(|b| b.selected(on))
    }
    pub fn min_width(self, w: f32) -> Self {
        self.with(|b| b.min_width(w))
    }
    pub fn small(self) -> Self {
        self.height(kit::H_SMALL)
    }
    pub fn height(mut self, h: f32) -> Self {
        self.h = h;
        self
    }
}

fn height(ctx: &egui::Context, h: f32) -> f32 {
    if crate::responsive::get(ctx).touch {
        h.max(crate::responsive::TOUCH_TARGET)
    } else {
        h
    }
}

impl egui::Widget for Btn {
    fn ui(self, ui: &mut Ui) -> Response {
        let h = height(ui.ctx(), self.h);
        let resp = ui.add(self.inner.height(h));
        if high_contrast(ui.ctx()) {
            ui.painter().rect_stroke(
                resp.rect,
                CornerRadius::same(r::M),
                Stroke::new(
                    1.5,
                    Color32::from_gray(if ui.is_enabled() { 220 } else { 110 }),
                ),
                StrokeKind::Inside,
            );
        }
        resp
    }
}

/// Room a button with this word takes in a row, with the gap after it (for fitting toolbars).
pub fn width(ui: &Ui, text: &str) -> f32 {
    let h = height(ui.ctx(), kit::H);
    let size = if h >= kit::H_LARGE {
        ts::TITLE
    } else {
        ts::BODY
    };
    let word = ui
        .painter()
        .layout_no_wrap(text.into(), FontId::proportional(size), Color32::WHITE)
        .size()
        .x;
    h + 2.0 * (h * 0.32).round() + word + ui.spacing().item_spacing.x
}

/// A button that opens a menu.
pub fn menu(ui: &mut Ui, button: Btn, content: impl FnOnce(&mut Ui)) -> Response {
    let resp = ui.add(button);
    let room = (ui.ctx().content_rect().height() - 40.0).max(100.0);
    egui::Popup::menu(&resp).show(|ui| {
        // Long menus scroll in a low window.
        egui::ScrollArea::vertical()
            .max_height(room)
            .show(ui, content);
    });
    resp
}

/// What a tile of the live view says by its colour.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tile {
    Normal,
    /// Stops something: a red block.
    Stop,
    /// The show is paused: all of it amber.
    Paused,
}

/// A big button of the live view, exactly `size`: the word is made smaller before it is cut.
pub fn tile(ui: &mut Ui, size: Vec2, icon: Icon, word: &str, hint: &str, kind: Tile) -> bool {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), word));
    let own = match kind {
        Tile::Normal => crate::theme::NEXT,
        Tile::Stop => c::LIVE,
        Tile::Paused => crate::theme::PAUSED,
    };
    let (face, ink, block, mark) = match kind {
        // Dim, so that GO is the only large green thing.
        Tile::Normal => (c::BG3, c::TEXT_STRONG, mix(c::BG3, own, 0.25), own),
        Tile::Stop => (c::BG3, c::TEXT_STRONG, own, Color32::WHITE),
        Tile::Paused => (own, c::INK, mix(own, c::INK, 0.86), own),
    };
    face_of(ui, &resp, rect, face, block);
    let side = block_width(rect);
    let p = ui.painter();
    let half = (side.min(rect.height()) * 0.23).min(16.0);
    let left = Rect::from_min_size(rect.min, vec2(side, rect.height()));
    kit::paint(
        p,
        Rect::from_center_size(left.center(), Vec2::splat(half * 2.0)),
        icon,
        mark,
    );
    let room = rect.width() - side - 10.0;
    let mut font = if size.y < 44.0 { 16.0 } else { 18.0 };
    let mut g = p.layout_no_wrap(word.into(), FontId::proportional(font), ink);
    while g.size().x > room && font > ts::META {
        font -= 1.0;
        g = p.layout_no_wrap(word.into(), FontId::proportional(font), ink);
    }
    let at = pos2(
        rect.left() + side + (rect.width() - side - g.size().x) / 2.0,
        rect.center().y - g.size().y / 2.0,
    );
    ui.painter_at(rect).galley(at, g, ink);
    resp.on_hover_text(hint).clicked()
}

/// Width of the symbol block of a tile.
fn block_width(rect: Rect) -> f32 {
    rect.height().min(rect.width() * 0.3).min(110.0)
}

/// Face, block and (high contrast) frame of a tile.
fn face_of(ui: &Ui, resp: &Response, rect: Rect, face: Color32, block: Color32) {
    let shade = |k: Color32| {
        if resp.is_pointer_button_down_on() {
            mix(k, c::INK, 0.18)
        } else if resp.hovered() || resp.has_focus() {
            mix(k, Color32::WHITE, 0.08)
        } else {
            k
        }
    };
    let rad = CornerRadius::same(r::M);
    let p = ui.painter();
    p.rect_filled(rect, rad, shade(face));
    p.rect_filled(
        Rect::from_min_size(rect.min, vec2(block_width(rect), rect.height())),
        CornerRadius {
            ne: 0,
            se: 0,
            ..rad
        },
        shade(block),
    );
    if high_contrast(ui.ctx()) {
        p.rect_stroke(
            rect,
            rad,
            Stroke::new(2.0, Color32::WHITE),
            StrokeKind::Inside,
        );
    }
}

/// GO and PANIC: all of it in `color`, a darker block with the symbol, a large word and maybe a
/// line below it.
pub fn big(
    ui: &mut Ui,
    size: Vec2,
    icon: Icon,
    word: &str,
    word_size: f32,
    color: Color32,
    below: Option<&str>,
) -> Response {
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), word));
    face_of(ui, &resp, rect, color, mix(color, c::INK, 0.42));
    let side = block_width(rect);
    let p = ui.painter_at(rect);
    let left = Rect::from_min_size(rect.min, vec2(side, rect.height()));
    let half = (side.min(rect.height()) * 0.24).min(30.0);
    kit::paint(
        &p,
        Rect::from_center_size(left.center(), Vec2::splat(half * 2.0)),
        icon,
        Color32::WHITE,
    );
    let free = Rect::from_min_max(pos2(left.right(), rect.top()), rect.max);
    let mut font = word_size;
    let fits = |font: f32| {
        p.layout_no_wrap(word.into(), FontId::proportional(font), Color32::WHITE)
            .size()
            .x
            <= free.width() - 8.0
    };
    while font > ts::META && !fits(font) {
        font -= 1.0;
    }
    p.text(
        free.center(),
        Align2::CENTER_CENTER,
        word,
        FontId::proportional(font),
        Color32::WHITE,
    );
    if let Some(t) = below {
        let g = p.layout(
            t.into(),
            FontId::proportional((size.y * 0.12).clamp(12.0, 18.0)),
            Color32::WHITE,
            free.width() - 12.0,
        );
        p.galley(
            pos2(
                free.center().x - g.size().x / 2.0,
                rect.bottom() - (size.y * 0.06).clamp(4.0, 12.0) - g.size().y,
            ),
            g,
            Color32::WHITE,
        );
    }
    resp
}
