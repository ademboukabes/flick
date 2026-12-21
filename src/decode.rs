//! Decodes photos at the size they are displayed.

mod jpeg;

use std::io;

use eframe::egui::{Color32, ColorImage};
use fast_image_resize::images::Image as ResizeImage;
use fast_image_resize::{
    FilterType, ImageBufferError, PixelType, ResizeAlg, ResizeError, ResizeOptions, Resizer,
};
use thiserror::Error;

use crate::orientation::Orientation;

/// Reasons a photo cannot be displayed.
#[derive(Debug, Error)]
pub enum DecodeError {
    /// The file could not be read.
    #[error("cannot read the file")]
    Read(#[from] io::Error),
    /// The content is not in a format Flick supports.
    #[error("not a supported photo format")]
    UnknownFormat,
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

/// Formats recognized from the first bytes of a file.
///
/// Extensions are not trusted: phones often export JPEG files named `.heic`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Jpeg,
}

/// Pixels as a decoder returns them, before the photo is turned upright.
struct Raster {
    pixels: Vec<u8>,
    layout: Layout,
    size: [usize; 2],
    /// Size before the decoder reduced the photo.
    full_size: [usize; 2],
}

/// Meaning of the bytes of a [`Raster`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Layout {
    /// The fourth byte is padding.
    Rgbx,
}

/// Decodes a photo upright and reduced to fit in `bounds`, never enlarged.
///
/// # Errors
///
/// Fails if `encoded` is damaged or not in a supported format.
pub fn decode_photo(encoded: &[u8], bounds: [usize; 2]) -> Result<DecodedPhoto, DecodeError> {
    let format = Format::detect(encoded).ok_or(DecodeError::UnknownFormat)?;
    let orientation = Orientation::of_photo(encoded);
    let bounds = orientation.apply_to_size(bounds);
    let raster = match format {
        Format::Jpeg => jpeg::decode(encoded, bounds)?,
    };

    let full_size = raster.full_size;
    let target = fit(full_size, bounds);
    let pixels = raster.resize(target)?.into_colors();
    Ok(DecodedPhoto {
        image: ColorImage::new(
            orientation.apply_to_size(target),
            orientation.apply_to_pixels(target, pixels),
        ),
        full_size: orientation.apply_to_size(full_size),
    })
}

impl Format {
    fn detect(encoded: &[u8]) -> Option<Self> {
        match encoded {
            [0xFF, 0xD8, 0xFF, ..] => Some(Self::Jpeg),
            _ => None,
        }
    }
}

impl Raster {
    fn resize(self, target: [usize; 2]) -> Result<Self, DecodeError> {
        if self.size == target {
            return Ok(self);
        }
        let [width, height] = self.size.map(to_u32);
        let [target_width, target_height] = target.map(to_u32);
        let pixel_type = self.layout.pixel_type();
        let source = ResizeImage::from_vec_u8(width, height, self.pixels, pixel_type)?;
        let mut resized = ResizeImage::new(target_width, target_height, pixel_type);
        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
            .use_alpha(false);
        Resizer::new().resize(&source, &mut resized, &options)?;
        Ok(Self {
            pixels: resized.into_vec(),
            size: target,
            ..self
        })
    }

    fn into_colors(self) -> Vec<Color32> {
        match self.layout {
            Layout::Rgbx => colors(&self.pixels, |[r, g, b, _]| Color32::from_rgb(r, g, b)),
        }
    }
}

impl Layout {
    fn pixel_type(self) -> PixelType {
        match self {
            Self::Rgbx => PixelType::U8x4,
        }
    }
}

fn colors<const N: usize>(pixels: &[u8], color: impl Fn([u8; N]) -> Color32) -> Vec<Color32> {
    let (pixels, _) = pixels.as_chunks::<N>();
    pixels.iter().map(|&pixel| color(pixel)).collect()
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

/// Every supported format limits sides to far less than 32 bits.
fn to_u32(side: usize) -> u32 {
    u32::try_from(side).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use turbojpeg::{Image, PixelFormat};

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
            let photo = decode_photo(&jpeg, bounds).unwrap();
            assert_eq!(photo.image.resolution(), expected);
            assert_eq!(photo.full_size, [400, 300]);
        }
    }

    #[test]
    fn small_photos_are_not_enlarged() {
        let photo = decode_photo(&red_blue_jpeg(40, 30), LARGE).unwrap();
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
        let photo = decode_photo(&jpeg, [100, 100]).unwrap();
        assert_eq!(photo.image.resolution(), [50, 100]);
        assert_eq!(photo.full_size, [200, 400]);
        assert!(is_red(photo.image[(25, 10)]));
        assert!(!is_red(photo.image[(25, 90)]));
    }

    #[test]
    fn damaged_files_are_errors() {
        assert!(decode_photo(b"", LARGE).is_err());
        assert!(decode_photo(b"definitely not a jpeg", LARGE).is_err());
        assert!(decode_photo(&red_blue_jpeg(64, 64)[..20], LARGE).is_err());
    }
}
