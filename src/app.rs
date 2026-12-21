//! Window and keyboard.

mod pictures;
mod removal;
mod review;
mod sorting;
mod widgets;
mod zoom;

use std::path::{Path, PathBuf};

use eframe::egui::{self, Context, Event, Key, Modifiers, Ui, ViewportBuilder, ViewportCommand};

use self::sorting::Sorting;
use self::widgets::{BACKGROUND, describe, draw_message};
use crate::session::Session;

const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// Decoding starts at this size, before the window size is known.
const INITIAL_BOUNDS: [usize; 2] = [1920, 1080];

/// Runs Flick until its window is closed, starting with `path` if given.
///
/// # Errors
///
/// Fails if the window or its graphics context cannot be created.
pub fn run(path: Option<&Path>) -> eframe::Result {
    let ctx = Context::default();
    let data_dir = dirs::data_local_dir().map(|dir| dir.join("Flick"));
    // Creating the app first decodes the photo while the window opens.
    let app = FlickApp::new(ctx.clone(), path, data_dir);
    eframe::run_native_ext(
        "Flick",
        native_options(),
        Some(ctx),
        Box::new(|_| Ok(Box::new(app))),
    )
}

/// Returns the window settings used by Flick.
#[must_use]
pub fn native_options() -> eframe::NativeOptions {
    // A test checks the icon, and a missing one must not prevent Flick from starting.
    let icon = eframe::icon_data::from_png_bytes(ICON).unwrap_or_default();
    eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_icon(icon)
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([640.0, 360.0])
            .with_drag_and_drop(true),
        ..Default::default()
    }
}

/// The whole application state.
pub struct FlickApp {
    ctx: Context,
    data_dir: Option<PathBuf>,
    /// Decoding size, kept between folders so that nothing is decoded twice.
    bounds: [usize; 2],
    screen: Screen,
}

enum Screen {
    Welcome { error: Option<String> },
    Sorting(Box<Sorting>),
}

impl FlickApp {
    /// Creates the app and starts decoding `path` if given.
    ///
    /// Decisions are saved in `data_dir`, or only kept in memory without one.
    #[must_use]
    pub fn new(ctx: Context, path: Option<&Path>, data_dir: Option<PathBuf>) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let mut app = Self {
            ctx,
            data_dir,
            bounds: INITIAL_BOUNDS,
            screen: Screen::Welcome { error: None },
        };
        if let Some(path) = path {
            app.open(path);
        }
        app
    }

    /// Opens a photo or a folder. A failure never discards a session in progress.
    ///
    /// Does nothing while photos are being sent away: their result must be seen.
    pub fn open(&mut self, path: &Path) {
        if let Screen::Sorting(sorting) = &self.screen
            && sorting.is_removing()
        {
            return;
        }
        match Session::open(path, self.data_dir.as_deref()) {
            Ok(session) => {
                let sorting = Sorting::new(&self.ctx, session, self.bounds);
                self.screen = Screen::Sorting(Box::new(sorting));
            }
            Err(error) => {
                if let Screen::Welcome { error: shown } = &mut self.screen {
                    *shown = Some(describe(&error));
                }
            }
        }
    }

    /// Tells whether the current photo, or its error, is on screen.
    #[must_use]
    pub fn is_photo_ready(&self) -> bool {
        match &self.screen {
            Screen::Welcome { .. } => false,
            Screen::Sorting(sorting) => sorting.is_photo_ready(),
        }
    }

    /// Follows the window when it outgrows the decoding size, such as on a 4K screen.
    fn grow_bounds(&mut self, ui: &Ui) {
        let window = ui.max_rect().size() * ui.pixels_per_point();
        let limit = ui.input(|input| input.max_texture_side);
        let grow = |bound: usize, side: f32| bound.max(pixels(side)).min(limit);
        self.bounds = [
            grow(self.bounds[0], window.x),
            grow(self.bounds[1], window.y),
        ];
    }

    fn handle_input(&mut self, ui: &Ui) {
        let (dropped, events) =
            ui.input(|input| (input.raw.dropped_files.clone(), input.events.clone()));
        if let Some(file) = dropped.first() {
            self.open(file.path());
        }
        for event in events {
            if let Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            {
                self.handle_key(ui, key, modifiers, repeat);
            }
        }
    }

    fn handle_key(&mut self, ui: &Ui, key: Key, modifiers: Modifiers, repeat: bool) {
        if let Screen::Sorting(sorting) = &mut self.screen
            && sorting.handle_key(key, modifiers, repeat)
        {
            return;
        }
        match key {
            Key::F if !repeat && !modifiers.command => toggle_fullscreen(ui),
            Key::Escape => ui.send_viewport_cmd(ViewportCommand::Fullscreen(false)),
            _ => {}
        }
    }
}

impl eframe::App for FlickApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.grow_bounds(ui);
        self.handle_input(ui);
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, BACKGROUND);
        match &mut self.screen {
            Screen::Welcome { error } => draw_message(
                ui.painter(),
                area,
                "Drop a photo or a folder here",
                error.as_deref().unwrap_or(
                    "Space keep   X reject   Arrows browse   Ctrl+Z undo   Z zoom   Enter review   F full screen",
                ),
            ),
            Screen::Sorting(sorting) => {
                sorting.show(ui, self.bounds);
                if sorting.is_over() {
                    self.screen = Screen::Welcome { error: None };
                    ui.request_repaint();
                }
            }
        }
    }
}

fn toggle_fullscreen(ui: &Ui) {
    let fullscreen = ui.input(|input| input.viewport().fullscreen.unwrap_or(false));
    ui.send_viewport_cmd(ViewportCommand::Fullscreen(!fullscreen));
}

/// Rounds a length in pixels up.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "window sides are small and positive"
)]
fn pixels(length: f32) -> usize {
    length.ceil() as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_icon_is_valid() {
        let icon = eframe::icon_data::from_png_bytes(ICON).unwrap();
        assert_eq!([icon.width, icon.height], [256, 256]);
    }
}
