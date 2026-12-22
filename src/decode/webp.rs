//! WebP decoding.

use webp::{Decoder, PixelLayout};

use super::{DecodeError, Pixels, Raster};

pub(super) fn decode(encoded: &[u8]) -> Result<Raster, DecodeError> {
    let image = Decoder::new(encoded).decode().ok_or(DecodeError::WebP)?;
    let size = [image.width() as usize, image.height() as usize];
    let pixels = match image.layout() {
        PixelLayout::Rgb => Pixels::Rgb(image.to_vec()),
        PixelLayout::Rgba => Pixels::Rgba(image.to_vec()),
    };
    Ok(Raster {
        pixels,
        size,
        full_size: size,
    })
}
