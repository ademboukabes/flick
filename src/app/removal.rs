//! Sends rejected photos away: asks first, shows the progress, then the result.

use eframe::egui::{Align2, Key, Painter, Rect, ScrollArea, Ui, UiBuilder, vec2};

use super::widgets::{
    MARGIN, MUTED, TEXT, WARNING, describe_size, draw_message, draw_text, draw_title, split_bar,
};
use crate::disposal::{Destination, Disposal, FOLDER_NAME, Failure, Outcome, Rejected};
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
    pub(super) fn ask(photos: Vec<Rejected>) -> Option<Self> {
        (!photos.is_empty()).then_some(Self {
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
                    self.step = Step::Done(Report::new(outcomes, *destination));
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
        let (content, bar) = split_bar(ui.painter(), ui.max_rect());
        let help = match &self.step {
            Step::Asking(photos) => {
                let size = photos.iter().filter_map(|photo| photo.stamp);
                let size = describe_size(size.map(|stamp| stamp.size).sum());
                let title = format!(
                    "Send {} ({size}) to the Recycle Bin?",
                    count_photos(photos.len())
                );
                let detail = "You can restore them from there. Other photos are not touched.";
                draw_message(ui.painter(), content, &title, detail);
                "Enter confirm   Esc cancel"
            }
            Step::Moving(disposal, _) => {
                let (done, total) = disposal.progress();
                let title = format!("{done} / {total}");
                draw_message(ui.painter(), content, &title, "Moving rejected photos");
                "Please wait"
            }
            Step::Done(report) => {
                let scroll = std::mem::take(&mut self.scroll);
                report.draw(ui, content, scroll);
                if report.refused.is_empty() {
                    "Esc close"
                } else {
                    "Enter move them to the folder   Esc leave them"
                }
            }
        };
        let left = bar.left_center() + vec2(MARGIN, 0.0);
        draw_text(ui.painter(), left, Align2::LEFT_CENTER, help, MUTED);
    }
}

fn start(ui: &Ui, photos: Vec<Rejected>, destination: Destination) -> Step {
    let ctx = ui.ctx().clone();
    let disposal = Disposal::start(photos, destination, move || ctx.request_repaint());
    Step::Moving(disposal, destination)
}

impl Report {
    fn new(outcomes: Vec<Outcome>, destination: Destination) -> Self {
        let mut moved = 0;
        let mut left = Vec::new();
        let mut refused = Vec::new();
        for (photo, result) in outcomes {
            let Err(failure) = result else {
                moved += 1;
                continue;
            };
            let name = photo.path.file_name().unwrap_or_default();
            left.push((name.to_string_lossy().into_owned(), failure.to_string()));
            if failure == Failure::NoRecycleBin {
                refused.push(photo);
            }
        }
        let moved = count_photos(moved);
        let (title, detail) = match destination {
            Destination::RecycleBin => (
                format!("{moved} sent to the Recycle Bin"),
                "Restore them from there if you change your mind, or empty it to free the space.",
            ),
            Destination::Folder => (
                format!("{moved} moved to {FOLDER_NAME}"),
                "This folder is next to your photos. Delete it yourself to free the space.",
            ),
        };
        Self {
            title,
            detail,
            left,
            refused,
        }
    }

    fn draw(&self, ui: &mut Ui, area: Rect, scroll: f32) {
        if self.left.is_empty() {
            draw_message(ui.painter(), area, &self.title, self.detail);
            return;
        }
        let width = LIST_WIDTH.min(area.width() - 2.0 * MARGIN);
        let column = Rect::from_center_size(area.center(), vec2(width, area.height() - 48.0));
        let top = column.left_top();
        draw_title(ui.painter(), top, Align2::LEFT_TOP, &self.title);
        let summary = if self.refused.is_empty() {
            format!("{} not moved:", count_photos(self.left.len()))
        } else {
            format!(
                "{} not moved. Press Enter to move {} to {FOLDER_NAME} instead.",
                count_photos(self.left.len()),
                self.refused.len(),
            )
        };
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

fn count_photos(count: usize) -> String {
    match count {
        1 => "1 photo".to_owned(),
        _ => format!("{count} photos"),
    }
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
        let report = Report::new(outcomes, Destination::RecycleBin);
        assert_eq!(report.title, "1 photo sent to the Recycle Bin");
        let names: Vec<_> = report.left.iter().map(|(name, _)| name).collect();
        assert_eq!(names, ["b.jpg", "c.jpg"]);
        assert_eq!(report.refused, [photo("c.jpg")]);
    }

    #[test]
    fn nothing_is_asked_without_rejected_photos() {
        assert!(Removal::ask(Vec::new()).is_none());
    }
}
