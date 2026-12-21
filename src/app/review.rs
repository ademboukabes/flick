//! Screen summing up a session, where rejected photos can be kept after all.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::{
    Align2, Color32, Context, CornerRadius, Key, Painter, Rect, ScrollArea, Stroke, StrokeKind, Ui,
    UiBuilder, Vec2, vec2,
};

use super::language::Language;
use super::pictures::Pictures;
use super::removal::{Progress, Removal};
use super::widgets::{
    Button, LARGE, MARGIN, MUTED, TEXT, draw_keys, draw_message, draw_state, draw_text, draw_title,
    show_buttons, split_bar,
};
use crate::session::Session;
use crate::triage::Decision;

const HEADER_HEIGHT: f32 = 92.0;
const TILE: Vec2 = vec2(210.0, 190.0);
const TILE_LABEL_HEIGHT: f32 = 30.0;
/// Decoding size of a thumbnail, sharp on screens scaled up to 200%.
const THUMBNAIL_BOUNDS: [usize; 2] = [400, 320];
const TILE_BACKGROUND: Color32 = Color32::from_gray(26);
/// A photo kept after all stays visible, but fades.
const FADED: Color32 = Color32::from_black_alpha(170);

pub(super) struct Review {
    language: Language,
    /// Photos that were rejected when the review opened.
    photos: Vec<usize>,
    /// Position in `photos`.
    selected: usize,
    columns: usize,
    scroll_to_selected: bool,
    thumbnails: Pictures,
    /// Open on top of the review.
    removal: Option<Removal>,
}

impl Review {
    pub(super) fn new(ctx: &Context, session: &Session, language: Language) -> Self {
        Self {
            language,
            photos: session.triage().rejected().collect(),
            selected: 0,
            columns: 1,
            scroll_to_selected: false,
            thumbnails: Pictures::new(ctx, Arc::clone(session.paths())),
            removal: None,
        }
    }

    /// Selects a photo, or returns `false` if it is not part of the review.
    pub(super) fn select(&mut self, index: usize) -> bool {
        let Ok(position) = self.photos.binary_search(&index) else {
            return false;
        };
        self.selected = position;
        self.scroll_to_selected = true;
        true
    }

    /// Tells whether decisions are on hold, while photos are being sent away.
    pub(super) fn is_removing(&self) -> bool {
        self.removal.is_some()
    }

    /// Returns whether the key was used.
    pub(super) fn handle_key(
        &mut self,
        session: &mut Session,
        key: Key,
        command: bool,
        repeat: bool,
    ) -> bool {
        if let Some(removal) = &mut self.removal {
            return removal.handle_key(key, repeat);
        }
        // Mac keyboards only have the second one.
        if matches!(key, Key::Delete | Key::Backspace) && !repeat {
            self.ask_to_remove(session);
            return true;
        }
        let Some(&photo) = self.photos.get(self.selected) else {
            return false;
        };
        let last = self.photos.len() - 1;
        let selected = match key {
            Key::ArrowRight => self.selected + 1,
            Key::ArrowLeft => self.selected.saturating_sub(1),
            Key::ArrowDown => self.selected + self.columns,
            // Stay in the same column on the first row.
            Key::ArrowUp => self
                .selected
                .checked_sub(self.columns)
                .unwrap_or(self.selected),
            Key::Space if !repeat => {
                session.revise(photo, Decision::Keep);
                self.selected + 1
            }
            Key::X if !repeat && !command => {
                session.revise(photo, Decision::Reject);
                self.selected + 1
            }
            _ => return false,
        };
        self.selected = selected.min(last);
        self.scroll_to_selected = true;
        true
    }

    fn ask_to_remove(&mut self, session: &Session) {
        self.removal = Removal::ask(session.rejected(), self.language);
    }

    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) -> Progress {
        if let Some(removal) = &mut self.removal {
            let progress = removal.show(ui, session);
            if progress == Progress::Cancelled {
                self.removal = None;
            }
            return progress;
        }
        let (content, bar) = split_bar(ui.painter(), ui.max_rect());
        let (header, grid) = content.split_top_bottom_at_y(content.top() + HEADER_HEIGHT);
        self.show_header(ui, header, session);
        let texts = self.language.texts();
        if self.photos.is_empty() {
            let (title, detail) = (texts.nothing_rejected, texts.nothing_rejected_detail);
            draw_message(ui.painter(), grid, title, detail);
        } else {
            let builder = UiBuilder::new().max_rect(grid.shrink2(vec2(MARGIN, 0.0)));
            ui.scope_builder(builder, |ui| self.show_grid(ui, session));
        }

        let left = bar.left_center() + vec2(MARGIN, 0.0);
        let keys = [
            (texts.key_space, texts.keep),
            ("X", texts.reject),
            ("Ctrl+Z", texts.undo),
            (texts.key_escape, texts.back_to_photos),
        ];
        draw_keys(ui.painter(), left, &keys);
        Progress::None
    }

    fn show_header(&mut self, ui: &Ui, area: Rect, session: &Session) {
        let (painter, triage) = (ui.painter(), session.triage());
        let left = area.left_top() + vec2(MARGIN + 5.0, 18.0);
        let title = self.language.texts().review;
        draw_title(painter, left, Align2::LEFT_TOP, title);
        let summary = format!(
            "{}   ·   {}",
            self.language.counts(triage.counts()),
            self.language.to_free(triage.rejected_size()),
        );
        let below = left + vec2(0.0, 34.0);
        draw_text(painter, below, Align2::LEFT_TOP, &summary, MUTED);

        let rejected = triage.counts().rejected;
        if rejected == 0 {
            return;
        }
        let send = Button {
            label: &self.language.send_photos(rejected),
            key: self.language.texts().key_delete,
            is_main: true,
        };
        let right = area.right_center() - vec2(MARGIN + 5.0, 0.0);
        if show_buttons(ui, right, Align2::RIGHT_CENTER, LARGE, &[send]).is_some() {
            self.ask_to_remove(session);
            ui.request_repaint();
        }
    }

    fn show_grid(&mut self, ui: &mut Ui, session: &Session) {
        self.columns = whole(ui.available_width() / TILE.x).max(1);
        let rows = self.photos.len().div_ceil(self.columns);
        ScrollArea::vertical()
            .auto_shrink(false)
            .show_viewport(ui, |ui, viewport| {
                ui.set_height(length(rows) * TILE.y);
                let origin = ui.max_rect().min;
                let columns = self.columns;
                let tile = |position: usize| {
                    let offset = vec2(length(position % columns), length(position / columns));
                    Rect::from_min_size(origin + offset * TILE, TILE)
                };

                if std::mem::take(&mut self.scroll_to_selected) {
                    ui.scroll_to_rect(tile(self.selected), None);
                }
                let visible = visible_tiles(viewport, columns, self.photos.len());
                self.load(ui, visible.clone());
                let clicked = ui
                    .input(|input| {
                        let click = input.pointer.primary_clicked();
                        click.then(|| input.pointer.interact_pos()).flatten()
                    })
                    .filter(|position| ui.clip_rect().contains(*position));
                for position in visible {
                    let area = tile(position);
                    if clicked.is_some_and(|click| area.contains(click)) {
                        self.selected = position;
                    }
                    self.draw_tile(ui.painter(), area, position, session);
                }
            });
    }

    /// Decodes the visible thumbnails, starting with the selected one.
    fn load(&mut self, ui: &Ui, visible: Range<usize>) {
        let mut wanted = self.photos[visible].to_vec();
        let selected = self.photos[self.selected];
        // False sorts first, and the sort is stable.
        wanted.sort_by_key(|&index| index != selected);
        self.thumbnails
            .update(ui, selected, &wanted, THUMBNAIL_BOUNDS);
    }

    fn draw_tile(&self, painter: &Painter, area: Rect, position: usize, session: &Session) {
        let index = self.photos[position];
        let decision = session.triage().decision(index);
        let frame = area.shrink(5.0);
        let radius = CornerRadius::same(6);
        painter.rect_filled(frame, radius, TILE_BACKGROUND);

        let (image, label) = frame.split_top_bottom_at_y(frame.bottom() - TILE_LABEL_HEIGHT);
        let image = image.shrink(5.0);
        match self.thumbnails.get(index).map(|picture| &picture.content) {
            Some(Ok(texture)) => texture.draw_whole(painter, image),
            Some(Err(_)) => {
                let center = image.center();
                let unreadable = self.language.texts().unreadable;
                draw_text(painter, center, Align2::CENTER_CENTER, unreadable, MUTED);
            }
            None => {}
        }
        if decision != Some(Decision::Reject) {
            painter.rect_filled(image, 0.0, FADED);
        }
        let state = label.left_center() + vec2(8.0, 0.0);
        draw_state(painter, state, decision, self.language);
        if position == self.selected {
            let stroke = Stroke::new(2.0, TEXT);
            painter.rect_stroke(frame, radius, stroke, StrokeKind::Inside);
        }
    }
}

/// Lists the tiles in the visible part of the grid, so that huge ones stay fast.
fn visible_tiles(viewport: Rect, columns: usize, count: usize) -> Range<usize> {
    let first_row = whole(viewport.top() / TILE.y);
    let end_row = whole(viewport.bottom() / TILE.y) + 1;
    let end = (end_row * columns).min(count);
    (first_row * columns).min(end)..end
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "negative values saturate to zero, as wanted"
)]
fn whole(number: f32) -> usize {
    number as usize
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a pixel of error is invisible in a grid of millions of rows"
)]
fn length(count: usize) -> f32 {
    count as f32
}

#[cfg(test)]
mod tests {
    use eframe::egui::pos2;

    use super::*;

    #[test]
    fn only_visible_tiles_are_listed() {
        let viewport = |top: f32, bottom: f32| {
            Rect::from_min_max(pos2(0.0, top * TILE.y), pos2(800.0, bottom * TILE.y))
        };
        assert_eq!(visible_tiles(viewport(0.0, 1.5), 4, 100), 0..8);
        assert_eq!(visible_tiles(viewport(2.5, 4.5), 4, 100), 8..20);
        assert_eq!(visible_tiles(viewport(0.0, 5.0), 4, 6), 0..6);
        assert_eq!(visible_tiles(viewport(50.0, 55.0), 4, 6), 6..6);
    }
}
