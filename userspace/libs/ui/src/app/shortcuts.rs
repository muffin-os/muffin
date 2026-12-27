use egui::{Event, Modifiers, Ui};
use muffin_settings::{Modifier, Shortcut};

use crate::overlay::OverlayHost;

/// Takes the presses of `shortcut` from the input, and tells if one of them is not a repeat
/// of the key.
///
/// The result is always `false` while a menu or a dialog has the keyboard. Use this
/// function for the shortcuts of the commands that the application adds to its menus,
/// because the menus only show a shortcut. The function does not know if a command is
/// disabled, so do not call it for a disabled command. To show the document after the
/// command, call [`go_back_to_document`](super::go_back_to_document).
///
/// The frame itself reads the shortcuts of `Settings` and of `Quit`.
pub fn take_shortcut(ui: &Ui, shortcut: Shortcut) -> bool {
    // egui does not report `Super`, so a press of the key alone looks like the shortcut.
    let is_system_shortcut = shortcut.modifiers.contains(Modifier::Super);
    if is_system_shortcut || OverlayHost::keyboard_layer(ui.ctx()).is_some() {
        return false;
    }
    let Some(shortcut_key) = egui_key(shortcut) else {
        return false;
    };
    ui.input_mut(|input| {
        let mut is_pressed = false;
        input.events.retain(|event| match *event {
            Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } if key == shortcut_key && are_modifiers_of(shortcut, modifiers) => {
                is_pressed |= !repeat;
                false
            }
            _ => true,
        });
        is_pressed
    })
}

fn egui_key(shortcut: Shortcut) -> Option<egui::Key> {
    // egui knows each key by the name that the settings use.
    egui::Key::from_name(&shortcut.key.to_string())
}

const fn are_modifiers_of(shortcut: Shortcut, pressed: Modifiers) -> bool {
    let expected = shortcut.modifiers;
    pressed.ctrl == expected.contains(Modifier::Ctrl)
        && pressed.alt == expected.contains(Modifier::Alt)
        && pressed.shift == expected.contains(Modifier::Shift)
}

#[cfg(test)]
mod tests {
    use egui::Key;
    use muffin_settings::{Choice, KeyCharacter, NamedKey};

    use super::*;

    #[test]
    fn given_each_key_of_the_settings_when_converted_then_key_with_the_same_meaning() {
        let shortcut = |key| Shortcut {
            modifiers: muffin_settings::Modifiers::NONE,
            key,
        };
        let characters = (' '..='~').filter_map(KeyCharacter::new);
        for key in characters.map(muffin_settings::Key::Character).chain(
            NamedKey::ALL
                .iter()
                .copied()
                .map(muffin_settings::Key::Named),
        ) {
            assert!(egui_key(shortcut(key)).is_some(), "{key}");
        }
        for (name, key) in [
            ("/", Key::Slash),
            (",", Key::Comma),
            ("Q", Key::Q),
            ("0", Key::Num0),
            ("Esc", Key::Escape),
            ("PageUp", Key::PageUp),
        ] {
            assert_eq!(egui_key(name.parse().unwrap()), Some(key));
        }
    }
}
