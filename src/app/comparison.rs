//! Screen showing similar photos side by side, to keep the best one.

use std::sync::Arc;

use eframe::egui::{Align2, Context, CursorIcon, Key, Modifiers, Rect, Ui, Vec2, vec2};

use super::language::Language;
use super::pictures::{Pictures, Texture};
use super::sorting::KEYBOARD_STEP;
use super::widgets::{
    Button, LARGE, MARGIN, TEXT, draw_centered_keys, draw_state, draw_text, show_buttons, split_bar,
};
use super::zoom::Zoom;
use crate::series::MAX_SERIES;
use crate::session::Session;
use crate::triage::Decision;

/// Largest side decoded to zoom in. Several photos at full resolution could fill the
/// memory of a small computer.
///
/// It is the width of the 12-megapixel photos of most phones, and exactly half of their
/// 48-megapixel ones, which JPEG files decode directly.
const DETAIL_SIDE: usize = 4032;
const HEADER_HEIGHT: f32 = 40.0;
/// Space below each photo for its button.
const CHOICE_HEIGHT: f32 = LARGE + 16.0;
const GAP: f32 = 6.0;
/// Keys choosing a photo, in display order.
const CHOICES: [(Key, &str); MAX_SERIES] = [
    (Key::Num1, "1"),
    (Key::Num2, "2"),
    (Key::Num3, "3"),
    (Key::Num4, "4"),
];

/// What the user decided about the photos compared.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Answer {
    /// Keep the photo at this index, and reject the others.
    Best(usize),
    /// Decide the same for every photo.
    All(Decision),
    /// Go back without deciding.
    Close,
}

pub(super) struct Comparison {
    ctx: Context,
    language: Language,
    /// Similar photos, in display order.
    members: Vec<usize>,
    /// Point in the middle of every zoomed photo, from 0 to 1 on each side.
    zoom: Option<Vec2>,
    /// Finer version of the photos, started by the first zoom.
    details: Option<Pictures>,
    /// Size of the area of a photo in physical pixels.
    screen: Vec2,
}

impl Comparison {
    pub(super) fn new(ctx: &Context, members: Vec<usize>, language: Language) -> Self {
        Self {
            ctx: ctx.clone(),
            language,
            members,
            zoom: None,
            details: None,
            screen: Vec2::ZERO,
        }
    }

    pub(super) fn members(&self) -> &[usize] {
        &self.members
    }

    /// Returns whether the key was used, and what it decided.
    pub(super) fn handle_key(
        &mut self,
        key: Key,
        modifiers: Modifiers,
        repeat: bool,
        pictures: &Pictures,
    ) -> (bool, Option<Answer>) {
        let choice = CHOICES
            .iter()
            .zip(&self.members)
            .find(|((choice, _), _)| *choice == key);
        let answer = match key {
            Key::ArrowRight if modifiers.shift => return self.pan(vec2(-1.0, 0.0), pictures),
            Key::ArrowLeft if modifiers.shift => return self.pan(vec2(1.0, 0.0), pictures),
            Key::ArrowDown if modifiers.shift => return self.pan(vec2(0.0, -1.0), pictures),
            Key::ArrowUp if modifiers.shift => return self.pan(vec2(0.0, 1.0), pictures),
            _ if repeat => return (false, None),
            _ if let Some((_, &index)) = choice => Answer::Best(index),
            Key::Z => {
                self.zoom = match self.zoom {
                    None => Some(Vec2::splat(0.5)),
                    Some(_) => None,
                };
                return (true, None);
            }
            Key::Space => Answer::All(Decision::Keep),
            Key::X if !modifiers.command => Answer::All(Decision::Reject),
            Key::Escape | Key::C => Answer::Close,
            _ => return (false, None),
        };
        (true, Some(answer))
    }

    pub(super) fn show(
        &mut self,
        ui: &Ui,
        session: &Session,
        pictures: &Pictures,
    ) -> Option<Answer> {
        let texts = self.language.texts();
        let painter = ui.painter();
        let (content, bar) = split_bar(painter, ui.max_rect());
        let (header, grid) = content.split_top_bottom_at_y(content.top() + HEADER_HEIGHT);
        let center = header.center();
        draw_text(
            painter,
            center,
            Align2::CENTER_CENTER,
            texts.choose_best,
            TEXT,
        );

        let cells = self.cells(grid, pictures);
        if let Some(cell) = cells.first() {
            self.screen = photo_area(*cell).size() * ui.pixels_per_point();
        }
        self.drag(ui, grid, pictures);
        self.load_details(ui, session);

        let mut answer = None;
        for ((&index, cell), (_, key)) in self.members.iter().zip(cells).zip(CHOICES) {
            let area = photo_area(cell);
            if let Some(texture) = self.texture(index, pictures) {
                match self.zoom {
                    None => texture.draw_whole(painter, area),
                    Some(center) => {
                        let zoom = zoomed(texture, center, self.screen);
                        texture.draw(painter, area, zoom);
                    }
                }
            }
            let below = area.center_bottom() + vec2(0.0, CHOICE_HEIGHT / 2.0);
            let keep = Button {
                label: texts.keep_this,
                key,
                is_main: false,
            };
            let clicked = show_buttons(ui, below, Align2::CENTER_CENTER, LARGE, &[keep]);
            if clicked.is_some() {
                answer = Some(Answer::Best(index));
            }
            // Photos already sorted can be compared again.
            if let Some(decision) = session.triage().decision(index) {
                let left = area.left_bottom() + vec2(MARGIN, CHOICE_HEIGHT / 2.0);
                draw_state(painter, left, Some(decision), self.language);
            }
        }

        let keys = [
            (texts.key_space, texts.keep_all),
            ("X", texts.reject_all),
            ("Z", texts.zoom),
            (texts.key_escape, texts.back_to_photos),
        ];
        draw_centered_keys(painter, bar, &keys);
        answer
    }

    /// Splits `area` between the photos, to show them as large as possible.
    fn cells(&self, area: Rect, pictures: &Pictures) -> Vec<Rect> {
        let photo = self
            .members
            .iter()
            .find_map(|&index| self.texture(index, pictures))
            .map_or(vec2(4.0, 3.0), Texture::full_size);
        let count = self.members.len();
        let cell =
            |columns: usize| area.size() / vec2(side(columns), side(count.div_ceil(columns)));
        let scale = |columns: usize| {
            let space = photo_area(Rect::from_min_size(area.min, cell(columns))).size();
            (space / photo).min_elem()
        };
        // Between equal sizes, the last one wins: prefer fewer columns.
        let columns = (1..=count)
            .rev()
            .max_by(|&a, &b| scale(a).total_cmp(&scale(b)))
            .unwrap_or(1);
        let size = cell(columns);
        (0..count)
            .map(|position| {
                let place = vec2(side(position % columns), side(position / columns));
                Rect::from_min_size(area.min + place * size, size)
            })
            .collect()
    }

    /// Returns the best version ready of a photo.
    fn texture<'a>(&'a self, index: usize, pictures: &'a Pictures) -> Option<&'a Texture> {
        let details = self
            .details
            .as_ref()
            .filter(|_| self.zoom.is_some())
            .and_then(|details| details.get(index));
        details
            .and_then(|details| details.content.as_ref().ok())
            .or_else(|| pictures.get(index)?.content.as_ref().ok())
    }

    /// Moves every zoomed photo with the keyboard.
    fn pan(&mut self, direction: Vec2, pictures: &Pictures) -> (bool, Option<Answer>) {
        self.move_by(direction * self.screen * KEYBOARD_STEP, pictures);
        (true, None)
    }

    fn drag(&mut self, ui: &Ui, area: Rect, pictures: &Pictures) {
        if self.zoom.is_none() {
            return;
        }
        let (is_over, dragged) = ui.input(|input| {
            let pointer = &input.pointer;
            let origin = pointer.press_origin();
            let is_dragged =
                pointer.primary_down() && origin.is_some_and(|press| area.contains(press));
            let is_over = pointer
                .hover_pos()
                .is_some_and(|hover| area.contains(hover));
            (
                is_over,
                if is_dragged {
                    pointer.delta()
                } else {
                    Vec2::ZERO
                },
            )
        });
        if is_over {
            ui.set_cursor_icon(CursorIcon::Grab);
        }
        if dragged != Vec2::ZERO {
            self.move_by(dragged * ui.pixels_per_point(), pictures);
        }
    }

    /// Moves every zoomed photo by the same part of its size.
    fn move_by(&mut self, offset: Vec2, pictures: &Pictures) {
        let first = self
            .members
            .iter()
            .find_map(|&index| self.texture(index, pictures));
        if let (Some(center), Some(texture)) = (self.zoom, first) {
            let photo = texture.full_size();
            let moved = zoomed(texture, center, self.screen).moved(offset, photo, self.screen);
            self.zoom = Some(moved.center / photo);
        }
    }

    /// Decodes finer photos while they are zoomed, and frees them afterwards.
    fn load_details(&mut self, ui: &Ui, session: &Session) {
        if self.zoom.is_some() && self.details.is_none() {
            let paths = Arc::clone(session.paths());
            self.details = Some(Pictures::new(&self.ctx, paths));
        }
        if let Some(details) = &mut self.details {
            let is_zoomed = self.zoom.is_some();
            let wanted: &[usize] = if is_zoomed { &self.members } else { &[] };
            let side = ui.input(|input| input.max_texture_side).min(DETAIL_SIDE);
            details.update(ui, self.members[0], wanted, [side; 2]);
        }
    }
}

/// Shows a photo at its actual size, or as large as it stays sharp.
fn zoomed(texture: &Texture, center: Vec2, screen: Vec2) -> Zoom {
    let photo = texture.full_size();
    let sharp = side(DETAIL_SIDE) / photo.max_elem();
    let scale = sharp.min(1.0).max(Zoom::fit(photo, screen).scale);
    let center = center * photo;
    // Moving by nothing only brings the photo back inside its borders.
    Zoom { scale, center }.moved(Vec2::ZERO, photo, screen)
}

fn photo_area(cell: Rect) -> Rect {
    let inner = cell.shrink(GAP);
    inner.with_max_y(inner.bottom() - CHOICE_HEIGHT)
}

#[expect(
    clippy::cast_precision_loss,
    reason = "counts of cells and sides of photos are small"
)]
fn side(count: usize) -> f32 {
    count as f32
}
