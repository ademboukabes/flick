//! Panel telling where a photo comes from, on top of it.

use eframe::egui::{Align2, Color32, CornerRadius, Painter, Rect, vec2};

use super::language::Language;
use super::pictures::Picture;
use super::widgets::{MARGIN, MUTED, TEXT, draw_text};

const LINE_HEIGHT: f32 = 23.0;
const BACKGROUND: Color32 = Color32::from_black_alpha(190);

/// Draws the details of a photo in the corner of `area`.
pub(super) fn draw_details(
    painter: &Painter,
    area: Rect,
    name: &str,
    picture: Option<&Picture>,
    language: Language,
) {
    let mut lines = vec![name.to_owned()];
    if let Some(picture) = picture {
        let info = &picture.info;
        lines.extend(info.taken.map(|taken| language.taken(taken)));
        let size = picture.content.as_ref().ok().map(|texture| {
            let size = texture.full_size();
            language.dimensions(size.x, size.y)
        });
        let weight = picture.stamp.map(|stamp| language.size(stamp.size));
        lines.extend(joined(size.into_iter().chain(weight)));
        lines.extend(info.camera.clone());
        lines.extend(joined(info.settings.iter().cloned()));
    }

    // Drawing outside of the clip area only measures.
    let nowhere = painter.with_clip_rect(Rect::NOTHING);
    let draw = |painter: &Painter| {
        let mut position = area.left_top() + vec2(2.0 * MARGIN, 2.0 * MARGIN);
        let mut width: f32 = 0.0;
        for (index, line) in lines.iter().enumerate() {
            let color = if index == 0 { TEXT } else { MUTED };
            let text = draw_text(painter, position, Align2::LEFT_TOP, line, color);
            width = width.max(text.width());
            position.y += LINE_HEIGHT;
        }
        vec2(width, position.y - area.top() - 2.0 * MARGIN)
    };
    let size = draw(&nowhere) + vec2(2.0 * MARGIN, 2.0 * MARGIN - 4.0);
    let panel = Rect::from_min_size(area.left_top() + vec2(MARGIN, MARGIN), size);
    painter.rect_filled(panel, CornerRadius::same(8), BACKGROUND);
    draw(painter);
}

fn joined(parts: impl Iterator<Item = String>) -> Option<String> {
    let parts: Vec<_> = parts.collect();
    (!parts.is_empty()).then(|| parts.join("   ·   "))
}
