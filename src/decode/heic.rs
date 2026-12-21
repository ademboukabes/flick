//! HEIC decoding.

use std::sync::{Mutex, PoisonError};

use heic_rs::{DecodeOptions, PixelLayout};

use super::{DecodeError, Layout, Raster};

/// Lets one photo at a time use every core.
///
/// The decoder is parallel by itself, so running several at once would only delay
/// the most urgent photo and hold more full-size images in memory.
static DECODING: Mutex<()> = Mutex::new(());

/// Decodes a photo, already upright: the format stores its own rotation.
pub(super) fn decode(encoded: &[u8]) -> Result<Raster, DecodeError> {
    let options = DecodeOptions::default()
        .with_layout(PixelLayout::Rgb8)
        .with_alpha(false);
    let image = {
        let _turn = DECODING.lock().unwrap_or_else(PoisonError::into_inner);
        heic_rs::decode(encoded, &options)?
    };
    let size = [image.width as usize, image.height as usize];
    Ok(Raster {
        pixels: image.data,
        layout: Layout::Rgb,
        size,
        full_size: size,
    })
}
