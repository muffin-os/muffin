use crate::palette::Rgb;

impl Rgb {
    pub(crate) fn wcag_contrast_ratio(self, other: Self) -> f64 {
        let luminance = self.relative_luminance();
        let other_luminance = other.relative_luminance();
        (luminance.max(other_luminance) + 0.05) / (luminance.min(other_luminance) + 0.05)
    }

    fn relative_luminance(self) -> f64 {
        0.2126 * srgb_to_linear(self.red)
            + 0.7152 * srgb_to_linear(self.green)
            + 0.0722 * srgb_to_linear(self.blue)
    }
}

fn srgb_to_linear(channel: u8) -> f64 {
    let encoded = f64::from(channel) / 255.0;
    // This limit is from sRGB. WCAG 2 has the limit 0.03928, which gives the same
    // result for each 8-bit value.
    if encoded <= 0.04045 {
        encoded / 12.92
    } else {
        ((encoded + 0.055) / 1.055).powf(2.4)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BLACK: Rgb = Rgb {
        red: 0,
        green: 0,
        blue: 0,
    };
    const WHITE: Rgb = Rgb {
        red: 255,
        green: 255,
        blue: 255,
    };

    #[test]
    fn given_black_and_white_when_compared_then_21_in_each_order() {
        assert!((BLACK.wcag_contrast_ratio(WHITE) - 21.0).abs() < 1e-9);
        assert!((WHITE.wcag_contrast_ratio(BLACK) - 21.0).abs() < 1e-9);
    }
}
