//! Photos decoded in the background and ready to draw.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{
    Color32, Context, Painter, Rect, TextureFilter, TextureHandle, TextureOptions, Ui, Vec2, pos2,
    vec2,
};

use super::widgets::describe;
use crate::decode::DecodedPhoto;
use crate::preload::{Job, Loaded, Preloader};
use crate::stamp::Stamp;

/// Textures of the photos near the current one.
pub(super) struct Pictures {
    preloader: Preloader,
    loaded: HashMap<usize, Picture>,
}

pub(super) struct Picture {
    bounds: [usize; 2],
    /// The file as it was when decoded.
    pub(super) stamp: Option<Stamp>,
    /// The photo, or why it cannot be shown.
    pub(super) content: Result<Texture, String>,
}

pub(super) struct Texture {
    handle: TextureHandle,
    full_size: Vec2,
}

impl Pictures {
    pub(super) fn new(ctx: &Context, paths: Arc<[PathBuf]>) -> Self {
        let ctx = ctx.clone();
        Self {
            preloader: Preloader::new(paths, move || ctx.request_repaint()),
            loaded: HashMap::new(),
        }
    }

    pub(super) fn get(&self, index: usize) -> Option<&Picture> {
        self.loaded.get(&index)
    }

    /// Asks for the `wanted` photos, most urgent first, and returns the ready ones.
    pub(super) fn request(
        &self,
        current: usize,
        wanted: &[usize],
        bounds: [usize; 2],
    ) -> Vec<Loaded> {
        let jobs = wanted
            .iter()
            .filter(|index| {
                self.loaded
                    .get(index)
                    .is_none_or(|picture| picture.bounds != bounds)
            })
            .map(|&index| Job { index, bounds })
            .collect();
        self.preloader.exchange(current, jobs)
    }

    /// Keeps exactly the `wanted` photos in memory, most urgent first.
    pub(super) fn update(&mut self, ui: &Ui, current: usize, wanted: &[usize], bounds: [usize; 2]) {
        self.loaded.retain(|index, _| wanted.contains(index));
        for Loaded { job, stamp, photo } in self.request(current, wanted, bounds) {
            if wanted.contains(&job.index) {
                let picture = Picture {
                    bounds: job.bounds,
                    stamp,
                    content: photo
                        .map(|photo| Texture::upload(ui, photo))
                        .map_err(|error| describe(&error)),
                };
                self.loaded.insert(job.index, picture);
            }
        }
    }
}

impl Texture {
    #[expect(
        clippy::cast_precision_loss,
        reason = "photo sides are far below the 24 bits of precision"
    )]
    fn upload(ui: &Ui, photo: DecodedPhoto) -> Self {
        let options = TextureOptions::LINEAR.with_mipmap_mode(Some(TextureFilter::Linear));
        let [width, height] = photo.full_size;
        Self {
            handle: ui.load_texture("photo", photo.image, options),
            full_size: vec2(width as f32, height as f32),
        }
    }

    /// Draws the photo centered and as large as possible, up to its full size.
    pub(super) fn draw(&self, painter: &Painter, area: Rect) {
        let full_size = self.full_size / painter.pixels_per_point();
        let ratio = (area.size() / full_size).min_elem().min(1.0);
        let whole_texture = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
        painter.image(
            self.handle.id(),
            Rect::from_center_size(area.center(), full_size * ratio),
            whole_texture,
            Color32::WHITE,
        );
    }
}
