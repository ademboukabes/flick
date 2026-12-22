//! Decodes photos at the size they are displayed.

mod heic;
mod jpeg;
mod png;
mod webp;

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
    /// The file is not a valid PNG.
    #[error("damaged or unsupported PNG")]
    Png(#[from] image::ImageError),
    /// The file is not a valid still WebP.
    #[error("damaged, animated or unsupported WebP")]
    WebP,
    /// The file is not a valid HEIC.
    #[error("damaged or unsupported HEIC")]
    Heic(#[from] heic_rs::Error),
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
    Png,
    WebP,
    Heic,
}

/// A photo as a decoder returns it, before it is turned upright.
struct Raster {
    pixels: Pixels,
    size: [usize; 2],
    /// Size before the decoder reduced the photo.
    full_size: [usize; 2],
}

/// Pixels in one of the layouts decoders produce.
enum Pixels {
    Rgb(Vec<u8>),
    /// Alpha is not premultiplied.
    Rgba(Vec<u8>),
    /// Ready to display, without another copy that large photos would make heavy.
    Opaque(Vec<Color32>),
}

/// Decodes a photo upright and reduced to fit in `bounds`, never enlarged.
///
/// # Errors
///
/// Fails if `encoded` is damaged or not in a supported format.
pub fn decode_photo(encoded: &[u8], bounds: [usize; 2]) -> Result<DecodedPhoto, DecodeError> {
    let format = Format::detect(encoded).ok_or(DecodeError::UnknownFormat)?;
    let orientation = match format {
        Format::Jpeg | Format::Png | Format::WebP => Orientation::of_photo(encoded),
        // Its decoder already turns the photo: the EXIF value would do it twice.
        Format::Heic => Orientation::default(),
    };
    let bounds = orientation.apply_to_size(bounds);
    let raster = match format {
        Format::Jpeg => jpeg::decode(encoded, bounds)?,
        Format::Png => png::decode(encoded)?,
        Format::WebP => webp::decode(encoded)?,
        Format::Heic => heic::decode(encoded)?,
    };

    let full_size = raster.full_size;
    let target = fit(full_size, bounds);
    let pixels = raster.resize(target)?;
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
            [0x89, b'P', b'N', b'G', ..] => Some(Self::Png),
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => Some(Self::WebP),
            [_, _, _, _, b'f', b't', b'y', b'p', ..] => Some(Self::Heic),
            _ => None,
        }
    }
}

impl Raster {
    /// Returns the pixels to display at the `target` size.
    fn resize(mut self, target: [usize; 2]) -> Result<Vec<Color32>, DecodeError> {
        if self.size == target {
            return Ok(self.pixels.into_colors());
        }
        let mut resized = self.pixels.blank(target[0] * target[1]);
        let source = self.pixels.as_image(self.size)?;
        let options = ResizeOptions::new()
            .resize_alg(ResizeAlg::Convolution(FilterType::Bilinear))
            .use_alpha(matches!(resized, Pixels::Rgba(_)));
        Resizer::new().resize(&source, &mut resized.as_image(target)?, &options)?;
        Ok(resized.into_colors())
    }
}

impl Pixels {
    /// Returns black pixels in the same layout.
    fn blank(&self, count: usize) -> Self {
        match self {
            Self::Rgb(_) => Self::Rgb(vec![0; 3 * count]),
            Self::Rgba(_) => Self::Rgba(vec![0; 4 * count]),
            Self::Opaque(_) => Self::Opaque(vec![Color32::BLACK; count]),
        }
    }

    fn as_image(&mut self, size: [usize; 2]) -> Result<ResizeImage<'_>, ImageBufferError> {
        let [width, height] = size.map(to_u32);
        let (bytes, pixel_type) = match self {
            Self::Rgb(bytes) => (bytes.as_mut_slice(), PixelType::U8x3),
            Self::Rgba(bytes) => (bytes.as_mut_slice(), PixelType::U8x4),
            Self::Opaque(colors) => (bytemuck::cast_slice_mut(colors), PixelType::U8x4),
        };
        ResizeImage::from_slice_u8(width, height, bytes, pixel_type)
    }

    fn into_colors(self) -> Vec<Color32> {
        match self {
            Self::Rgb(bytes) => colors(&bytes, |[r, g, b]| Color32::from_rgb(r, g, b)),
            Self::Rgba(bytes) => colors(&bytes, |[r, g, b, a]| {
                Color32::from_rgba_unmultiplied(r, g, b, a)
            }),
            Self::Opaque(colors) => colors,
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
    use std::io::Cursor;

    use turbojpeg::{Image, PixelFormat};

    use super::*;

    const LARGE: [usize; 2] = [10_000, 10_000];

    /// Draws a photo whose left half is red and right half is blue.
    fn red_blue_pixels(width: usize, height: usize) -> Vec<u8> {
        (0..width * height)
            .flat_map(|i| {
                if i % width < width / 2 {
                    [255, 0, 0]
                } else {
                    [0, 0, 255]
                }
            })
            .collect()
    }

    fn red_blue_jpeg(width: usize, height: usize) -> Vec<u8> {
        let pixels = red_blue_pixels(width, height);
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
        assert!(decode_photo(b"RIFF\0\0\0\0WEBPdamaged", LARGE).is_err());
        assert!(decode_photo(b"\0\0\0\x18ftypheicdamaged", LARGE).is_err());
        assert!(decode_photo(b"\x89PNG\r\n\x1A\ndamaged", LARGE).is_err());
    }

    fn png(pixels: &[u8], [width, height]: [u32; 2], color: image::ExtendedColorType) -> Vec<u8> {
        let mut png = Cursor::new(Vec::new());
        image::write_buffer_with_format(
            &mut png,
            pixels,
            width,
            height,
            color,
            image::ImageFormat::Png,
        )
        .unwrap();
        png.into_inner()
    }

    #[test]
    fn png_photos_are_decoded_and_reduced() {
        let pixels = red_blue_pixels(400, 300);
        let png = png(&pixels, [400, 300], image::ExtendedColorType::Rgb8);
        let photo = decode_photo(&png, [100, 100]).unwrap();
        assert_eq!(photo.image.resolution(), [100, 75]);
        assert_eq!(photo.full_size, [400, 300]);
        assert!(is_red(photo.image[(10, 40)]));
        assert!(!is_red(photo.image[(90, 40)]));
    }

    #[test]
    fn png_transparency_is_kept() {
        let pixels = [255, 0, 0, 0].repeat(16);
        let png = png(&pixels, [4, 4], image::ExtendedColorType::Rgba8);
        let photo = decode_photo(&png, [2, 2]).unwrap();
        assert_eq!(photo.image[(0, 0)], Color32::TRANSPARENT);
    }

    #[test]
    fn webp_photos_are_decoded_and_reduced() {
        let pixels = red_blue_pixels(400, 300);
        let webp = ::webp::Encoder::from_rgb(&pixels, 400, 300).encode(90.0);
        let photo = decode_photo(&webp, [100, 100]).unwrap();
        assert_eq!(photo.image.resolution(), [100, 75]);
        assert_eq!(photo.full_size, [400, 300]);
        assert!(is_red(photo.image[(10, 40)]));
        assert!(!is_red(photo.image[(90, 40)]));
    }

    #[test]
    fn heic_photos_are_turned_upright_only_once() {
        // Encoded by macOS from a 128x64 photo, red on the left, with orientation 6
        // stored both in the container and in the EXIF metadata.
        let heic = include_bytes!("../tests/fixtures/rotated.heic");
        assert_ne!(Orientation::of_photo(heic), Orientation::default());
        let photo = decode_photo(heic, LARGE).unwrap();
        assert_eq!(photo.full_size, [64, 128]);
        assert!(is_red(photo.image[(32, 10)]));
        assert!(!is_red(photo.image[(32, 118)]));
    }
}
