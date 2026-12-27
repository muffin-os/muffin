use std::borrow::Cow;
use std::fs;
use std::path::{Path, PathBuf};

use muffin_settings::ThemeName;
use muffin_theme::{Base, Focus, Hue, PaletteColor, Role, Step, Theme};
use muffin_ui::theme_source::{UnusableTheme, load_custom_theme, theme_file, theme_name};

use crate::store::ApplyError;

const CUSTOM_THEME: &str = "custom";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accent {
    Hue(Hue),
    CustomColor,
}

impl Accent {
    fn of(theme: &Theme) -> Self {
        let color = theme.color(Role::Accent, Focus::Focused);
        Hue::ALL
            .into_iter()
            .find(|&hue| PaletteColor::Pastel(hue, Step::S300).rgb() == color)
            .map_or(Self::CustomColor, Self::Hue)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Hue(Hue::Peach) => "Peach",
            Self::Hue(Hue::Rose) => "Rose",
            Self::Hue(Hue::Butter) => "Butter",
            Self::Hue(Hue::Sage) => "Sage",
            Self::Hue(Hue::Sky) => "Sky",
            Self::Hue(Hue::Lavender) => "Lavender",
            Self::CustomColor => "Other",
        }
    }
}

pub struct ThemeChoice {
    pub name: ThemeName,
    theme: Result<Theme, UnusableTheme>,
}

impl ThemeChoice {
    fn built_in(base: Base) -> Self {
        Self {
            name: ThemeName::new(base.name()).expect("the name of a built-in theme is permitted"),
            theme: Ok(Theme::built_in(base)),
        }
    }

    fn read(directory: &Path, name: ThemeName) -> Self {
        let theme = load_custom_theme(directory, name.as_str());
        Self { name, theme }
    }

    pub fn label(&self) -> &str {
        match (Base::from_name(self.name.as_str()), &self.theme) {
            (Some(Base::Light), _) => "Light",
            (Some(Base::Dark), _) => "Dark",
            (None, Ok(theme)) => theme.name(),
            (None, Err(UnusableTheme::BreaksRules(refused))) => refused.name(),
            (None, Err(UnusableTheme::Unreadable { .. })) => self.name.as_str(),
        }
    }

    pub fn refusal(&self) -> Option<&UnusableTheme> {
        self.theme.as_ref().err()
    }

    fn theme_shown_by_system(&self) -> Cow<'_, Theme> {
        match &self.theme {
            Ok(theme) => Cow::Borrowed(theme),
            Err(refusal) => Cow::Owned(Theme::built_in(refusal.base())),
        }
    }
}

pub struct Themes {
    directory: PathBuf,
    choices: Vec<ThemeChoice>,
}

impl Themes {
    pub fn read(directory: PathBuf, selected: &ThemeName) -> Self {
        let mut themes = Self {
            directory,
            choices: Vec::new(),
        };
        themes.reload(selected);
        themes
    }

    pub fn reload(&mut self, selected: &ThemeName) {
        let entries = fs::read_dir(&self.directory).into_iter().flatten();
        let mut names: Vec<String> = entries
            .filter_map(|entry| {
                let file_name = entry.ok()?.file_name().into_string().ok()?;
                theme_name(&file_name).map(ToOwned::to_owned)
            })
            // The page must show the selected theme, also if its file is absent.
            .chain([selected.as_str().to_owned()])
            // The system ignores a file with the name of a built-in theme.
            .filter(|name| Base::from_name(name).is_none())
            .collect();
        names.sort();
        names.dedup();
        let custom = names
            .into_iter()
            .filter_map(|name| ThemeName::new(name).ok())
            .map(|name| ThemeChoice::read(&self.directory, name));
        let built_in = Base::ALL.into_iter().map(ThemeChoice::built_in);
        self.choices = built_in.chain(custom).collect();
    }

    pub fn choices(&self) -> &[ThemeChoice] {
        &self.choices
    }

    pub fn accent(&self, name: &ThemeName) -> Accent {
        Accent::of(&self.theme_shown_by_system(name))
    }

    fn theme_shown_by_system(&self, name: &ThemeName) -> Cow<'_, Theme> {
        let choice = self.choices.iter().find(|choice| choice.name == *name);
        choice.map_or_else(
            || Cow::Owned(Theme::default()),
            ThemeChoice::theme_shown_by_system,
        )
    }

    pub fn write_custom(&self, base_of: &ThemeName, accent: Hue) -> Result<ThemeName, ApplyError> {
        let name = ThemeName::new(CUSTOM_THEME).expect("the name of the custom theme is permitted");
        let base = self.theme_shown_by_system(base_of).base();
        let text = format!(
            "name: Custom\nbase: {}\naccent: {}\n",
            base.name(),
            accent.name()
        );
        let file = theme_file(&self.directory, name.as_str());
        fs::write(file, text).map_err(|reason| ApplyError::NotStored {
            directory: self.directory.clone(),
            reason,
        })?;
        Ok(name)
    }
}
