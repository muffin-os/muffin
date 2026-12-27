use std::ops::Mul;

use egui::emath::GuiRounding;
use egui::{Event, MouseWheelUnit, Pos2, RawInput, Rect, Vec2};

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

    #[must_use]
    pub const fn points_per_pixel(self) -> f32 {
        1.0 / self.0
    }

    #[must_use]
    pub const fn half_pixel(self) -> f32 {
        self.points_per_pixel() / 2.0
    }

    /// `length` also fits if it is longer than `available` by [`Self::half_pixel`]
    /// or less, because that difference is an error of the rounding.
    #[must_use]
    pub const fn fits(self, length: f32, available: f32) -> bool {
        length <= available + self.half_pixel()
    }

    /// Gives the center of the display pixel that has its top left corner at `position`, for
    /// example the position of an event. `Rect::contains` includes the right and the bottom edge of
    /// a rectangle. Thus it accepts the corner of the first pixel after the rectangle, but not the
    /// center of that pixel.
    #[must_use]
    pub fn pixel_center(self, position: Pos2) -> Pos2 {
        position + Vec2::splat(self.half_pixel())
    }

    pub(crate) fn convert_input_from_pixels_to_points(self, input: &mut RawInput) {
        if let Some(rect) = &mut input.screen_rect {
            *rect = self.pixels_to_points(*rect);
        }
        for event in &mut input.events {
            match event {
                Event::PointerMoved(pos)
                | Event::PointerButton { pos, .. }
                | Event::Touch { pos, .. }
                | Event::MiddleClickPaste { pos, .. } => *pos = self.pixels_to_points(*pos),
                Event::MouseWheel {
                    unit: MouseWheelUnit::Point,
                    delta,
                    ..
                } => *delta = self.pixels_to_points(*delta),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use egui::{Modifiers, PointerButton, pos2, vec2};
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

    #[test]
    fn given_input_in_display_pixels_when_converted_then_in_points() {
        let button = |pos| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        };
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(640.0, 400.0))),
            events: vec![
                Event::PointerMoved(pos2(20.0, 10.0)),
                button(pos2(640.0, 400.0)),
            ],
            ..RawInput::default()
        };

        with_setting(muffin_settings::Scale::Percent200)
            .convert_input_from_pixels_to_points(&mut input);

        assert_eq!(
            input.screen_rect,
            Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(320.0, 200.0)))
        );
        assert_eq!(
            input.events,
            [
                Event::PointerMoved(pos2(10.0, 5.0)),
                button(pos2(320.0, 200.0)),
            ]
        );
    }
}
