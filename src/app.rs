//! Window and keyboard.

mod comparison;
mod details;
mod language;
mod pictures;
mod removal;
mod review;
mod sorting;
mod widgets;
mod zoom;

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::thread;

use eframe::Renderer;
use eframe::egui::{
    self, Align2, Color32, ColorImage, Context, Event, Key, Modifiers, Rect, TextureHandle,
    TextureOptions, Ui, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2,
};
use rfd::AsyncFileDialog;

pub use self::language::Language;
use self::sorting::Sorting;
use self::widgets::{
    BACKGROUND, Button, LARGE, MUTED, WARNING, draw_centered_keys, draw_message, draw_text,
    show_buttons,
};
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
    let language = Language::of_system();
    let result = open_window(path, language, Renderer::Glow);
    // Virtual machines, remote desktops and old drivers may lack OpenGL. DirectX is always
    // there, though slower without a graphics card.
    #[cfg(windows)]
    let result = match result {
        Err(Failure::BeforeStart(_)) => open_window(path, language, Renderer::Wgpu),
        result => result,
    };
    let result = result.map_err(|(Failure::BeforeStart(error) | Failure::Running(error))| error);
    if let Err(error) = &result {
        // Without a console, Flick would seem to do nothing at all.
        rfd::MessageDialog::new()
            .set_level(rfd::MessageLevel::Error)
            .set_title("Flick")
            .set_description(format!("{}\n\n{error}", language.texts().cannot_start))
            .show();
    }
    result
}

enum Failure {
    /// Nothing was shown yet: another renderer may work.
    BeforeStart(eframe::Error),
    Running(eframe::Error),
}

fn open_window(path: Option<&Path>, language: Language, renderer: Renderer) -> Result<(), Failure> {
    let ctx = Context::default();
    let data_dir = dirs::data_local_dir().map(|dir| dir.join("Flick"));
    // Creating the app first decodes the photo while the window opens.
    let app = FlickApp::new(ctx.clone(), path, data_dir, language);
    let options = eframe::NativeOptions {
        renderer,
        ..native_options()
    };
    let started = Cell::new(false);
    let start: eframe::AppCreator<'_> = Box::new(|_| {
        started.set(true);
        Ok(Box::new(app))
    });
    eframe::run_native_ext("Flick", options, Some(ctx), start).map_err(|error| {
        if started.get() {
            Failure::Running(error)
        } else {
            Failure::BeforeStart(error)
        }
    })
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
            // On a small screen, the bar would be hidden behind the taskbar.
            .with_maximized(true)
            .with_drag_and_drop(true),
        ..Default::default()
    }
}

/// The whole application state.
pub struct FlickApp {
    ctx: Context,
    language: Language,
    data_dir: Option<PathBuf>,
    /// Decoding size, kept between folders so that nothing is decoded twice.
    bounds: [usize; 2],
    screen: Screen,
    /// Answer of the folder dialog, while it is open.
    dialog: Option<Receiver<PathBuf>>,
    logo: Option<TextureHandle>,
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
    pub fn new(
        ctx: Context,
        path: Option<&Path>,
        data_dir: Option<PathBuf>,
        language: Language,
    ) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let mut app = Self {
            ctx,
            language,
            data_dir,
            bounds: INITIAL_BOUNDS,
            screen: Screen::Welcome { error: None },
            dialog: None,
            logo: None,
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
        if self.is_removing() {
            return;
        }
        match Session::open(path, self.data_dir.as_deref()) {
            Ok(session) => {
                let sorting = Sorting::new(&self.ctx, session, self.bounds, self.language);
                self.screen = Screen::Sorting(Box::new(sorting));
            }
            Err(error) => {
                let error = self.language.open_error(&error);
                match &mut self.screen {
                    Screen::Welcome { error: shown } => *shown = Some(error),
                    Screen::Sorting(sorting) => sorting.report(error),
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

    /// Lets the user choose a folder, without stopping the interface meanwhile.
    fn ask_folder(&mut self, frame: &eframe::Frame) {
        if self.dialog.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        // The dialog must be created here, but can be waited for anywhere.
        let answer = AsyncFileDialog::new().set_parent(frame).pick_folder();
        let ctx = self.ctx.clone();
        thread::spawn(move || {
            if let Some(folder) = pollster::block_on(answer) {
                // Fails only if Flick is closing.
                let _ = sender.send(folder.path().to_owned());
            }
            drop(sender);
            ctx.request_repaint();
        });
        self.dialog = Some(receiver);
    }

    fn poll_dialog(&mut self) {
        let answer = self.dialog.as_ref().map(Receiver::try_recv);
        match answer {
            Some(Ok(folder)) => {
                self.dialog = None;
                self.open(&folder);
            }
            Some(Err(TryRecvError::Disconnected)) => self.dialog = None,
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }

    /// Returns whether the user wants to open a folder.
    fn show_welcome(&mut self, ui: &Ui) -> bool {
        let Screen::Welcome { error } = &self.screen else {
            return false;
        };
        let texts = self.language.texts();
        let (painter, center) = (ui.painter(), ui.max_rect().center());
        let logo = self.logo.get_or_insert_with(|| load_logo(ui));
        let area = Rect::from_center_size(center - vec2(0.0, 150.0), Vec2::splat(88.0));
        let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(logo.id(), area, whole, Color32::WHITE);

        let message = Rect::from_center_size(center - vec2(0.0, 55.0), Vec2::ZERO);
        draw_message(painter, message, texts.welcome, texts.welcome_detail);
        let open = Button {
            label: texts.open_folder,
            key: "O",
            is_main: true,
        };
        let button = center + vec2(0.0, 25.0);
        let clicked = show_buttons(ui, button, Align2::CENTER_CENTER, LARGE, &[open]);
        let (below, color) = match error {
            Some(error) => (error.as_str(), WARNING),
            None => (texts.drop_hint, MUTED),
        };
        let position = center + vec2(0.0, 68.0);
        draw_text(painter, position, Align2::CENTER_CENTER, below, color);
        let keys = [
            (texts.key_space, texts.keep),
            ("X", texts.reject),
            ("Ctrl+Z", texts.undo),
            ("Z", texts.zoom),
            ("C", texts.compare),
            ("I", texts.details),
            ("F", texts.full_screen),
        ];
        let below = ui.max_rect().translate(vec2(0.0, 140.0));
        draw_centered_keys(painter, below, &keys);
        clicked.is_some()
    }

    /// Returns whether the user wants to open a folder.
    fn handle_input(&mut self, ui: &Ui) -> bool {
        let mut wants_folder = false;
        let (dropped, events) =
            ui.input(|input| (input.raw.dropped_files.clone(), input.events.clone()));
        if let Some(file) = dropped.first() {
            self.open(file.path());
        }
        for event in events {
            if let Event::Key {
                key,
                physical_key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            {
                let key = intended_key(key, physical_key);
                wants_folder |= self.handle_key(ui, key, modifiers, repeat);
            }
        }
        wants_folder
    }

    /// Returns whether the user wants to open a folder.
    fn handle_key(&mut self, ui: &Ui, key: Key, modifiers: Modifiers, repeat: bool) -> bool {
        if let Screen::Sorting(sorting) = &mut self.screen
            && sorting.handle_key(key, modifiers, repeat)
        {
            return false;
        }
        match key {
            Key::O if !repeat => return !self.is_removing(),
            Key::Enter if !repeat => return matches!(self.screen, Screen::Welcome { .. }),
            Key::F if !repeat && !modifiers.command => toggle_fullscreen(ui),
            Key::Escape => ui.send_viewport_cmd(ViewportCommand::Fullscreen(false)),
            _ => {}
        }
        false
    }

    fn is_removing(&self) -> bool {
        matches!(&self.screen, Screen::Sorting(sorting) if sorting.is_removing())
    }
}

impl eframe::App for FlickApp {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.grow_bounds(ui);
        self.poll_dialog();
        let mut wants_folder = self.handle_input(ui);
        let area = ui.max_rect();
        ui.painter().rect_filled(area, 0.0, BACKGROUND);
        match &mut self.screen {
            Screen::Welcome { .. } => wants_folder |= self.show_welcome(ui),
            Screen::Sorting(sorting) => {
                sorting.show(ui, self.bounds);
                if sorting.is_over() {
                    self.screen = Screen::Welcome { error: None };
                    ui.request_repaint();
                }
            }
        }
        if wants_folder {
            self.ask_folder(frame);
        }
    }
}

/// Recognizes number keys by their place: French keyboards need Shift to type digits.
fn intended_key(key: Key, physical_key: Option<Key>) -> Key {
    match physical_key {
        Some(digit @ (Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4)) => digit,
        _ => key,
    }
}

fn load_logo(ui: &Ui) -> TextureHandle {
    let icon = eframe::icon_data::from_png_bytes(ICON).unwrap_or_default();
    let size = [icon.width as usize, icon.height as usize];
    let image = ColorImage::from_rgba_unmultiplied(size, &icon.rgba);
    let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
    ui.load_texture("logo", image, options)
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
    fn number_keys_work_on_french_keyboards() {
        assert_eq!(intended_key(Key::Quote, Some(Key::Num4)), Key::Num4);
        assert_eq!(intended_key(Key::Z, Some(Key::W)), Key::Z);
        assert_eq!(intended_key(Key::Num1, None), Key::Num1);
    }

    #[test]
    fn embedded_icon_is_valid() {
        let icon = eframe::icon_data::from_png_bytes(ICON).unwrap();
        assert_eq!([icon.width, icon.height], [256, 256]);
    }
}
