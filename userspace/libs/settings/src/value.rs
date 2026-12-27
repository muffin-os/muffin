use std::error::Error;
use std::fmt;

use crate::Choice;
use crate::choice::choices;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ThemeName(String);

impl ThemeName {
    /// Examines only the form of the name. The theme can be absent.
    pub fn new(name: impl Into<String>) -> Result<Self, InvalidThemeName> {
        let name = name.into();
        // A custom theme is the file `<name>.yaml` in the theme directory, so
        // the name must not lead out of this directory.
        if name.is_empty()
            || name.starts_with('.')
            || name.contains(|c: char| c == '/' || c.is_control())
        {
            return Err(InvalidThemeName);
        }
        Ok(Self(name))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for ThemeName {
    fn default() -> Self {
        Self("light".to_owned())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidThemeName;

impl fmt::Display for InvalidThemeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "a theme name must have a character, must not start with \".\", \
             and must not contain \"/\" or a control character",
        )
    }
}

impl Error for InvalidThemeName {}

choices! {
    #[derive(Default)]
    pub enum Scale {
        #[default]
        Percent100 = "100" => "100 %",
        Percent125 = "125" => "125 %",
        Percent150 = "150" => "150 %",
        Percent175 = "175" => "175 %",
        Percent200 = "200" => "200 %",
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
}

choices! {
    #[derive(Default)]
    pub enum TilingLayout {
        #[default]
        Dwindle = "dwindle" => "Dwindle",
        Column = "column" => "Large window and column",
    }
}

choices! {
    #[derive(Default)]
    pub enum FocusMode {
        #[default]
        Press = "press" => "On a press",
        Pointer = "pointer" => "Below the cursor",
    }
}

choices! {
    #[derive(Default)]
    pub enum MenuRowMode {
        #[default]
        Always = "always" => "Always",
        AfterAlt = "after-alt" => "After the Alt key",
    }
}

choices! {
    pub enum MenuBarItem {
        Launcher = "launcher" => "Launcher button",
        Workspaces = "workspaces" => "Workspaces",
        WindowTitle = "window-title" => "Window title",
        KeyboardLayout = "keyboard-layout" => "Keyboard layout",
        Network = "network" => "Network",
        Sound = "sound" => "Sound",
        Battery = "battery" => "Battery",
        Notifications = "notifications" => "Notifications",
        Clock = "clock" => "Clock",
    }
}

/// The items of one zone of the menu bar, from left to right.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuBarItems(Vec<MenuBarItem>);

impl MenuBarItems {
    pub fn new(items: Vec<MenuBarItem>) -> Result<Self, RepeatedMenuBarItem> {
        for (index, item) in items.iter().enumerate() {
            if items[..index].contains(item) {
                return Err(RepeatedMenuBarItem(*item));
            }
        }
        Ok(Self(items))
    }

    #[must_use]
    pub fn as_slice(&self) -> &[MenuBarItem] {
        &self.0
    }

    pub(crate) fn default_start() -> Self {
        Self(vec![MenuBarItem::Launcher, MenuBarItem::Workspaces])
    }

    pub(crate) fn default_center() -> Self {
        Self(vec![MenuBarItem::WindowTitle])
    }

    pub(crate) fn default_end() -> Self {
        Self(vec![
            MenuBarItem::KeyboardLayout,
            MenuBarItem::Network,
            MenuBarItem::Sound,
            MenuBarItem::Battery,
            MenuBarItem::Notifications,
            MenuBarItem::Clock,
        ])
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RepeatedMenuBarItem(pub MenuBarItem);

impl fmt::Display for RepeatedMenuBarItem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the zone has the item \"{}\" two times", self.0.id())
    }
}

impl Error for RepeatedMenuBarItem {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RangedNumber<const MIN: u32, const MAX: u32>(u32);

impl<const MIN: u32, const MAX: u32> RangedNumber<MIN, MAX> {
    #[must_use]
    pub const fn new(number: u32) -> Option<Self> {
        if MIN <= number && number <= MAX {
            Some(Self(number))
        } else {
            None
        }
    }

    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (MIN..=MAX).map(Self)
    }
}

pub type MaxLauncherResults = RangedNumber<3, 12>;
pub type NotificationSeconds = RangedNumber<2, 30>;
pub type MaxVisibleNotifications = RangedNumber<1, 6>;

choices! {
    #[derive(Default)]
    pub enum Corner {
        TopLeft = "top-left" => "Top left",
        TopRight = "top-right" => "Top right",
        #[default]
        BottomLeft = "bottom-left" => "Bottom left",
        BottomRight = "bottom-right" => "Bottom right",
    }
}

choices! {
    #[derive(Default)]
    pub enum TimeFormat {
        #[default]
        Hours24 = "24-hours" => "24 hours",
        Hours12 = "12-hours" => "12 hours",
    }
}

choices! {
    #[derive(Default)]
    pub enum DateFormat {
        #[default]
        WeekdayDayMonth = "weekday-day-month" => "Wed 23 Dec",
        WeekdayMonthDay = "weekday-month-day" => "Wed Dec 23",
        YearMonthDay = "year-month-day" => "2026-12-23",
    }
}

choices! {
    // The compositor gives the id to `libinput::Keyboard::set_layout`, so the id
    // is the name of the layout in `libinput`.
    #[derive(Default)]
    pub enum KeyboardLayout {
        #[default]
        Us = "US",
        Dvorak = "Dvorak",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_name_that_leaves_theme_directory_when_made_then_refused() {
        for name in ["", ".", "..", "../passwd", "a/b", "/etc/passwd", "a\nb"] {
            assert_eq!(ThemeName::new(name), Err(InvalidThemeName), "{name:?}");
        }
    }

    #[test]
    fn given_repeated_item_when_made_then_refused() {
        let items = vec![MenuBarItem::Clock, MenuBarItem::Sound, MenuBarItem::Clock];

        assert_eq!(
            MenuBarItems::new(items),
            Err(RepeatedMenuBarItem(MenuBarItem::Clock))
        );
    }

    #[test]
    fn given_number_when_made_then_only_range_is_permitted() {
        let numbers = [1, 2, 30, 31].map(|n| NotificationSeconds::new(n).map(|s| s.get()));

        assert_eq!(numbers, [None, Some(2), Some(30), None]);
    }

    #[test]
    fn given_each_scale_when_factor_read_then_design_factor() {
        let factors: Vec<f32> = Scale::ALL.iter().map(|scale| scale.factor()).collect();

        assert_eq!(factors, [1.0, 1.25, 1.5, 1.75, 2.0]);
    }
}
