//! Finds photos of the same scene taken one after the other.

use std::collections::HashMap;

use eframe::egui::ColorImage;

use crate::info::Taken;

/// Most photos compared at once: more would be too small to judge.
pub const MAX_SERIES: usize = 4;

/// Cells per side when summing up a photo.
const CELLS: usize = 9;
/// Pixels read per side of a cell: enough to ignore noise, without reading them all.
const SAMPLES: usize = 12;
/// Differences allowed out of 128, when unrelated photos have about 64.
const MAX_DISTANCE: u32 = 30;
/// Differences allowed when the camera says that photos were taken in a row: people
/// and the camera itself move between two of them.
const MAX_DISTANCE_IN_A_ROW: u32 = 44;
const IN_A_ROW_SECONDS: u32 = 10;

/// Summary of what a photo looks like, that small changes barely affect.
///
/// Each bit tells whether a cell is brighter than its neighbor, on the right for the
/// first half and below for the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Look {
    gradients: u128,
    is_portrait: bool,
    taken: Option<Taken>,
}

impl Look {
    /// Sums up a photo, at any resolution, and when it was taken.
    #[must_use]
    pub fn of(image: &ColorImage, taken: Option<Taken>) -> Self {
        let cells: [[u32; CELLS]; CELLS] =
            std::array::from_fn(|y| std::array::from_fn(|x| brightness(image, x, y)));
        let mut gradients = 0;
        for (y, x) in (0..CELLS - 1).flat_map(|y| (0..CELLS - 1).map(move |x| (y, x))) {
            gradients = gradients << 1 | u128::from(cells[y][x] > cells[y][x + 1]);
            gradients = gradients << 1 | u128::from(cells[y][x] > cells[y + 1][x]);
        }
        let [width, height] = image.resolution();
        Self {
            gradients,
            is_portrait: height > width,
            taken,
        }
    }

    /// Tells whether two photos seem to show the same scene.
    #[must_use]
    pub fn is_similar(self, other: Self) -> bool {
        let is_in_a_row = match (self.taken, other.taken) {
            (Some(taken), Some(other)) => taken.is_within(IN_A_ROW_SECONDS, other),
            _ => false,
        };
        let max_distance = if is_in_a_row {
            MAX_DISTANCE_IN_A_ROW
        } else {
            MAX_DISTANCE
        };
        self.is_portrait == other.is_portrait && self.distance(other) <= max_distance
    }

    fn distance(self, other: Self) -> u32 {
        (self.gradients ^ other.gradients).count_ones()
    }
}

/// Adds up the brightness of points spread over a cell.
fn brightness(image: &ColorImage, x: usize, y: usize) -> u32 {
    let [width, height] = image.resolution();
    let point = |cell: usize, sample: usize, side: usize| {
        (cell * SAMPLES + sample) * side / (CELLS * SAMPLES)
    };
    (0..SAMPLES)
        .flat_map(|row| (0..SAMPLES).map(move |column| (row, column)))
        .map(|(row, column)| {
            let pixel = image[(point(x, column, width), point(y, row, height))];
            2 * u32::from(pixel.r()) + 5 * u32::from(pixel.g()) + u32::from(pixel.b())
        })
        .sum()
}

/// Photos that look like the current one, as far as is known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Series {
    /// The similar photos in display order, including the current one.
    pub members: Vec<usize>,
    /// Photos to look at before knowing whether the series goes on.
    pub unknown: Vec<usize>,
}

impl Series {
    /// Gathers the photos around `position` that look like it, or like their neighbor in
    /// the series: a subject that moves changes little by little.
    ///
    /// `looks` has the photos seen so far, with `None` for the unreadable ones. Photos
    /// for which `is_skipped` is true are ignored, without ending the series.
    #[must_use]
    pub fn around(
        position: usize,
        len: usize,
        looks: &HashMap<usize, Option<Look>>,
        is_skipped: impl Fn(usize) -> bool,
    ) -> Self {
        let mut series = Self {
            members: vec![position],
            unknown: Vec::new(),
        };
        let current = match looks.get(&position) {
            Some(Some(look)) => *look,
            Some(None) => return series,
            None => {
                series.unknown.push(position);
                return series;
            }
        };
        let before: &mut dyn Iterator<Item = usize> = &mut (0..position).rev();
        let after: &mut dyn Iterator<Item = usize> = &mut (position + 1..len);
        for side in [before, after] {
            let mut neighbor = current;
            for index in side.filter(|&index| !is_skipped(index)) {
                if series.members.len() == MAX_SERIES {
                    break;
                }
                match looks.get(&index) {
                    Some(Some(look)) if look.is_similar(current) || look.is_similar(neighbor) => {
                        series.members.push(index);
                        neighbor = *look;
                    }
                    Some(_) => break,
                    None => {
                        series.unknown.push(index);
                        break;
                    }
                }
            }
        }
        series.members.sort_unstable();
        series
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::Color32;

    use super::*;

    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_precision_loss,
        clippy::cast_sign_loss,
        reason = "the test photos are small, and their colors between 0 and 240"
    )]
    /// Draws soft shapes that depend on `scene`, moved by `shift` and lit by `light`.
    fn photo(size: [usize; 2], scene: f32, shift: f32, light: f32) -> ColorImage {
        let [width, height] = size.map(|side| side as f32);
        let pixels = (0..size[0] * size[1])
            .map(|index| {
                let x = (index % size[0]) as f32 / width + shift;
                let y = (index / size[0]) as f32 / height;
                let wave = (x * 5.0 * scene).sin() + (y * 7.0 + x * scene).cos();
                Color32::from_gray(((wave + 2.0) * 60.0 * light) as u8)
            })
            .collect();
        ColorImage::new(size, pixels)
    }

    fn look(scene: f32) -> Look {
        Look::of(&photo([90, 60], scene, 0.0, 1.0), None)
    }

    #[test]
    fn small_changes_keep_the_same_look() {
        let reference = Look::of(&photo([900, 600], 1.7, 0.0, 1.0), None);
        for other in [
            photo([300, 200], 1.7, 0.0, 1.0),
            photo([900, 600], 1.7, 0.02, 1.0),
            photo([900, 600], 1.7, 0.0, 0.7),
        ] {
            assert!(reference.is_similar(Look::of(&other, None)));
        }
    }

    #[test]
    fn other_scenes_and_orientations_look_different() {
        let reference = Look::of(&photo([900, 600], 1.7, 0.0, 1.0), None);
        assert!(!reference.is_similar(Look::of(&photo([900, 600], 4.0, 0.0, 1.0), None)));
        assert!(!reference.is_similar(Look::of(&photo([600, 900], 1.7, 0.0, 1.0), None)));
    }

    #[test]
    fn photos_taken_in_a_row_may_differ_more() {
        let at = |second| {
            let (year, month, day, hour, minute) = (2026, 8, 12, 14, 3);
            Some(Taken {
                year,
                month,
                day,
                hour,
                minute,
                second,
            })
        };
        let look = |gradients, taken| Look {
            gradients,
            is_portrait: false,
            taken,
        };
        let (first, moved) = (look(0, at(10)), (1 << 40) - 1);
        assert!(first.is_similar(look(moved, at(14))));
        assert!(!first.is_similar(look(moved, at(50))));
        assert!(!first.is_similar(look(moved, None)));
        assert!(!first.is_similar(look(u128::MAX >> 64, at(14))));
    }

    #[test]
    fn tiny_photos_have_a_look() {
        let _ = Look::of(&photo([1, 1], 1.0, 0.0, 1.0), None);
    }

    #[test]
    fn a_series_stops_at_the_first_different_photo() {
        let looks = [1.7, 4.0, 1.7, 1.7, 1.7, 4.0, 1.7].map(|scene| Some(look(scene)));
        let looks = looks.into_iter().enumerate().collect();
        let series = Series::around(3, 7, &looks, |_| false);
        assert_eq!(series.members, [2, 3, 4]);
        assert_eq!(series.unknown, []);
        // Ignoring the photo in between joins both sides.
        let series = Series::around(3, 7, &looks, |index| index == 5);
        assert_eq!(series.members, [2, 3, 4, 6]);
    }

    #[test]
    fn a_series_follows_a_subject_that_moves() {
        let looks = [0, 20, 40, 60].map(|changes| Look {
            gradients: (1 << changes) - 1,
            is_portrait: false,
            taken: None,
        });
        assert!(!looks[0].is_similar(looks[2]));
        let looks = looks.map(Some).into_iter().enumerate().collect();
        for position in 0..4 {
            let series = Series::around(position, 4, &looks, |_| false);
            assert_eq!(series.members, [0, 1, 2, 3]);
        }
    }

    #[test]
    fn unknown_photos_are_asked_for_and_unreadable_ones_end_the_series() {
        let looks = HashMap::from([(1, None), (2, Some(look(1.7))), (3, Some(look(1.7)))]);
        let series = Series::around(2, 9, &looks, |_| false);
        assert_eq!(series.members, [2, 3]);
        assert_eq!(series.unknown, [4]);
        assert_eq!(Series::around(1, 9, &looks, |_| false).members, [1]);
        assert_eq!(Series::around(5, 9, &looks, |_| false).unknown, [5]);
    }

    #[test]
    fn long_series_are_cut() {
        let looks = (0..9).map(|index| (index, Some(look(1.7)))).collect();
        let series = Series::around(0, 9, &looks, |_| false);
        assert_eq!(series.members, [0, 1, 2, 3]);
        assert_eq!(series.unknown, []);
    }
}
