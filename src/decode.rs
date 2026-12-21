//! Decodes photos at the size they are displayed.

use std::io;

use eframe::egui::{Color32, ColorImage};
use fast_image_resize::images::Image as ResizeImage;
use fast_image_resize::{
    FilterType, ImageBufferError, PixelType, ResizeAlg, ResizeError, ResizeOptions, Resizer,
};
use thiserror::Error;
use turbojpeg::{Decompressor, Image, PixelFormat, ScalingFactor};

use crate::orientation::Orientation;

const BYTES_PER_PIXEL: usize = 4;

/// Reductions the JPEG decoder can do with SIMD while decoding, smallest first.
const REDUCTIONS: [ScalingFactor; 3] = [
    ScalingFactor::ONE_EIGHTH,
    ScalingFactor::ONE_QUARTER,
    ScalingFactor::ONE_HALF,
];

/// Reasons a photo cannot be displayed.
#[derive(Debug, Error)]
pub enum DecodeError {
    /// The file could not be read.
    #[error("cannot read the file")]
    Read(#[from] io::Error),
    /// The file is not a valid JPEG.
    #[error("damaged or unsupported JPEG")]
    Jpeg(#[from] turbojpeg::Error),
    /// The decoded photo has an unusable size.
    #[error("unusable photo size")]
    Buffer(#[from] ImageBufferError),
    /// The photo could not be reduced to the display size.
    #[error("cannot resize the photo")]
    Resize(#[from] ResizeError),
}

/// A decoded photo, upright.
#[derive(Debug)]
pub struct DecodedPhoto {
    /// Pixels, possibly reduced.
    pub image: ColorImage,
    /// Size of the photo before any reduction.
    pub full_size: [usize; 2],
}

/// Decodes a JPEG upright and reduced to fit in `bounds`, never enlarged.
///
/// # Errors
///
/// Fails if `encoded` is not a JPEG that can be converted to RGB.
pub fn decode_jpeg(encoded: &[u8], bounds: [usize; 2]) -> Result<DecodedPhoto, DecodeError> {
    let orientation = Orientation::of_photo(encoded);

    let mut decompressor = Decompressor::new()?;
    // Cameras often write slightly invalid files that still decode fine.
    decompressor.set_accept_warnings(true);
    let header = decompressor.read_header(encoded)?;
    let target = fit(
        [header.width, header.height],
        orientation.apply_to_size(bounds),
    );

    let reduction = if header.is_lossless {
        ScalingFactor::ONE
    } else {
        smallest_reduction_covering([header.width, header.height], target)
    };
    decompressor.set_scaling_factor(reduction)?;
    let decoded = header.scaled(reduction);
    let pitch = decoded.width * BYTES_PER_PIXEL;
    let mut rgba = vec![0; pitch * decoded.height];
    decompressor.decompress(
        encoded,
        Image {
            pixels: rgba.as_mut_slice(),
            width: decoded.width,
            pitch,
            height: decoded.height,
            format: PixelFormat::RGBA,
        },
    )?;

    let rgba = resize(rgba, [decoded.width, decoded.height], target)?;
    let (pixels, _) = rgba.as_chunks::<BYTES_PER_PIXEL>();
    let pixels = pixels
        .iter()
        .map(|&[r, g, b, _]| Color32::from_rgb(r, g, b))
        .collect();
    Ok(DecodedPhoto {
        image: ColorImage::new(
            orientation.apply_to_size(target),
            orientation.apply_to_pixels(target, pixels),
        ),
        full_size: orientation.apply_to_size([header.width, header.height]),
    })
}

/// Returns the largest size with the ratio of `size` that fits in `bounds`.
fn fit([width, height]: [usize; 2], [max_width, max_height]: [usize; 2]) -> [usize; 2] {
    if width <= max_width && height <= max_height {
        [width, height]
    } else if width * max_height > height * max_width {
        [max_width, (height * max_width / width).max(1)]
    } else {
        [(width * max_height / height).max(1), max_height]
    }
}

fn smallest_reduction_covering(size: [usize; 2], target: [usize; 2]) -> ScalingFactor {
    REDUCTIONS
        .into_iter()
        .find(|factor| factor.scale(size[0]) >= target[0] && factor.scale(size[1]) >= target[1])
        .unwrap_or(ScalingFactor::ONE)
}

fn resize(rgba: Vec<u8>, from: [usize; 2], to: [usize; 2]) -> Result<Vec<u8>, DecodeError> {
    if from == to {
        return Ok(rgba);
    }
    let [from_width, from_height] = from.map(to_u32);
    let [to_width, to_height] = to.map(to_u32);
    let source = ResizeImage::from_vec_u8(from_width, from_height, rgba, PixelType::U8x4)?;
    let mut resized = ResizeImage::new(to_width, to_height, PixelType::U8x4);
    let options = ResizeOptions::new()
        .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
        .use_alpha(false);
    Resizer::new().resize(&source, &mut resized, &options)?;
    Ok(resized.into_vec())
}

/// JPEG sides are stored on 16 bits, so the conversion never saturates.
fn to_u32(side: usize) -> u32 {
    u32::try_from(side).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LARGE: [usize; 2] = [10_000, 10_000];

    /// Encodes a photo whose left half is red and right half is blue.
    fn red_blue_jpeg(width: usize, height: usize) -> Vec<u8> {
        let pixels: Vec<u8> = (0..width * height)
            .flat_map(|i| {
                if i % width < width / 2 {
                    [255, 0, 0]
                } else {
                    [0, 0, 255]
                }
            })
            .collect();
        let image = Image {
            pixels: pixels.as_slice(),
            width,
            pitch: width * 3,
            height,
            format: PixelFormat::RGB,
        };
        turbojpeg::compress(image, 95, turbojpeg::Subsamp::None)
            .unwrap()
            .to_vec()
    }

    /// Inserts an EXIF segment holding only an orientation.
    fn with_orientation(jpeg: &[u8], value: u8) -> Vec<u8> {
        let mut exif = b"\xFF\xE1\x00\x22Exif\0\0MM\0\x2A\0\0\0\x08\0\x01".to_vec();
        exif.extend([0x01, 0x12, 0, 3, 0, 0, 0, 1, 0, value, 0, 0, 0, 0, 0, 0]);
        [&jpeg[..2], &exif, &jpeg[2..]].concat()
    }

    fn is_red(color: Color32) -> bool {
        color.r() > 200 && color.b() < 50
    }

    #[test]
    fn photos_are_reduced_to_fit_the_bounds() {
        let jpeg = red_blue_jpeg(400, 300);
        for (bounds, expected) in [([100, 100], [100, 75]), ([350, 150], [200, 150])] {
            let photo = decode_jpeg(&jpeg, bounds).unwrap();
            assert_eq!(photo.image.resolution(), expected);
            assert_eq!(photo.full_size, [400, 300]);
        }
    }

    #[test]
    fn small_photos_are_not_enlarged() {
        let photo = decode_jpeg(&red_blue_jpeg(40, 30), LARGE).unwrap();
        assert_eq!(photo.image.resolution(), [40, 30]);
    }

    #[test]
    fn extreme_ratios_keep_at_least_one_pixel() {
        assert_eq!(fit([60_000, 1], [100, 100]), [100, 1]);
        assert_eq!(fit([1, 60_000], [100, 100]), [1, 100]);
    }

    #[test]
    fn exif_orientation_is_applied_after_reduction() {
        // Value 6 asks for a clockwise turn: the left side ends up on top.
        let jpeg = with_orientation(&red_blue_jpeg(400, 200), 6);
        let photo = decode_jpeg(&jpeg, [100, 100]).unwrap();
        assert_eq!(photo.image.resolution(), [50, 100]);
        assert_eq!(photo.full_size, [200, 400]);
        assert!(is_red(photo.image[(25, 10)]));
        assert!(!is_red(photo.image[(25, 90)]));
    }

    #[test]
    fn damaged_files_are_errors() {
        assert!(decode_jpeg(b"", LARGE).is_err());
        assert!(decode_jpeg(b"definitely not a jpeg", LARGE).is_err());
        assert!(decode_jpeg(&red_blue_jpeg(64, 64)[..20], LARGE).is_err());
    }
}
