//! Screen showing one photo at a time.

use std::sync::Arc;

use eframe::egui::{Align2, Context, Key, Painter, Rect, Ui, vec2};

use super::pictures::Pictures;
use super::widgets::{
    MARGIN, MUTED, TEXT, WARNING, describe_counts, draw_message, draw_state, draw_text, split_bar,
};
use crate::preload::window;
use crate::session::{Notice, Session};
use crate::triage::Decision;

pub(super) struct Sorting {
    session: Session,
    pictures: Pictures,
}

impl Sorting {
    pub(super) fn new(ctx: &Context, session: Session, bounds: [usize; 2]) -> Self {
        let sorting = Self {
            pictures: Pictures::new(ctx, Arc::clone(session.paths())),
            session,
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
    pub(super) fn handle_key(&mut self, key: Key, command: bool, repeat: bool) -> bool {
        if key == Key::Z && command {
            self.session.undo();
            return true;
        }
        match key {
            Key::ArrowRight => self.session.go_next(),
            Key::ArrowLeft => self.session.go_previous(),
            Key::Space if !repeat => self.decide(Decision::Keep),
            Key::X if !repeat && !command => self.decide(Decision::Reject),
            _ => return false,
        }
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, bounds: [usize; 2]) {
        let nearby = self.nearby();
        self.pictures.update(ui, self.position(), &nearby, bounds);
        self.draw(ui.painter(), ui.max_rect());
    }

    fn position(&self) -> usize {
        self.session.triage().position()
    }

    fn nearby(&self) -> Vec<usize> {
        window(self.position(), self.session.paths().len()).collect()
    }

    /// Ignores decisions on a photo the user has not seen yet.
    fn decide(&mut self, decision: Decision) {
        if let Some(picture) = self.pictures.get(self.position()) {
            self.session.decide(decision, picture.stamp);
        }
    }

    fn draw(&self, painter: &Painter, area: Rect) {
        let (photo_area, bar) = split_bar(painter, area);
        if let Some(picture) = self.pictures.get(self.position()) {
            match &picture.content {
                Ok(texture) => texture.draw(painter, photo_area),
                Err(error) => {
                    draw_message(painter, photo_area, "This photo cannot be shown", error);
                }
            }
        }
        self.draw_bar(painter, bar);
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
        let counts = describe_counts(triage.counts());
        draw_text(painter, right, Align2::RIGHT_CENTER, &counts, MUTED);
    }
}
