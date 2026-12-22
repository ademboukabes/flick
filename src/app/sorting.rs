//! Screen showing one photo at a time.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{Align2, Context, CursorIcon, Key, Modifiers, Painter, Rect, Ui, Vec2, vec2};

use super::comparison::{Answer, Comparison};
use super::details::draw_details;
use super::language::Language;
use super::pictures::{Pictures, Texture};
use super::removal::Progress;
use super::review::Review;
use super::widgets::{
    Button, MARGIN, MUTED, SMALL, TEXT, WARNING, draw_centered_keys, draw_message, draw_state,
    draw_text, show_buttons, split_bar,
};
use super::zoom::Zoom;
use crate::preload::window;
use crate::series::{Look, Series};
use crate::session::{Notice, Session};
use crate::triage::{Decision, Verdict};

/// Zoom for one point of mouse wheel: a notch is about 20%.
const WHEEL_SPEED: f32 = 0.004;
/// Part of the screen crossed by one press of Shift and an arrow.
pub(super) const KEYBOARD_STEP: f32 = 0.15;
/// Photos decoded ahead of a comparison.
const NEXT_PHOTOS: usize = 2;
/// Space for the review button, then for the comparison one.
const REVIEW_WIDTH: f32 = 140.0;
const COMPARE_WIDTH: f32 = 130.0;

/// Why similar photos are being looked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Search {
    /// The user asked to compare the current photo.
    Asked,
    /// The rest of a long series has to be compared with this photo, the best so far.
    Against(usize),
}

pub(super) struct Sorting {
    ctx: Context,
    language: Language,
    /// Error shown until the next key.
    error: Option<String>,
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
    /// What the photos decoded so far look like.
    looks: HashMap<usize, Option<Look>>,
    /// Set until all the similar photos are ready to be compared.
    search: Option<Search>,
    comparison: Option<Comparison>,
    are_details_shown: bool,
    /// Open on top of the photo.
    review: Option<Review>,
}

impl Sorting {
    pub(super) fn new(
        ctx: &Context,
        session: Session,
        bounds: [usize; 2],
        language: Language,
    ) -> Self {
        let sorting = Self {
            ctx: ctx.clone(),
            language,
            error: None,
            pictures: Pictures::new(ctx, Arc::clone(session.paths())),
            session,
            details: None,
            zoom: None,
            wheel_target: None,
            screen: Vec2::ZERO,
            looks: HashMap::new(),
            search: None,
            comparison: None,
            are_details_shown: false,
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

    /// Shows an error that does not concern the current photo.
    pub(super) fn report(&mut self, error: String) {
        self.error = Some(error);
    }

    /// Returns whether the key was used.
    pub(super) fn handle_key(&mut self, key: Key, modifiers: Modifiers, repeat: bool) -> bool {
        let command = modifiers.command;
        self.error = None;
        if key == Key::Z && command && !self.is_removing() {
            self.comparison = None;
            self.search = None;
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
        if let Some(comparison) = &mut self.comparison {
            let (is_used, answer) = comparison.handle_key(key, modifiers, repeat, &self.pictures);
            if let Some(answer) = answer {
                self.settle_comparison(answer);
            }
            return is_used;
        }
        // Any other action replaces the comparison about to open.
        let search = self.search.take();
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
            Key::C if !repeat && !command => self.search = Some(Search::Asked),
            Key::I if !repeat => self.are_details_shown = !self.are_details_shown,
            Key::Enter if !repeat => self.open_review(),
            _ => {
                self.search = search;
                return false;
            }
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
        let wanted = self.wanted();
        self.pictures.update(ui, self.position(), &wanted, bounds);
        for index in wanted {
            if let Some(picture) = self.pictures.get(index) {
                self.looks.insert(index, picture.look);
            }
        }
        if let Some(search) = self.search {
            self.gather(ui, search);
        }
        if let Some(comparison) = &mut self.comparison {
            if let Some(answer) = comparison.show(ui, &self.session, &self.pictures) {
                self.settle_comparison(answer);
                ui.request_repaint();
            }
            return;
        }
        let (photo_area, bar) = split_bar(ui.painter(), ui.max_rect());
        self.screen = photo_area.size() * ui.pixels_per_point();
        self.handle_pointer(ui, photo_area);
        self.load_details(ui);
        self.draw_photo(ui.painter(), photo_area);
        if self.are_details_shown {
            let name = self.session.paths()[self.position()].file_name();
            let name = name.unwrap_or_default().to_string_lossy();
            let picture = self.pictures.get(self.position());
            draw_details(ui.painter(), photo_area, &name, picture, self.language);
        }
        self.show_bar(ui, bar);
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
        // Photos have moved in the list.
        self.looks.clear();
    }

    fn position(&self) -> usize {
        self.session.triage().position()
    }

    fn nearby(&self) -> Vec<usize> {
        window(self.position(), self.session.paths().len()).collect()
    }

    /// Lists the photos to have in memory, most urgent first.
    fn wanted(&self) -> Vec<usize> {
        if let Some(comparison) = &self.comparison {
            let members = comparison.members();
            // Have the next photos ready for when the user has chosen.
            let after = members.last().map_or(0, |last| last + 1);
            let next = (after..self.session.paths().len()).take(NEXT_PHOTOS);
            return members.iter().copied().chain(next).collect();
        }
        let mut wanted = self.nearby();
        if self.search.is_some() {
            let Series { members, unknown } = self.series();
            for index in members.into_iter().chain(unknown) {
                if !wanted.contains(&index) {
                    wanted.push(index);
                }
            }
        }
        wanted
    }

    /// Finds the photos similar to the current one, without those already rejected.
    fn series(&self) -> Series {
        let (triage, len) = (self.session.triage(), self.session.paths().len());
        Series::around(self.position(), len, &self.looks, |index| {
            triage.decision(index) == Some(Decision::Reject)
        })
    }

    /// Returns the closest photo that can be compared, preferably after the current one.
    fn neighbor(&self) -> Option<usize> {
        let triage = self.session.triage();
        self.nearby().into_iter().skip(1).find(|&index| {
            let is_readable = self
                .pictures
                .get(index)
                .is_none_or(|picture| picture.content.is_ok());
            is_readable && triage.decision(index) != Some(Decision::Reject)
        })
    }

    /// Opens the comparison once every similar photo is known and ready.
    fn gather(&mut self, ui: &Ui, search: Search) {
        let Series {
            mut members,
            unknown,
        } = self.series();
        if search == Search::Asked && members.len() == 1 {
            // The user may see a likeness that Flick does not.
            members.extend(self.neighbor());
            members.sort_unstable();
        }
        let is_ready = members
            .iter()
            .all(|&index| self.pictures.get(index).is_some());
        if !unknown.is_empty() || !is_ready {
            // Photos just discovered are only asked for in the next frame.
            ui.request_repaint();
            return;
        }
        self.search = None;
        let is_useful = match search {
            Search::Asked => members.len() > 1,
            Search::Against(best) => members.contains(&best),
        };
        if is_useful {
            self.zoom = None;
            self.comparison = Some(Comparison::new(&self.ctx, members, self.language));
        } else if search == Search::Asked {
            self.error = Some(self.language.texts().nothing_to_compare.to_owned());
        }
    }

    fn settle_comparison(&mut self, answer: Answer) {
        let Some(comparison) = self.comparison.take() else {
            return;
        };
        let position = self.position();
        let mut members = comparison.members().to_vec();
        // Undoing returns to the first photo listed. False sorts first.
        members.sort_by_key(|&index| index != position);
        let verdicts: Vec<_> = members
            .iter()
            .filter_map(|&index| {
                let decision = match answer {
                    Answer::Best(best) if best == index => Decision::Keep,
                    Answer::Best(_) => Decision::Reject,
                    Answer::All(decision) => decision,
                    Answer::Close => return None,
                };
                let stamp = self.pictures.get(index)?.stamp;
                Some((index, Verdict { decision, stamp }))
            })
            .collect();
        if verdicts.is_empty() {
            return;
        }
        self.session.decide_together(&verdicts);
        if self.session.triage().counts().undecided == 0 {
            self.open_review();
        } else if let Answer::Best(best) = answer {
            let is_after_series = !members.contains(&self.position());
            self.search = is_after_series.then_some(Search::Against(best));
        }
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
        self.review = Some(Review::new(&self.ctx, &self.session, self.language));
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
                let title = self.language.texts().cannot_be_shown;
                draw_message(painter, area, title, &self.language.decode_error(error));
            }
        }
    }

    fn show_bar(&mut self, ui: &Ui, bar: Rect) {
        let (language, texts) = (self.language, self.language.texts());
        let (painter, triage) = (ui.painter(), self.session.triage());
        let left = bar.left_center() + vec2(MARGIN, 0.0);
        let progress = format!("{} / {}", triage.position() + 1, self.session.paths().len());
        let progress = draw_text(painter, left, Align2::LEFT_CENTER, &progress, TEXT);
        let state = progress.right_center() + vec2(MARGIN, 0.0);
        let decision = triage.decision(triage.position());
        let state = draw_state(painter, state, decision, language);

        let mut counts = language.counts(triage.counts());
        if let Some(zoom) = self.zoom() {
            counts = format!("{:.0} %   ·   {counts}", zoom.scale * 100.0);
        }
        let can_compare = self.series().members.len() > 1;
        let right = bar.right_center() - vec2(MARGIN / 2.0, 0.0);
        let buttons_width = REVIEW_WIDTH + if can_compare { COMPARE_WIDTH } else { 0.0 };
        let before = right - vec2(buttons_width, 0.0);
        // Drawing outside of the clip area only measures.
        let nowhere = painter.with_clip_rect(Rect::NOTHING);
        let measured = draw_text(&nowhere, before, Align2::RIGHT_CENTER, &counts, MUTED);
        let has_room = measured.left() > state.right() + MARGIN;
        if has_room {
            draw_text(painter, before, Align2::RIGHT_CENTER, &counts, MUTED);
        }
        let end = if has_room { measured.left() } else { before.x };
        let middle = bar
            .with_min_x(state.right() + MARGIN)
            .with_max_x(end - MARGIN);

        let notice = match (&self.error, self.session.notice()) {
            _ if self.search == Some(Search::Asked) => Some(texts.preparing_comparison.to_owned()),
            (Some(error), _) => Some(error.clone()),
            (None, Some(Notice::NotSaved)) => Some(texts.not_saved.to_owned()),
            (None, Some(Notice::Changed(count))) => Some(language.changed(count)),
            (None, None) => None,
        };
        if let Some(notice) = notice {
            let center = middle.center();
            draw_text(painter, center, Align2::CENTER_CENTER, &notice, WARNING);
        } else {
            let keys = [
                (texts.key_space, texts.keep),
                ("X", texts.reject),
                ("Ctrl+Z", texts.undo),
                ("Z", texts.zoom),
            ];
            draw_centered_keys(painter, middle, &keys);
        }

        let compare = Button {
            label: texts.compare,
            key: "C",
            is_main: true,
        };
        let review = Button {
            label: texts.review,
            key: texts.key_enter,
            is_main: false,
        };
        let buttons = if can_compare {
            vec![compare, review]
        } else {
            vec![review]
        };
        if let Some(clicked) = show_buttons(ui, right, Align2::RIGHT_CENTER, SMALL, &buttons) {
            if clicked + 1 == buttons.len() {
                self.open_review();
            } else {
                self.search = Some(Search::Asked);
            }
            ui.request_repaint();
        }
    }
}
