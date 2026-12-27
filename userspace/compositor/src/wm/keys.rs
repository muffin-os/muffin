use compositor_seat::PressedKey;
use libinput::KeyCode;
use muffin_settings::{Key, KeyCharacter, Modifier, Modifiers, NamedKey, Shortcut};

pub(crate) fn shortcut_key(pressed: PressedKey) -> Option<Key> {
    let named = match pressed.code {
        KeyCode::SPACE => NamedKey::Space,
        KeyCode::ENTER => NamedKey::Enter,
        KeyCode::ESC => NamedKey::Esc,
        KeyCode::TAB => NamedKey::Tab,
        KeyCode::BACKSPACE => NamedKey::Backspace,
        KeyCode::DELETE => NamedKey::Delete,
        KeyCode::LEFT => NamedKey::Left,
        KeyCode::RIGHT => NamedKey::Right,
        KeyCode::UP => NamedKey::Up,
        KeyCode::DOWN => NamedKey::Down,
        KeyCode::HOME => NamedKey::Home,
        KeyCode::END => NamedKey::End,
        KeyCode::PAGE_UP => NamedKey::PageUp,
        KeyCode::PAGE_DOWN => NamedKey::PageDown,
        KeyCode::F1 => NamedKey::F1,
        KeyCode::F2 => NamedKey::F2,
        KeyCode::F3 => NamedKey::F3,
        KeyCode::F4 => NamedKey::F4,
        KeyCode::F5 => NamedKey::F5,
        KeyCode::F6 => NamedKey::F6,
        KeyCode::F7 => NamedKey::F7,
        KeyCode::F8 => NamedKey::F8,
        KeyCode::F9 => NamedKey::F9,
        KeyCode::F10 => NamedKey::F10,
        KeyCode::F11 => NamedKey::F11,
        KeyCode::F12 => NamedKey::F12,
        _ => return KeyCharacter::new(pressed.unmodified_character?).map(Key::Character),
    };
    Some(Key::Named(named))
}

pub(crate) fn super_shortcut(pressed: PressedKey) -> Option<Shortcut> {
    let mut modifiers = Modifiers::one(Modifier::Super);
    for (modifier, is_down) in [
        (Modifier::Ctrl, pressed.modifiers.is_ctrl_down),
        (Modifier::Alt, pressed.modifiers.is_alt_down),
        (Modifier::Shift, pressed.modifiers.is_shift_down),
    ] {
        if is_down {
            modifiers = modifiers.with(modifier)?;
        }
    }
    Some(Shortcut {
        modifiers,
        key: shortcut_key(pressed)?,
    })
}

#[cfg(test)]
mod tests {
    use libinput::Keyboard;
    use muffin_settings::{Action, Choice, KeyboardLayout};

    use super::*;

    fn all_keys(layout: KeyboardLayout, modifiers: libinput::Modifiers) -> Vec<PressedKey> {
        let mut keyboard = Keyboard::new();
        keyboard.set_layout(layout.id()).unwrap();
        (1..=u16::from(u8::MAX))
            .map(KeyCode)
            .map(|code| PressedKey {
                code,
                unmodified_character: keyboard.unmodified_char(code),
                modifiers,
            })
            .collect()
    }

    #[test]
    fn one_key_gives_the_default_shortcut_of_each_system_action() {
        for &layout in KeyboardLayout::ALL {
            for action in Action::all() {
                let shortcut = action.default_shortcut();
                if !shortcut.modifiers.contains(Modifier::Super) {
                    continue;
                }
                let modifiers = libinput::Modifiers {
                    is_shift_down: shortcut.modifiers.contains(Modifier::Shift),
                    ..libinput::Modifiers::default()
                };
                let count = all_keys(layout, modifiers)
                    .into_iter()
                    .filter(|&key| super_shortcut(key) == Some(shortcut))
                    .count();
                assert_eq!(count, 1, "{action:?} on {}", layout.id());
            }
        }
    }

    #[test]
    fn a_shortcut_has_at_most_two_modifier_keys() {
        let modifiers = libinput::Modifiers {
            is_ctrl_down: true,
            is_shift_down: true,
            ..libinput::Modifiers::default()
        };
        for key in all_keys(KeyboardLayout::ALL[0], modifiers) {
            assert_eq!(super_shortcut(key), None);
        }
    }
}
