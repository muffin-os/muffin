use crate::{Choice, RangedNumber, Setting, SettingKey};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingKind {
    Toggle {
        off: Setting,
        on: Setting,
    },
    Select(Vec<SelectOption>),
    Slider {
        unit: Option<&'static str>,
        /// The steps are in the order of their numbers.
        steps: Vec<SliderStep>,
    },
    Theme,
    MenuBarItems,
    Shortcut,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub label: &'static str,
    pub value: Setting,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SliderStep {
    pub number: u32,
    pub value: Setting,
}

impl SettingKey {
    #[must_use]
    pub fn kind(self) -> SettingKind {
        match self {
            Self::Theme => SettingKind::Theme,
            Self::Scale => select(Setting::Scale),
            Self::TilingLayout => select(Setting::TilingLayout),
            Self::FocusMode => select(Setting::FocusMode),
            Self::MenuRow => select(Setting::MenuRow),
            Self::MenuBarStart | Self::MenuBarCenter | Self::MenuBarEnd => {
                SettingKind::MenuBarItems
            }
            Self::WorkspaceHint => toggle(Setting::WorkspaceHint),
            Self::MaxLauncherResults => slider(None, Setting::MaxLauncherResults),
            Self::NotificationCorner => select(Setting::NotificationCorner),
            Self::NotificationDuration => slider(Some("s"), Setting::NotificationDuration),
            Self::MaxVisibleNotifications => slider(None, Setting::MaxVisibleNotifications),
            Self::QuietMode => toggle(Setting::QuietMode),
            Self::TimeFormat => select(Setting::TimeFormat),
            Self::DateFormat => select(Setting::DateFormat),
            Self::ReduceMotion => toggle(Setting::ReduceMotion),
            Self::KeyboardLayout => select(Setting::KeyboardLayout),
            Self::Shortcut(_) => SettingKind::Shortcut,
        }
    }
}

fn toggle(setting: fn(bool) -> Setting) -> SettingKind {
    SettingKind::Toggle {
        off: setting(false),
        on: setting(true),
    }
}

fn select<T: Choice>(setting: fn(T) -> Setting) -> SettingKind {
    let options = T::ALL.iter().map(|&choice| SelectOption {
        label: choice.label(),
        value: setting(choice),
    });
    SettingKind::Select(options.collect())
}

fn slider<const MIN: u32, const MAX: u32>(
    unit: Option<&'static str>,
    setting: fn(RangedNumber<MIN, MAX>) -> Setting,
) -> SettingKind {
    let steps = RangedNumber::all().map(|number| SliderStep {
        number: number.get(),
        value: setting(number),
    });
    SettingKind::Slider {
        unit,
        steps: steps.collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labeled_values(kind: &SettingKind) -> Vec<(String, Setting)> {
        match kind {
            SettingKind::Toggle { off, on } => {
                vec![("Off".into(), off.clone()), ("On".into(), on.clone())]
            }
            SettingKind::Select(options) => options
                .iter()
                .map(|option| (option.label.to_owned(), option.value.clone()))
                .collect(),
            SettingKind::Slider { steps, .. } => steps
                .iter()
                .map(|step| (step.number.to_string(), step.value.clone()))
                .collect(),
            SettingKind::Theme | SettingKind::MenuBarItems | SettingKind::Shortcut => {
                panic!("the catalogue does not list the values of {kind:?}")
            }
        }
    }

    #[test]
    fn given_design_defaults_when_catalogue_read_then_shown_default_is_equal() {
        let expected = [
            (SettingKey::Scale, "100 %"),
            (SettingKey::TilingLayout, "Dwindle"),
            (SettingKey::FocusMode, "On a press"),
            (SettingKey::MenuRow, "Always"),
            (SettingKey::WorkspaceHint, "On"),
            (SettingKey::MaxLauncherResults, "8"),
            (SettingKey::NotificationCorner, "Bottom left"),
            (SettingKey::NotificationDuration, "6"),
            (SettingKey::MaxVisibleNotifications, "3"),
            (SettingKey::QuietMode, "Off"),
            (SettingKey::TimeFormat, "24 hours"),
            (SettingKey::DateFormat, "Wed 23 Dec"),
            (SettingKey::ReduceMotion, "Off"),
            (SettingKey::KeyboardLayout, "US"),
        ];

        for (key, label) in expected {
            let default = key.default_value();
            let shown: Vec<String> = labeled_values(&key.kind())
                .into_iter()
                .filter(|(_, value)| *value == default)
                .map(|(label, _)| label)
                .collect();
            assert_eq!(shown, [label], "{key}");
        }
    }

    #[test]
    fn given_design_values_when_catalogue_read_then_shown_values_are_equal() {
        let expected: [(SettingKey, &[&str]); 2] = [
            (
                SettingKey::Scale,
                &["100 %", "125 %", "150 %", "175 %", "200 %"],
            ),
            (SettingKey::KeyboardLayout, &["US", "Dvorak"]),
        ];

        for (key, labels) in expected {
            let shown: Vec<String> = labeled_values(&key.kind())
                .into_iter()
                .map(|(label, _)| label)
                .collect();
            assert_eq!(shown, labels, "{key}");
        }
    }
}
