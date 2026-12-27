use std::time::Duration;

use crate::named::named_enum;

named_enum! {
    pub enum Typeface {
        Ui = "font.ui",
        Code = "font.code",
    }
}

impl Typeface {
    pub(crate) const fn default_family(self) -> &'static str {
        match self {
            Self::Ui => "Inter",
            Self::Code => "JetBrains Mono",
        }
    }
}

named_enum! {
    pub enum TextStyle {
        Caption = "text.caption",
        Body = "text.body",
        BodyStrong = "text.body-strong",
        Title = "text.title",
        Heading = "text.heading",
        Display = "text.display",
        Clock = "text.clock",
        Code = "text.code",
        InputLarge = "text.input-large",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Weight {
    Regular = 400,
    SemiBold = 600,
}

impl Weight {
    pub(crate) const ALL: [Self; 2] = [Self::Regular, Self::SemiBold];

    pub(crate) fn from_number(number: i64) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&weight| weight as i64 == number)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextMetrics {
    pub size: u16,
    pub line_height: u16,
    pub weight: Weight,
}

impl TextStyle {
    pub(crate) const fn default_metrics(self) -> TextMetrics {
        let (size, line_height, weight) = match self {
            Self::Caption => (12, 16, Weight::Regular),
            Self::Body => (14, 20, Weight::Regular),
            Self::BodyStrong => (14, 20, Weight::SemiBold),
            Self::Title => (16, 24, Weight::SemiBold),
            Self::Heading => (20, 28, Weight::SemiBold),
            Self::Display => (32, 40, Weight::SemiBold),
            Self::Clock => (64, 72, Weight::SemiBold),
            Self::Code => (13, 20, Weight::Regular),
            Self::InputLarge => (18, 24, Weight::Regular),
        };
        TextMetrics {
            size,
            line_height,
            weight,
        }
    }

    #[must_use]
    pub const fn typeface(self) -> Typeface {
        match self {
            Self::Code => Typeface::Code,
            Self::Caption
            | Self::Body
            | Self::BodyStrong
            | Self::Title
            | Self::Heading
            | Self::Display
            | Self::Clock
            | Self::InputLarge => Typeface::Ui,
        }
    }
}

named_enum! {
    pub enum Length {
        SizeRow = "size.row",
        SizeRowLarge = "size.row-large",
        SizeRowInput = "size.row-input",
        SizeStatusLine = "size.status-line",
        SizeIcon = "size.icon",
        SizeCheck = "size.check",
        SizeScrollbar = "size.scrollbar",
        SizeCursor = "size.cursor",
        SizeLauncherWidth = "size.launcher-width",
        SizeDialogWidth = "size.dialog-width",
        SizeNotificationWidth = "size.notification-width",
        SizeNotificationHeight = "size.notification-height",
        SizePanelWidth = "size.panel-width",
        SizeTooltip = "size.tooltip",
        SizeKeyCap = "size.key-cap",
        SizeProgress = "size.progress",
        SizeSidebarMin = "size.sidebar-min",
        SizeSidebarMax = "size.sidebar-max",
        Space2 = "space.2",
        Space4 = "space.4",
        Space8 = "space.8",
        Space12 = "space.12",
        Space16 = "space.16",
        Space24 = "space.24",
        Space32 = "space.32",
        Space48 = "space.48",
        GapWindow = "gap.window",
        LineWidth = "line.width",
        LineWindow = "line.window",
        LineFocus = "line.focus",
        LineFocusGap = "line.focus-gap",
        Radius = "radius",
    }
}

impl Length {
    pub(crate) const fn default_design_pixels(self) -> u16 {
        match self {
            Self::SizeRow => 28,
            Self::SizeRowLarge => 36,
            Self::SizeRowInput => 44,
            Self::SizeStatusLine => 24,
            Self::SizeIcon => 16,
            Self::SizeCheck => 16,
            Self::SizeScrollbar => 12,
            Self::SizeCursor => 20,
            Self::SizeLauncherWidth => 560,
            Self::SizeDialogWidth => 360,
            Self::SizeNotificationWidth => 356,
            Self::SizeNotificationHeight => 80,
            Self::SizePanelWidth => 320,
            Self::SizeTooltip => 24,
            Self::SizeKeyCap => 20,
            Self::SizeProgress => 4,
            Self::SizeSidebarMin => 168,
            Self::SizeSidebarMax => 240,
            Self::Space2 => 2,
            Self::Space4 => 4,
            Self::Space8 => 8,
            Self::Space12 => 12,
            Self::Space16 => 16,
            Self::Space24 => 24,
            Self::Space32 => 32,
            Self::Space48 => 48,
            Self::GapWindow => 4,
            Self::LineWidth => 1,
            Self::LineWindow => 2,
            Self::LineFocus => 2,
            Self::LineFocusGap => 2,
            Self::Radius => 0,
        }
    }

    #[must_use]
    pub const fn is_line_width(self) -> bool {
        matches!(self, Self::LineWidth | Self::LineWindow | Self::LineFocus)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dash {
    pub dash: u16,
    pub space: u16,
}

impl Dash {
    pub(crate) const TOKEN: &str = "line.dash";

    pub(crate) fn shortest_part(self) -> u16 {
        self.dash.min(self.space)
    }
}

impl Default for Dash {
    fn default() -> Self {
        Self { dash: 2, space: 2 }
    }
}

named_enum! {
    #[derive(Default)]
    pub enum DesktopPattern {
        #[default]
        Dots = "dots",
        None = "none",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlinkPeriod(Duration);

impl BlinkPeriod {
    /// Returns `None` for a duration of zero.
    #[must_use]
    pub const fn new(duration: Duration) -> Option<Self> {
        if duration.is_zero() {
            None
        } else {
            Some(Self(duration))
        }
    }

    #[must_use]
    pub const fn duration(self) -> Duration {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    pub fade: Duration,
    pub tooltip_delay: Duration,
    pub progress_delay: Duration,
    /// Without a period, the caret does not blink.
    pub caret_blink_period: Option<BlinkPeriod>,
}

impl Default for Times {
    fn default() -> Self {
        Self {
            fade: Duration::from_millis(80),
            tooltip_delay: Duration::from_millis(300),
            progress_delay: Duration::from_millis(150),
            caret_blink_period: None,
        }
    }
}

impl Times {
    pub(crate) const FADE_TOKEN: &str = "time.fade";
    pub(crate) const TOOLTIP_DELAY_TOKEN: &str = "time.tooltip-delay";
    pub(crate) const PROGRESS_DELAY_TOKEN: &str = "time.progress-delay";
    pub(crate) const CARET_BLINK_TOKEN: &str = "time.caret-blink";

    #[must_use]
    pub const fn with_reduced_motion(self) -> Self {
        // The two delays stay, because a delay moves nothing on the screen.
        Self {
            fade: Duration::ZERO,
            caret_blink_period: None,
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_blinking_caret_when_motion_reduced_then_only_the_delays_stay() {
        let times = Times {
            caret_blink_period: BlinkPeriod::new(Duration::from_millis(500)),
            ..Times::default()
        };

        assert_eq!(
            times.with_reduced_motion(),
            Times {
                fade: Duration::ZERO,
                tooltip_delay: Duration::from_millis(300),
                progress_delay: Duration::from_millis(150),
                caret_blink_period: None,
            }
        );
    }
}
