//! Screen showing one photo at a time.

use std::sync::Arc;

use eframe::egui::{Align2, Context, CursorIcon, Key, Modifiers, Painter, Rect, Ui, Vec2, vec2};

use super::pictures::{Pictures, Texture};
use super::removal::Progress;
use super::review::Review;
use super::widgets::{
    MARGIN, MUTED, TEXT, WARNING, describe_counts, draw_message, draw_state, draw_text, split_bar,
};
use super::zoom::Zoom;
use crate::preload::window;
use crate::session::{Notice, Session};
use crate::triage::Decision;

/// Zoom for one point of mouse wheel: a notch is about 20%.
const WHEEL_SPEED: f32 = 0.004;
/// Part of the screen crossed by one press of Shift and an arrow.
const KEYBOARD_STEP: f32 = 0.15;

pub(super) struct Sorting {
    ctx: Context,
    session: Session,
    pictures: Pictures,
    /// Full resolution of the current photo, started by the first zoom.
    details: Option<Pictures>,
    /// Zoom on the photo at this index: moving to another one resets it.
    zoom: Option<(usize, Zoom)>,
    /// Photo on which the wheel started turning. Scrolling is smoothed, so the end of
    /// a movement could otherwise zoom the next photo.
    wheel_target: Option<usize>,
    /// Size of the photo area in physical pixels.
    screen: Vec2,
    /// Open on top of the photo.
    review: Option<Review>,
}

impl Sorting {
    pub(super) fn new(ctx: &Context, session: Session, bounds: [usize; 2]) -> Self {
        let sorting = Self {
            ctx: ctx.clone(),
            pictures: Pictures::new(ctx, Arc::clone(session.paths())),
            session,
            details: None,
            zoom: None,
            wheel_target: None,
            screen: Vec2::ZERO,
            review: None,
        };
        // Nothing can be finished yet: this only starts the decoding.
        let _ = sorting
            .pictures
            .request(sorting.position(), &sorting.nearby(), bounds);
        sorting
    }

    pub(super) fn is_photo_ready(&self) -> bool {
        self.pictures.get(self.position()).is_some()
    }

    /// Returns whether the key was used.
    pub(super) fn handle_key(&mut self, key: Key, modifiers: Modifiers, repeat: bool) -> bool {
        let command = modifiers.command;
        if key == Key::Z && command && !self.is_removing() {
            if self.session.undo()
                && let Some(review) = &mut self.review
                && !review.select(self.session.triage().position())
            {
                // The photo is not in the review: go back to it.
                self.review = None;
            }
            return true;
        }
        if let Some(review) = &mut self.review {
            match key {
                Key::Escape if !review.is_removing() => self.review = None,
                _ => return review.handle_key(&mut self.session, key, command, repeat),
            }
            return true;
        }
        match key {
            Key::ArrowRight if modifiers.shift => self.move_by(vec2(-1.0, 0.0)),
            Key::ArrowLeft if modifiers.shift => self.move_by(vec2(1.0, 0.0)),
            Key::ArrowDown if modifiers.shift => self.move_by(vec2(0.0, -1.0)),
            Key::ArrowUp if modifiers.shift => self.move_by(vec2(0.0, 1.0)),
            Key::Z if !repeat => self.toggle_zoom(),
            Key::ArrowRight => self.session.go_next(),
            Key::ArrowLeft => self.session.go_previous(),
            Key::Space if !repeat => self.decide(Decision::Keep),
            Key::X if !repeat && !command => self.decide(Decision::Reject),
            Key::Enter if !repeat => self.open_review(),
            _ => return false,
        }
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, bounds: [usize; 2]) {
        if let Some(review) = &mut self.review {
            match review.show(ui, &mut self.session) {
                Progress::Settled => self.reload(),
                Progress::Finished => self.review = None,
                Progress::None | Progress::Cancelled => {}
            }
            return;
        }
        let nearby = self.nearby();
        self.pictures.update(ui, self.position(), &nearby, bounds);
        let (photo_area, bar) = split_bar(ui.painter(), ui.max_rect());
        self.screen = photo_area.size() * ui.pixels_per_point();
        self.handle_pointer(ui, photo_area);
        self.load_details(ui);
        self.draw_photo(ui.painter(), photo_area);
        self.draw_bar(ui.painter(), bar);
    }

    /// Tells whether rejected photos are being sent away, or about to be.
    pub(super) fn is_removing(&self) -> bool {
        self.review.as_ref().is_some_and(Review::is_removing)
    }

    /// Tells whether every photo was sent away and the user has seen the result.
    pub(super) fn is_over(&self) -> bool {
        self.session.paths().is_empty() && self.review.is_none()
    }

    /// Starts again from the files: some are gone, and others changed.
    fn reload(&mut self) {
        self.pictures = Pictures::new(&self.ctx, Arc::clone(self.session.paths()));
        self.details = None;
        self.zoom = None;
    }

    fn position(&self) -> usize {
        self.session.triage().position()
    }

    fn nearby(&self) -> Vec<usize> {
        window(self.position(), self.session.paths().len()).collect()
    }

    /// Returns the current photo, unless it is not ready or cannot be shown.
    fn texture(&self) -> Option<&Texture> {
        self.pictures.get(self.position())?.content.as_ref().ok()
    }

    /// Returns the zoom chosen by the user, or `None` if the photo fits the screen.
    fn zoom(&self) -> Option<Zoom> {
        self.zoom
            .filter(|(index, _)| *index == self.position())
            .map(|(_, zoom)| zoom)
    }

    fn toggle_zoom(&mut self) {
        self.zoom = match (self.zoom(), self.texture()) {
            (None, Some(texture)) => {
                Some((self.position(), Zoom::actual_size(texture.full_size())))
            }
            _ => None,
        };
    }

    /// Moves a zoomed photo with the keyboard.
    fn move_by(&mut self, direction: Vec2) {
        if let (Some(zoom), Some(texture)) = (self.zoom(), self.texture()) {
            let offset = direction * self.screen * KEYBOARD_STEP;
            let moved = zoom.moved(offset, texture.full_size(), self.screen);
            self.zoom = Some((self.position(), moved));
        }
    }

    /// Zooms with the wheel, or a pinch, and moves the photo by dragging it.
    fn handle_pointer(&mut self, ui: &Ui, area: Rect) {
        let Some(photo) = self.texture().map(Texture::full_size) else {
            return;
        };
        let (factor, pointer, dragged) = ui.input(|input| {
            let wheel = (input.smooth_scroll_delta().y * WHEEL_SPEED).exp();
            let pointer = &input.pointer;
            let is_dragged = pointer.primary_down()
                && pointer
                    .press_origin()
                    .is_some_and(|press| area.contains(press));
            let dragged = if is_dragged {
                pointer.delta()
            } else {
                Vec2::ZERO
            };
            let hover = pointer.hover_pos().filter(|hover| area.contains(*hover));
            (wheel * input.zoom_delta(), hover, dragged)
        });

        let is_zooming = (factor - 1.0).abs() > f32::EPSILON;
        if !is_zooming {
            self.wheel_target = None;
        }
        let pixels_per_point = ui.pixels_per_point();
        if let Some(pointer) = pointer
            && is_zooming
            && *self.wheel_target.get_or_insert(self.position()) == self.position()
        {
            let anchor = (pointer - area.center()) * pixels_per_point;
            let zoom = self
                .zoom()
                .unwrap_or_else(|| Zoom::fit(photo, self.screen))
                .zoomed(factor, anchor, photo, self.screen);
            self.zoom = Some((self.position(), zoom));
        }
        if let Some(zoom) = self.zoom() {
            if pointer.is_some() {
                ui.set_cursor_icon(CursorIcon::Grab);
            }
            if dragged != Vec2::ZERO {
                let moved = zoom.moved(dragged * pixels_per_point, photo, self.screen);
                self.zoom = Some((self.position(), moved));
            }
        }
    }

    /// Decodes the full resolution when the zoom needs it, and frees it afterwards.
    fn load_details(&mut self, ui: &Ui) {
        let position = self.position();
        let is_needed = match (self.zoom(), self.texture()) {
            (Some(zoom), Some(texture)) => zoom.scale > texture.sharp_scale(),
            _ => false,
        };
        if is_needed && self.details.is_none() {
            let paths = Arc::clone(self.session.paths());
            self.details = Some(Pictures::new(&self.ctx, paths));
        }
        if let Some(details) = &mut self.details {
            let wanted: &[usize] = if is_needed { &[position] } else { &[] };
            let bounds = [ui.input(|input| input.max_texture_side); 2];
            details.update(ui, position, wanted, bounds);
        }
    }

    /// Ignores decisions on a photo the user has not seen yet.
    fn decide(&mut self, decision: Decision) {
        if let Some(picture) = self.pictures.get(self.position()) {
            self.session.decide(decision, picture.stamp);
            if self.session.triage().counts().undecided == 0 {
                self.open_review();
            }
        }
    }

    fn open_review(&mut self) {
        self.review = Some(Review::new(&self.ctx, &self.session));
    }

    fn draw_photo(&self, painter: &Painter, area: Rect) {
        let position = self.position();
        let Some(picture) = self.pictures.get(position) else {
            return;
        };
        match (&picture.content, self.zoom()) {
            (Ok(texture), None) => texture.draw_whole(painter, area),
            (Ok(texture), Some(zoom)) => {
                // Until the full resolution is ready, enlarge what is there.
                let details = self
                    .details
                    .as_ref()
                    .and_then(|details| details.get(position));
                details
                    .and_then(|details| details.content.as_ref().ok())
                    .unwrap_or(texture)
                    .draw(painter, area, zoom);
            }
            (Err(error), _) => {
                draw_message(painter, area, "This photo cannot be shown", error);
            }
        }
    }

    fn draw_bar(&self, painter: &Painter, bar: Rect) {
        let triage = self.session.triage();
        let left = bar.left_center() + vec2(MARGIN, 0.0);
        let progress = format!("{} / {}", triage.position() + 1, self.session.paths().len());
        let progress = draw_text(painter, left, Align2::LEFT_CENTER, &progress, TEXT);
        draw_state(
            painter,
            progress.right_center() + vec2(MARGIN, 0.0),
            triage.decision(triage.position()),
        );

        let notice = match self.session.notice() {
            Some(Notice::NotSaved) => "Decisions are not being saved".to_owned(),
            Some(Notice::Changed(1)) => "1 photo changed: decide again".to_owned(),
            Some(Notice::Changed(count)) => format!("{count} photos changed: decide again"),
            None => String::new(),
        };
        draw_text(
            painter,
            bar.center(),
            Align2::CENTER_CENTER,
            &notice,
            WARNING,
        );

        let right = bar.right_center() - vec2(MARGIN, 0.0);
        let mut counts = describe_counts(triage.counts());
        if let Some(zoom) = self.zoom() {
            counts = format!("{:.0} %   ·   {counts}", zoom.scale * 100.0);
        }
        draw_text(painter, right, Align2::RIGHT_CENTER, &counts, MUTED);
    }
}
