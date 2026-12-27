use crate::named::named_enum;
use crate::palette::PaletteColor::{self, Neutral as Gray, Pastel};
use crate::palette::{Hue, Neutral, Rgb, Step};
use crate::role::{Focus, Role};
use crate::scale::Scale;
use crate::tokens::{Dash, DesktopPattern, Length, TextMetrics, TextStyle, Times, Typeface};

named_enum! {
    /// A built-in theme. Each custom theme starts from one of them.
    #[derive(Default)]
    pub enum Base {
        #[default]
        Light = "light",
        Dark = "dark",
    }
}

impl Base {
    const fn color(self, role: Role, accent: Hue) -> PaletteColor {
        match self {
            Self::Light => light_color(role, accent),
            Self::Dark => dark_color(role, accent),
        }
    }
}

pub const DEFAULT_ACCENT: Hue = Hue::Peach;

#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    pub(crate) name: String,
    pub(crate) base: Base,
    pub(crate) colors: [PaletteColor; Role::ALL.len()],
    pub(crate) typefaces: [String; Typeface::ALL.len()],
    pub(crate) text_styles: [TextMetrics; TextStyle::ALL.len()],
    pub(crate) lengths: [u16; Length::ALL.len()],
    pub(crate) dash: Dash,
    pub(crate) scale: Scale,
    pub(crate) desktop_pattern: DesktopPattern,
    pub(crate) times: Times,
}

impl Default for Theme {
    fn default() -> Self {
        Self::built_in(Base::default())
    }
}

impl Theme {
    #[must_use]
    pub fn built_in(base: Base) -> Self {
        Self::new(base.name().to_owned(), base, DEFAULT_ACCENT)
    }

    pub(crate) fn new(name: String, base: Base, accent: Hue) -> Self {
        Self {
            name,
            base,
            colors: Role::ALL.map(|role| base.color(role, accent)),
            typefaces: Typeface::ALL.map(|typeface| typeface.default_family().to_owned()),
            text_styles: TextStyle::ALL.map(TextStyle::default_metrics),
            lengths: Length::ALL.map(Length::default_design_pixels),
            dash: Dash::default(),
            scale: Scale::default(),
            desktop_pattern: DesktopPattern::default(),
            times: Times::default(),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    #[must_use]
    pub const fn base(&self) -> Base {
        self.base
    }

    /// Without the focus, an accent role gives the color of its gray role in
    /// `docs/design/behaviors/focus.md`.
    #[must_use]
    pub const fn color(&self, role: Role, focus: Focus) -> Rgb {
        self.colors[role.for_focus(focus) as usize].rgb()
    }

    pub(crate) fn contrast_ratio(&self, foreground: Role, background: Role) -> f64 {
        self.color(foreground, Focus::Focused)
            .wcag_contrast_ratio(self.color(background, Focus::Focused))
    }

    #[must_use]
    pub fn font_family(&self, typeface: Typeface) -> &str {
        &self.typefaces[typeface as usize]
    }

    #[must_use]
    pub const fn text_metrics(&self, style: TextStyle) -> TextMetrics {
        self.text_styles[style as usize]
    }

    #[must_use]
    pub const fn length(&self, length: Length) -> u16 {
        self.lengths[length as usize]
    }

    #[must_use]
    pub const fn dash(&self) -> Dash {
        self.dash
    }

    #[must_use]
    pub const fn scale(&self) -> Scale {
        self.scale
    }

    #[must_use]
    pub const fn desktop_pattern(&self) -> DesktopPattern {
        self.desktop_pattern
    }

    #[must_use]
    pub const fn times(&self) -> Times {
        self.times
    }
}

const fn light_color(role: Role, accent: Hue) -> PaletteColor {
    match role {
        Role::Desktop | Role::Fill => Gray(Neutral::Slate200),
        Role::DesktopPattern | Role::FillHover | Role::Border => Gray(Neutral::Slate300),
        Role::Surface => Gray(Neutral::Slate50),
        Role::SurfaceRaised => Gray(Neutral::Slate100),
        Role::SurfaceSunken | Role::CursorOutline => Gray(Neutral::White),
        Role::FillPressed | Role::TextDisabled => Gray(Neutral::Slate400),
        Role::BorderStrong => Gray(Neutral::Slate500),
        Role::Text | Role::OnAccent | Role::CursorFill => Gray(Neutral::Slate900),
        Role::TextMuted => Gray(Neutral::Slate600),
        Role::Link | Role::InfoText => Pastel(Hue::Sky, Step::S700),
        Role::Selection => Pastel(accent, Step::S200),
        Role::Accent => Pastel(accent, Step::S300),
        Role::AccentHover => Pastel(accent, Step::S400),
        Role::AccentPressed => Pastel(accent, Step::S500),
        Role::AccentBorder => Pastel(accent, Step::S600),
        Role::DangerFill => Pastel(Hue::Rose, Step::S300),
        Role::DangerBorder => Pastel(Hue::Rose, Step::S600),
        Role::DangerText => Pastel(Hue::Rose, Step::S700),
        Role::WarningFill => Pastel(Hue::Butter, Step::S300),
        Role::WarningBorder => Pastel(Hue::Butter, Step::S600),
        Role::WarningText => Pastel(Hue::Butter, Step::S700),
        Role::SuccessFill => Pastel(Hue::Sage, Step::S300),
        Role::SuccessBorder => Pastel(Hue::Sage, Step::S600),
        Role::SuccessText => Pastel(Hue::Sage, Step::S700),
        Role::InfoFill => Pastel(Hue::Sky, Step::S300),
        Role::InfoBorder => Pastel(Hue::Sky, Step::S600),
    }
}

const fn dark_color(role: Role, accent: Hue) -> PaletteColor {
    match role {
        Role::Desktop | Role::SurfaceSunken => Gray(Neutral::Slate950),
        Role::DesktopPattern | Role::SurfaceRaised => Gray(Neutral::Slate800),
        Role::Surface | Role::OnAccent | Role::CursorFill => Gray(Neutral::Slate900),
        Role::Fill | Role::Border => Gray(Neutral::Slate700),
        Role::FillHover | Role::TextDisabled => Gray(Neutral::Slate600),
        Role::FillPressed => Gray(Neutral::Slate500),
        Role::BorderStrong | Role::TextMuted => Gray(Neutral::Slate400),
        Role::Text => Gray(Neutral::Slate100),
        Role::Link | Role::InfoFill | Role::InfoBorder | Role::InfoText => {
            Pastel(Hue::Sky, Step::S300)
        }
        Role::Selection => Pastel(accent, Step::S700),
        Role::Accent | Role::AccentBorder => Pastel(accent, Step::S300),
        Role::AccentHover => Pastel(accent, Step::S200),
        Role::AccentPressed => Pastel(accent, Step::S400),
        Role::DangerFill | Role::DangerBorder | Role::DangerText => Pastel(Hue::Rose, Step::S300),
        Role::WarningFill | Role::WarningBorder | Role::WarningText => {
            Pastel(Hue::Butter, Step::S300)
        }
        Role::SuccessFill | Role::SuccessBorder | Role::SuccessText => {
            Pastel(Hue::Sage, Step::S300)
        }
        Role::CursorOutline => Gray(Neutral::White),
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    // From `docs/design/theme/light.md`.
    const LIGHT: [(&str, u32); 34] = [
        ("desktop", 0xDBE0E6),
        ("desktop-pattern", 0xC4CBD4),
        ("surface", 0xF5F7F9),
        ("surface-raised", 0xEBEFF3),
        ("surface-sunken", 0xFFFFFF),
        ("fill", 0xDBE0E6),
        ("fill-hover", 0xC4CBD4),
        ("fill-pressed", 0x9BA6B1),
        ("border", 0xC4CBD4),
        ("border-strong", 0x606C78),
        ("text", 0x1B222A),
        ("text-muted", 0x4D5864),
        ("text-disabled", 0x9BA6B1),
        ("link", 0x005B88),
        ("selection", 0xFED9C1),
        ("accent", 0xFAC4A0),
        ("accent-hover", 0xEDA97C),
        ("accent-pressed", 0xDB8C54),
        ("on-accent", 0x1B222A),
        ("accent-border", 0xA95F23),
        ("danger-fill", 0xFEBDC6),
        ("danger-border", 0xAE5364),
        ("danger-text", 0x853948),
        ("warning-fill", 0xE1D196),
        ("warning-border", 0x8A7304),
        ("warning-text", 0x665400),
        ("success-fill", 0xADE0B6),
        ("success-border", 0x36884D),
        ("success-text", 0x1E6534),
        ("info-fill", 0xA4D8FE),
        ("info-border", 0x197CB3),
        ("info-text", 0x005B88),
        ("cursor-fill", 0x1B222A),
        ("cursor-outline", 0xFFFFFF),
    ];

    // From `docs/design/theme/dark.md`.
    const DARK: [(&str, u32); 34] = [
        ("desktop", 0x11171D),
        ("desktop-pattern", 0x2B343D),
        ("surface", 0x1B222A),
        ("surface-raised", 0x2B343D),
        ("surface-sunken", 0x11171D),
        ("fill", 0x3C4651),
        ("fill-hover", 0x4D5864),
        ("fill-pressed", 0x606C78),
        ("border", 0x3C4651),
        ("border-strong", 0x9BA6B1),
        ("text", 0xEBEFF3),
        ("text-muted", 0x9BA6B1),
        ("text-disabled", 0x4D5864),
        ("link", 0xA4D8FE),
        ("selection", 0x80430C),
        ("accent", 0xFAC4A0),
        ("accent-hover", 0xFED9C1),
        ("accent-pressed", 0xEDA97C),
        ("on-accent", 0x1B222A),
        ("accent-border", 0xFAC4A0),
        ("danger-fill", 0xFEBDC6),
        ("danger-border", 0xFEBDC6),
        ("danger-text", 0xFEBDC6),
        ("warning-fill", 0xE1D196),
        ("warning-border", 0xE1D196),
        ("warning-text", 0xE1D196),
        ("success-fill", 0xADE0B6),
        ("success-border", 0xADE0B6),
        ("success-text", 0xADE0B6),
        ("info-fill", 0xA4D8FE),
        ("info-border", 0xA4D8FE),
        ("info-text", 0xA4D8FE),
        ("cursor-fill", 0x1B222A),
        ("cursor-outline", 0xFFFFFF),
    ];

    // From `docs/design/theme/contrast.md`.
    #[expect(clippy::approx_constant, reason = "a ratio of 6.28 is not TAU")]
    const RATIOS: [(Role, Role, f64, f64); 49] = [
        (Role::Text, Role::Surface, 14.94, 13.88),
        (Role::Text, Role::SurfaceRaised, 13.88, 10.94),
        (Role::Text, Role::SurfaceSunken, 16.04, 15.61),
        (Role::Text, Role::Desktop, 12.08, 15.61),
        (Role::Text, Role::Fill, 12.08, 8.31),
        (Role::Text, Role::FillHover, 9.81, 6.28),
        (Role::Text, Role::FillPressed, 6.48, 4.64),
        (Role::TextMuted, Role::Surface, 6.75, 6.48),
        (Role::TextMuted, Role::SurfaceRaised, 6.28, 5.11),
        (Role::TextMuted, Role::SurfaceSunken, 7.25, 7.29),
        (Role::TextMuted, Role::Desktop, 5.46, 7.29),
        (Role::OnAccent, Role::Accent, 10.29, 10.29),
        (Role::OnAccent, Role::AccentHover, 8.07, 12.16),
        (Role::OnAccent, Role::AccentPressed, 6.03, 8.07),
        (Role::Text, Role::Selection, 12.16, 6.67),
        (Role::Link, Role::Surface, 6.86, 10.57),
        (Role::Link, Role::SurfaceRaised, 6.37, 8.33),
        (Role::DangerText, Role::Surface, 7.31, 10.17),
        (Role::DangerText, Role::SurfaceRaised, 6.79, 8.01),
        (Role::WarningText, Role::Surface, 6.90, 10.51),
        (Role::WarningText, Role::SurfaceRaised, 6.41, 8.28),
        (Role::SuccessText, Role::Surface, 6.59, 10.78),
        (Role::SuccessText, Role::SurfaceRaised, 6.13, 8.50),
        (Role::InfoText, Role::Surface, 6.86, 10.57),
        (Role::InfoText, Role::SurfaceRaised, 6.37, 8.33),
        (Role::OnAccent, Role::DangerFill, 10.17, 10.17),
        (Role::OnAccent, Role::WarningFill, 10.51, 10.51),
        (Role::OnAccent, Role::SuccessFill, 10.78, 10.78),
        (Role::OnAccent, Role::InfoFill, 10.57, 10.57),
        (Role::TextDisabled, Role::Surface, 2.31, 2.21),
        (Role::TextDisabled, Role::SurfaceRaised, 2.14, 1.74),
        (Role::BorderStrong, Role::Surface, 5.00, 6.48),
        (Role::BorderStrong, Role::SurfaceRaised, 4.64, 5.11),
        (Role::BorderStrong, Role::SurfaceSunken, 5.37, 7.29),
        (Role::BorderStrong, Role::Fill, 4.04, 3.88),
        (Role::BorderStrong, Role::FillHover, 3.28, 2.93),
        (Role::BorderStrong, Role::FillPressed, 2.17, 2.17),
        (Role::AccentBorder, Role::Surface, 4.50, 10.29),
        (Role::AccentBorder, Role::SurfaceRaised, 4.18, 8.11),
        (Role::AccentBorder, Role::Desktop, 3.64, 11.57),
        (Role::OnAccent, Role::Accent, 10.29, 10.29),
        (Role::OnAccent, Role::AccentPressed, 6.03, 8.07),
        (Role::DangerBorder, Role::Surface, 4.63, 10.17),
        (Role::DangerBorder, Role::SurfaceRaised, 4.31, 8.01),
        (Role::DangerText, Role::Fill, 5.91, 6.09),
        (Role::DangerText, Role::FillPressed, 3.17, 3.40),
        (Role::WarningBorder, Role::SurfaceRaised, 4.01, 8.28),
        (Role::SuccessBorder, Role::SurfaceRaised, 3.80, 8.50),
        (Role::InfoBorder, Role::SurfaceRaised, 3.97, 8.33),
    ];

    // `TYPEFACES`, `TEXT_STYLES`, and `LENGTHS` are from
    // `docs/design/theme/tokens.md`.
    const TYPEFACES: [(&str, &str); Typeface::ALL.len()] =
        [("font.ui", "Inter"), ("font.code", "JetBrains Mono")];

    const TEXT_STYLES: [(&str, u16, u16, u16); TextStyle::ALL.len()] = [
        ("text.caption", 12, 16, 400),
        ("text.body", 14, 20, 400),
        ("text.body-strong", 14, 20, 600),
        ("text.title", 16, 24, 600),
        ("text.heading", 20, 28, 600),
        ("text.display", 32, 40, 600),
        ("text.clock", 64, 72, 600),
        ("text.code", 13, 20, 400),
        ("text.input-large", 18, 24, 400),
    ];

    const LENGTHS: [(&str, u16); Length::ALL.len()] = [
        ("size.row", 28),
        ("size.row-large", 36),
        ("size.row-input", 44),
        ("size.status-line", 24),
        ("size.icon", 16),
        ("size.check", 16),
        ("size.scrollbar", 12),
        ("size.cursor", 20),
        ("size.launcher-width", 560),
        ("size.dialog-width", 360),
        ("size.notification-width", 356),
        ("size.notification-height", 80),
        ("size.panel-width", 320),
        ("size.tooltip", 24),
        ("size.key-cap", 20),
        ("size.progress", 4),
        ("size.sidebar-min", 168),
        ("size.sidebar-max", 240),
        ("space.2", 2),
        ("space.4", 4),
        ("space.8", 8),
        ("space.12", 12),
        ("space.16", 16),
        ("space.24", 24),
        ("space.32", 32),
        ("space.48", 48),
        ("gap.window", 4),
        ("line.width", 1),
        ("line.window", 2),
        ("line.focus", 2),
        ("line.focus-gap", 2),
        ("radius", 0),
    ];

    #[test]
    fn given_built_in_themes_when_colors_read_then_equal_to_the_design() {
        for (base, table) in [(Base::Light, LIGHT), (Base::Dark, DARK)] {
            let theme = Theme::built_in(base);
            for (role, expected) in table {
                let color = theme.color(Role::from_name(role).unwrap(), Focus::Focused);
                assert_eq!(
                    color,
                    Rgb::from_rrggbb(expected),
                    "{role} in {}",
                    base.name()
                );
            }
        }
    }

    #[test]
    fn given_built_in_themes_when_ratios_computed_then_equal_to_the_design() {
        let light = Theme::built_in(Base::Light);
        let dark = Theme::built_in(Base::Dark);
        for (foreground, background, light_ratio, dark_ratio) in RATIOS {
            for (theme, expected) in [(&light, light_ratio), (&dark, dark_ratio)] {
                let ratio = theme.contrast_ratio(foreground, background);
                assert!(
                    (ratio - expected).abs() <= 0.01,
                    "{foreground:?} on {background:?} in {}: {ratio}, not {expected}",
                    theme.name()
                );
            }
        }
    }

    #[test]
    fn given_built_in_themes_when_tokens_read_then_equal_to_the_design() {
        for theme in Base::ALL.map(Theme::built_in) {
            assert_eq!(
                Typeface::ALL.map(|typeface| (typeface.name(), theme.font_family(typeface))),
                TYPEFACES
            );
            assert_eq!(
                TextStyle::ALL.map(|style| {
                    let metrics = theme.text_metrics(style);
                    (
                        style.name(),
                        metrics.size,
                        metrics.line_height,
                        metrics.weight as u16,
                    )
                }),
                TEXT_STYLES
            );
            assert_eq!(
                Length::ALL.map(|length| (length.name(), theme.length(length))),
                LENGTHS
            );
            assert_eq!(theme.dash(), Dash { dash: 2, space: 2 });
            assert_eq!(theme.scale().factor(), 1.0);
            assert_eq!(
                theme.times(),
                Times {
                    fade: Duration::from_millis(80),
                    tooltip_delay: Duration::from_millis(300),
                    progress_delay: Duration::from_millis(150),
                    caret_blink_period: None,
                }
            );
            // From `docs/design/guidelines/customization.md`.
            assert_eq!(theme.desktop_pattern(), DesktopPattern::Dots);
        }
    }

    #[test]
    fn given_no_focus_when_colors_read_then_only_accent_roles_are_gray() {
        // From `docs/design/behaviors/focus.md`.
        let gray_roles = [
            (Role::Accent, "slate-200", "slate-700"),
            (Role::AccentHover, "slate-300", "slate-600"),
            (Role::AccentPressed, "slate-400", "slate-500"),
            (Role::AccentBorder, "slate-500", "slate-400"),
            (Role::OnAccent, "slate-900", "slate-100"),
        ];
        let light = Theme::built_in(Base::Light);
        let dark = Theme::built_in(Base::Dark);
        for (role, light_gray, dark_gray) in gray_roles {
            for (theme, gray) in [(&light, light_gray), (&dark, dark_gray)] {
                let expected = PaletteColor::from_name(gray).unwrap().rgb();
                assert_eq!(theme.color(role, Focus::Unfocused), expected, "{role:?}");
            }
        }
        for role in Role::ALL {
            if gray_roles.iter().all(|(accent, ..)| *accent != role) {
                assert_eq!(
                    light.color(role, Focus::Unfocused),
                    light.color(role, Focus::Focused),
                    "{role:?}"
                );
            }
        }
    }

    #[test]
    fn given_no_selection_when_theme_used_then_light() {
        assert_eq!(Theme::default(), Theme::built_in(Base::Light));
    }
}
