mod dvorak;
mod us;

use std::fmt;

use dvorak::DVORAK;
use us::US;

use crate::{KeyCode, Modifiers};

pub static LAYOUTS: [&Layout; 2] = [&US, &DVORAK];

pub const KEY_1: KeyCode = KeyCode(2);
pub const KEY_Q: KeyCode = KeyCode(16);
pub const KEY_A: KeyCode = KeyCode(30);
pub const KEY_GRAVE: KeyCode = KeyCode(41);
pub const KEY_BACKSLASH: KeyCode = KeyCode(43);
pub const KEY_Z: KeyCode = KeyCode(44);

pub struct Layout {
    pub name: &'static str,
    grave: Row<1>,
    digit_row: Row<12>,
    upper_row: Row<12>,
    home_row: Row<11>,
    backslash: Row<1>,
    lower_row: Row<10>,
}

struct Row<const KEY_COUNT: usize> {
    unshifted: [u8; KEY_COUNT],
    shifted: [u8; KEY_COUNT],
}

pub struct KeyCharacters {
    unshifted: char,
    shifted: char,
}

impl Layout {
    pub fn characters_of(&self, code: KeyCode) -> Option<KeyCharacters> {
        self.digit_row
            .characters_of(code, KEY_1)
            .or_else(|| self.upper_row.characters_of(code, KEY_Q))
            .or_else(|| self.home_row.characters_of(code, KEY_A))
            .or_else(|| self.grave.characters_of(code, KEY_GRAVE))
            .or_else(|| self.backslash.characters_of(code, KEY_BACKSLASH))
            .or_else(|| self.lower_row.characters_of(code, KEY_Z))
    }
}

impl Default for &Layout {
    fn default() -> Self {
        &US
    }
}

impl fmt::Debug for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name)
    }
}

impl<const KEY_COUNT: usize> Row<KEY_COUNT> {
    fn characters_of(&self, code: KeyCode, first_code: KeyCode) -> Option<KeyCharacters> {
        let index = usize::from(code.0.checked_sub(first_code.0)?);
        Some(KeyCharacters {
            unshifted: char::from(*self.unshifted.get(index)?),
            shifted: char::from(*self.shifted.get(index)?),
        })
    }
}

impl KeyCharacters {
    pub fn character_for(&self, modifiers: Modifiers) -> char {
        let is_shifted = if self.unshifted.is_ascii_alphabetic() {
            modifiers.is_upper_case_selected()
        } else {
            modifiers.is_shift_down
        };
        if is_shifted {
            self.shifted
        } else {
            self.unshifted
        }
    }
}
