//! Colors and drawing shared by all screens.

use eframe::egui::{Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, vec2};

use crate::triage::{Counts, Decision};

pub(super) const BACKGROUND: Color32 = Color32::from_gray(16);
pub(super) const TEXT: Color32 = Color32::from_gray(225);
pub(super) const MUTED: Color32 = Color32::from_gray(150);
pub(super) const WARNING: Color32 = Color32::from_rgb(245, 185, 85);
const BAR: Color32 = Color32::from_gray(28);
const KEPT: Color32 = Color32::from_rgb(110, 205, 130);
const REJECTED: Color32 = Color32::from_rgb(240, 120, 110);

pub(super) const BAR_HEIGHT: f32 = 36.0;
pub(super) const MARGIN: f32 = 14.0;
const ICON_RADIUS: f32 = 5.0;
const SMALL_TEXT: f32 = 15.0;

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
pub(super) fn draw_state(painter: &Painter, left: Pos2, state: Option<Decision>) {
    let (name, color) = match state {
        Some(Decision::Keep) => ("Kept", KEPT),
        Some(Decision::Reject) => ("Rejected", REJECTED),
        None => ("Undecided", MUTED),
    };
    let icon = left + vec2(ICON_RADIUS, 0.0);
    draw_state_icon(painter, icon, state, color);
    let text = icon + vec2(ICON_RADIUS + 6.0, 0.0);
    draw_text(painter, text, Align2::LEFT_CENTER, name, color);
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

pub(super) fn describe_counts(counts: Counts) -> String {
    format!(
        "{} kept   {} rejected   {} left",
        counts.kept, counts.rejected, counts.undecided
    )
}

/// Formats a size like Explorer: powers of 1024 and one decimal.
pub(super) fn describe_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} bytes");
    }
    let mut unit = 0;
    let mut scale: u64 = 1024;
    while bytes / scale >= 1024 && unit + 1 < UNITS.len() {
        scale *= 1024;
        unit += 1;
    }
    let tenths = bytes % scale * 10 / scale;
    format!("{}.{tenths} {}", bytes / scale, UNITS[unit])
}

/// Formats an error with its causes.
pub(super) fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_use_the_largest_fitting_unit() {
        assert_eq!(describe_size(0), "0 bytes");
        assert_eq!(describe_size(1023), "1023 bytes");
        assert_eq!(describe_size(1536), "1.5 KB");
        assert_eq!(describe_size(1024 * 1024 - 1), "1023.9 KB");
        assert_eq!(describe_size(5 << 30), "5.0 GB");
        assert_eq!(describe_size(u64::MAX), "16777215.9 TB");
    }
}
