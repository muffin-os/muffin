use serde::{Deserialize, Serialize};

use crate::layouts::US;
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

/// `Keyboard` holds the state of a keyboard with the US layout. It tracks the Shift, Ctrl,
/// Alt and Super keys and Caps Lock, and turns key presses into characters.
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
}

impl Keyboard {
    pub fn new() -> Self {
        Self::default()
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

    fn char_of(&self, code: KeyCode) -> Option<char> {
        // Enter, Backspace, Tab and Space have the same character in each
        // layout, so the layout tables do not have them.
        Some(match code {
            KeyCode::ENTER => ENTER,
            KeyCode::BACKSPACE => BACKSPACE,
            KeyCode::TAB => TAB,
            KeyCode::SPACE => ' ',
            _ => US.characters_of(code)?.character_for(self.modifiers()),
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

    const DVORAK_ROWS: ExpectedRows = [
        (2, "1! 2@ 3# 4$ 5% 6^ 7& 8* 9( 0) [{ ]}"),
        (16, "'\" ,< .> pP yY fF gG cC rR lL /? =+"),
        (30, "aA oO eE uU iI dD hH tT nN sS -_"),
        (41, "`~"),
        (43, "\\|"),
        (44, ";: qQ jJ kK xX bB mM wW vV zZ"),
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
