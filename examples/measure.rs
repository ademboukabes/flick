//! Measures how long Flick takes to show the next photo, in its real window.
//!
//! Usage: `cargo run --release --example measure -- <folder>`
//!
//! Times run from the key press to the start of the frame that follows the one
//! showing the photo, so they include decoding, upload, drawing and vsync.
//! Nothing is saved: a session in progress in that folder is left alone.
//! The window stays on top, because systems stop drawing hidden windows.

use std::error::Error;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{Context, Event, Key, Modifiers, RawInput, Ui, ViewportCommand};
use flick::app::{FlickApp, Language, native_options};
use flick::photo_list::PhotoList;

/// Pace of someone sorting 500 photos in under 5 minutes.
const PACE: Duration = Duration::from_millis(500);
const SAMPLES: usize = 30;

fn main() -> Result<(), Box<dyn Error>> {
    let folder = PathBuf::from(std::env::args_os().nth(1).ok_or("missing folder")?);
    let photos = PhotoList::open(&folder)?.paths().to_vec();
    if photos.len() <= SAMPLES {
        return Err(format!("at least {} photos are needed", SAMPLES + 1).into());
    }

    let ctx = Context::default();
    let app = FlickApp::new(ctx.clone(), Some(&folder), None, Language::English);
    let measure = Measure {
        app,
        photos,
        phase: Phase::Preloaded,
        pending: None,
        next_action: Instant::now() + 2 * PACE,
        shown: false,
        samples: Vec::with_capacity(SAMPLES),
    };
    let mut options = native_options();
    // Small enough for Flick to decode for a 1080p screen, even at 200% scaling.
    options.viewport = options
        .viewport
        .with_inner_size([960.0, 540.0])
        .with_always_on_top();
    eframe::run_native_ext(
        "Flick",
        options,
        Some(ctx),
        Box::new(|_| Ok(Box::new(measure))),
    )?;
    Ok(())
}

#[derive(Clone, Copy)]
enum Phase {
    Preloaded,
    NotPreloaded,
}

struct Measure {
    app: FlickApp,
    photos: Vec<PathBuf>,
    phase: Phase,
    pending: Option<Instant>,
    next_action: Instant,
    shown: bool,
    samples: Vec<Duration>,
}

impl Measure {
    fn act(&mut self, input: &mut RawInput) {
        self.pending = Some(Instant::now());
        self.shown = false;
        match self.phase {
            Phase::Preloaded => input.events.push(Event::Key {
                key: Key::ArrowRight,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }),
            // Reopening the folder elsewhere drops everything already decoded.
            Phase::NotPreloaded => self.app.open(&self.photos[self.samples.len()]),
        }
    }

    fn finish_phase(&mut self, ctx: &Context) {
        let samples = std::mem::take(&mut self.samples);
        match self.phase {
            Phase::Preloaded => {
                report("preloaded photo", 50, samples);
                self.phase = Phase::NotPreloaded;
            }
            Phase::NotPreloaded => {
                report("photo not preloaded", 200, samples);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }
}

impl eframe::App for Measure {
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if self.shown
            && let Some(start) = self.pending.take()
        {
            self.samples.push(start.elapsed());
            self.next_action = Instant::now() + PACE;
            if self.samples.len() == SAMPLES {
                self.finish_phase(ctx);
            }
        }
        if self.pending.is_none() && Instant::now() >= self.next_action {
            self.act(input);
        }
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.app.ui(ui, frame);
        self.shown = self.app.is_photo_ready();
        ui.request_repaint();
    }
}

fn report(name: &str, target_ms: u32, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let percentile = |percent: usize| {
        let rank = (samples.len() * percent).div_ceil(100).max(1);
        samples[rank - 1].as_secs_f64() * 1000.0
    };
    println!(
        "{name}: median {:.1} ms, p95 {:.1} ms (target {target_ms} ms)",
        percentile(50),
        percentile(95),
    );
}
