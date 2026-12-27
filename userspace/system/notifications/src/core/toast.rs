use std::time::Instant;

use egui::{Key, Ui};
use muffin_notify::NotificationId;
use muffin_ui::keys;

use crate::card::{Card, CardKind, Choice, Clock};
use crate::center::{Center, TimeOnScreen};

/// Fills the full surface of `ui`.
pub fn show_and_update_time_on_screen(
    ui: &mut Ui,
    center: &mut Center,
    id: NotificationId,
    now: Instant,
    clock: Clock,
) -> Option<Choice> {
    let rect = ui.max_rect();
    let (has_keyboard, cursor) = ui.input(|input| (input.focused, input.pointer.latest_pos()));
    let has_cursor = cursor.is_some_and(|cursor| rect.contains(cursor));
    let time = center.update_time_on_screen(id, has_keyboard || has_cursor, now);
    if let TimeOnScreen::Remaining(remaining) = time {
        ui.ctx().request_repaint_after(remaining);
    }
    let card = Card {
        entry: center.entry(id)?,
        kind: CardKind::Toast,
        clock,
    };
    let output = card.show(ui, rect);
    // A button keeps its focus only while the surface has the keyboard. Otherwise `Space` can close
    // the notification when the user comes back to it later.
    let has_expected_focus = if has_keyboard {
        output.contains_focus
    } else {
        keys::has_focus(ui.ctx(), output.body.id)
    };
    if !has_expected_focus {
        output.body.request_focus();
        ui.ctx()
            .request_discard("the focus goes to the notification");
    }
    if ui.input(|input| input.key_pressed(Key::Escape)) {
        return Some(Choice::Close);
    }
    output.choice
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::{Event, Vec2, pos2};
    use muffin_settings::Scale;
    use muffin_theme::Base;

    use super::*;
    use crate::center::tests::{RULES, add, notification};
    use crate::testing::{CLOCK, Surface, appearance};

    struct TestToast {
        surface: Surface,
        center: Center,
        id: NotificationId,
        start: Instant,
    }

    impl TestToast {
        fn new() -> Self {
            let mut center = Center::new(RULES);
            let id = add(&mut center, notification("x"));
            let size = Vec2::new(356.0, 80.0);
            let mut surface = Surface::new(appearance(Base::Light, Scale::Percent100), size);
            surface.has_keyboard = false;
            Self {
                surface,
                center,
                id,
                start: Instant::now(),
            }
        }

        fn is_on_screen_after_frame(&mut self, second: u64, events: Vec<Event>) -> bool {
            let now = self.start + Duration::from_secs(second);
            let (center, id) = (&mut self.center, self.id);
            self.surface.frame(events, |ui| {
                show_and_update_time_on_screen(ui, center, id, now, CLOCK)
            });
            self.center.is_on_screen(id)
        }

        fn press_key(&mut self, key: Key) -> Option<Choice> {
            let (center, id, now) = (&mut self.center, self.id, self.start);
            self.surface.press_key(key, |ui| {
                show_and_update_time_on_screen(ui, center, id, now, CLOCK)
            })
        }
    }

    #[test]
    fn given_cursor_on_the_notification_when_time_passes_then_it_stays() {
        let mut toast = TestToast::new();
        assert!(toast.is_on_screen_after_frame(0, vec![]));
        assert!(toast.is_on_screen_after_frame(1, vec![Event::PointerMoved(pos2(5.0, 5.0))]));
        assert!(toast.is_on_screen_after_frame(100, vec![Event::PointerGone]));

        // The first second passed before the cursor arrived.
        assert!(toast.is_on_screen_after_frame(104, vec![]));
        assert!(!toast.is_on_screen_after_frame(105, vec![]));
    }

    #[test]
    fn given_keyboard_when_time_passes_then_it_stays() {
        let mut toast = TestToast::new();
        toast.is_on_screen_after_frame(0, vec![]);
        toast.surface.has_keyboard = true;
        assert!(toast.is_on_screen_after_frame(2, vec![]));
        assert!(toast.is_on_screen_after_frame(100, vec![]));

        toast.surface.has_keyboard = false;
        assert!(toast.is_on_screen_after_frame(101, vec![]));
        assert!(!toast.is_on_screen_after_frame(105, vec![]));
    }

    #[test]
    fn given_focus_on_a_button_when_keyboard_comes_back_then_focus_on_the_notification() {
        let mut toast = TestToast::new();
        toast.surface.has_keyboard = true;
        toast.is_on_screen_after_frame(0, vec![]);
        toast.press_key(Key::Tab);
        assert_eq!(toast.press_key(Key::Space), Some(Choice::Close));

        for has_keyboard in [false, true] {
            toast.surface.has_keyboard = has_keyboard;
            toast.is_on_screen_after_frame(0, vec![]);
        }

        assert_eq!(toast.press_key(Key::Space), Some(Choice::OpenSource));
    }

    #[test]
    fn given_focus_on_the_notification_or_a_button_when_escape_pressed_then_it_closes() {
        let mut toast = TestToast::new();
        toast.surface.has_keyboard = true;
        toast.is_on_screen_after_frame(0, vec![]);

        assert_eq!(toast.press_key(Key::Escape), Some(Choice::Close));
        toast.press_key(Key::Tab);
        toast.press_key(Key::Tab);
        assert_eq!(toast.press_key(Key::Escape), Some(Choice::Close));
    }
}
