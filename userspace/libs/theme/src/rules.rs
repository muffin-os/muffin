use std::fmt;
use std::time::Duration;

use crate::role::Role;
use crate::theme::Theme;
use crate::tokens::{BlinkPeriod, Dash, Length, TextStyle, Times};

const MIN_TEXT_CONTRAST: f64 = 4.5;
const MIN_LINE_CONTRAST: f64 = 3.0;

const BACKGROUNDS_OF_TEXT: &[(Role, &[Role])] = &[
    (
        Role::Text,
        &[
            Role::Surface,
            Role::SurfaceRaised,
            Role::SurfaceSunken,
            Role::Desktop,
            Role::Fill,
            Role::FillHover,
            Role::FillPressed,
            Role::Selection,
        ],
    ),
    (
        Role::TextMuted,
        &[
            Role::Surface,
            Role::SurfaceRaised,
            Role::SurfaceSunken,
            Role::Desktop,
        ],
    ),
    (
        Role::OnAccent,
        &[
            Role::Accent,
            Role::AccentHover,
            Role::AccentPressed,
            Role::DangerFill,
            Role::WarningFill,
            Role::SuccessFill,
            Role::InfoFill,
        ],
    ),
    (Role::Link, &[Role::Surface, Role::SurfaceRaised]),
    (Role::DangerText, &[Role::Surface, Role::SurfaceRaised]),
    (Role::WarningText, &[Role::Surface, Role::SurfaceRaised]),
    (Role::SuccessText, &[Role::Surface, Role::SurfaceRaised]),
    (Role::InfoText, &[Role::Surface, Role::SurfaceRaised]),
];

// A mark in `on-accent` must also have the contrast of a line, but
// `BACKGROUNDS_OF_TEXT` has the same pairs with a larger minimum.
const BACKGROUNDS_OF_LINES: &[(Role, &[Role])] = &[
    (
        Role::AccentBorder,
        &[
            Role::Surface,
            Role::SurfaceRaised,
            Role::SurfaceSunken,
            Role::Desktop,
        ],
    ),
    (
        Role::BorderStrong,
        &[
            Role::Surface,
            Role::SurfaceRaised,
            Role::SurfaceSunken,
            Role::Fill,
        ],
    ),
    (Role::DangerBorder, &[Role::Surface, Role::SurfaceRaised]),
    (Role::DangerText, &[Role::Fill, Role::FillPressed]),
    (Role::WarningBorder, &[Role::SurfaceRaised]),
    (Role::SuccessBorder, &[Role::SurfaceRaised]),
    (Role::InfoBorder, &[Role::SurfaceRaised]),
];

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Violation {
    Contrast {
        foreground: Role,
        background: Role,
        ratio: f64,
        min_ratio: f64,
    },
    TooSmall {
        token: &'static str,
        design_pixels: u16,
        min_design_pixels: u16,
    },
    Time {
        token: &'static str,
        duration: Duration,
        limit: TimeLimit,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimeLimit {
    AtMost(Duration),
    ZeroOrAtLeast(Duration),
}

impl fmt::Display for TimeLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AtMost(max) => write!(f, "{} ms or less", max.as_millis()),
            Self::ZeroOrAtLeast(min) => write!(f, "0 ms, or {} ms or more", min.as_millis()),
        }
    }
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Contrast {
                foreground,
                background,
                ratio,
                min_ratio,
            } => write!(
                f,
                // With two decimals, a ratio below the minimum can print as the
                // minimum: `peach-600` on `slate-50` has the ratio 4.497, which
                // prints as 4.50.
                "{} on {}: the ratio is {ratio:.3}:1, the minimum is {min_ratio}:1",
                foreground.name(),
                background.name()
            ),
            Self::TooSmall {
                token,
                design_pixels,
                min_design_pixels,
            } => write!(
                f,
                "{token}: the value is {design_pixels} px, \
                 the limit is {min_design_pixels} px or more"
            ),
            Self::Time {
                token,
                duration,
                limit,
            } => write!(
                f,
                "{token}: the value is {} ms, the limit is {limit}",
                duration.as_millis()
            ),
        }
    }
}

impl Theme {
    pub(crate) fn violations(&self) -> Vec<Violation> {
        self.contrast_violations(BACKGROUNDS_OF_TEXT, MIN_TEXT_CONTRAST)
            .chain(self.contrast_violations(BACKGROUNDS_OF_LINES, MIN_LINE_CONTRAST))
            .chain(self.length_violations())
            .chain(self.times().violations())
            .collect()
    }

    fn contrast_violations(
        &self,
        backgrounds_of: &'static [(Role, &'static [Role])],
        min_ratio: f64,
    ) -> impl Iterator<Item = Violation> {
        backgrounds_of
            .iter()
            .flat_map(move |&(foreground, backgrounds)| {
                backgrounds.iter().filter_map(move |&background| {
                    let ratio = self.contrast_ratio(foreground, background);
                    (ratio < min_ratio).then_some(Violation::Contrast {
                        foreground,
                        background,
                        ratio,
                        min_ratio,
                    })
                })
            })
    }

    fn length_violations(&self) -> impl Iterator<Item = Violation> {
        [
            (Length::SizeRow.name(), self.length(Length::SizeRow), 24),
            (
                TextStyle::Caption.name(),
                self.text_metrics(TextStyle::Caption).size,
                11,
            ),
            (Length::LineFocus.name(), self.length(Length::LineFocus), 2),
            // Without a dash or without a space, the line is not dashed.
            (Dash::TOKEN, self.dash().shortest_part(), 1),
        ]
        .into_iter()
        .filter(|&(_, design_pixels, min_design_pixels)| design_pixels < min_design_pixels)
        .map(
            |(token, design_pixels, min_design_pixels)| Violation::TooSmall {
                token,
                design_pixels,
                min_design_pixels,
            },
        )
    }
}

impl Times {
    fn violations(self) -> impl Iterator<Item = Violation> {
        const MAX_FADE: Duration = Duration::from_millis(100);
        const MAX_DELAY: Duration = Duration::from_millis(1000);
        const MIN_BLINK_PERIOD: Duration = Duration::from_millis(500);

        let too_short_blink = self
            .caret_blink_period
            .map(BlinkPeriod::duration)
            .filter(|duration| *duration < MIN_BLINK_PERIOD)
            .map(|duration| Violation::Time {
                token: Self::CARET_BLINK_TOKEN,
                duration,
                limit: TimeLimit::ZeroOrAtLeast(MIN_BLINK_PERIOD),
            });
        [
            (Self::FADE_TOKEN, self.fade, MAX_FADE),
            (Self::TOOLTIP_DELAY_TOKEN, self.tooltip_delay, MAX_DELAY),
            (Self::PROGRESS_DELAY_TOKEN, self.progress_delay, MAX_DELAY),
        ]
        .into_iter()
        .filter(|(_, duration, max)| duration > max)
        .map(|(token, duration, max)| Violation::Time {
            token,
            duration,
            limit: TimeLimit::AtMost(max),
        })
        .chain(too_short_blink)
    }
}
