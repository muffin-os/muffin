use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use rust_yaml::Value;
use serde::Deserialize;

use crate::palette::{Hue, PaletteColor};
use crate::role::Role;
use crate::rules::Violation;
use crate::scale::Scale;
use crate::theme::{Base, DEFAULT_ACCENT, Theme};
use crate::tokens::{
    BlinkPeriod, Dash, DesktopPattern, Length, TextMetrics, TextStyle, Times, Typeface, Weight,
};

#[derive(Debug, Clone, PartialEq)]
pub enum ThemeError {
    /// The reason can have more than one line. It does not end with a line
    /// break.
    Malformed(String),
    Refused(RefusedTheme),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RefusedTheme(Box<Theme>);

impl RefusedTheme {
    #[must_use]
    pub fn name(&self) -> &str {
        self.0.name()
    }

    #[must_use]
    pub fn base(&self) -> Base {
        self.0.base()
    }

    #[must_use]
    pub fn violations(&self) -> Vec<Violation> {
        self.0.violations()
    }
}

/// A refused theme has one line for each violation. The text does not end with a
/// line break.
impl fmt::Display for ThemeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(reason) => f.write_str(reason),
            Self::Refused(refused) => {
                for (index, violation) in refused.violations().iter().enumerate() {
                    if index > 0 {
                        f.write_str("\n")?;
                    }
                    violation.fmt(f)?;
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for ThemeError {}

#[derive(Deserialize)]
struct ThemeFile {
    name: String,
    base: String,
    accent: Option<String>,
    // The YAML text `tokens:` without tokens is a null value, which serde does
    // not accept for a map.
    tokens: Option<BTreeMap<String, Value>>,
}

impl ThemeFile {
    fn into_theme(self) -> Result<Theme, String> {
        let base = Base::from_name(&self.base).ok_or_else(|| {
            let permitted = quoted_alternatives(Base::ALL.map(Base::name));
            format!("base: `{}` is not {permitted}", self.base)
        })?;
        let accent = match self.accent {
            Some(accent) => Hue::from_name(&accent)
                .ok_or_else(|| format!("accent: `{accent}` is not a hue of the palette"))?,
            None => DEFAULT_ACCENT,
        };
        let mut theme = Theme::new(self.name, base, accent);
        for (token, value) in self.tokens.iter().flatten() {
            if *value != Value::Null {
                theme
                    .set_token(token, value)
                    .map_err(|e| format!("{token}: {e}"))?;
            }
        }
        Ok(theme)
    }
}

impl Theme {
    /// The keys `base` and `accent` give a value to each token, and a value in
    /// `tokens` replaces it. A token with an unknown name has no effect.
    ///
    /// # Errors
    ///
    /// Returns [`ThemeError::Malformed`] if the text is not YAML, if the key
    /// `name` or `base` is absent, or if a value has a wrong form or an unknown
    /// name. Returns [`ThemeError::Refused`] for a theme that does not obey the
    /// rules in `docs/design/theme/custom-themes.md`.
    pub fn from_yaml(yaml: &str) -> Result<Self, ThemeError> {
        let theme = rust_yaml::from_str::<ThemeFile>(yaml)
            .map_err(|e| e.to_string().trim_end().to_owned())
            .and_then(ThemeFile::into_theme)
            .map_err(ThemeError::Malformed)?;
        if theme.violations().is_empty() {
            Ok(theme)
        } else {
            Err(ThemeError::Refused(RefusedTheme(Box::new(theme))))
        }
    }

    fn set_token(&mut self, token: &str, value: &Value) -> Result<(), String> {
        if let Some(role) = token.strip_prefix("color.").and_then(Role::from_name) {
            self.colors[role as usize] = parse_palette_color(value)?;
        } else if let Some(typeface) = Typeface::from_name(token) {
            parse_text(value)?.clone_into(&mut self.typefaces[typeface as usize]);
        } else if let Some(style) = TextStyle::from_name(token) {
            self.text_styles[style as usize] = parse_text_metrics(value)?;
        } else if let Some(length) = Length::from_name(token) {
            self.lengths[length as usize] = parse_design_pixels(value)?;
        } else {
            match token {
                Dash::TOKEN => {
                    self.dash = Dash {
                        dash: parse_design_pixels(field(value, "dash")?)?,
                        space: parse_design_pixels(field(value, "space")?)?,
                    }
                }
                "scale" => self.scale = parse_scale(value)?,
                "desktop.pattern" => self.desktop_pattern = parse_desktop_pattern(value)?,
                Times::FADE_TOKEN => self.times.fade = parse_milliseconds(value)?,
                Times::TOOLTIP_DELAY_TOKEN => {
                    self.times.tooltip_delay = parse_milliseconds(value)?;
                }
                Times::PROGRESS_DELAY_TOKEN => {
                    self.times.progress_delay = parse_milliseconds(value)?;
                }
                Times::CARET_BLINK_TOKEN => {
                    self.times.caret_blink_period = BlinkPeriod::new(parse_milliseconds(value)?);
                }
                // A theme for a newer version of the system can have a token that
                // this version does not know.
                _ => {}
            }
        }
        Ok(())
    }
}

fn parse_text(value: &Value) -> Result<&str, String> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err("the value is not a text".to_owned()),
    }
}

fn parse_palette_color(value: &Value) -> Result<PaletteColor, String> {
    let name = parse_text(value)?;
    PaletteColor::from_name(name).ok_or_else(|| format!("`{name}` is not a color of the palette"))
}

fn parse_desktop_pattern(value: &Value) -> Result<DesktopPattern, String> {
    let name = parse_text(value)?;
    DesktopPattern::from_name(name).ok_or_else(|| {
        let permitted = quoted_alternatives(DesktopPattern::ALL.map(DesktopPattern::name));
        format!("`{name}` is not {permitted}")
    })
}

fn quoted_alternatives<const N: usize>(names: [&str; N]) -> String {
    names.map(|name| format!("`{name}`")).join(" or ")
}

fn parse_design_pixels(value: &Value) -> Result<u16, String> {
    match value {
        Value::Int(pixels) => u16::try_from(*pixels).ok(),
        _ => None,
    }
    .ok_or_else(|| format!("the value is not a whole number from 0 to {}", u16::MAX))
}

fn parse_milliseconds(value: &Value) -> Result<Duration, String> {
    match value {
        Value::Int(milliseconds) => u64::try_from(*milliseconds).ok(),
        _ => None,
    }
    .map(Duration::from_millis)
    .ok_or_else(|| "the value is not a whole number of milliseconds".to_owned())
}

fn parse_scale(value: &Value) -> Result<Scale, String> {
    let factor = match value {
        Value::Int(factor) => Some(*factor as f32),
        Value::Float(factor) => Some(*factor as f32),
        _ => None,
    };
    factor.and_then(Scale::from_factor).ok_or_else(|| {
        format!(
            "the value is not one of {}",
            Scale::ALL.map(Scale::name).join(", ")
        )
    })
}

fn parse_text_metrics(value: &Value) -> Result<TextMetrics, String> {
    Ok(TextMetrics {
        size: parse_design_pixels(field(value, "size")?)?,
        line_height: parse_design_pixels(field(value, "line-height")?)?,
        weight: parse_weight(field(value, "weight")?)?,
    })
}

fn parse_weight(value: &Value) -> Result<Weight, String> {
    match value {
        Value::Int(number) => Weight::from_number(*number),
        _ => None,
    }
    .ok_or_else(|| {
        let permitted = Weight::ALL.map(|weight| (weight as u16).to_string());
        format!("the weight is not {}", permitted.join(" or "))
    })
}

fn field<'a>(value: &'a Value, key: &str) -> Result<&'a Value, String> {
    match value {
        Value::Mapping(fields) => fields.get(&Value::String(key.to_owned())),
        _ => None,
    }
    .ok_or_else(|| format!("the value has no key `{key}`"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::palette::{Neutral, Rgb, Step};
    use crate::role::Focus;
    use crate::rules::TimeLimit;

    // From `docs/design/theme/contrast.md` and
    // `docs/design/theme/custom-themes.md`. A pair can have more than one minimum
    // there, for example `on-accent` on `accent`. A theme must obey the largest.
    const PAIRS_WITH_MIN_RATIO: [(&str, &str, f64); 44] = [
        ("text", "surface", 4.5),
        ("text", "surface-raised", 4.5),
        ("text", "surface-sunken", 4.5),
        ("text", "desktop", 4.5),
        ("text", "fill", 4.5),
        ("text", "fill-hover", 4.5),
        ("text", "fill-pressed", 4.5),
        ("text-muted", "surface", 4.5),
        ("text-muted", "surface-raised", 4.5),
        ("text-muted", "surface-sunken", 4.5),
        ("text-muted", "desktop", 4.5),
        ("on-accent", "accent", 4.5),
        ("on-accent", "accent-hover", 4.5),
        ("on-accent", "accent-pressed", 4.5),
        ("text", "selection", 4.5),
        ("link", "surface", 4.5),
        ("link", "surface-raised", 4.5),
        ("danger-text", "surface", 4.5),
        ("danger-text", "surface-raised", 4.5),
        ("warning-text", "surface", 4.5),
        ("warning-text", "surface-raised", 4.5),
        ("success-text", "surface", 4.5),
        ("success-text", "surface-raised", 4.5),
        ("info-text", "surface", 4.5),
        ("info-text", "surface-raised", 4.5),
        ("on-accent", "danger-fill", 4.5),
        ("on-accent", "warning-fill", 4.5),
        ("on-accent", "success-fill", 4.5),
        ("on-accent", "info-fill", 4.5),
        ("border-strong", "surface", 3.0),
        ("border-strong", "surface-raised", 3.0),
        ("border-strong", "surface-sunken", 3.0),
        ("border-strong", "fill", 3.0),
        ("accent-border", "surface", 3.0),
        ("accent-border", "surface-raised", 3.0),
        ("accent-border", "desktop", 3.0),
        ("danger-border", "surface", 3.0),
        ("danger-border", "surface-raised", 3.0),
        ("danger-text", "fill", 3.0),
        ("danger-text", "fill-pressed", 3.0),
        ("warning-border", "surface-raised", 3.0),
        ("success-border", "surface-raised", 3.0),
        ("info-border", "surface-raised", 3.0),
        ("accent-border", "surface-sunken", 3.0),
    ];

    fn light_with(tokens: &str) -> Result<Theme, ThemeError> {
        Theme::from_yaml(&format!("name: test\nbase: light\ntokens:\n{tokens}"))
    }

    fn violations_of(tokens: &str) -> Vec<Violation> {
        match light_with(tokens) {
            Err(ThemeError::Refused(refused)) => refused.violations(),
            other => panic!("the theme is not refused: {other:?}"),
        }
    }

    fn malformed_reason(yaml: &str) -> String {
        match Theme::from_yaml(yaml) {
            Err(ThemeError::Malformed(reason)) => reason,
            other => panic!("the file is not malformed: {other:?}"),
        }
    }

    #[test]
    fn given_only_name_and_base_when_parsed_then_has_the_values_of_the_base() {
        for base in Base::ALL {
            let theme = Theme::from_yaml(&format!("name: Mine\nbase: {}\n", base.name()));

            assert_eq!(
                theme,
                Ok(Theme {
                    name: "Mine".to_owned(),
                    ..Theme::built_in(base)
                })
            );
        }
    }

    #[test]
    fn given_accent_when_parsed_then_sets_the_five_accent_roles() {
        let steps = [
            (Role::Accent, Step::S300, Step::S300),
            (Role::AccentHover, Step::S400, Step::S200),
            (Role::AccentPressed, Step::S500, Step::S400),
            (Role::AccentBorder, Step::S600, Step::S300),
            (Role::Selection, Step::S200, Step::S700),
        ];
        for hue in Hue::ALL {
            for base in Base::ALL {
                let yaml = format!("name: x\nbase: {}\naccent: {}\n", base.name(), hue.name());
                let theme = Theme::from_yaml(&yaml).unwrap();
                let mut expected = Theme::built_in(base).colors;
                for (role, light, dark) in steps {
                    let step = match base {
                        Base::Light => light,
                        Base::Dark => dark,
                    };
                    expected[role as usize] = PaletteColor::Pastel(hue, step);
                }

                assert_eq!(theme.colors, expected, "{yaml}");
            }
        }
    }

    #[test]
    fn given_value_for_each_kind_of_token_when_parsed_then_replaces_the_base() {
        let theme = Theme::from_yaml(
            "name: x
base: dark
accent: sky
tokens:
  color.accent: butter-300
  font.code: Iosevka
  text.body: { size: 15, line-height: 22, weight: 600 }
  size.row: 24
  gap.window: 0
  line.dash: { dash: 3, space: 1 }
  scale: 1.25
  desktop.pattern: none
  time.fade: 100
  time.tooltip-delay: 1000
  time.progress-delay: 0
  time.caret-blink: 500
",
        )
        .unwrap();

        let mut expected = Theme::new("x".to_owned(), Base::Dark, Hue::Sky);
        expected.colors[Role::Accent as usize] = PaletteColor::Pastel(Hue::Butter, Step::S300);
        expected.typefaces[Typeface::Code as usize] = "Iosevka".to_owned();
        expected.text_styles[TextStyle::Body as usize] = TextMetrics {
            size: 15,
            line_height: 22,
            weight: Weight::SemiBold,
        };
        expected.lengths[Length::SizeRow as usize] = 24;
        expected.lengths[Length::GapWindow as usize] = 0;
        expected.dash = Dash { dash: 3, space: 1 };
        expected.scale = Scale::Percent125;
        expected.desktop_pattern = DesktopPattern::None;
        expected.times.fade = Duration::from_millis(100);
        expected.times.tooltip_delay = Duration::from_millis(1000);
        expected.times.progress_delay = Duration::ZERO;
        expected.times.caret_blink_period = BlinkPeriod::new(Duration::from_millis(500));
        assert_eq!(theme, expected);
    }

    #[test]
    fn given_caret_blink_of_zero_when_parsed_then_no_blink_period() {
        let theme = light_with("  time.caret-blink: 0\n").unwrap();

        assert_eq!(theme.times().caret_blink_period, None);
    }

    #[test]
    fn given_unknown_tokens_or_no_values_when_parsed_then_has_the_values_of_the_base() {
        let base = Theme::from_yaml("name: test\nbase: light\n");

        assert_eq!(
            light_with("  size.moon: 3\n  color.glow: [1, 2]\n  size.row:\n"),
            base
        );
        assert_eq!(light_with(""), base);
        assert_eq!(
            Theme::from_yaml("name: test\nbase: light\nauthor: me\n"),
            base
        );
    }

    #[test]
    fn given_each_pair_with_a_minimum_when_colors_equal_then_refused_with_that_minimum() {
        for (foreground, background, expected) in PAIRS_WITH_MIN_RATIO {
            let tokens =
                format!("  color.{foreground}: slate-500\n  color.{background}: slate-500\n");
            let reported: Vec<_> = violations_of(&tokens)
                .into_iter()
                .filter_map(|violation| match violation {
                    Violation::Contrast {
                        foreground: f,
                        background: b,
                        ratio,
                        min_ratio,
                    } if f.name() == foreground && b.name() == background => {
                        Some((ratio, min_ratio))
                    }
                    _ => None,
                })
                .collect();

            assert_eq!(reported, [(1.0, expected)], "{foreground} on {background}");
        }
    }

    #[test]
    fn given_text_and_lines_below_their_minimum_when_parsed_then_minimum_is_4_5_or_3() {
        assert!(light_with("  color.border-strong: peach-600\n").is_ok());

        let violations =
            violations_of("  color.link: peach-600\n  color.border-strong: peach-500\n");

        assert_eq!(
            violations
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>(),
            [
                "link on surface: the ratio is 4.497:1, the minimum is 4.5:1",
                "link on surface-raised: the ratio is 4.180:1, the minimum is 4.5:1",
                "border-strong on surface: the ratio is 2.478:1, the minimum is 3:1",
                "border-strong on surface-raised: the ratio is 2.303:1, the minimum is 3:1",
                "border-strong on surface-sunken: the ratio is 2.661:1, the minimum is 3:1",
                "border-strong on fill: the ratio is 2.004:1, the minimum is 3:1",
            ]
        );
    }

    #[test]
    fn given_values_past_each_limit_when_parsed_then_all_violations_returned() {
        let violations = violations_of(
            "  size.row: 23
  text.caption: { size: 10, line-height: 16, weight: 400 }
  line.focus: 1
  line.dash: { dash: 2, space: 0 }
  time.fade: 101
  time.tooltip-delay: 1001
  time.progress-delay: 1001
  time.caret-blink: 499
",
        );

        let too_small = |token, design_pixels, min_design_pixels| Violation::TooSmall {
            token,
            design_pixels,
            min_design_pixels,
        };
        let time = |token, milliseconds, limit| Violation::Time {
            token,
            duration: Duration::from_millis(milliseconds),
            limit,
        };
        let at_most = |limit| TimeLimit::AtMost(Duration::from_millis(limit));
        assert_eq!(
            violations,
            [
                too_small("size.row", 23, 24),
                too_small("text.caption", 10, 11),
                too_small("line.focus", 1, 2),
                too_small("line.dash", 0, 1),
                time("time.fade", 101, at_most(100)),
                time("time.tooltip-delay", 1001, at_most(1000)),
                time("time.progress-delay", 1001, at_most(1000)),
                time(
                    "time.caret-blink",
                    499,
                    TimeLimit::ZeroOrAtLeast(Duration::from_millis(500))
                ),
            ]
        );
    }

    #[test]
    fn given_values_at_the_limits_of_text_and_lines_when_parsed_then_valid() {
        let tokens = "  text.caption: { size: 11, line-height: 14, weight: 400 }
  line.focus: 2
  line.dash: { dash: 1, space: 1 }
";

        assert!(light_with(tokens).is_ok());
    }

    #[test]
    fn given_refused_theme_when_parsed_then_error_has_name_and_base() {
        let error = Theme::from_yaml("name: bad\nbase: dark\ntokens: { size.row: 1 }\n");

        let Err(ThemeError::Refused(refused)) = error else {
            panic!("the theme is not refused: {error:?}");
        };
        assert_eq!((refused.name(), refused.base()), ("bad", Base::Dark));
    }

    #[test]
    fn given_value_with_the_wrong_form_when_parsed_then_reason_names_the_key() {
        for (key, value) in [
            ("color.text", "\"#000000\""),
            ("color.text", "5"),
            ("font.ui", "7"),
            ("text.body", "14"),
            ("text.body", "{ size: 14, weight: 400 }"),
            ("text.body", "{ size: 14, line-height: 20, weight: 500 }"),
            ("size.row", "-1"),
            ("size.row", "28.5"),
            ("size.row", "28 px"),
            ("line.dash", "2"),
            ("scale", "1.1"),
            ("desktop.pattern", "stripes"),
            ("time.fade", "-80"),
        ] {
            let yaml = format!("name: x\nbase: light\ntokens:\n  {key}: {value}\n");
            let reason = malformed_reason(&yaml);

            assert!(reason.starts_with(&format!("{key}: ")), "{reason}");
        }
        assert!(malformed_reason("name: x\nbase: blue\n").starts_with("base: "));
        assert!(malformed_reason("name: x\nbase: light\naccent: mint\n").starts_with("accent: "));
    }

    #[test]
    fn given_value_that_is_not_a_variant_when_parsed_then_reason_names_each_variant() {
        let token_reason =
            |token: &str| malformed_reason(&format!("name: x\nbase: light\ntokens:\n  {token}\n"));

        assert_eq!(
            malformed_reason("name: x\nbase: blue\n"),
            "base: `blue` is not `light` or `dark`"
        );
        assert_eq!(
            token_reason("desktop.pattern: stripes"),
            "desktop.pattern: `stripes` is not `dots` or `none`"
        );
        assert_eq!(
            token_reason("text.body: { size: 14, line-height: 20, weight: 500 }"),
            "text.body: the weight is not 400 or 600"
        );
        assert_eq!(
            token_reason("scale: 1.1"),
            "scale: the value is not one of 1, 1.25, 1.5, 1.75, 2"
        );
    }

    #[test]
    fn given_file_without_name_or_base_when_parsed_then_malformed() {
        assert!(malformed_reason("base: light\n").contains("name"));
        assert!(malformed_reason("name: x\n").contains("base"));
        malformed_reason("");
        malformed_reason("name: [\n");
    }

    #[test]
    fn given_malformed_file_when_error_printed_then_no_line_break_at_the_end() {
        for yaml in ["\tname: x\n", "name: [\n", "base: light\n"] {
            let error = Theme::from_yaml(yaml).unwrap_err().to_string();

            assert_eq!(error, error.trim_end());
            assert!(error.starts_with("Error at line "), "{error}");
        }
    }

    #[test]
    fn given_custom_gray_role_when_place_has_no_focus_then_accent_uses_it() {
        let theme = light_with("  color.fill: white\n").unwrap();

        let white: Rgb = PaletteColor::Neutral(Neutral::White).rgb();
        assert_eq!(theme.color(Role::Accent, Focus::Unfocused), white);
    }
}
