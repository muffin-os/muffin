use crate::named::named_enum;

/// The color space is sRGB.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rgb {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
}

impl Rgb {
    pub(crate) const fn from_rrggbb(rrggbb: u32) -> Self {
        let [_, red, green, blue] = rrggbb.to_be_bytes();
        Self { red, green, blue }
    }

    #[must_use]
    pub const fn to_opaque_argb(self) -> u32 {
        u32::from_be_bytes([u8::MAX, self.red, self.green, self.blue])
    }
}

named_enum! {
    pub enum Neutral {
        White = "white",
        Slate50 = "slate-50",
        Slate100 = "slate-100",
        Slate200 = "slate-200",
        Slate300 = "slate-300",
        Slate400 = "slate-400",
        Slate500 = "slate-500",
        Slate600 = "slate-600",
        Slate700 = "slate-700",
        Slate800 = "slate-800",
        Slate900 = "slate-900",
        Slate950 = "slate-950",
    }
}

named_enum! {
    pub enum Hue {
        Peach = "peach",
        Rose = "rose",
        Butter = "butter",
        Sage = "sage",
        Sky = "sky",
        Lavender = "lavender",
    }
}

named_enum! {
    pub enum Step {
        S100 = "100",
        S200 = "200",
        S300 = "300",
        S400 = "400",
        S500 = "500",
        S600 = "600",
        S700 = "700",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteColor {
    Neutral(Neutral),
    Pastel(Hue, Step),
}

impl PaletteColor {
    #[must_use]
    pub fn from_name(name: &str) -> Option<Self> {
        if let Some(neutral) = Neutral::from_name(name) {
            return Some(Self::Neutral(neutral));
        }
        let (hue, step) = name.split_once('-')?;
        Some(Self::Pastel(Hue::from_name(hue)?, Step::from_name(step)?))
    }

    #[must_use]
    pub const fn rgb(self) -> Rgb {
        Rgb::from_rrggbb(match self {
            Self::Neutral(neutral) => match neutral {
                Neutral::White => 0xFFFFFF,
                Neutral::Slate50 => 0xF5F7F9,
                Neutral::Slate100 => 0xEBEFF3,
                Neutral::Slate200 => 0xDBE0E6,
                Neutral::Slate300 => 0xC4CBD4,
                Neutral::Slate400 => 0x9BA6B1,
                Neutral::Slate500 => 0x606C78,
                Neutral::Slate600 => 0x4D5864,
                Neutral::Slate700 => 0x3C4651,
                Neutral::Slate800 => 0x2B343D,
                Neutral::Slate900 => 0x1B222A,
                Neutral::Slate950 => 0x11171D,
            },
            Self::Pastel(hue, step) => hue.rrggbb_by_step()[step as usize],
        })
    }
}

impl Hue {
    const fn rrggbb_by_step(self) -> [u32; Step::ALL.len()] {
        match self {
            Self::Peach => [
                0xFFECE0, 0xFED9C1, 0xFAC4A0, 0xEDA97C, 0xDB8C54, 0xA95F23, 0x80430C,
            ],
            Self::Rose => [
                0xFEEAED, 0xFED5DA, 0xFEBDC6, 0xF3A0AC, 0xE18090, 0xAE5364, 0x853948,
            ],
            Self::Butter => [
                0xF6F0DC, 0xECE2BB, 0xE1D196, 0xCEBA6D, 0xB9A03E, 0x8A7304, 0x665400,
            ],
            Self::Sage => [
                0xE4F6E6, 0xCAECCF, 0xADE0B6, 0x8BCD99, 0x66B679, 0x36884D, 0x1E6534,
            ],
            Self::Sky => [
                0xE2F3FF, 0xC5E6FF, 0xA4D8FE, 0x7DC3F4, 0x52ABE5, 0x197CB3, 0x005B88,
            ],
            Self::Lavender => [
                0xF1EEFE, 0xE3DCFF, 0xD4C8FE, 0xBFAEF4, 0xA792E4, 0x7A64B3, 0x5A4789,
            ],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_opaque_argb_pixel_has_the_channels_after_a_full_alpha() {
        let color = Rgb {
            red: 0x12,
            green: 0x34,
            blue: 0x56,
        };
        assert_eq!(color.to_opaque_argb(), 0xFF12_3456);
    }

    // From `docs/design/palette.md`.
    const PALETTE: [(&str, u32); 54] = [
        ("white", 0xFFFFFF),
        ("slate-50", 0xF5F7F9),
        ("slate-100", 0xEBEFF3),
        ("slate-200", 0xDBE0E6),
        ("slate-300", 0xC4CBD4),
        ("slate-400", 0x9BA6B1),
        ("slate-500", 0x606C78),
        ("slate-600", 0x4D5864),
        ("slate-700", 0x3C4651),
        ("slate-800", 0x2B343D),
        ("slate-900", 0x1B222A),
        ("slate-950", 0x11171D),
        ("peach-100", 0xFFECE0),
        ("peach-200", 0xFED9C1),
        ("peach-300", 0xFAC4A0),
        ("peach-400", 0xEDA97C),
        ("peach-500", 0xDB8C54),
        ("peach-600", 0xA95F23),
        ("peach-700", 0x80430C),
        ("rose-100", 0xFEEAED),
        ("rose-200", 0xFED5DA),
        ("rose-300", 0xFEBDC6),
        ("rose-400", 0xF3A0AC),
        ("rose-500", 0xE18090),
        ("rose-600", 0xAE5364),
        ("rose-700", 0x853948),
        ("butter-100", 0xF6F0DC),
        ("butter-200", 0xECE2BB),
        ("butter-300", 0xE1D196),
        ("butter-400", 0xCEBA6D),
        ("butter-500", 0xB9A03E),
        ("butter-600", 0x8A7304),
        ("butter-700", 0x665400),
        ("sage-100", 0xE4F6E6),
        ("sage-200", 0xCAECCF),
        ("sage-300", 0xADE0B6),
        ("sage-400", 0x8BCD99),
        ("sage-500", 0x66B679),
        ("sage-600", 0x36884D),
        ("sage-700", 0x1E6534),
        ("sky-100", 0xE2F3FF),
        ("sky-200", 0xC5E6FF),
        ("sky-300", 0xA4D8FE),
        ("sky-400", 0x7DC3F4),
        ("sky-500", 0x52ABE5),
        ("sky-600", 0x197CB3),
        ("sky-700", 0x005B88),
        ("lavender-100", 0xF1EEFE),
        ("lavender-200", 0xE3DCFF),
        ("lavender-300", 0xD4C8FE),
        ("lavender-400", 0xBFAEF4),
        ("lavender-500", 0xA792E4),
        ("lavender-600", 0x7A64B3),
        ("lavender-700", 0x5A4789),
    ];

    #[test]
    fn given_each_palette_name_when_looked_up_then_has_the_hex_value_of_the_design() {
        for (name, rrggbb) in PALETTE {
            let color = PaletteColor::from_name(name).unwrap_or_else(|| panic!("no color {name}"));

            assert_eq!(color.rgb(), Rgb::from_rrggbb(rrggbb), "{name}");
        }
    }

    #[test]
    fn given_names_outside_the_palette_when_looked_up_then_none() {
        for name in [
            "",
            "slate",
            "slate-150",
            "peach",
            "peach-800",
            "mint-300",
            "#FFFFFF",
        ] {
            assert_eq!(PaletteColor::from_name(name), None, "{name}");
        }
    }
}
