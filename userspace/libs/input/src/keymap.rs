use std::error::Error;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::layouts::{LAYOUTS, Layout};
use crate::{Event, KeyCode, KeyState};

/// The character that [`Keyboard::apply`] gives for the Enter key.
pub const ENTER: char = '\n';
/// The character that [`Keyboard::apply`] gives for the Backspace key.
pub const BACKSPACE: char = '\u{8}';
/// The character that [`Keyboard::apply`] gives for the Tab key.
pub const TAB: char = '\t';

/// Super is absent, because only the system uses that key.
/// [`Keyboard::is_super_down`] gives its state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    pub is_shift_down: bool,
    pub is_ctrl_down: bool,
    pub is_alt_down: bool,
    pub is_caps_lock_on: bool,
}

impl Modifiers {
    pub(crate) fn is_upper_case_selected(self) -> bool {
        self.is_shift_down != self.is_caps_lock_on
    }
}

/// The layout is `US` until [`Keyboard::set_layout`] selects a different one.
#[derive(Debug, Default, Clone)]
pub struct Keyboard {
    is_left_shift_down: bool,
    is_right_shift_down: bool,
    is_left_ctrl_down: bool,
    is_right_ctrl_down: bool,
    is_left_alt_down: bool,
    is_right_alt_down: bool,
    is_left_super_down: bool,
    is_right_super_down: bool,
    is_caps_lock_on: bool,
    layout: &'static Layout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnknownLayout;

impl fmt::Display for UnknownLayout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("no keyboard layout has this name")
    }
}

impl Error for UnknownLayout {}

impl Modifiers {
    pub fn is_ctrl_or_alt_down(self) -> bool {
        self.is_ctrl_down || self.is_alt_down
    }
}

impl Keyboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// The modifier keys and Caps Lock keep their state. After an error, the
    /// keyboard keeps its layout.
    pub fn set_layout(&mut self, name: &str) -> Result<(), UnknownLayout> {
        self.layout = LAYOUTS
            .into_iter()
            .find(|layout| layout.name == name)
            .ok_or(UnknownLayout)?;
        Ok(())
    }

    /// Updates the modifier state for a key event. For a press or a repeat
    /// of a key with a character, returns the character. Enter gives
    /// [`ENTER`], Backspace gives [`BACKSPACE`], and Tab gives [`TAB`]. All
    /// other events, and the keypad, give `None`.
    pub fn apply(&mut self, event: Event) -> Option<char> {
        let Event::Key { code, state } = event else {
            return None;
        };
        let is_down = state != KeyState::Released;
        match code {
            KeyCode::LEFT_SHIFT => self.is_left_shift_down = is_down,
            KeyCode::RIGHT_SHIFT => self.is_right_shift_down = is_down,
            KeyCode::LEFT_CTRL => self.is_left_ctrl_down = is_down,
            KeyCode::RIGHT_CTRL => self.is_right_ctrl_down = is_down,
            KeyCode::LEFT_ALT => self.is_left_alt_down = is_down,
            KeyCode::RIGHT_ALT => self.is_right_alt_down = is_down,
            KeyCode::LEFT_SUPER => self.is_left_super_down = is_down,
            KeyCode::RIGHT_SUPER => self.is_right_super_down = is_down,
            KeyCode::CAPS_LOCK if state == KeyState::Pressed => {
                self.is_caps_lock_on = !self.is_caps_lock_on;
            }
            _ if is_down => return self.char_of(code),
            _ => {}
        }
        None
    }

    pub fn is_shift_down(&self) -> bool {
        self.is_left_shift_down || self.is_right_shift_down
    }

    pub fn is_ctrl_down(&self) -> bool {
        self.is_left_ctrl_down || self.is_right_ctrl_down
    }

    pub fn is_alt_down(&self) -> bool {
        self.is_left_alt_down || self.is_right_alt_down
    }

    pub fn is_super_down(&self) -> bool {
        self.is_left_super_down || self.is_right_super_down
    }

    pub fn is_caps_lock_on(&self) -> bool {
        self.is_caps_lock_on
    }

    pub fn modifiers(&self) -> Modifiers {
        Modifiers {
            is_shift_down: self.is_shift_down(),
            is_ctrl_down: self.is_ctrl_down(),
            is_alt_down: self.is_alt_down(),
            is_caps_lock_on: self.is_caps_lock_on,
        }
    }

    /// Returns the character that a press of the key gives while no modifier key is down and
    /// Caps Lock is off.
    pub fn unmodified_char(&self, code: KeyCode) -> Option<char> {
        let unmodified = Self {
            layout: self.layout,
            ..Self::default()
        };
        unmodified.char_of(code)
    }

    fn char_of(&self, code: KeyCode) -> Option<char> {
        character_in_each_layout(code).or_else(|| {
            let characters = self.layout.characters_of(code)?;
            Some(characters.character_for(self.modifiers()))
        })
    }
}

fn character_in_each_layout(code: KeyCode) -> Option<char> {
    match code {
        KeyCode::ENTER => Some(ENTER),
        KeyCode::BACKSPACE => Some(BACKSPACE),
        KeyCode::TAB => Some(TAB),
        KeyCode::SPACE => Some(' '),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;
    use crate::layouts::{KEY_BACKSLASH, KEY_GRAVE, KEY_Q, KEY_Z};

    const KEY_A: KeyCode = KeyCode(30);
    const KEY_1: KeyCode = KeyCode(2);
    const KEY_SLASH: KeyCode = KeyCode(53);

    fn key(code: KeyCode, state: KeyState) -> Event {
        Event::Key { code, state }
    }

    fn press(keyboard: &mut Keyboard, code: KeyCode) -> Option<char> {
        keyboard.apply(key(code, KeyState::Pressed))
    }

    struct KeyRow {
        first_code: KeyCode,
        unshifted_and_shifted: &'static str,
    }

    const fn row(first_code: KeyCode, unshifted_and_shifted: &'static str) -> KeyRow {
        KeyRow {
            first_code,
            unshifted_and_shifted,
        }
    }

    const US_ROWS: [KeyRow; 6] = [
        row(KEY_1, "1! 2@ 3# 4$ 5% 6^ 7& 8* 9( 0) -_ =+"),
        row(KEY_Q, "qQ wW eE rR tT yY uU iI oO pP [{ ]}"),
        row(KEY_A, "aA sS dD fF gG hH jJ kK lL ;: '\""),
        row(KEY_GRAVE, "`~"),
        row(KEY_BACKSLASH, "\\|"),
        row(KEY_Z, "zZ xX cC vV bB nN mM ,< .> /?"),
    ];

    const DVORAK_ROWS: [KeyRow; 6] = [
        row(KEY_1, "1! 2@ 3# 4$ 5% 6^ 7& 8* 9( 0) [{ ]}"),
        row(KEY_Q, "'\" ,< .> pP yY fF gG cC rR lL /? =+"),
        row(KEY_A, "aA oO eE uU iI dD hH tT nN sS -_"),
        row(KEY_GRAVE, "`~"),
        row(KEY_BACKSLASH, "\\|"),
        row(KEY_Z, ";: qQ jJ kK xX bB mM wW vV zZ"),
    ];

    const KEYS_THAT_CHANGE_CHARACTERS: [KeyCode; 3] = [
        KeyCode::LEFT_SHIFT,
        KeyCode::RIGHT_SHIFT,
        KeyCode::CAPS_LOCK,
    ];

    fn assert_only_these_keys_type(keyboard: &Keyboard, rows: [KeyRow; 6]) {
        let mut expected = BTreeMap::from([
            (KeyCode::ENTER, (ENTER, ENTER)),
            (KeyCode::BACKSPACE, (BACKSPACE, BACKSPACE)),
            (KeyCode::TAB, (TAB, TAB)),
            (KeyCode::SPACE, (' ', ' ')),
        ]);
        for row in rows {
            let pairs = row.unshifted_and_shifted.split(' ');
            for (code, pair) in (row.first_code.0..).zip(pairs) {
                let mut characters = pair.chars();
                let unshifted = characters.next().unwrap();
                let shifted = characters.next().unwrap();
                expected.insert(KeyCode(code), (unshifted, shifted));
            }
        }

        for (is_shift_down, is_caps_lock_on) in
            [(false, false), (true, false), (false, true), (true, true)]
        {
            let mut keyboard = keyboard.clone();
            if is_shift_down {
                press(&mut keyboard, KeyCode::LEFT_SHIFT);
            }
            if is_caps_lock_on {
                press(&mut keyboard, KeyCode::CAPS_LOCK);
            }
            for code in (0..=u16::MAX).map(KeyCode) {
                if KEYS_THAT_CHANGE_CHARACTERS.contains(&code) {
                    continue;
                }
                let character = expected.get(&code).map(|&(unshifted, shifted)| {
                    let has_inverted_case = is_caps_lock_on && unshifted.is_alphabetic();
                    if is_shift_down != has_inverted_case {
                        shifted
                    } else {
                        unshifted
                    }
                });
                assert_eq!(
                    press(&mut keyboard, code),
                    character,
                    "{code:?}, Shift: {is_shift_down}, Caps Lock: {is_caps_lock_on}"
                );
            }
        }
    }

    #[test]
    fn each_key_types_its_us_character() {
        assert_only_these_keys_type(&Keyboard::new(), US_ROWS);
    }

    #[test]
    fn each_key_types_its_dvorak_character() {
        let mut keyboard = Keyboard::new();
        assert_eq!(keyboard.set_layout("Dvorak"), Ok(()));
        assert_only_these_keys_type(&keyboard, DVORAK_ROWS);
    }

    #[test]
    fn unknown_layout_name_keeps_the_layout() {
        let mut keyboard = Keyboard::new();
        keyboard.set_layout("Dvorak").unwrap();
        for name in ["", "dvorak", "Colemak"] {
            assert_eq!(keyboard.set_layout(name), Err(UnknownLayout), "{name:?}");
        }
        assert_eq!(press(&mut keyboard, KEY_SLASH), Some('z'));
    }

    #[test]
    fn layout_change_keeps_shift_and_caps_lock() {
        let mut keyboard = Keyboard::new();
        press(&mut keyboard, KeyCode::CAPS_LOCK);
        press(&mut keyboard, KeyCode::LEFT_SHIFT);
        keyboard.set_layout("Dvorak").unwrap();
        assert_eq!(press(&mut keyboard, KEY_SLASH), Some('z'));
        assert_eq!(press(&mut keyboard, KEY_1), Some('!'));

        keyboard.apply(key(KeyCode::LEFT_SHIFT, KeyState::Released));
        keyboard.set_layout("US").unwrap();
        assert_eq!(press(&mut keyboard, KEY_SLASH), Some('/'));
        assert_eq!(press(&mut keyboard, KEY_A), Some('A'));
    }

    #[test]
    fn shift_selects_the_upper_character() {
        let mut keyboard = Keyboard::new();
        assert_eq!(press(&mut keyboard, KEY_A), Some('a'));
        assert_eq!(press(&mut keyboard, KEY_1), Some('1'));

        assert_eq!(press(&mut keyboard, KeyCode::RIGHT_SHIFT), None);
        assert_eq!(press(&mut keyboard, KEY_A), Some('A'));
        assert_eq!(press(&mut keyboard, KEY_1), Some('!'));
        assert_eq!(press(&mut keyboard, KEY_SLASH), Some('?'));
        assert_eq!(press(&mut keyboard, KeyCode::ENTER), Some(ENTER));

        keyboard.apply(key(KeyCode::RIGHT_SHIFT, KeyState::Released));
        assert_eq!(press(&mut keyboard, KEY_A), Some('a'));
    }

    #[test]
    fn caps_lock_inverts_only_the_case_of_letters() {
        let mut keyboard = Keyboard::new();
        assert_eq!(press(&mut keyboard, KeyCode::CAPS_LOCK), None);
        keyboard.apply(key(KeyCode::CAPS_LOCK, KeyState::Repeated));
        keyboard.apply(key(KeyCode::CAPS_LOCK, KeyState::Released));
        assert_eq!(press(&mut keyboard, KEY_A), Some('A'));
        assert_eq!(press(&mut keyboard, KEY_1), Some('1'));

        press(&mut keyboard, KeyCode::LEFT_SHIFT);
        assert_eq!(press(&mut keyboard, KEY_A), Some('a'));
    }

    #[test]
    fn unmodified_char_obeys_the_layout_and_ignores_shift_and_caps_lock() {
        let mut keyboard = Keyboard::new();
        keyboard.set_layout("Dvorak").unwrap();
        press(&mut keyboard, KeyCode::LEFT_SHIFT);
        assert_eq!(keyboard.unmodified_char(KEY_SLASH), Some('z'));
        assert_eq!(keyboard.unmodified_char(KeyCode::LEFT_SHIFT), None);

        keyboard.apply(key(KeyCode::LEFT_SHIFT, KeyState::Released));
        press(&mut keyboard, KeyCode::CAPS_LOCK);
        assert_eq!(keyboard.unmodified_char(KEY_SLASH), Some('z'));
        assert_eq!(press(&mut keyboard, KEY_SLASH), Some('Z'));
    }

    #[test]
    fn repeat_types_and_release_does_not() {
        let mut keyboard = Keyboard::new();
        assert_eq!(
            keyboard.apply(key(KeyCode::BACKSPACE, KeyState::Repeated)),
            Some(BACKSPACE)
        );
        assert_eq!(
            keyboard.apply(key(KeyCode::BACKSPACE, KeyState::Released)),
            None
        );
    }

    #[test]
    fn ctrl_and_alt_track_both_keys_and_type_nothing() {
        let mut keyboard = Keyboard::new();
        assert_eq!(press(&mut keyboard, KeyCode::LEFT_CTRL), None);
        assert_eq!(press(&mut keyboard, KeyCode::RIGHT_ALT), None);
        assert!(keyboard.is_ctrl_down() && keyboard.is_alt_down());

        keyboard.apply(key(KeyCode::LEFT_CTRL, KeyState::Released));
        keyboard.apply(key(KeyCode::RIGHT_ALT, KeyState::Released));
        assert!(!keyboard.is_ctrl_down() && !keyboard.is_alt_down());
    }

    #[test]
    fn super_stays_down_until_both_keys_are_up() {
        let mut keyboard = Keyboard::new();
        assert_eq!(press(&mut keyboard, KeyCode::LEFT_SUPER), None);
        assert_eq!(press(&mut keyboard, KeyCode::RIGHT_SUPER), None);

        keyboard.apply(key(KeyCode::LEFT_SUPER, KeyState::Released));
        assert!(keyboard.is_super_down());
        keyboard.apply(key(KeyCode::RIGHT_SUPER, KeyState::Released));
        assert!(!keyboard.is_super_down());
    }
}
