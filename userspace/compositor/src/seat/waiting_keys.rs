//! This module holds the keys that the user types before a surface is ready for them.

use std::collections::VecDeque;
use std::time::Instant;

use compositor_heartbeat::ANSWER_TIMEOUT;
use libinput::Event;

struct Wait<Id> {
    surface: Id,
    deadline: Instant,
}

/// `WaitingKeys` holds the key events between the activation of a hidden layer surface and
/// the time at which its client shows it. Thus the text that the user types immediately
/// after the shortcut goes to the surface and not to the window below it.
///
/// The owner gives each input event to [`WaitingKeys::hold`]. It calls
/// [`WaitingKeys::end`] when the surface has the keyboard or cannot get it, and at the
/// time [`WaitingKeys::deadline`]. Then it routes each event of [`WaitingKeys::next_key`].
pub struct WaitingKeys<Id> {
    wait: Option<Wait<Id>>,
    keys: VecDeque<Event>,
}

impl<Id: Copy> WaitingKeys<Id> {
    #[must_use]
    pub fn new() -> Self {
        Self {
            wait: None,
            keys: VecDeque::new(),
        }
    }

    /// The next keys wait for `surface`. The keys that already wait for a different surface
    /// also wait for this one. The deadline is [`ANSWER_TIMEOUT`] after `now`.
    pub fn start(&mut self, surface: Id, now: Instant) {
        self.wait = Some(Wait {
            surface,
            deadline: now + ANSWER_TIMEOUT,
        });
    }

    #[must_use]
    pub fn surface(&self) -> Option<Id> {
        self.wait.as_ref().map(|wait| wait.surface)
    }

    /// Returns the time at which the client of the surface is too late.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.wait.as_ref().map(|wait| wait.deadline)
    }

    pub fn end(&mut self) {
        self.wait = None;
    }

    /// Ends the wait for `awaited`. It has no effect on a different wait.
    pub fn end_wait_for(&mut self, awaited: Awaited<Id>) {
        self.wait.take_if(|wait| wait.awaited == awaited);
    }

    /// Ends the wait for a new window when `event` is a press of `Super` or of a mouse button.
    /// The start of a program must not delay a system shortcut, and the user can select a
    /// different window with a press. The result is `true` when this ends the wait. The owner
    /// then routes each event of [`WaitingKeys::next_key`] before `event`, because the user
    /// typed them before.
    #[must_use]
    pub fn end_at_super_or_button_press(&mut self, event: Event) -> bool {
        let is_end = matches!(
            event,
            Event::Key {
                code: KeyCode::LEFT_SUPER | KeyCode::RIGHT_SUPER,
                state: KeyState::Pressed,
            } | Event::Button {
                state: ButtonState::Pressed,
                ..
            }
        );
        if is_end && self.awaited() == Some(Awaited::NewWindow) {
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

impl<Id: Copy> Default for WaitingKeys<Id> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use libinput::{KeyCode, KeyState};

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

        keys.start("launcher", now);
        assert_eq!(keys.surface(), Some("launcher"));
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
        keys.start("launcher", now);
        keys.hold(key(1));
        keys.hold(key(2));
        keys.end();
        assert_eq!(keys.next_key(), Some(key(1)));
        keys.start("sheet", now);
        assert_eq!(keys.next_key(), None);
        keys.end();
        assert_eq!(keys.pop_ready_key(), Some(key(2)));
    }

    #[test]
    fn each_wait_has_its_own_deadline() {
        let now = Instant::now();
        let mut keys = WaitingKeys::new();
        assert_eq!(keys.deadline(), None);
        keys.start("launcher", now);
        assert_eq!(keys.deadline(), Some(now + ANSWER_TIMEOUT));
        let later = now + Duration::from_millis(1);
        keys.start("sheet", later);
        assert_eq!(keys.surface(), Some("sheet"));
        assert_eq!(keys.deadline(), Some(later + ANSWER_TIMEOUT));
        keys.end();
        assert_eq!(keys.deadline(), None);
    }
}
