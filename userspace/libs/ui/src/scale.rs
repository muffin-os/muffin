use std::ops::Mul;

use egui::emath::GuiRounding;

/// The number of display pixels for each egui point. One egui point is one pixel of the design, so
/// a larger scale makes all things larger: text, icons, controls, lines, and gaps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlobalScale(f32);

impl GlobalScale {
    #[must_use]
    pub const fn new(setting: muffin_settings::Scale, token: muffin_theme::Scale) -> Self {
        Self(setting.factor() * token.factor())
    }

    #[must_use]
    pub const fn factor(self) -> f32 {
        self.0
    }

    /// The result is the nearest full number of display pixels, in egui points.
    #[must_use]
    pub fn round(self, points: impl Into<f32>) -> f32 {
        points.into().round_to_pixels(self.0)
    }

    /// The result is one display pixel or more, so that each line is visible.
    #[must_use]
    pub fn round_line(self, points: impl Into<f32>) -> f32 {
        self.round(points).max(self.points_per_pixel())
    }

    #[must_use]
    pub fn round_up(self, points: impl Into<f32>) -> f32 {
        (points.into() * self.0).ceil() / self.0
    }

    pub(crate) fn pixels_to_points<T: Mul<f32, Output = T>>(self, pixels: T) -> T {
        pixels * self.points_per_pixel()
    }

    #[must_use]
    pub fn round_rect(self, rect: Rect) -> Rect {
        rect.round_to_pixels(self.0)
    }
}

#[cfg(test)]
mod tests {
    use muffin_settings::Choice;

    use super::*;

    fn with_setting(setting: muffin_settings::Scale) -> GlobalScale {
        GlobalScale::new(setting, muffin_theme::Scale::default())
    }

    #[test]
    fn given_setting_and_token_when_combined_then_both_multiply() {
        let scale = GlobalScale::new(
            muffin_settings::Scale::Percent150,
            muffin_theme::Scale::Percent200,
        );

        assert_eq!(scale.factor(), 3.0);
    }

    #[test]
    fn given_each_step_when_length_rounded_then_full_display_pixels() {
        for (setting, token) in muffin_settings::Scale::ALL
            .iter()
            .zip(muffin_theme::Scale::ALL)
        {
            let scale = with_setting(*setting);
            for length in [2u16, 4, 8, 12, 16, 24, 28, 36, 44, 48] {
                let pixels = scale.round(length) * scale.factor();

                assert!(
                    (pixels - token.to_display_pixels(length) as f32).abs() < 1e-3,
                    "{length} at {setting:?}: {pixels}"
                );
            }
        }
    }

    #[test]
    fn given_thin_line_when_rounded_then_one_display_pixel_or_more() {
        let scale = with_setting(muffin_settings::Scale::Percent125);

        assert_eq!(scale.round_line(0u16), 0.8);
        assert_eq!(scale.round_line(1u16), 0.8);
        assert_eq!(scale.round_line(2u16), scale.round(2u16));
    }
}
