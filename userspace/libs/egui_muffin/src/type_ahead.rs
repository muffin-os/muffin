use egui::{Event, Key, Modifiers};

/// `type_ahead` returns the key events of `events`, without the other events. `events` are
/// the events that no frame of a closed menu got. The user typed them after the key that
/// closed the menu, so they are for the parent of the menu.
///
/// The result has the press and the release of each key. It leaves out a release or a
/// repeat without the press, because the menu got the press.
pub(crate) fn type_ahead(events: impl IntoIterator<Item = Event>) -> Vec<Event> {
    let mut keys = Vec::new();
    let mut keys_down: Vec<Key> = Vec::new();
    let mut modifiers = Modifiers::NONE;
    for event in events_after_last_menu_frame {
        match event {
            Event::Key {
                key,
                pressed,
                repeat,
                ..
            } => {
                let is_press = pressed && !repeat;
                let did_menu_get_press = !is_press && !keys_down.contains(&key);
                if did_menu_get_press {
                    continue;
                }
                keys_down.retain(|&key_down| key_down != key);
                if pressed {
                    keys_down.push(key);
                }
            }
            Event::ModifiersChanged(changed) => modifiers = changed,
            Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_) => {}
            _ => continue,
        }
        keys.push(event);
    }
    // The compositor sends a release only to the surface that it sent the press to. Without
    // these releases, the keys stay down in the parent.
    keys.extend(keys_down.into_iter().map(|key| Event::Key {
        key,
        physical_key: Some(key),
        pressed: false,
        repeat: false,
        modifiers: Modifiers::NONE,
    }));
    if modifiers != Modifiers::NONE {
        keys.push(Event::ModifiersChanged(Modifiers::NONE));
    }
    keys
}

#[cfg(test)]
mod tests {
    use egui::Pos2;

    use super::*;

    fn key(key: Key, pressed: bool, repeat: bool) -> Event {
        Event::Key {
            key,
            physical_key: Some(key),
            pressed,
            repeat,
            modifiers: Modifiers::NONE,
        }
    }

    #[test]
    fn the_parent_gets_each_key_that_the_menu_did_not_get() {
        let text = || Event::Text("a".to_owned());
        let events = [
            key(Key::Escape, true, true),
            key(Key::Escape, false, false),
            Event::PointerMoved(Pos2::ZERO),
            key(Key::A, true, false),
            text(),
            Event::WindowFocused(false),
        ];
        assert_eq!(
            type_ahead_for_parent(events),
            [key(Key::A, true, false), text(), key(Key::A, false, false),]
        );
    }

    #[test]
    fn no_key_stays_down_in_the_parent() {
        let shift = Event::ModifiersChanged(Modifiers::SHIFT);
        let events = [
            shift.clone(),
            key(Key::A, true, false),
            key(Key::A, true, true),
            key(Key::A, false, false),
        ];
        let mut expected = events.to_vec();
        expected.push(Event::ModifiersChanged(Modifiers::NONE));
        assert_eq!(type_ahead_for_parent(events), expected);
    }
}
