//! Colors and drawing shared by all screens.

use eframe::egui::{
    Align2, Color32, CornerRadius, CursorIcon, FontId, Id, Painter, Pos2, Rect, Sense, Shape,
    Stroke, StrokeKind, Ui, pos2, vec2,
};

use super::language::Language;
use crate::triage::Decision;

pub(super) const BACKGROUND: Color32 = Color32::from_gray(16);
pub(super) const TEXT: Color32 = Color32::from_gray(225);
pub(super) const MUTED: Color32 = Color32::from_gray(150);
pub(super) const WARNING: Color32 = Color32::from_rgb(245, 185, 85);
const ACCENT: Color32 = Color32::from_rgb(255, 84, 54);
const ACCENT_HOVERED: Color32 = Color32::from_rgb(255, 118, 92);
const ON_ACCENT: Color32 = Color32::from_gray(16);
const BUTTON: Color32 = Color32::from_gray(46);
const BUTTON_HOVERED: Color32 = Color32::from_gray(64);
const BAR: Color32 = Color32::from_gray(28);
const KEPT: Color32 = Color32::from_rgb(110, 205, 130);
const REJECTED: Color32 = Color32::from_rgb(240, 120, 110);

pub(super) const BAR_HEIGHT: f32 = 36.0;
pub(super) const MARGIN: f32 = 14.0;
const ICON_RADIUS: f32 = 5.0;
const SMALL_TEXT: f32 = 15.0;
const KEY_TEXT: f32 = 13.0;
const KEYS_GAP: f32 = 18.0;
const BUTTON_GAP: f32 = 12.0;

/// Something to click, which always has a key too.
pub(super) struct Button<'a> {
    pub(super) label: &'a str,
    pub(super) key: &'a str,
    /// Draws attention to the main action of a screen.
    pub(super) is_main: bool,
}

/// Height of the buttons of a screen.
pub(super) const LARGE: f32 = 44.0;
/// Height of the buttons of a bar.
pub(super) const SMALL: f32 = 26.0;

/// Splits the bar off the bottom of `area`, and draws its background.
pub(super) fn split_bar(painter: &Painter, area: Rect) -> (Rect, Rect) {
    let (content, bar) = area.split_top_bottom_at_y(area.bottom() - BAR_HEIGHT);
    painter.rect_filled(bar, 0.0, BAR);
    (content, bar)
}

/// Writes small text and returns where it is.
pub(super) fn draw_text(
    painter: &Painter,
    position: Pos2,
    align: Align2,
    text: &str,
    color: Color32,
) -> Rect {
    painter.text(
        position,
        align,
        text,
        FontId::proportional(SMALL_TEXT),
        color,
    )
}

/// Writes a title in the middle of `area`, with a detail below.
pub(super) fn draw_message(painter: &Painter, area: Rect, title: &str, detail: &str) {
    let center = area.center();
    draw_title(
        painter,
        center - vec2(0.0, 6.0),
        Align2::CENTER_BOTTOM,
        title,
    );
    let below = center + vec2(0.0, 6.0);
    draw_text(painter, below, Align2::CENTER_TOP, detail, MUTED);
}

pub(super) fn draw_title(painter: &Painter, position: Pos2, align: Align2, title: &str) {
    painter.text(position, align, title, FontId::proportional(24.0), TEXT);
}

/// Draws the state of a photo as an icon and a word, starting at `left`.
///
/// Returns where the word is.
pub(super) fn draw_state(
    painter: &Painter,
    left: Pos2,
    state: Option<Decision>,
    language: Language,
) -> Rect {
    let texts = language.texts();
    let (name, color) = match state {
        Some(Decision::Keep) => (texts.kept, KEPT),
        Some(Decision::Reject) => (texts.rejected, REJECTED),
        None => (texts.undecided, MUTED),
    };
    let icon = left + vec2(ICON_RADIUS, 0.0);
    draw_state_icon(painter, icon, state, color);
    let text = icon + vec2(ICON_RADIUS + 6.0, 0.0);
    draw_text(painter, text, Align2::LEFT_CENTER, name, color)
}

/// Draws a check, a cross or a dash, which the bundled fonts lack.
fn draw_state_icon(painter: &Painter, center: Pos2, state: Option<Decision>, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let line = |points: &[(f32, f32)]| {
        let points = points
            .iter()
            .map(|&(x, y)| center + ICON_RADIUS * vec2(x, y));
        painter.add(Shape::line(points.collect(), stroke));
    };
    match state {
        Some(Decision::Keep) => line(&[(-0.9, 0.1), (-0.2, 0.8), (1.0, -0.7)]),
        Some(Decision::Reject) => {
            line(&[(-0.8, -0.8), (0.8, 0.8)]);
            line(&[(-0.8, 0.8), (0.8, -0.8)]);
        }
        None => line(&[(-0.8, 0.0), (0.8, 0.0)]),
    }
}

/// Draws the outline of a key and returns where it is.
fn draw_key(painter: &Painter, left: Pos2, key: &str, color: Color32) -> Rect {
    let font = FontId::proportional(KEY_TEXT);
    let text = painter.layout_no_wrap(key.to_owned(), font, color);
    let size = vec2((text.size().x + 12.0).max(22.0), 20.0);
    let area = Rect::from_min_size(left - vec2(0.0, size.y / 2.0), size);
    let stroke = Stroke::new(1.0, color.gamma_multiply(0.6));
    painter.rect_stroke(area, CornerRadius::same(5), stroke, StrokeKind::Inside);
    painter.galley(area.center() - text.size() / 2.0, text, color);
    area
}

/// Lists keys and what they do, starting at `left`, and returns where the list ends.
pub(super) fn draw_keys(painter: &Painter, left: Pos2, keys: &[(&str, &str)]) -> f32 {
    let mut left = left;
    for (key, action) in keys {
        let key = draw_key(painter, left, key, MUTED);
        let after = key.right_center() + vec2(7.0, 0.0);
        let action = draw_text(painter, after, Align2::LEFT_CENTER, action, MUTED);
        left = action.right_center() + vec2(KEYS_GAP, 0.0);
    }
    left.x
}

/// Lists keys in the middle of `area`, or nothing if they do not fit.
pub(super) fn draw_centered_keys(painter: &Painter, area: Rect, keys: &[(&str, &str)]) {
    // Drawing outside of the clip area only measures.
    let nowhere = painter.with_clip_rect(Rect::NOTHING);
    let width = draw_keys(&nowhere, pos2(0.0, 0.0), keys) - KEYS_GAP;
    if width <= area.width() {
        let left = area.center() - vec2(width / 2.0, 0.0);
        draw_keys(painter, left, keys);
    }
}

/// Shows buttons side by side and returns the one that was clicked.
pub(super) fn show_buttons(
    ui: &Ui,
    position: Pos2,
    align: Align2,
    height: f32,
    buttons: &[Button],
) -> Option<usize> {
    let painter = ui.painter();
    let font = FontId::proportional(if height > SMALL { 17.0 } else { SMALL_TEXT });
    let padding = height * 0.36;
    let layout = |button: &Button| {
        let color = if button.is_main { ON_ACCENT } else { TEXT };
        let label = painter.layout_no_wrap(button.label.to_owned(), font.clone(), color);
        let key = FontId::proportional(KEY_TEXT);
        let key = painter.layout_no_wrap(button.key.to_owned(), key, color);
        let key = (key.size().x + 12.0).max(22.0);
        let width = 2.0 * padding + label.size().x + 10.0 + key;
        (label, color, width)
    };
    let layouts: Vec<_> = buttons.iter().map(layout).collect();
    let width = layouts
        .iter()
        .map(|(.., width)| width + BUTTON_GAP)
        .sum::<f32>()
        - BUTTON_GAP;
    let mut left = align
        .anchor_size(position, vec2(width, height))
        .left_center();
    let mut clicked = None;
    for (index, (button, (label, color, width))) in buttons.iter().zip(layouts).enumerate() {
        let area = Rect::from_min_size(left - vec2(0.0, height / 2.0), vec2(width, height));
        // Not focusable: Space and the arrows already have a meaning.
        let response = ui.interact(area, Id::unique((button.label, button.key)), Sense::CLICK);
        if response.clicked() {
            clicked = Some(index);
        }
        if response.hovered() {
            ui.set_cursor_icon(CursorIcon::PointingHand);
        }
        let fill = match (button.is_main, response.hovered()) {
            (true, false) => ACCENT,
            (true, true) => ACCENT_HOVERED,
            (false, false) => BUTTON,
            (false, true) => BUTTON_HOVERED,
        };
        painter.rect_filled(area, CornerRadius::same(8), fill);
        let text = area.left_center() + vec2(padding, -label.size().y / 2.0);
        let key = area.left_center() + vec2(padding + label.size().x + 10.0, 0.0);
        painter.galley(text, label, color);
        draw_key(painter, key, button.key, color);
        left.x += width + BUTTON_GAP;
    }
    clicked
}
