use std::fs;
use std::path::{Path, PathBuf};

use muffin_settings::{SETTINGS_PATH, Settings};
use muffin_theme::{Base, RefusedTheme, Theme, ThemeError};

use crate::style::Appearance;

pub const THEMES_DIR: &str = "/etc/muffin/themes";
const THEME_FILE_SUFFIX: &str = ".yaml";

#[derive(Debug, Clone)]
pub struct ThemeSource {
    settings_file: PathBuf,
    themes_directory: PathBuf,
}

impl ThemeSource {
    #[must_use]
    pub fn system() -> Self {
        Self::new(SETTINGS_PATH, THEMES_DIR)
    }

    #[must_use]
    pub fn new(settings_file: impl Into<PathBuf>, themes_directory: impl Into<PathBuf>) -> Self {
        Self {
            settings_file: settings_file.into(),
            themes_directory: themes_directory.into(),
        }
    }

    /// Prints one line for each value that it refuses. A refused setting gets its default. In place
    /// of a theme that breaks the rules of the design, the appearance has the base of that theme.
    /// In place of a theme file that is not readable, it has the default base.
    #[must_use]
    pub fn load(&self) -> Appearance {
        let settings = load_settings(&self.settings_file);
        let name = settings.theme.as_str();
        let theme = match Base::from_name(name) {
            Some(base) => Theme::built_in(base),
            None => load_custom_theme(&self.themes_directory, name).unwrap_or_else(|unusable| {
                for reason in unusable.reason_lines() {
                    println!("theme: refused {name}: {reason}");
                }
                Theme::built_in(unusable.base())
            }),
        };
        Appearance { settings, theme }
    }
}

fn load_settings(file: &Path) -> Settings {
    match Settings::load(file) {
        Ok(loaded) => {
            for value in loaded.refused {
                println!("settings: refused {value}");
            }
            loaded.settings
        }
        Err(error) => {
            println!(
                "settings: refused {}: {}",
                file.display(),
                one_line(&error.to_string())
            );
            Settings::default()
        }
    }
}

#[derive(Debug)]
pub enum UnusableTheme {
    Unreadable { reason: String },
    BreaksRules(RefusedTheme),
}

impl UnusableTheme {
    /// A reason can have more than one line.
    #[must_use]
    pub fn reasons(&self) -> Vec<String> {
        match self {
            Self::Unreadable { reason } => vec![reason.clone()],
            Self::BreaksRules(theme) => {
                theme.violations().iter().map(ToString::to_string).collect()
            }
        }
    }

    fn reason_lines(&self) -> Vec<String> {
        self.reasons()
            .iter()
            .map(|reason| one_line(reason))
            .collect()
    }

    /// The system shows the built-in theme of this base in place of the custom theme.
    #[must_use]
    pub fn base(&self) -> Base {
        match self {
            Self::Unreadable { .. } => Base::default(),
            Self::BreaksRules(theme) => theme.base(),
        }
    }
}

#[must_use]
pub fn theme_file(directory: &Path, theme_name: &str) -> PathBuf {
    directory.join(format!("{theme_name}{THEME_FILE_SUFFIX}"))
}

/// Returns `None` for a file that is not a theme file.
#[must_use]
pub fn theme_name(file_name: &str) -> Option<&str> {
    file_name.strip_suffix(THEME_FILE_SUFFIX)
}

pub fn load_custom_theme(directory: &Path, name: &str) -> Result<Theme, UnusableTheme> {
    let file = theme_file(directory, name);
    let yaml = fs::read_to_string(&file).map_err(|error| UnusableTheme::Unreadable {
        reason: format!("{}: {error}", file.display()),
    })?;
    Theme::from_yaml(&yaml).map_err(|error| match error {
        ThemeError::Malformed(reason) => UnusableTheme::Unreadable { reason },
        ThemeError::Refused(theme) => UnusableTheme::BreaksRules(theme),
    })
}

fn one_line(text: &str) -> String {
    // The YAML parser gives errors with more than one line, but the console gets
    // one line for each refused value.
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use std::env;

    use muffin_settings::Scale;

    use super::*;

    fn source_with_theme_mine(directory_name: &str, settings: &str, theme: &str) -> ThemeSource {
        let directory = PathBuf::from(env::var_os("TEST_TMPDIR").unwrap()).join(directory_name);
        fs::create_dir_all(&directory).unwrap();
        fs::write(directory.join("settings.yaml"), settings).unwrap();
        fs::write(directory.join("mine.yaml"), theme).unwrap();
        ThemeSource::new(directory.join("settings.yaml"), directory)
    }

    #[test]
    fn given_no_files_when_loaded_then_defaults_of_the_design() {
        let appearance = ThemeSource::new("/nonexistent/settings.yaml", "/nonexistent").load();

        assert_eq!(appearance.settings, Settings::default());
        assert_eq!(appearance.theme, Theme::built_in(Base::Light));
    }

    #[test]
    fn given_dark_in_the_settings_when_loaded_then_dark_theme_and_other_settings() {
        let appearance = source_with_theme_mine("dark", "theme: dark\nscale: 150\n", "").load();

        assert_eq!(appearance.theme, Theme::built_in(Base::Dark));
        assert_eq!(appearance.settings.scale, Scale::Percent150);
    }

    #[test]
    fn given_theme_file_when_loaded_then_custom_theme() {
        let yaml = "name: Mine\nbase: dark\naccent: sky\n";

        let appearance = source_with_theme_mine("custom", "theme: mine\n", yaml).load();

        assert_eq!(appearance.theme, Theme::from_yaml(yaml).unwrap());
    }

    #[test]
    fn given_theme_that_breaks_rules_when_loaded_then_base_theme_and_each_rule() {
        let source = source_with_theme_mine(
            "refused",
            "theme: mine\n",
            "name: x\nbase: dark\ntokens: { size.row: 20, time.fade: 200 }\n",
        );

        assert_eq!(source.load().theme, Theme::built_in(Base::Dark));
        let unusable = load_custom_theme(&source.themes_directory, "mine").unwrap_err();
        assert_eq!(unusable.base(), Base::Dark);
        let reasons = unusable.reason_lines();
        assert_eq!(reasons.len(), 2, "{unusable:?}");
        assert!(reasons[0].starts_with("size.row: "), "{unusable:?}");
        assert!(reasons[1].starts_with("time.fade: "), "{unusable:?}");
    }

    #[test]
    fn given_unreadable_theme_when_loaded_then_light_theme_and_one_line() {
        let source = source_with_theme_mine("malformed", "theme: mine\n", "name: [\n");

        assert_eq!(source.load().theme, Theme::built_in(Base::Light));
        for name in ["mine", "absent"] {
            let unusable = load_custom_theme(&source.themes_directory, name).unwrap_err();
            assert!(
                matches!(unusable, UnusableTheme::Unreadable { .. }),
                "{unusable:?}"
            );
            assert_eq!(unusable.base(), Base::Light);
            let reasons = unusable.reason_lines();
            assert_eq!(reasons.len(), 1, "{unusable:?}");
            assert!(!reasons[0].contains('\n'), "{unusable:?}");
        }
    }

    #[test]
    fn given_damaged_settings_file_when_loaded_then_default_settings() {
        let appearance = source_with_theme_mine("settings", "theme: [dark\n", "").load();

        assert_eq!(appearance.settings, Settings::default());
    }
}
