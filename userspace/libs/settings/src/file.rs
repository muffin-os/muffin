use std::collections::BTreeMap;
use std::error::Error;
use std::fmt;
use std::fs::File;
use std::io::{self, Write};
use std::path::Path;

use rust_yaml::{Value, Yaml};

use crate::{
    Choice, InvalidThemeName, MenuBarItem, MenuBarItems, ParseShortcutError, RangedNumber,
    RepeatedMenuBarItem, Setting, SettingKey, Settings, ShortcutError, ShortcutTable, ThemeName,
};

pub const SETTINGS_PATH: &str = "/etc/muffin/settings.yaml";

#[derive(Debug, Default, PartialEq, Eq)]
pub struct LoadedSettings {
    pub settings: Settings,
    /// Each setting with a refused value has its default in `settings`.
    pub refused: Vec<RefusedValue>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct RefusedValue {
    pub key: SettingKey,
    pub reason: ValueError,
}

impl fmt::Display for RefusedValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.key, self.reason)
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ValueError {
    IncorrectType { expected: &'static str },
    UnknownChoice(String),
    OutOfRange { min: u32, max: u32 },
    ThemeName(InvalidThemeName),
    RepeatedItem(RepeatedMenuBarItem),
    ShortcutForm(ParseShortcutError),
    Shortcut(ShortcutError),
}

impl fmt::Display for ValueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IncorrectType { expected } => write!(f, "the value is not {expected}"),
            Self::UnknownChoice(value) => write!(f, "the setting has no value \"{value}\""),
            Self::OutOfRange { min, max } => write!(f, "the value is not from {min} to {max}"),
            Self::ThemeName(error) => error.fmt(f),
            Self::RepeatedItem(error) => error.fmt(f),
            Self::ShortcutForm(error) => error.fmt(f),
            Self::Shortcut(error) => error.fmt(f),
        }
    }
}

#[derive(Debug)]
pub enum LoadError {
    Io(io::Error),
    Yaml(Box<rust_yaml::Error>),
    NotAMapping,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Yaml(error) => error.fmt(f),
            Self::NotAMapping => f.write_str("the file is not a mapping"),
        }
    }
}

impl Error for LoadError {}

impl Settings {
    /// A setting that the file does not have gets its default, and a file that
    /// does not exist gives all defaults. An unknown key has no effect.
    pub fn load(path: &Path) -> Result<LoadedSettings, LoadError> {
        match std::fs::read_to_string(path) {
            Ok(text) => LoadedSettings::from_yaml(&text),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(LoadedSettings::default()),
            Err(error) => Err(LoadError::Io(error)),
        }
    }

    /// The file gets only the settings that are different from their defaults.
    /// A process that reads the file at the same time can see a part of the
    /// text.
    pub fn store(&self, path: &Path) -> io::Result<()> {
        // The kernel has no `rename`, so we cannot write a second file and put
        // it in the place of the old one.
        let mut file = File::create(path)?;
        file.write_all(self.to_yaml().as_bytes())?;
        file.sync_all()
    }

    fn to_yaml(&self) -> String {
        let defaults = Self::default();
        SettingKey::all()
            .map(|key| (key, self.get(key)))
            .filter(|(key, value)| *value != defaults.get(*key))
            .map(|(key, value)| format!("{key}: {}\n", value.to_yaml()))
            .collect()
    }
}

impl LoadedSettings {
    fn from_yaml(text: &str) -> Result<Self, LoadError> {
        let mut loaded = Self::default();
        let mut shortcut_changes = BTreeMap::new();
        let values = match Yaml::new()
            .load_str(text)
            .map_err(|error| LoadError::Yaml(Box::new(error)))?
        {
            Value::Mapping(values) => values,
            // YAML has this value for a file that is empty or has only comments.
            Value::Null => return Ok(loaded),
            _ => return Err(LoadError::NotAMapping),
        };
        for key in SettingKey::all() {
            let Some(value) = values.get(&Value::String(key.to_string())) else {
                continue;
            };
            let result = match Setting::from_yaml(key, value) {
                Ok(Setting::Shortcut(action, shortcut)) => {
                    shortcut_changes.insert(action, shortcut);
                    Ok(())
                }
                Ok(setting) => loaded.settings.set(setting).map_err(ValueError::Shortcut),
                Err(reason) => Err(reason),
            };
            if let Err(reason) = result {
                loaded.refused.push(RefusedValue { key, reason });
            }
        }
        let (shortcuts, refused_shortcuts) = ShortcutTable::from_changes(shortcut_changes);
        loaded.settings.shortcuts = shortcuts;
        loaded.refused.extend(
            refused_shortcuts
                .into_iter()
                .map(|(action, error)| RefusedValue {
                    key: SettingKey::Shortcut(action),
                    reason: ValueError::Shortcut(error),
                }),
        );
        Ok(loaded)
    }
}

impl Setting {
    fn from_yaml(key: SettingKey, value: &Value) -> Result<Self, ValueError> {
        Ok(match key {
            SettingKey::Theme => {
                let name = parse_text(value)?;
                Self::Theme(ThemeName::new(name).map_err(ValueError::ThemeName)?)
            }
            SettingKey::Scale => Self::Scale(parse_choice(value)?),
            SettingKey::TilingLayout => Self::TilingLayout(parse_choice(value)?),
            SettingKey::FocusMode => Self::FocusMode(parse_choice(value)?),
            SettingKey::MenuRow => Self::MenuRow(parse_choice(value)?),
            SettingKey::MenuBarStart => Self::MenuBarStart(parse_items(value)?),
            SettingKey::MenuBarCenter => Self::MenuBarCenter(parse_items(value)?),
            SettingKey::MenuBarEnd => Self::MenuBarEnd(parse_items(value)?),
            SettingKey::WorkspaceHint => Self::WorkspaceHint(parse_bool(value)?),
            SettingKey::MaxLauncherResults => Self::MaxLauncherResults(parse_number(value)?),
            SettingKey::NotificationCorner => Self::NotificationCorner(parse_choice(value)?),
            SettingKey::NotificationDuration => Self::NotificationDuration(parse_number(value)?),
            SettingKey::MaxVisibleNotifications => {
                Self::MaxVisibleNotifications(parse_number(value)?)
            }
            SettingKey::QuietMode => Self::QuietMode(parse_bool(value)?),
            SettingKey::TimeFormat => Self::TimeFormat(parse_choice(value)?),
            SettingKey::DateFormat => Self::DateFormat(parse_choice(value)?),
            SettingKey::ReduceMotion => Self::ReduceMotion(parse_bool(value)?),
            SettingKey::KeyboardLayout => Self::KeyboardLayout(parse_choice(value)?),
            SettingKey::Shortcut(action) => {
                let shortcut = parse_text(value)?
                    .parse()
                    .map_err(ValueError::ShortcutForm)?;
                Self::Shortcut(action, shortcut)
            }
        })
    }

    fn to_yaml(&self) -> String {
        match self {
            Self::Theme(name) => yaml_string(name.as_str()),
            Self::Scale(choice) => choice.id().to_owned(),
            Self::TilingLayout(choice) => choice.id().to_owned(),
            Self::FocusMode(choice) => choice.id().to_owned(),
            Self::MenuRow(choice) => choice.id().to_owned(),
            Self::MenuBarStart(items) | Self::MenuBarCenter(items) | Self::MenuBarEnd(items) => {
                let ids: Vec<&str> = items.as_slice().iter().map(|item| item.id()).collect();
                format!("[{}]", ids.join(", "))
            }
            Self::WorkspaceHint(is_on) | Self::QuietMode(is_on) | Self::ReduceMotion(is_on) => {
                is_on.to_string()
            }
            Self::MaxLauncherResults(number) => number.get().to_string(),
            Self::NotificationCorner(choice) => choice.id().to_owned(),
            Self::NotificationDuration(number) => number.get().to_string(),
            Self::MaxVisibleNotifications(number) => number.get().to_string(),
            Self::TimeFormat(choice) => choice.id().to_owned(),
            Self::DateFormat(choice) => choice.id().to_owned(),
            Self::KeyboardLayout(choice) => choice.id().to_owned(),
            Self::Shortcut(_, shortcut) => yaml_string(&shortcut.to_string()),
        }
    }
}

fn parse_text(value: &Value) -> Result<&str, ValueError> {
    match value {
        Value::String(text) => Ok(text),
        _ => Err(ValueError::IncorrectType { expected: "a text" }),
    }
}

fn parse_bool(value: &Value) -> Result<bool, ValueError> {
    match value {
        Value::Bool(value) => Ok(*value),
        _ => Err(ValueError::IncorrectType {
            expected: "true or false",
        }),
    }
}

fn parse_choice<T: Choice>(value: &Value) -> Result<T, ValueError> {
    let id = match value {
        // YAML reads an id such as `125` as a number.
        Value::Int(number) => &number.to_string(),
        _ => parse_text(value)?,
    };
    T::from_id(id).ok_or_else(|| ValueError::UnknownChoice(id.to_owned()))
}

fn parse_number<const MIN: u32, const MAX: u32>(
    value: &Value,
) -> Result<RangedNumber<MIN, MAX>, ValueError> {
    let Value::Int(number) = value else {
        return Err(ValueError::IncorrectType {
            expected: "a whole number",
        });
    };
    u32::try_from(*number)
        .ok()
        .and_then(RangedNumber::new)
        .ok_or(ValueError::OutOfRange { min: MIN, max: MAX })
}

fn parse_items(value: &Value) -> Result<MenuBarItems, ValueError> {
    let Value::Sequence(values) = value else {
        return Err(ValueError::IncorrectType { expected: "a list" });
    };
    let items: Vec<MenuBarItem> = values.iter().map(parse_choice).collect::<Result<_, _>>()?;
    MenuBarItems::new(items).map_err(ValueError::RepeatedItem)
}

fn yaml_string(text: &str) -> String {
    // YAML also needs an escape for a control character. `ThemeName::new`
    // refuses control characters, and `Shortcut` writes none.
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs};

    use super::*;
    use crate::settings::tests::changed_settings;
    use crate::{Action, Scale};

    fn test_path(name: &str) -> PathBuf {
        PathBuf::from(env::var_os("TEST_TMPDIR").unwrap()).join(name)
    }

    fn load_text(text: &str) -> LoadedSettings {
        LoadedSettings::from_yaml(text).unwrap()
    }

    #[test]
    fn given_no_file_when_loaded_then_defaults() {
        let loaded = Settings::load(&test_path("absent.yaml")).unwrap();

        assert_eq!(loaded.settings, Settings::default());
        assert_eq!(loaded.refused, []);
    }

    #[test]
    fn given_changed_settings_when_stored_and_loaded_then_equal() {
        let path = test_path("changed.yaml");
        let settings = changed_settings();

        settings.store(&path).unwrap();
        let loaded = Settings::load(&path).unwrap();

        assert_eq!(loaded.refused, []);
        assert_eq!(loaded.settings, settings);
    }

    #[test]
    fn given_long_file_when_defaults_stored_then_no_old_value_stays() {
        let path = test_path("reset.yaml");
        fs::write(&path, "theme: dark\nscale: 200\n").unwrap();

        Settings::default().store(&path).unwrap();

        assert_eq!(Settings::load(&path).unwrap().settings, Settings::default());
    }

    #[test]
    fn given_one_change_when_stored_then_file_has_only_that_key() {
        let path = test_path("one.yaml");
        let settings = Settings {
            scale: Scale::Percent125,
            ..Settings::default()
        };

        settings.store(&path).unwrap();

        assert_eq!(fs::read_to_string(&path).unwrap(), "scale: 125\n");
    }

    #[test]
    fn given_theme_name_with_yaml_meaning_when_stored_and_loaded_then_equal() {
        for name in [
            "true", "null", "123", "0x10", "a: b", "a #b", "- a", "\"a\"", "a\\n", " a ", "é", "~",
        ] {
            let settings = Settings {
                theme: ThemeName::new(name).unwrap(),
                ..Settings::default()
            };

            let loaded = load_text(&settings.to_yaml());

            assert_eq!(loaded.settings.theme.as_str(), name);
        }
    }

    #[test]
    fn given_each_character_key_when_stored_and_loaded_then_equal() {
        for character in "A0-=[]\\;'`,./".chars() {
            let mut settings = Settings::default();
            let shortcut = format!("Ctrl+Alt+{character}").parse().unwrap();
            settings.shortcuts.set(Action::Cancel, shortcut).unwrap();
            let bare = character.to_string().parse().unwrap();
            settings
                .shortcuts
                .set(Action::ActivateControl, bare)
                .unwrap();

            let loaded = load_text(&settings.to_yaml());

            assert_eq!(loaded.settings, settings);
        }
    }

    #[test]
    fn given_unknown_key_when_loaded_then_ignored() {
        let loaded = load_text("future.setting: [1, 2]\n7: x\nscale: 150\n");

        assert_eq!(loaded.settings.scale, Scale::Percent150);
        assert_eq!(loaded.refused, []);
    }

    #[test]
    fn given_empty_file_or_comment_when_loaded_then_defaults() {
        for text in ["", "\n", "# No changes.\n"] {
            assert_eq!(load_text(text).settings, Settings::default(), "{text:?}");
        }
    }

    #[test]
    fn given_file_that_is_no_mapping_when_loaded_then_error() {
        assert!(matches!(
            LoadedSettings::from_yaml("- a\n"),
            Err(LoadError::NotAMapping)
        ));
        assert!(matches!(
            LoadedSettings::from_yaml("theme: [dark"),
            Err(LoadError::Yaml(_))
        ));
    }

    #[test]
    fn given_values_that_are_not_permitted_when_loaded_then_refused_and_others_apply() {
        let loaded = load_text(
            "theme: ../passwd\n\
             scale: 110\n\
             window.focus: 1.5\n\
             menu-bar.end: [clock, clock]\n\
             workspace.hint: hidden\n\
             launcher.results: 0\n\
             notification.limit: -1\n\
             notification.time: 12\n\
             shortcut.close-window: Super+Ctrl+Alt+Q\n\
             shortcut.fill-workspace: Super+R\n",
        );

        let refused: Vec<String> = loaded.refused.iter().map(ToString::to_string).collect();
        assert_eq!(
            refused,
            [
                "theme: a theme name must have a character, must not start with \".\", \
                 and must not contain \"/\" or a control character",
                "scale: the setting has no value \"110\"",
                "window.focus: the value is not a text",
                "menu-bar.end: the zone has the item \"clock\" two times",
                "workspace.hint: the value is not true or false",
                "launcher.results: the value is not from 3 to 12",
                "notification.limit: the value is not from 1 to 6",
                "shortcut.close-window: the shortcut has more than 2 modifier keys",
                "shortcut.fill-workspace: Super+R is the shortcut of \
                 \"Change the size of the window\"",
            ]
        );
        let expected = Settings {
            notification_duration: RangedNumber::new(12).unwrap(),
            ..Settings::default()
        };
        assert_eq!(loaded.settings, expected);
    }
}
