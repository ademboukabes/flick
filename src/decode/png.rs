//! PNG decoding.

use std::io::Cursor;

use image::{ImageFormat, ImageReader};

use super::{DecodeError, Layout, Raster};

pub(super) fn decode(encoded: &[u8]) -> Result<Raster, DecodeError> {
    let image = ImageReader::with_format(Cursor::new(encoded), ImageFormat::Png).decode()?;
    let size = [image.width() as usize, image.height() as usize];
    let (pixels, layout) = if image.color().has_alpha() {
        (image.into_rgba8().into_raw(), Layout::Rgba)
    } else {
        (image.into_rgb8().into_raw(), Layout::Rgb)
    };
    Ok(Raster {
        pixels,
        layout,
        size,
        full_size: size,
    })
}
