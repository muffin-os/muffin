use std::collections::VecDeque;
use std::time::Instant;

use compositor_heartbeat::ANSWER_TIMEOUT;
use libinput::{ButtonState, Event, KeyCode, KeyState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Awaited<Id> {
    HiddenLayer(Id),
    /// The program that the user started opens this window later, so it has no id.
    NewWindow,
}

struct Wait<Id> {
    awaited: Awaited<Id>,
    deadline: Instant,
}

/// `WaitingKeys` holds the key events until the awaited surface can get them. A user types
/// immediately after the shortcut of the launcher or after the start of a program. Without the
/// wait, the first keys go to the window that had the keyboard before.
///
/// The owner ends the wait when the surface has the keyboard or cannot get it, and at the
/// [`WaitingKeys::deadline`].
pub struct WaitingKeys<Id> {
    wait: Option<Wait<Id>>,
    keys: VecDeque<Event>,
}

impl<Id: Copy + Eq> WaitingKeys<Id> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            wait: None,
            keys: VecDeque::new(),
        }
    }

    /// The keys that already wait for a different surface also wait for this one.
    pub fn start(&mut self, awaited: Awaited<Id>, now: Instant) {
        self.wait = Some(Wait {
            awaited,
            deadline: now + ANSWER_TIMEOUT,
        });
    }

    #[must_use]
    pub fn awaited(&self) -> Option<Awaited<Id>> {
        self.wait.as_ref().map(|wait| wait.awaited)
    }

    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.wait.as_ref().map(|wait| wait.deadline)
    }

    pub fn end(&mut self) {
        self.wait = None;
    }

    pub fn end_wait_for(&mut self, awaited: Awaited<Id>) {
        self.wait.take_if(|wait| wait.awaited == awaited);
    }

    /// Ends the wait for a new window when `event` is a press of `Super` or of a mouse button.
    /// The start of a program must not delay a system shortcut, and the user can select a
    /// different window with a press.
    ///
    /// The result is `true` when this ends the wait. The user typed the waiting keys before
    /// `event`, so the owner routes them before it.
    #[must_use]
    pub fn end_at_super_or_button_press(&mut self, event: Event) -> bool {
        let is_super_or_button_press = matches!(
            event,
            Event::Key {
                code: KeyCode::LEFT_SUPER | KeyCode::RIGHT_SUPER,
                state: KeyState::Pressed,
            } | Event::Button {
                state: ButtonState::Pressed,
                ..
            }
        );
        if is_super_or_button_press && self.awaited() == Some(Awaited::NewWindow) {
            self.end();
            true
        } else {
            false
        }
    }

    /// Returns `event` when it does not have to wait. A key event also waits when earlier key
    /// events are still here, so that the keys keep their sequence.
    pub fn hold(&mut self, event: Event) -> Option<Event> {
        let is_key = matches!(event, Event::Key { .. });
        if is_key && (self.wait.is_some() || !self.keys.is_empty()) {
            self.keys.push_back(event);
            None
        } else {
            Some(event)
        }
    }

    pub fn pop_ready_key(&mut self) -> Option<Event> {
        if self.wait.is_some() {
            return None;
        }
        self.keys.pop_front()
    }
}

impl<Id: Copy + Eq> Default for WaitingKeys<Id> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use libinput::MouseButton;

    use super::*;

    fn key(code: u16) -> Event {
        Event::Key {
            code: KeyCode(code),
            state: KeyState::Pressed,
        }
    }

    #[test]
    fn the_keys_keep_their_sequence_until_the_end_of_the_wait() {
        let now = Instant::now();
        let mut keys = WaitingKeys::new();
        assert_eq!(keys.hold(key(1)), Some(key(1)));

        keys.start(Awaited::HiddenLayer("launcher"), now);
        assert_eq!(keys.awaited(), Some(Awaited::HiddenLayer("launcher")));
        assert_eq!(keys.hold(key(2)), None);
        assert_eq!(keys.hold(key(3)), None);
        let wheel = Event::Wheel { delta: 1 };
        assert_eq!(keys.hold(wheel), Some(wheel));
        assert_eq!(keys.pop_ready_key(), None);

        keys.end();
        assert_eq!(keys.pop_ready_key(), Some(key(2)));
        assert_eq!(keys.hold(key(4)), None, "the key 3 still waits");
        assert_eq!(keys.pop_ready_key(), Some(key(3)));
        assert_eq!(keys.pop_ready_key(), Some(key(4)));
        assert_eq!(keys.pop_ready_key(), None);
        assert_eq!(keys.hold(key(5)), Some(key(5)));
    }

    #[test]
    fn a_key_can_start_the_next_wait() {
        let now = Instant::now();
        let mut keys = WaitingKeys::new();
        keys.start(Awaited::HiddenLayer("launcher"), now);
        keys.hold(key(1));
        keys.hold(key(2));
        keys.end();
        assert_eq!(keys.pop_ready_key(), Some(key(1)));
        keys.start(Awaited::HiddenLayer("sheet"), now);
        assert_eq!(keys.pop_ready_key(), None);
        keys.end();
        assert_eq!(keys.pop_ready_key(), Some(key(2)));
    }

    #[test]
    fn each_wait_has_its_own_deadline() {
        let now = Instant::now();
        let mut keys = WaitingKeys::new();
        assert_eq!(keys.deadline(), None);
        keys.start(Awaited::HiddenLayer("launcher"), now);
        assert_eq!(keys.deadline(), Some(now + ANSWER_TIMEOUT));
        let later = now + Duration::from_millis(1);
        keys.start(Awaited::NewWindow, later);
        assert_eq!(keys.awaited(), Some(Awaited::NewWindow));
        assert_eq!(keys.deadline(), Some(later + ANSWER_TIMEOUT));
        keys.end();
        assert_eq!(keys.deadline(), None);
    }

    #[test]
    fn a_press_of_super_or_of_a_button_ends_the_wait_for_a_new_window() {
        let button = |state| Event::Button {
            button: MouseButton::Left,
            state,
        };
        let super_key = |code, state| Event::Key { code, state };
        for (event, ends_wait) in [
            (super_key(KeyCode::LEFT_SUPER, KeyState::Pressed), true),
            (super_key(KeyCode::RIGHT_SUPER, KeyState::Pressed), true),
            (button(ButtonState::Pressed), true),
            (super_key(KeyCode::LEFT_SUPER, KeyState::Released), false),
            (button(ButtonState::Released), false),
            (key(2), false),
            (Event::Wheel { delta: 1 }, false),
            (Event::Motion { dx: 1, dy: 1 }, false),
        ] {
            let mut keys = WaitingKeys::new();
            keys.start(Awaited::NewWindow, Instant::now());
            assert!(!keys.end_at_super_or_button_press(key(1)));
            assert_eq!(keys.hold(key(1)), None);
            assert_eq!(
                keys.end_at_super_or_button_press(event),
                ends_wait,
                "{event:?}"
            );
            let ready = ends_wait.then_some(key(1));
            assert_eq!(keys.pop_ready_key(), ready, "{event:?}");
            if ends_wait {
                assert_eq!(keys.hold(event), Some(event));
            }

            keys.start(Awaited::HiddenLayer("launcher"), Instant::now());
            assert!(!keys.end_at_super_or_button_press(event), "{event:?}");
            assert_eq!(keys.awaited(), Some(Awaited::HiddenLayer("launcher")));
        }
    }

    #[test]
    fn the_keys_keep_their_sequence_when_a_new_window_replaces_an_awaited_layer() {
        let mut keys = WaitingKeys::new();
        keys.start(Awaited::HiddenLayer("launcher"), Instant::now());
        keys.hold(key(1));
        keys.start(Awaited::NewWindow, Instant::now());
        keys.hold(key(2));
        keys.end_wait_for(Awaited::HiddenLayer("launcher"));
        assert_eq!(keys.pop_ready_key(), None);
        keys.end_wait_for(Awaited::NewWindow);
        assert_eq!(keys.pop_ready_key(), Some(key(1)));
        assert_eq!(keys.pop_ready_key(), Some(key(2)));
    }

    #[test]
    fn the_end_of_one_wait_does_not_end_a_different_one() {
        let mut keys = WaitingKeys::new();
        keys.start(Awaited::HiddenLayer("launcher"), Instant::now());
        keys.end_wait_for(Awaited::NewWindow);
        keys.end_wait_for(Awaited::HiddenLayer("sheet"));
        assert_eq!(keys.awaited(), Some(Awaited::HiddenLayer("launcher")));
        keys.end_wait_for(Awaited::HiddenLayer("launcher"));
        assert_eq!(keys.awaited(), None);

        keys.start(Awaited::NewWindow, Instant::now());
        keys.end_wait_for(Awaited::HiddenLayer("launcher"));
        assert_eq!(keys.awaited(), Some(Awaited::NewWindow));
        keys.end_wait_for(Awaited::NewWindow);
        assert_eq!(keys.awaited(), None);
    }
}
