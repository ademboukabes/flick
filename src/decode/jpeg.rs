//! JPEG decoding, reduced on the fly to save time and memory.

use eframe::egui::Color32;
use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor};

use super::{DecodeError, Pixels, Raster, fit};

const BYTES_PER_PIXEL: usize = 4;

/// Reductions the decoder can do with SIMD, smallest first.
const REDUCTIONS: [ScalingFactor; 3] = [
    ScalingFactor::ONE_EIGHTH,
    ScalingFactor::ONE_QUARTER,
    ScalingFactor::ONE_HALF,
];

/// Decodes a photo at the smallest size that still covers `bounds`.
pub(super) fn decode(encoded: &[u8], bounds: [usize; 2]) -> Result<Raster, DecodeError> {
    let mut decompressor = Decompressor::new()?;
    // Cameras often write slightly invalid files that still decode fine.
    decompressor.set_accept_warnings(true);
    let header = decompressor.read_header(encoded)?;
    let full_size = [header.width, header.height];

    let reduction = if header.is_lossless {
        ScalingFactor::ONE
    } else {
        smallest_reduction_covering(full_size, fit(full_size, bounds))
    };
    decompressor.set_scaling_factor(reduction)?;
    let reduced = header.scaled(reduction);
    let pitch = reduced.width * BYTES_PER_PIXEL;
    let mut pixels = vec![Color32::BLACK; reduced.width * reduced.height];
    decompressor.decompress(
        encoded,
        Image {
            pixels: bytemuck::cast_slice_mut(&mut pixels),
            width: reduced.width,
            pitch,
            height: reduced.height,
            // The layout of `Color32`, always opaque here.
            format: PixelFormat::RGBA,
        },
    )?;
    Ok(Raster {
        pixels: Pixels::Opaque(pixels),
        size: [reduced.width, reduced.height],
        full_size,
    })
}

fn smallest_reduction_covering(size: [usize; 2], target: [usize; 2]) -> ScalingFactor {
    REDUCTIONS
        .into_iter()
        .find(|factor| factor.scale(size[0]) >= target[0] && factor.scale(size[1]) >= target[1])
        .unwrap_or(ScalingFactor::ONE)
}
