use std::collections::VecDeque;

use compositor_protocol::seat::SeatEvent;
use egui::{Event, Pos2};

use crate::InputMapper;
use crate::input::frame_end;

#[derive(Default)]
pub(crate) struct PendingInput {
    mapper: InputMapper,
    events: Vec<Event>,
    // The surface can move while events wait. The first events have positions for these
    // earlier places, and the other events have positions for the current place.
    earlier_places: VecDeque<EarlierPlace>,
}

struct EarlierPlace {
    events_end: usize,
    screen_origin: Pos2,
}

pub(crate) struct FrameEvents {
    pub(crate) events: Vec<Event>,
    pub(crate) screen_origin: Pos2,
}

impl PendingInput {
    pub(crate) fn map(&mut self, event: SeatEvent) {
        self.mapper.map(event, &mut self.events);
    }

    #[cfg(target_os = "muffin")]
    pub(crate) fn cancel_key(&mut self, key: compositor_protocol::seat::KeyEvent) {
        self.mapper.cancel_key(key, &mut self.events);
    }

    #[cfg(target_os = "muffin")]
    pub(crate) fn push_mapped(&mut self, events: Vec<Event>) {
        self.events.extend(events);
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    #[cfg(target_os = "muffin")]
    pub(crate) fn into_events(self) -> Vec<Event> {
        self.events
    }

    pub(crate) fn move_surface(&mut self, old_origin: Pos2, new_origin: Pos2) {
        if old_origin == new_origin {
            return;
        }
        // The user pressed the control that was below the cursor in the old place. If we adapt
        // the position of that press, it can reach a neighbor of the control. Thus the events
        // up to the last press or release keep the old place.
        let buttons_end = self
            .events
            .iter()
            .rposition(|event| matches!(event, Event::PointerButton { .. }))
            .map_or(0, |index| index + 1);
        let earlier_end = self
            .earlier_places
            .back()
            .map_or(0, |place| place.events_end);
        if buttons_end > earlier_end {
            self.earlier_places.push_back(EarlierPlace {
                events_end: buttons_end,
                screen_origin: old_origin,
            });
        }
        let offset = old_origin - new_origin;
        let motions = self.events[buttons_end..]
            .iter_mut()
            .filter_map(|event| match event {
                Event::PointerMoved(position) => Some(position),
                _ => None,
            });
        for position in motions {
            *position += offset;
        }
        self.mapper.move_pointer(offset);
    }

    pub(crate) fn take_frame(&mut self, current_origin: Pos2) -> FrameEvents {
        let end = frame_end(&self.events);
        let screen_origin = self
            .earlier_places
            .front()
            .map_or(current_origin, |place| place.screen_origin);
        for place in &mut self.earlier_places {
            place.events_end = place.events_end.saturating_sub(end);
        }
        self.earlier_places.retain(|place| place.events_end > 0);
        FrameEvents {
            events: self.events.drain(..end).collect(),
            screen_origin,
        }
    }
}

#[cfg(test)]
mod tests {
    use compositor_protocol::seat::{InputSerial, PointerButtonEvent, PointerMotionEvent};
    use egui::{Button, Context, RawInput, Rect, Vec2};
    use libinput::{ButtonState, Modifiers, MouseButton};

    use super::*;

    #[derive(Clone, Copy)]
    enum Step {
        MoveCursorOnScreen(i32, i32),
        Button(ButtonState),
        MoveSurfaceOnScreen(i32, i32),
    }

    const PRESS: Step = Step::Button(ButtonState::Pressed);
    const RELEASE: Step = Step::Button(ButtonState::Released);

    const BUTTON_WIDTH: i32 = 100;

    #[derive(Default)]
    struct FrameResults {
        pointer_positions_on_screen: Vec<Pos2>,
        clicked_buttons: Vec<&'static str>,
    }

    fn run_frames_with_buttons_x_and_y(steps: &[Step], events_per_read: usize) -> FrameResults {
        let ctx = Context::default();
        let mut results = FrameResults::default();
        let mut show = |events: Vec<Event>| {
            let input = RawInput {
                focused: true,
                events,
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| {
                let size = Vec2::new(BUTTON_WIDTH as f32, 30.0);
                for (name, left) in [("X", 0.0), ("Y", size.x)] {
                    let place = Rect::from_min_size(Pos2::new(left, 0.0), size);
                    if ui.put(place, Button::new(name)).clicked() {
                        results.clicked_buttons.push(name);
                    }
                }
            })
            .drop_without_applying_deltas();
        };
        // egui finds the button below a press with the places of the frame before.
        show(Vec::new());

        let mut pending = PendingInput::default();
        let (mut left, mut top) = (0, 0);
        let origin = |left: i32, top: i32| Pos2::new(left as f32, top as f32);
        for read in steps.chunks(events_per_read) {
            for step in read {
                let event = match *step {
                    Step::MoveCursorOnScreen(x, y) => {
                        SeatEvent::PointerMotion(PointerMotionEvent {
                            x: x - left,
                            y: y - top,
                        })
                    }
                    Step::Button(state) => SeatEvent::PointerButton(PointerButtonEvent {
                        button: MouseButton::Left,
                        state,
                        modifiers: Modifiers::default(),
                        serial: InputSerial(1),
                    }),
                    Step::MoveSurfaceOnScreen(x, y) => {
                        pending.move_surface(origin(left, top), origin(x, y));
                        (left, top) = (x, y);
                        continue;
                    }
                };
                pending.map(event);
            }
            while !pending.is_empty() {
                let FrameEvents {
                    events,
                    screen_origin,
                } = pending.take_frame(origin(left, top));
                let positions = events.iter().filter_map(|event| match event {
                    Event::PointerMoved(position) | Event::PointerButton { pos: position, .. } => {
                        Some(*position)
                    }
                    _ => None,
                });
                results
                    .pointer_positions_on_screen
                    .extend(positions.map(|position| screen_origin + position.to_vec2()));
                show(events);
            }
        }
        results
    }

    #[test]
    fn a_surface_that_moves_leaves_each_position_at_its_place_on_the_screen() {
        let steps = [
            Step::MoveCursorOnScreen(110, 10),
            Step::MoveCursorOnScreen(120, 10),
            Step::MoveSurfaceOnScreen(40, 5),
            Step::MoveCursorOnScreen(130, 12),
            PRESS,
            Step::MoveCursorOnScreen(140, 13),
            Step::MoveSurfaceOnScreen(20, 0),
            RELEASE,
            Step::MoveSurfaceOnScreen(30, 8),
            Step::MoveCursorOnScreen(150, 14),
        ];
        let expected = [
            (110.0, 10.0),
            (120.0, 10.0),
            (130.0, 12.0),
            (130.0, 12.0),
            (140.0, 13.0),
            (140.0, 13.0),
            (150.0, 14.0),
        ]
        .map(|(x, y)| Pos2::new(x, y));
        for events_per_read in 1..=steps.len() {
            let results = run_frames_with_buttons_x_and_y(&steps, events_per_read);
            assert_eq!(
                results.pointer_positions_on_screen, expected,
                "{events_per_read} events in a read"
            );
        }
    }

    #[test]
    fn a_press_before_a_move_stays_on_the_control_that_the_user_pressed() {
        let cursor_on_x = Step::MoveCursorOnScreen(50, 10);
        let press_x = [cursor_on_x, PRESS];
        let move_y_below_cursor = [Step::MoveSurfaceOnScreen(-BUTTON_WIDTH, 0), cursor_on_x];
        let release_on_y = [&press_x[..], &move_y_below_cursor, &[RELEASE]].concat();
        let release_on_x = [&press_x[..], &[RELEASE], &move_y_below_cursor].concat();
        for events_per_read in 1..=release_on_y.len() {
            let clicked_buttons = |steps: &[Step]| {
                run_frames_with_buttons_x_and_y(steps, events_per_read).clicked_buttons
            };
            let message = format!("{events_per_read} events in a read");
            assert!(clicked_buttons(&release_on_y).is_empty(), "{message}");
            assert_eq!(clicked_buttons(&release_on_x), ["X"], "{message}");
        }
    }
}
