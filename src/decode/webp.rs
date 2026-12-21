//! WebP decoding.

use webp::{Decoder, PixelLayout};

use super::{DecodeError, Layout, Raster};

pub(super) fn decode(encoded: &[u8]) -> Result<Raster, DecodeError> {
    let image = Decoder::new(encoded).decode().ok_or(DecodeError::WebP)?;
    let size = [image.width() as usize, image.height() as usize];
    let layout = match image.layout() {
        PixelLayout::Rgb => Layout::Rgb,
        PixelLayout::Rgba => Layout::Rgba,
    };
    Ok(Raster {
        pixels: image.to_vec(),
        layout,
        size,
        full_size: size,
    })
}
