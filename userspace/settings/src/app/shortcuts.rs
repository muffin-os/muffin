use std::borrow::Cow;
use std::sync::LazyLock;

use muffin_settings::{
    Action, ActionGroup, Choice, Key, KeyCharacter, Modifier, Modifiers, NamedKey, Shortcut,
};
use muffin_ui::format;

pub static KEY_OPTIONS: LazyLock<Vec<(Key, Cow<'static, str>)>> = LazyLock::new(|| {
    let punctuation = ('!'..='~').filter(|character| !character.is_ascii_alphanumeric());
    let characters = ('A'..='Z').chain('0'..='9').chain(punctuation);
    let characters = characters.filter_map(KeyCharacter::new).map(Key::Character);
    let named_keys = NamedKey::ALL.iter().copied().map(Key::Named);
    characters
        .chain(named_keys)
        .map(|key| (key, key_label(key)))
        .collect()
});

fn key_label(key: Key) -> Cow<'static, str> {
    match key {
        // The writing rules permit no period at the end of a label.
        Key::Character(character) if character.get() == '.' => Cow::Borrowed("Period (.)"),
        _ => format::key(key),
    }
}

static MODIFIER_OPTIONS: LazyLock<Vec<(Modifiers, String)>> = LazyLock::new(|| {
    let one = Modifier::ALL.iter().map(|&key| Modifiers::one(key));
    let two = Modifier::ALL
        .iter()
        .enumerate()
        .flat_map(|(index, &first)| {
            let later = Modifier::ALL[index + 1..].iter();
            later.filter_map(move |&second| Modifiers::one(first).with(second))
        });
    [Modifiers::NONE]
        .into_iter()
        .chain(one)
        .chain(two)
        .map(|modifiers| (modifiers, modifiers_label(modifiers)))
        .collect()
});

pub fn permitted_modifiers(
    group: ActionGroup,
) -> impl Iterator<Item = &'static (Modifiers, String)> {
    let needs_super = group != ActionGroup::Application;
    let options = MODIFIER_OPTIONS.iter();
    options.filter(move |(modifiers, _)| modifiers.contains(Modifier::Super) == needs_super)
}

fn modifiers_label(modifiers: Modifiers) -> String {
    if modifiers == Modifiers::NONE {
        return "None".to_owned();
    }
    let names: Vec<&str> = modifiers.iter().map(Modifier::id).collect();
    names.join("+")
}

pub const fn group_title(group: ActionGroup) -> &'static str {
    match group {
        ActionGroup::Windows => "Shortcuts for windows",
        ActionGroup::Workspaces => "Shortcuts for workspaces",
        ActionGroup::System => "Shortcuts for the system",
        ActionGroup::Application => "Shortcuts for each application",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RefusedShortcut {
    pub action: Action,
    pub shortcut: Shortcut,
    pub owner: Action,
}

impl RefusedShortcut {
    pub fn message(&self, kept: Shortcut) -> String {
        format!(
            "{} is the shortcut of \"{}\". This command keeps {}.",
            format::shortcut(self.shortcut),
            self.owner.label(),
            format::shortcut(kept),
        )
    }
}
