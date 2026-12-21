//! Window, keyboard and drawing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, Context, Event, FontId, Key, Painter, Pos2, Rect, Shape, Stroke,
    TextureHandle, TextureOptions, Ui, Vec2, ViewportBuilder, ViewportCommand, pos2, vec2,
};

use crate::decode::DecodedPhoto;
use crate::photo_list::PhotoList;
use crate::preload::{Job, Loaded, Preloader, window};
use crate::triage::{Decision, Triage};

const ICON: &[u8] = include_bytes!("../assets/icon.png");
/// Decoding starts at this size, before the window size is known.
const INITIAL_BOUNDS: [usize; 2] = [1920, 1080];
const BAR_HEIGHT: f32 = 36.0;
const BAR_MARGIN: f32 = 14.0;
const ICON_RADIUS: f32 = 5.0;

const BACKGROUND: Color32 = Color32::from_gray(16);
const BAR: Color32 = Color32::from_gray(28);
const TEXT: Color32 = Color32::from_gray(225);
const MUTED: Color32 = Color32::from_gray(150);
const KEPT: Color32 = Color32::from_rgb(110, 205, 130);
const REJECTED: Color32 = Color32::from_rgb(240, 120, 110);

/// Runs Flick until its window is closed, starting with `path` if given.
///
/// # Errors
///
/// Fails if the window or its graphics context cannot be created.
pub fn run(path: Option<&Path>) -> eframe::Result {
    let ctx = Context::default();
    // Creating the app first decodes the photo while the window opens.
    let app = FlickApp::new(ctx.clone(), path);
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
    /// Decoding size, kept between folders so that nothing is decoded twice.
    bounds: [usize; 2],
    screen: Screen,
}

enum Screen {
    Welcome { error: Option<String> },
    Sorting(Box<Session>),
}

struct Session {
    paths: Arc<[PathBuf]>,
    triage: Triage,
    preloader: Preloader,
    bounds: [usize; 2],
    photos: HashMap<usize, Photo>,
}

struct Photo {
    bounds: [usize; 2],
    content: Result<Picture, String>,
}

struct Picture {
    texture: TextureHandle,
    full_size: Vec2,
}

impl FlickApp {
    /// Creates the app and starts decoding `path` if given.
    #[must_use]
    pub fn new(ctx: Context, path: Option<&Path>) -> Self {
        ctx.set_theme(egui::Theme::Dark);
        let mut app = Self {
            ctx,
            bounds: INITIAL_BOUNDS,
            screen: Screen::Welcome { error: None },
        };
        if let Some(path) = path {
            app.open(path);
        }
        app
    }

    /// Opens a photo or a folder. A failure never discards a session in progress.
    pub fn open(&mut self, path: &Path) {
        match PhotoList::open(path) {
            Ok(list) => {
                self.screen =
                    Screen::Sorting(Box::new(Session::new(&self.ctx, &list, self.bounds)));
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
            Screen::Sorting(session) => session.is_ready(),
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
                match key {
                    Key::F if !repeat => toggle_fullscreen(ui),
                    Key::Escape => ui.send_viewport_cmd(ViewportCommand::Fullscreen(false)),
                    _ => {
                        if let Screen::Sorting(session) = &mut self.screen {
                            session.handle_key(key, modifiers.command, repeat);
                        }
                    }
                }
            }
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
            Screen::Welcome { error } => draw_welcome(ui.painter(), area, error.as_deref()),
            Screen::Sorting(session) => {
                session.update(ui, self.bounds);
                session.draw(ui.painter(), area);
            }
        }
    }
}

impl Session {
    fn new(ctx: &Context, list: &PhotoList, bounds: [usize; 2]) -> Self {
        let paths = Arc::clone(list.paths());
        let ctx = ctx.clone();
        let mut session = Self {
            triage: Triage::new(paths.len(), list.start()),
            preloader: Preloader::new(Arc::clone(&paths), move || ctx.request_repaint()),
            paths,
            bounds,
            photos: HashMap::new(),
        };
        // Nothing can be finished yet: this only starts the decoding.
        let _ = session.preload();
        session
    }

    fn is_ready(&self) -> bool {
        self.photos.contains_key(&self.triage.position())
    }

    fn handle_key(&mut self, key: Key, command: bool, repeat: bool) {
        match key {
            Key::ArrowRight => self.triage.go_next(),
            Key::ArrowLeft => self.triage.go_previous(),
            Key::Z if command => self.triage.undo(),
            Key::Space if !repeat => self.decide(Decision::Keep),
            Key::X if !repeat && !command => self.decide(Decision::Reject),
            _ => {}
        }
    }

    /// Ignores decisions on a photo the user has not seen yet.
    fn decide(&mut self, decision: Decision) {
        if self.is_ready() {
            self.triage.decide(decision);
        }
    }

    /// Requests the photos around the current one and uploads the decoded ones.
    fn update(&mut self, ui: &Ui, bounds: [usize; 2]) {
        self.bounds = bounds;
        let position = self.triage.position();
        self.photos
            .retain(|index, _| window(position, self.paths.len()).any(|near| near == *index));
        for Loaded { job, photo } in self.preload() {
            if !window(position, self.paths.len()).any(|near| near == job.index) {
                continue;
            }
            let content = photo
                .map(|photo| Picture::upload(ui, photo))
                .map_err(|error| describe(&error));
            let bounds = job.bounds;
            self.photos.insert(job.index, Photo { bounds, content });
        }
    }

    fn preload(&mut self) -> Vec<Loaded> {
        let bounds = self.bounds;
        let position = self.triage.position();
        let wanted = window(position, self.paths.len())
            .filter(|index| {
                self.photos
                    .get(index)
                    .is_none_or(|photo| photo.bounds != bounds)
            })
            .map(|index| Job { index, bounds })
            .collect();
        self.preloader.exchange(position, wanted)
    }

    fn draw(&self, painter: &Painter, area: Rect) {
        let (photo_area, bar) = area.split_top_bottom_at_y(area.bottom() - BAR_HEIGHT);
        match self.photos.get(&self.triage.position()) {
            Some(Photo {
                content: Ok(picture),
                ..
            }) => picture.draw(painter, photo_area),
            Some(Photo {
                content: Err(error),
                ..
            }) => draw_message(painter, photo_area, "This photo cannot be shown", error),
            None => {}
        }
        self.draw_bar(painter, bar);
    }

    fn draw_bar(&self, painter: &Painter, bar: Rect) {
        painter.rect_filled(bar, 0.0, BAR);
        let font = FontId::proportional(15.0);
        let position = self.triage.position();
        let (state, color) = match self.triage.current() {
            Some(Decision::Keep) => ("Kept", KEPT),
            Some(Decision::Reject) => ("Rejected", REJECTED),
            None => ("Undecided", MUTED),
        };

        let left = bar.left_center() + vec2(BAR_MARGIN, 0.0);
        let progress = format!("{} / {}", position + 1, self.paths.len());
        let progress = painter.text(left, Align2::LEFT_CENTER, progress, font.clone(), TEXT);
        let icon = progress.right_center() + vec2(BAR_MARGIN + ICON_RADIUS, 0.0);
        draw_state_icon(painter, icon, self.triage.current(), color);
        painter.text(
            icon + vec2(ICON_RADIUS + 6.0, 0.0),
            Align2::LEFT_CENTER,
            state,
            font.clone(),
            color,
        );

        let counts = self.triage.counts();
        painter.text(
            bar.right_center() - vec2(BAR_MARGIN, 0.0),
            Align2::RIGHT_CENTER,
            format!(
                "{} kept   {} rejected   {} left",
                counts.kept, counts.rejected, counts.undecided
            ),
            font,
            MUTED,
        );
    }
}

impl Picture {
    #[expect(
        clippy::cast_precision_loss,
        reason = "JPEG sides are stored on 16 bits"
    )]
    fn upload(ui: &Ui, photo: DecodedPhoto) -> Self {
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(egui::TextureFilter::Linear));
        let [width, height] = photo.full_size;
        Self {
            texture: ui.load_texture("photo", photo.image, options),
            full_size: vec2(width as f32, height as f32),
        }
    }

    /// Draws the photo centered and as large as possible, up to its full size.
    fn draw(&self, painter: &Painter, area: Rect) {
        let full_size = self.full_size / painter.pixels_per_point();
        let ratio = (area.size() / full_size).min_elem().min(1.0);
        let whole_texture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(
            self.texture.id(),
            Rect::from_center_size(area.center(), full_size * ratio),
            whole_texture,
            Color32::WHITE,
        );
    }
}

fn draw_welcome(painter: &Painter, area: Rect, error: Option<&str>) {
    draw_message(
        painter,
        area,
        "Drop a photo or a folder here",
        error.unwrap_or("Space keep   X reject   Arrows browse   Ctrl+Z undo   F full screen"),
    );
}

/// Draws a check, a cross or a dash, which the bundled fonts lack.
fn draw_state_icon(painter: &Painter, center: Pos2, state: Option<Decision>, color: Color32) {
    let stroke = Stroke::new(2.0, color);
    let line = |points: &[(f32, f32)]| {
        let points = points
            .iter()
            .map(|&(x, y)| center + ICON_RADIUS * vec2(x, y));
        painter.add(Shape::line(points.collect(), stroke));
    };
    match state {
        Some(Decision::Keep) => line(&[(-0.9, 0.1), (-0.2, 0.8), (1.0, -0.7)]),
        Some(Decision::Reject) => {
            line(&[(-0.8, -0.8), (0.8, 0.8)]);
            line(&[(-0.8, 0.8), (0.8, -0.8)]);
        }
        None => line(&[(-0.8, 0.0), (0.8, 0.0)]),
    }
}

fn draw_message(painter: &Painter, area: Rect, title: &str, detail: &str) {
    let center = area.center();
    painter.text(
        center - vec2(0.0, 6.0),
        Align2::CENTER_BOTTOM,
        title,
        FontId::proportional(24.0),
        TEXT,
    );
    painter.text(
        center + vec2(0.0, 6.0),
        Align2::CENTER_TOP,
        detail,
        FontId::proportional(15.0),
        MUTED,
    );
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

/// Formats an error with its causes.
fn describe(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        text.push_str(": ");
        text.push_str(&cause.to_string());
        source = cause.source();
    }
    text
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
