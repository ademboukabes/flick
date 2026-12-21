//! Which part of a photo is visible, and how large.

use eframe::egui::{Vec2, vec2};

const MIN_SCALE: f32 = 0.1;
const MAX_SCALE: f32 = 8.0;

/// Placement of a photo in the window. Sizes on screen are in physical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Zoom {
    /// Screen pixels per photo pixel.
    pub(super) scale: f32,
    /// Point of the photo in the middle of the screen, in photo pixels.
    pub(super) center: Vec2,
}

impl Zoom {
    /// Shows the whole photo as large as possible, up to its actual size.
    pub(super) fn fit(photo: Vec2, screen: Vec2) -> Self {
        Self {
            scale: (screen / photo).min_elem().min(1.0),
            center: photo / 2.0,
        }
    }

    /// Shows the middle of the photo with one photo pixel per screen pixel.
    pub(super) fn actual_size(photo: Vec2) -> Self {
        Self {
            scale: 1.0,
            center: photo / 2.0,
        }
    }

    /// Multiplies the scale, keeping still the point at `anchor` from the middle.
    pub(super) fn zoomed(self, factor: f32, anchor: Vec2, photo: Vec2, screen: Vec2) -> Self {
        // A huge photo may need less than the minimum to fit.
        let min_scale = Self::fit(photo, screen).scale.min(MIN_SCALE);
        let scale = (self.scale * factor).clamp(min_scale, MAX_SCALE);
        let center = self.center + anchor / self.scale - anchor / scale;
        Self { scale, center }.without_empty_borders(photo, screen)
    }

    /// Moves the photo by `offset` on screen.
    pub(super) fn moved(self, offset: Vec2, photo: Vec2, screen: Vec2) -> Self {
        Self {
            center: self.center - offset / self.scale,
            ..self
        }
        .without_empty_borders(photo, screen)
    }

    fn without_empty_borders(self, photo: Vec2, screen: Vec2) -> Self {
        let visible = screen / self.scale;
        let limit = |center: f32, photo: f32, visible: f32| {
            if photo <= visible {
                photo / 2.0
            } else {
                center.clamp(visible / 2.0, photo - visible / 2.0)
            }
        };
        Self {
            center: vec2(
                limit(self.center.x, photo.x, visible.x),
                limit(self.center.y, photo.y, visible.y),
            ),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PHOTO: Vec2 = vec2(4000.0, 3000.0);
    const SCREEN: Vec2 = vec2(1000.0, 1000.0);

    #[test]
    fn fitting_reduces_large_photos_but_never_enlarges() {
        assert_eq!(Zoom::fit(PHOTO, SCREEN).scale, 0.25);
        assert_eq!(Zoom::fit(vec2(100.0, 50.0), SCREEN).scale, 1.0);
    }

    #[test]
    fn the_point_under_the_pointer_stays_still() {
        let anchor = vec2(200.0, -100.0);
        let before = Zoom::actual_size(PHOTO);
        let after = before.zoomed(2.0, anchor, PHOTO, SCREEN);
        assert_eq!(after.scale, 2.0);
        assert_eq!(
            before.center + anchor / before.scale,
            after.center + anchor / after.scale
        );
    }

    #[test]
    fn the_scale_stays_between_its_limits() {
        let zoom = Zoom::actual_size(PHOTO);
        let scale = |factor, photo| zoom.zoomed(factor, Vec2::ZERO, photo, SCREEN).scale;
        assert_eq!(scale(1000.0, PHOTO), MAX_SCALE);
        assert_eq!(scale(0.001, PHOTO), MIN_SCALE);
        assert_eq!(scale(0.001, PHOTO * 10.0), 0.025);
    }

    #[test]
    fn moving_stops_at_the_edges() {
        let zoom = Zoom::actual_size(PHOTO);
        let moved = zoom.moved(vec2(9999.0, -9999.0), PHOTO, SCREEN);
        assert_eq!(moved.center, vec2(500.0, 2500.0));
    }

    #[test]
    fn a_photo_smaller_than_the_screen_stays_centered() {
        let photo = vec2(400.0, 3000.0);
        let moved = Zoom::actual_size(photo).moved(vec2(50.0, 50.0), photo, SCREEN);
        assert_eq!(moved.center, vec2(200.0, 1450.0));
    }
}
