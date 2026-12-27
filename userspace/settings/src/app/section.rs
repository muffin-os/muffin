use std::borrow::Cow;
use std::fmt;

use muffin_settings::SettingKey;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Section {
    Appearance,
    Windows,
    MenuBar,
    Keyboard,
    Notifications,
    Launcher,
    Desktop,
    Menus,
    DateAndTime,
    Motion,
}

impl Section {
    pub const ALL: [Self; 10] = [
        Self::Appearance,
        Self::Windows,
        Self::MenuBar,
        Self::Keyboard,
        Self::Notifications,
        Self::Launcher,
        Self::Desktop,
        Self::Menus,
        Self::DateAndTime,
        Self::Motion,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Appearance => "Appearance",
            Self::Windows => "Windows",
            Self::MenuBar => "Menu bar",
            Self::Keyboard => "Keyboard",
            Self::Notifications => "Notifications",
            Self::Launcher => "Launcher",
            Self::Desktop => "Desktop",
            Self::Menus => "Menus",
            Self::DateAndTime => "Date and time",
            Self::Motion => "Motion",
        }
    }

    pub const fn of(key: SettingKey) -> Self {
        match key {
            SettingKey::Theme | SettingKey::Scale => Self::Appearance,
            SettingKey::TilingLayout | SettingKey::FocusMode => Self::Windows,
            SettingKey::MenuBarStart | SettingKey::MenuBarCenter | SettingKey::MenuBarEnd => {
                Self::MenuBar
            }
            SettingKey::KeyboardLayout | SettingKey::Shortcut(_) => Self::Keyboard,
            SettingKey::NotificationCorner
            | SettingKey::NotificationDuration
            | SettingKey::MaxVisibleNotifications
            | SettingKey::QuietMode => Self::Notifications,
            SettingKey::MaxLauncherResults => Self::Launcher,
            SettingKey::WorkspaceHint => Self::Desktop,
            SettingKey::MenuRow => Self::Menus,
            SettingKey::TimeFormat | SettingKey::DateFormat => Self::DateAndTime,
            SettingKey::ReduceMotion => Self::Motion,
        }
    }

    pub fn keys(self) -> impl Iterator<Item = SettingKey> {
        SettingKey::all().filter(move |&key| Self::of(key) == self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PageSetting {
    Catalogue(SettingKey),
    // The accent is in a theme file, so the catalogue of the settings file does not have it.
    Accent,
}

impl PageSetting {
    pub fn name(self) -> Cow<'static, str> {
        match self {
            Self::Catalogue(key) => key.name(),
            Self::Accent => Cow::Borrowed("Accent"),
        }
    }
}

impl fmt::Display for PageSetting {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Catalogue(key) => key.fmt(f),
            Self::Accent => f.write_str("accent"),
        }
    }
}
