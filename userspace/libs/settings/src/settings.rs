use std::borrow::Cow;
use std::error::Error;
use std::fmt;
use std::str::FromStr;

use crate::{
    Action, Corner, DateFormat, FocusMode, KeyboardLayout, MaxLauncherResults,
    MaxVisibleNotifications, MenuBarItems, MenuRowMode, NotificationSeconds, Scale, Shortcut,
    ShortcutError, ShortcutTable, ThemeName, TilingLayout, TimeFormat,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    Theme,
    Scale,
    TilingLayout,
    FocusMode,
    MenuRow,
    MenuBarStart,
    MenuBarCenter,
    MenuBarEnd,
    WorkspaceHint,
    MaxLauncherResults,
    NotificationCorner,
    NotificationDuration,
    MaxVisibleNotifications,
    QuietMode,
    TimeFormat,
    DateFormat,
    ReduceMotion,
    KeyboardLayout,
    Shortcut(Action),
}

impl SettingKey {
    pub fn all() -> impl Iterator<Item = Self> {
        [
            Self::Theme,
            Self::Scale,
            Self::TilingLayout,
            Self::FocusMode,
            Self::MenuRow,
            Self::MenuBarStart,
            Self::MenuBarCenter,
            Self::MenuBarEnd,
            Self::WorkspaceHint,
            Self::MaxLauncherResults,
            Self::NotificationCorner,
            Self::NotificationDuration,
            Self::MaxVisibleNotifications,
            Self::QuietMode,
            Self::TimeFormat,
            Self::DateFormat,
            Self::ReduceMotion,
            Self::KeyboardLayout,
        ]
        .into_iter()
        .chain(Action::all().map(Self::Shortcut))
    }

    #[must_use]
    pub fn name(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
            Self::Theme => "Theme",
            Self::Scale => "Global scale",
            Self::TilingLayout => "Tiling layout",
            Self::FocusMode => "Focus of a window",
            Self::MenuRow => "Menu row of a window",
            Self::MenuBarStart => "Menu bar items at the start",
            Self::MenuBarCenter => "Menu bar items in the center",
            Self::MenuBarEnd => "Menu bar items at the end",
            Self::WorkspaceHint => "Hint on an empty workspace",
            Self::MaxLauncherResults => "Number of launcher results",
            Self::NotificationCorner => "Corner for notifications",
            Self::NotificationDuration => "Time of a notification",
            Self::MaxVisibleNotifications => "Number of visible notifications",
            Self::QuietMode => "Quiet mode",
            Self::TimeFormat => "Time format",
            Self::DateFormat => "Date format",
            Self::ReduceMotion => "Reduce motion",
            Self::KeyboardLayout => "Keyboard layout",
            Self::Shortcut(action) => {
                let mut name = action.label().into_owned();
                name[..1].make_ascii_lowercase();
                name.insert_str(0, "Shortcut to ");
                return Cow::Owned(name);
            }
        })
    }

    #[must_use]
    pub fn default_value(self) -> Setting {
        Settings::default().get(self)
    }
}

/// Writes the key of the settings file, for example `scale` or
/// `shortcut.close-window`.
impl fmt::Display for SettingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Theme => "theme",
            Self::Scale => "scale",
            Self::TilingLayout => "window.layout",
            Self::FocusMode => "window.focus",
            Self::MenuRow => "window.menu-row",
            Self::MenuBarStart => "menu-bar.start",
            Self::MenuBarCenter => "menu-bar.center",
            Self::MenuBarEnd => "menu-bar.end",
            Self::WorkspaceHint => "workspace.hint",
            Self::MaxLauncherResults => "launcher.results",
            Self::NotificationCorner => "notification.corner",
            Self::NotificationDuration => "notification.time",
            Self::MaxVisibleNotifications => "notification.limit",
            Self::QuietMode => "notification.quiet-mode",
            Self::TimeFormat => "format.time",
            Self::DateFormat => "format.date",
            Self::ReduceMotion => "motion.reduce",
            Self::KeyboardLayout => "keyboard.layout",
            Self::Shortcut(action) => return write!(f, "shortcut.{action}"),
        })
    }
}

impl FromStr for SettingKey {
    type Err = UnknownSettingKey;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Self::all()
            .find(|key| key.to_string() == text)
            .ok_or(UnknownSettingKey)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownSettingKey;

impl fmt::Display for UnknownSettingKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no setting has this key")
    }
}

impl Error for UnknownSettingKey {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Setting {
    Theme(ThemeName),
    Scale(Scale),
    TilingLayout(TilingLayout),
    FocusMode(FocusMode),
    MenuRow(MenuRowMode),
    MenuBarStart(MenuBarItems),
    MenuBarCenter(MenuBarItems),
    MenuBarEnd(MenuBarItems),
    WorkspaceHint(bool),
    MaxLauncherResults(MaxLauncherResults),
    NotificationCorner(Corner),
    NotificationDuration(NotificationSeconds),
    MaxVisibleNotifications(MaxVisibleNotifications),
    QuietMode(bool),
    TimeFormat(TimeFormat),
    DateFormat(DateFormat),
    ReduceMotion(bool),
    KeyboardLayout(KeyboardLayout),
    Shortcut(Action, Shortcut),
}

impl Setting {
    #[must_use]
    pub const fn key(&self) -> SettingKey {
        match self {
            Self::Theme(_) => SettingKey::Theme,
            Self::Scale(_) => SettingKey::Scale,
            Self::TilingLayout(_) => SettingKey::TilingLayout,
            Self::FocusMode(_) => SettingKey::FocusMode,
            Self::MenuRow(_) => SettingKey::MenuRow,
            Self::MenuBarStart(_) => SettingKey::MenuBarStart,
            Self::MenuBarCenter(_) => SettingKey::MenuBarCenter,
            Self::MenuBarEnd(_) => SettingKey::MenuBarEnd,
            Self::WorkspaceHint(_) => SettingKey::WorkspaceHint,
            Self::MaxLauncherResults(_) => SettingKey::MaxLauncherResults,
            Self::NotificationCorner(_) => SettingKey::NotificationCorner,
            Self::NotificationDuration(_) => SettingKey::NotificationDuration,
            Self::MaxVisibleNotifications(_) => SettingKey::MaxVisibleNotifications,
            Self::QuietMode(_) => SettingKey::QuietMode,
            Self::TimeFormat(_) => SettingKey::TimeFormat,
            Self::DateFormat(_) => SettingKey::DateFormat,
            Self::ReduceMotion(_) => SettingKey::ReduceMotion,
            Self::KeyboardLayout(_) => SettingKey::KeyboardLayout,
            Self::Shortcut(action, _) => SettingKey::Shortcut(*action),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub theme: ThemeName,
    pub scale: Scale,
    pub tiling_layout: TilingLayout,
    pub focus_mode: FocusMode,
    pub menu_row: MenuRowMode,
    pub menu_bar_start: MenuBarItems,
    pub menu_bar_center: MenuBarItems,
    pub menu_bar_end: MenuBarItems,
    pub shows_workspace_hint: bool,
    pub max_launcher_results: MaxLauncherResults,
    pub notification_corner: Corner,
    pub notification_duration: NotificationSeconds,
    pub max_visible_notifications: MaxVisibleNotifications,
    pub is_quiet_mode_on: bool,
    pub time_format: TimeFormat,
    pub date_format: DateFormat,
    pub is_motion_reduced: bool,
    pub keyboard_layout: KeyboardLayout,
    pub shortcuts: ShortcutTable,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: ThemeName::default(),
            scale: Scale::default(),
            tiling_layout: TilingLayout::default(),
            focus_mode: FocusMode::default(),
            menu_row: MenuRowMode::default(),
            menu_bar_start: MenuBarItems::default_start(),
            menu_bar_center: MenuBarItems::default_center(),
            menu_bar_end: MenuBarItems::default_end(),
            shows_workspace_hint: true,
            max_launcher_results: const { MaxLauncherResults::new(8).unwrap() },
            notification_corner: Corner::default(),
            notification_duration: const { NotificationSeconds::new(6).unwrap() },
            max_visible_notifications: const { MaxVisibleNotifications::new(3).unwrap() },
            is_quiet_mode_on: false,
            time_format: TimeFormat::default(),
            date_format: DateFormat::default(),
            is_motion_reduced: false,
            keyboard_layout: KeyboardLayout::default(),
            shortcuts: ShortcutTable::default(),
        }
    }
}

impl Settings {
    #[must_use]
    pub fn get(&self, key: SettingKey) -> Setting {
        match key {
            SettingKey::Theme => Setting::Theme(self.theme.clone()),
            SettingKey::Scale => Setting::Scale(self.scale),
            SettingKey::TilingLayout => Setting::TilingLayout(self.tiling_layout),
            SettingKey::FocusMode => Setting::FocusMode(self.focus_mode),
            SettingKey::MenuRow => Setting::MenuRow(self.menu_row),
            SettingKey::MenuBarStart => Setting::MenuBarStart(self.menu_bar_start.clone()),
            SettingKey::MenuBarCenter => Setting::MenuBarCenter(self.menu_bar_center.clone()),
            SettingKey::MenuBarEnd => Setting::MenuBarEnd(self.menu_bar_end.clone()),
            SettingKey::WorkspaceHint => Setting::WorkspaceHint(self.shows_workspace_hint),
            SettingKey::MaxLauncherResults => {
                Setting::MaxLauncherResults(self.max_launcher_results)
            }
            SettingKey::NotificationCorner => Setting::NotificationCorner(self.notification_corner),
            SettingKey::NotificationDuration => {
                Setting::NotificationDuration(self.notification_duration)
            }
            SettingKey::MaxVisibleNotifications => {
                Setting::MaxVisibleNotifications(self.max_visible_notifications)
            }
            SettingKey::QuietMode => Setting::QuietMode(self.is_quiet_mode_on),
            SettingKey::TimeFormat => Setting::TimeFormat(self.time_format),
            SettingKey::DateFormat => Setting::DateFormat(self.date_format),
            SettingKey::ReduceMotion => Setting::ReduceMotion(self.is_motion_reduced),
            SettingKey::KeyboardLayout => Setting::KeyboardLayout(self.keyboard_layout),
            SettingKey::Shortcut(action) => Setting::Shortcut(action, self.shortcuts.get(action)),
        }
    }

    /// Only a [`Setting::Shortcut`] can give an error. [`ShortcutTable::set`]
    /// tells the state after the error.
    pub fn set(&mut self, setting: Setting) -> Result<(), ShortcutError> {
        match setting {
            Setting::Theme(name) => self.theme = name,
            Setting::Scale(scale) => self.scale = scale,
            Setting::TilingLayout(layout) => self.tiling_layout = layout,
            Setting::FocusMode(mode) => self.focus_mode = mode,
            Setting::MenuRow(mode) => self.menu_row = mode,
            Setting::MenuBarStart(items) => self.menu_bar_start = items,
            Setting::MenuBarCenter(items) => self.menu_bar_center = items,
            Setting::MenuBarEnd(items) => self.menu_bar_end = items,
            Setting::WorkspaceHint(is_on) => self.shows_workspace_hint = is_on,
            Setting::MaxLauncherResults(count) => self.max_launcher_results = count,
            Setting::NotificationCorner(corner) => self.notification_corner = corner,
            Setting::NotificationDuration(seconds) => self.notification_duration = seconds,
            Setting::MaxVisibleNotifications(count) => self.max_visible_notifications = count,
            Setting::QuietMode(is_on) => self.is_quiet_mode_on = is_on,
            Setting::TimeFormat(format) => self.time_format = format,
            Setting::DateFormat(format) => self.date_format = format,
            Setting::ReduceMotion(is_on) => self.is_motion_reduced = is_on,
            Setting::KeyboardLayout(layout) => self.keyboard_layout = layout,
            Setting::Shortcut(action, shortcut) => self.shortcuts.set(action, shortcut)?,
        }
        Ok(())
    }

    pub fn reset_all(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::MenuBarItem;

    fn changed_values() -> Vec<Setting> {
        vec![
            Setting::Theme(ThemeName::new("sage").unwrap()),
            Setting::Scale(Scale::Percent150),
            Setting::TilingLayout(TilingLayout::Column),
            Setting::FocusMode(FocusMode::Pointer),
            Setting::MenuRow(MenuRowMode::AfterAlt),
            Setting::MenuBarStart(MenuBarItems::new(vec![MenuBarItem::Workspaces]).unwrap()),
            Setting::MenuBarCenter(MenuBarItems::new(vec![]).unwrap()),
            Setting::MenuBarEnd(
                MenuBarItems::new(vec![MenuBarItem::Clock, MenuBarItem::KeyboardLayout]).unwrap(),
            ),
            Setting::WorkspaceHint(false),
            Setting::MaxLauncherResults(MaxLauncherResults::new(5).unwrap()),
            Setting::NotificationCorner(Corner::TopRight),
            Setting::NotificationDuration(NotificationSeconds::new(10).unwrap()),
            Setting::MaxVisibleNotifications(MaxVisibleNotifications::new(1).unwrap()),
            Setting::QuietMode(true),
            Setting::TimeFormat(TimeFormat::Hours12),
            Setting::DateFormat(DateFormat::YearMonthDay),
            Setting::ReduceMotion(true),
            Setting::KeyboardLayout(KeyboardLayout::Dvorak),
            Setting::Shortcut(Action::CloseWindow, "Super+'".parse().unwrap()),
        ]
    }

    pub(crate) fn changed_settings() -> Settings {
        let mut settings = Settings::default();
        for value in changed_values() {
            settings.set(value).unwrap();
        }
        settings
    }

    #[test]
    fn given_no_change_when_theme_and_menu_bar_read_then_design_defaults() {
        let settings = Settings::default();

        assert_eq!(settings.theme.as_str(), "light");
        assert_eq!(
            settings.menu_bar_start.as_slice(),
            [MenuBarItem::Launcher, MenuBarItem::Workspaces]
        );
        assert_eq!(
            settings.menu_bar_center.as_slice(),
            [MenuBarItem::WindowTitle]
        );
        assert_eq!(
            settings.menu_bar_end.as_slice(),
            [
                MenuBarItem::KeyboardLayout,
                MenuBarItem::Network,
                MenuBarItem::Sound,
                MenuBarItem::Battery,
                MenuBarItem::Notifications,
                MenuBarItem::Clock,
            ]
        );
    }

    #[test]
    fn given_each_key_when_written_and_parsed_then_equal() {
        for key in SettingKey::all() {
            assert_eq!(key.to_string().parse(), Ok(key));
        }
    }

    #[test]
    fn given_changed_setting_when_default_set_then_only_that_setting_has_default() {
        for value in changed_values() {
            let key = value.key();
            let mut settings = changed_settings();

            settings.set(key.default_value()).unwrap();

            assert_eq!(settings.get(key), Settings::default().get(key));
            settings.set(value).unwrap();
            assert_eq!(settings, changed_settings());
        }
    }

    #[test]
    fn given_changed_settings_when_all_reset_then_default() {
        let mut settings = changed_settings();

        settings.reset_all();

        assert_eq!(settings, Settings::default());
    }

    #[test]
    fn given_default_shortcut_with_other_owner_when_default_set_then_conflict_and_old_value() {
        let mut settings = Settings::default();
        let old = "Super+W".parse().unwrap();
        let default = Action::CloseWindow.default_shortcut();
        settings.shortcuts.set(Action::CloseWindow, old).unwrap();
        settings
            .shortcuts
            .set(Action::FillWorkspace, default)
            .unwrap();

        let result = settings.set(SettingKey::Shortcut(Action::CloseWindow).default_value());

        assert_eq!(
            result,
            Err(ShortcutError::Conflict {
                shortcut: default,
                owner: Action::FillWorkspace,
            })
        );
        assert_eq!(settings.shortcuts.get(Action::CloseWindow), old);
    }
}
