//! Sends rejected photos away: asks first, shows the progress, then the result.

use eframe::egui::{Align2, Key, Painter, Rect, ScrollArea, Ui, UiBuilder, vec2};

use super::language::Language;
use super::widgets::{
    Button, LARGE, MARGIN, MUTED, TEXT, WARNING, draw_message, draw_text, draw_title, show_buttons,
    split_bar,
};
use crate::disposal::{Destination, Disposal, Failure, Outcome, Rejected};
use crate::session::Session;

const LINE_HEIGHT: f32 = 24.0;
const LIST_WIDTH: f32 = 720.0;
/// Distance scrolled by one press of an arrow.
const SCROLL_STEP: f32 = 3.0 * LINE_HEIGHT;

/// What the review has to do after showing a removal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Progress {
    None,
    /// The user changed their mind: no file was touched.
    Cancelled,
    /// The session was just updated with the result.
    Settled,
    /// The user has seen the result.
    Finished,
}

pub(super) struct Removal {
    language: Language,
    step: Step,
    confirmed: bool,
    closed: bool,
    scroll: f32,
}

enum Step {
    Asking(Vec<Rejected>),
    Moving(Disposal, Destination),
    Done(Report),
}

struct Report {
    title: String,
    detail: &'static str,
    /// Names of the photos left in place, and why.
    left: Vec<(String, String)>,
    /// Photos to offer moving to a folder instead.
    refused: Vec<Rejected>,
}

impl Removal {
    /// Asks to confirm, unless there is nothing to send.
    pub(super) fn ask(photos: Vec<Rejected>, language: Language) -> Option<Self> {
        (!photos.is_empty()).then_some(Self {
            language,
            step: Step::Asking(photos),
            confirmed: false,
            closed: false,
            scroll: 0.0,
        })
    }

    /// Returns whether the key was used.
    pub(super) fn handle_key(&mut self, key: Key, repeat: bool) -> bool {
        if let Step::Moving(..) = self.step {
            return false;
        }
        match key {
            Key::Enter if !repeat => self.confirmed = true,
            Key::Escape => self.closed = true,
            Key::ArrowDown => self.scroll -= SCROLL_STEP,
            Key::ArrowUp => self.scroll += SCROLL_STEP,
            _ => return false,
        }
        true
    }

    pub(super) fn show(&mut self, ui: &mut Ui, session: &mut Session) -> Progress {
        let confirmed = std::mem::take(&mut self.confirmed);
        // Escape wins if both keys were pressed since the last frame.
        let closed = std::mem::take(&mut self.closed);
        let mut progress = Progress::None;
        match &mut self.step {
            Step::Asking(_) if closed => return Progress::Cancelled,
            Step::Asking(photos) if confirmed => {
                let photos = std::mem::take(photos);
                self.step = start(ui, photos, Destination::RecycleBin);
            }
            Step::Moving(disposal, destination) => {
                if let Some(outcomes) = disposal.poll() {
                    session.settle(&outcomes);
                    self.step = Step::Done(Report::new(outcomes, *destination, self.language));
                    progress = Progress::Settled;
                }
            }
            Step::Done(report) if closed || (confirmed && report.refused.is_empty()) => {
                return Progress::Finished;
            }
            Step::Done(report) if confirmed => {
                let photos = std::mem::take(&mut report.refused);
                self.step = start(ui, photos, Destination::Folder);
            }
            Step::Asking(_) | Step::Done(_) => {}
        }
        self.draw(ui);
        progress
    }

    fn draw(&mut self, ui: &mut Ui) {
        let (language, texts) = (self.language, self.language.texts());
        let (content, bar) = split_bar(ui.painter(), ui.max_rect());
        let message = content.translate(vec2(0.0, -LARGE));
        let folder;
        let (confirm, close) = match &self.step {
            Step::Asking(photos) => {
                let size = photos.iter().filter_map(|photo| photo.stamp);
                let size = size.map(|stamp| stamp.size).sum();
                let title = language.ask(photos.len(), size);
                draw_message(ui.painter(), message, &title, texts.ask_detail);
                (Some(texts.send), texts.cancel)
            }
            Step::Moving(disposal, _) => {
                let (done, total) = disposal.progress();
                let title = format!("{done} / {total}");
                draw_message(ui.painter(), message, &title, texts.moving);
                let left = bar.left_center() + vec2(MARGIN, 0.0);
                let wait = texts.please_wait;
                draw_text(ui.painter(), left, Align2::LEFT_CENTER, wait, MUTED);
                return;
            }
            Step::Done(report) => {
                let scroll = std::mem::take(&mut self.scroll);
                let area = if report.left.is_empty() {
                    message
                } else {
                    content.with_max_y(content.bottom() - 2.0 * LARGE)
                };
                report.draw(ui, area, scroll, language);
                if report.refused.is_empty() {
                    (None, texts.close)
                } else {
                    folder = language.use_folder(report.refused.len());
                    (Some(folder.as_str()), texts.leave_in_place)
                }
            }
        };
        let is_list = matches!(&self.step, Step::Done(report) if !report.left.is_empty());
        let position = if is_list {
            content.center_bottom() - vec2(0.0, LARGE)
        } else {
            message.center() + vec2(0.0, 2.0 * LARGE)
        };
        let close = Button {
            label: close,
            key: texts.key_escape,
            is_main: false,
        };
        let confirm = confirm.map(|label| Button {
            label,
            key: texts.key_enter,
            is_main: true,
        });
        let buttons: Vec<_> = confirm.into_iter().chain([close]).collect();
        let clicked = show_buttons(ui, position, Align2::CENTER_CENTER, LARGE, &buttons);
        if let Some(clicked) = clicked {
            if buttons[clicked].is_main {
                self.confirmed = true;
            } else {
                self.closed = true;
            }
            ui.request_repaint();
        }
    }
}

fn start(ui: &Ui, photos: Vec<Rejected>, destination: Destination) -> Step {
    let ctx = ui.ctx().clone();
    let disposal = Disposal::start(photos, destination, move || ctx.request_repaint());
    Step::Moving(disposal, destination)
}

impl Report {
    fn new(outcomes: Vec<Outcome>, destination: Destination, language: Language) -> Self {
        let mut moved = 0;
        let mut left = Vec::new();
        let mut refused = Vec::new();
        for (photo, result) in outcomes {
            let Err(failure) = result else {
                moved += 1;
                continue;
            };
            let name = photo.path.file_name().unwrap_or_default();
            left.push((
                name.to_string_lossy().into_owned(),
                language.failure(&failure),
            ));
            if failure == Failure::NoRecycleBin {
                refused.push(photo);
            }
        }
        Self {
            title: language.moved(moved, destination),
            detail: language.moved_detail(destination),
            left,
            refused,
        }
    }

    fn draw(&self, ui: &mut Ui, area: Rect, scroll: f32, language: Language) {
        if self.left.is_empty() {
            draw_message(ui.painter(), area, &self.title, self.detail);
            return;
        }
        let width = LIST_WIDTH.min(area.width() - 2.0 * MARGIN);
        let column = Rect::from_center_size(area.center(), vec2(width, area.height() - 48.0));
        let top = column.left_top();
        draw_title(ui.painter(), top, Align2::LEFT_TOP, &self.title);
        let summary = language.not_moved(self.left.len());
        let below = top + vec2(0.0, 40.0);
        draw_text(ui.painter(), below, Align2::LEFT_TOP, &summary, WARNING);
        let list = column.with_min_y(below.y + 34.0);
        ui.scope_builder(UiBuilder::new().max_rect(list), |ui| {
            ScrollArea::vertical().auto_shrink(false).show_rows(
                ui,
                LINE_HEIGHT - ui.spacing().item_spacing.y,
                self.left.len(),
                |ui, rows| {
                    ui.scroll_with_delta(vec2(0.0, scroll));
                    for (name, reason) in &self.left[rows] {
                        let size = vec2(
                            ui.available_width(),
                            LINE_HEIGHT - ui.spacing().item_spacing.y,
                        );
                        let line = ui.allocate_space(size).1;
                        draw_line(ui.painter(), line, name, reason);
                    }
                },
            );
        });
    }
}

fn draw_line(painter: &Painter, line: Rect, name: &str, reason: &str) {
    let name = draw_text(painter, line.left_center(), Align2::LEFT_CENTER, name, TEXT);
    let after = name.right_center() + vec2(MARGIN, 0.0);
    draw_text(painter, after, Align2::LEFT_CENTER, reason, MUTED);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_lists_every_photo_left_in_place() {
        let photo = |name: &str| Rejected {
            path: name.into(),
            stamp: None,
        };
        let outcomes = vec![
            (photo("a.jpg"), Ok(())),
            (photo("b.jpg"), Err(Failure::Changed)),
            (photo("c.jpg"), Err(Failure::NoRecycleBin)),
        ];
        let report = Report::new(outcomes, Destination::RecycleBin, Language::English);
        assert_eq!(report.title, "1 photo sent to the Recycle Bin");
        let names: Vec<_> = report.left.iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["b.jpg", "c.jpg"]);
        assert_eq!(report.refused, [photo("c.jpg")]);
    }

    #[test]
    fn nothing_is_asked_without_rejected_photos() {
        assert!(Removal::ask(Vec::new(), Language::English).is_none());
    }
}
