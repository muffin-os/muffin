use crate::named::named_enum;

named_enum! {
    #[derive(Default)]
    pub enum Scale {
        #[default]
        Percent100 = "1",
        Percent125 = "1.25",
        Percent150 = "1.5",
        Percent175 = "1.75",
        Percent200 = "2",
    }
}

impl Scale {
    #[must_use]
    pub const fn factor(self) -> f32 {
        match self {
            Self::Percent100 => 1.0,
            Self::Percent125 => 1.25,
            Self::Percent150 => 1.5,
            Self::Percent175 => 1.75,
            Self::Percent200 => 2.0,
        }
    }

    #[must_use]
    pub fn from_factor(factor: f32) -> Option<Self> {
        Self::ALL.into_iter().find(|step| step.factor() == factor)
    }

    /// One half of a display pixel rounds away from zero.
    #[must_use]
    pub fn to_display_pixels(self, design_pixels: impl Into<f32>) -> i32 {
        (design_pixels.into() * self.factor()).round() as i32
    }

    /// Returns 1 or more, also for a line with a width of 0.
    #[must_use]
    pub fn line_to_display_pixels(self, design_pixels: impl Into<f32>) -> i32 {
        self.to_display_pixels(design_pixels).max(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_each_step_when_length_scaled_then_full_display_pixels() {
        let rows = Scale::ALL.map(|scale| scale.to_display_pixels(28u16));
        let dashes = Scale::ALL.map(|scale| scale.to_display_pixels(2u16));

        assert_eq!(rows, [28, 35, 42, 49, 56]);
        assert_eq!(dashes, [2, 3, 3, 4, 4]);
    }

    #[test]
    fn given_position_left_of_the_origin_when_scaled_then_stays_negative() {
        assert_eq!(Scale::Percent150.to_display_pixels(-7.0_f32), -11);
    }

    #[test]
    fn given_thin_line_when_scaled_then_at_least_one_display_pixel() {
        assert_eq!(Scale::Percent100.line_to_display_pixels(0u16), 1);
        assert_eq!(Scale::Percent125.line_to_display_pixels(1u16), 1);
        assert_eq!(Scale::Percent150.line_to_display_pixels(1u16), 2);
    }

    #[test]
    fn given_factor_between_steps_when_looked_up_then_none() {
        assert_eq!(Scale::from_factor(1.75), Some(Scale::Percent175));
        assert_eq!(Scale::from_factor(1.1), None);
    }
}
