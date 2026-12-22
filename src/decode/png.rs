//! PNG decoding.

use std::io::Cursor;

use image::{ImageFormat, ImageReader};

use super::{DecodeError, Pixels, Raster};

pub(super) fn decode(encoded: &[u8]) -> Result<Raster, DecodeError> {
    let image = ImageReader::with_format(Cursor::new(encoded), ImageFormat::Png).decode()?;
    let size = [image.width() as usize, image.height() as usize];
    let pixels = if image.color().has_alpha() {
        Pixels::Rgba(image.into_rgba8().into_raw())
    } else {
        Pixels::Rgb(image.into_rgb8().into_raw())
    };
    Ok(Raster {
        pixels,
        size,
        full_size: size,
    })
}
