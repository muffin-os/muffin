use std::error::Error;
use std::fmt;
use std::str::FromStr;

use crate::Choice;
use crate::choice::choices;

choices! {
    /// The text form of a shortcut gives its modifier keys in the order of the
    /// variants.
    pub enum Modifier {
        Super = "Super",
        Ctrl = "Ctrl",
        Alt = "Alt",
        Shift = "Shift",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Modifiers(u8);

impl Modifiers {
    pub const NONE: Self = Self(0);

    // `docs/design/behaviors/keyboard.md` gives this rule.
    pub const MAX_COUNT: u32 = 2;

    #[must_use]
    pub const fn one(modifier: Modifier) -> Self {
        Self(Self::bit(modifier))
    }

    /// Returns `None` if the set then has more than [`Self::MAX_COUNT`] keys.
    #[must_use]
    pub const fn with(self, modifier: Modifier) -> Option<Self> {
        let bits = self.0 | Self::bit(modifier);
        if bits.count_ones() > Self::MAX_COUNT {
            return None;
        }
        Some(Self(bits))
    }

    #[must_use]
    pub const fn contains(self, modifier: Modifier) -> bool {
        self.0 & Self::bit(modifier) != 0
    }

    pub fn iter(self) -> impl Iterator<Item = Modifier> {
        Modifier::ALL
            .iter()
            .copied()
            .filter(move |&modifier| self.contains(modifier))
    }

    const fn bit(modifier: Modifier) -> u8 {
        1 << modifier as u8
    }
}

/// The character of a letter key is the capital letter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KeyCharacter(char);

impl KeyCharacter {
    /// Returns `Some` for a letter from A to Z, for a digit, and for a
    /// punctuation character that a US keyboard gives without `Shift`. A small
    /// letter gives the same key as its capital letter. The space key is
    /// [`NamedKey::Space`].
    #[must_use]
    pub const fn new(character: char) -> Option<Self> {
        match character.to_ascii_uppercase() {
            capital @ ('A'..='Z'
            | '0'..='9'
            | '-'
            | '='
            | '['
            | ']'
            | '\\'
            | ';'
            | '\''
            | '`'
            | ','
            | '.'
            | '/') => Some(Self(capital)),
            _ => None,
        }
    }

    pub(crate) const fn last_digit_of(number: u8) -> Self {
        Self((b'0' + number % 10) as char)
    }

    #[must_use]
    pub const fn get(self) -> char {
        self.0
    }
}

choices! {
    pub enum NamedKey {
        Space = "Space",
        Enter = "Enter",
        Esc = "Esc",
        Tab = "Tab",
        Backspace = "Backspace",
        Delete = "Delete" => "Del",
        Left = "Left",
        Right = "Right",
        Up = "Up",
        Down = "Down",
        Home = "Home",
        End = "End",
        PageUp = "PageUp" => "Page Up",
        PageDown = "PageDown" => "Page Down",
        F1 = "F1",
        F2 = "F2",
        F3 = "F3",
        F4 = "F4",
        F5 = "F5",
        F6 = "F6",
        F7 = "F7",
        F8 = "F8",
        F9 = "F9",
        F10 = "F10",
        F11 = "F11",
        F12 = "F12",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Key {
    Character(KeyCharacter),
    Named(NamedKey),
}

impl Key {
    fn from_name(name: &str) -> Option<Self> {
        let mut characters = name.chars();
        match (characters.next(), characters.next()) {
            (Some(character), None) => KeyCharacter::new(character).map(Self::Character),
            _ => NamedKey::from_id(name).map(Self::Named),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Character(character) => write!(f, "{}", character.get()),
            Self::Named(key) => f.write_str(key.id()),
        }
    }
}

/// The text form is, for example, `Super+Shift+1`. The parser accepts the
/// modifier keys in each order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Shortcut {
    pub modifiers: Modifiers,
    pub key: Key,
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for modifier in self.modifiers.iter() {
            write!(f, "{}+", modifier.id())?;
        }
        self.key.fmt(f)
    }
}

impl FromStr for Shortcut {
    type Err = ParseShortcutError;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (modifier_names, key_name) = match text.rsplit_once('+') {
            Some((modifier_names, key_name)) => (Some(modifier_names), key_name),
            None => (None, text),
        };
        let mut modifiers = Modifiers::NONE;
        for name in modifier_names
            .into_iter()
            .flat_map(|names| names.split('+'))
        {
            let modifier = Modifier::from_id(name)
                .ok_or_else(|| ParseShortcutError::UnknownModifier(name.to_owned()))?;
            if modifiers.contains(modifier) {
                return Err(ParseShortcutError::RepeatedModifier(modifier));
            }
            modifiers = modifiers
                .with(modifier)
                .ok_or(ParseShortcutError::TooManyModifiers)?;
        }
        let key = Key::from_name(key_name)
            .ok_or_else(|| ParseShortcutError::UnknownKey(key_name.to_owned()))?;
        Ok(Self { modifiers, key })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseShortcutError {
    UnknownModifier(String),
    UnknownKey(String),
    RepeatedModifier(Modifier),
    TooManyModifiers,
}

impl fmt::Display for ParseShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownModifier(name) => write!(f, "\"{name}\" is not a modifier key"),
            Self::UnknownKey(name) => write!(f, "\"{name}\" is not a key"),
            Self::RepeatedModifier(modifier) => {
                write!(f, "the shortcut has {} two times", modifier.id())
            }
            Self::TooManyModifiers => write!(
                f,
                "the shortcut has more than {} modifier keys",
                Modifiers::MAX_COUNT
            ),
        }
    }
}

impl Error for ParseShortcutError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_canonical_text_when_parsed_and_written_then_equal() {
        for text in [
            "Super+Shift+1",
            "Ctrl+Shift+Z",
            "Super+Space",
            "Super+/",
            "Ctrl+,",
            "Ctrl+-",
            "Shift+Tab",
            "Alt+F12",
            "Esc",
        ] {
            assert_eq!(text.parse::<Shortcut>().unwrap().to_string(), text);
        }
    }

    #[test]
    fn given_other_modifier_order_and_small_letter_when_parsed_then_canonical() {
        let shortcut: Shortcut = "Shift+Super+q".parse().unwrap();

        assert_eq!(shortcut.to_string(), "Super+Shift+Q");
    }

    #[test]
    fn given_three_modifiers_when_parsed_then_refused() {
        assert_eq!(
            "Super+Ctrl+Shift+A".parse::<Shortcut>(),
            Err(ParseShortcutError::TooManyModifiers)
        );
    }

    #[test]
    fn given_incorrect_text_when_parsed_then_error_names_the_part() {
        let unknown_key = |name: &str| ParseShortcutError::UnknownKey(name.to_owned());
        let unknown_modifier = |name: &str| ParseShortcutError::UnknownModifier(name.to_owned());
        for (text, error) in [
            ("", unknown_key("")),
            ("Super", unknown_key("Super")),
            ("Super+", unknown_key("")),
            ("Super+?", unknown_key("?")),
            ("Hyper+A", unknown_modifier("Hyper")),
            ("+A", unknown_modifier("")),
            ("Ctrl++", unknown_modifier("")),
            (
                "Super+Super+A",
                ParseShortcutError::RepeatedModifier(Modifier::Super),
            ),
        ] {
            assert_eq!(text.parse::<Shortcut>(), Err(error), "{text:?}");
        }
    }
}
