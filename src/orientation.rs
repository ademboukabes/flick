//! Reads the EXIF orientation of a photo and applies it to pixels.

use std::io::Cursor;

use exif::{In, Reader, Tag};

/// Transformation that makes a stored photo upright.
///
/// Every EXIF orientation is a transposition followed by mirrors.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Orientation {
    transpose: bool,
    mirror_x: bool,
    mirror_y: bool,
}

impl Orientation {
    /// Reads the orientation of an encoded photo, upright when absent or invalid.
    #[must_use]
    pub fn of_photo(encoded: &[u8]) -> Self {
        Reader::new()
            .read_from_container(&mut Cursor::new(encoded))
            .ok()
            .and_then(|exif| {
                exif.get_field(Tag::Orientation, In::PRIMARY)?
                    .value
                    .get_uint(0)
            })
            .map_or_else(Self::default, Self::from_exif)
    }

    fn from_exif(value: u32) -> Self {
        let (transpose, mirror_x, mirror_y) = match value {
            2 => (false, true, false),
            3 => (false, true, true),
            4 => (false, false, true),
            5 => (true, false, false),
            6 => (true, true, false),
            7 => (true, true, true),
            8 => (true, false, true),
            _ => (false, false, false),
        };
        Self {
            transpose,
            mirror_x,
            mirror_y,
        }
    }

    /// Returns the size of a photo once upright. The operation is its own inverse.
    #[must_use]
    pub fn apply_to_size(self, [width, height]: [usize; 2]) -> [usize; 2] {
        if self.transpose {
            [height, width]
        } else {
            [width, height]
        }
    }

    /// Returns the pixels of a photo once upright.
    ///
    /// `size` is the stored size, and `pixels` must hold exactly that many pixels.
    #[must_use]
    pub fn apply_to_pixels<P: Copy>(self, size: [usize; 2], pixels: Vec<P>) -> Vec<P> {
        if self == Self::default() {
            return pixels;
        }
        let [stored_width, _] = size;
        let [width, height] = self.apply_to_size(size);
        let mut upright = Vec::with_capacity(pixels.len());
        for y in 0..height {
            let y = if self.mirror_y { height - 1 - y } else { y };
            upright.extend((0..width).map(|x| {
                let x = if self.mirror_x { width - 1 - x } else { x };
                let (column, row) = if self.transpose { (y, x) } else { (x, y) };
                pixels[row * stored_width + column]
            }));
        }
        upright
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each entry is how a camera stores the upright photo `abc / def`.
    const STORED: [(u32, [usize; 2], &str); 8] = [
        (1, [3, 2], "abcdef"),
        (2, [3, 2], "cbafed"),
        (3, [3, 2], "fedcba"),
        (4, [3, 2], "defabc"),
        (5, [2, 3], "adbecf"),
        (6, [2, 3], "cfbead"),
        (7, [2, 3], "fcebda"),
        (8, [2, 3], "daebfc"),
    ];

    #[test]
    fn all_eight_orientations_become_upright() {
        for (value, size, pixels) in STORED {
            let orientation = Orientation::from_exif(value);
            let upright = orientation.apply_to_pixels(size, pixels.chars().collect());
            assert_eq!(orientation.apply_to_size(size), [3, 2], "value {value}");
            assert_eq!(
                upright.iter().collect::<String>(),
                "abcdef",
                "value {value}"
            );
        }
    }

    #[test]
    fn unknown_values_and_missing_metadata_mean_upright() {
        assert_eq!(Orientation::from_exif(42), Orientation::default());
        assert_eq!(
            Orientation::of_photo(b"not a photo"),
            Orientation::default()
        );
    }
}
