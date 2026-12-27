use std::fmt;

use compositor_protocol::seat::{
    FocusEvent, KeyEvent, PointerButtonEvent, PointerMotionEvent, PointerWheelEvent, SeatEvent,
};
use egui::{
    Event as EguiEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, TouchPhase, Vec2,
};
use libinput::{ButtonState, KeyCode, KeyState, MouseButton};

/// `WindowRect` is the position of the window on the screen, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl WindowRect {
    /// This function returns a window of `width` by `height` in the center of
    /// a screen of `screen_width` by `screen_height`. A side larger than the
    /// screen gets the screen side.
    pub fn centered(
        (screen_width, screen_height): (u32, u32),
        (width, height): (u32, u32),
    ) -> Self {
        let (width, height) = (width.min(screen_width), height.min(screen_height));
        Self {
            x: (screen_width - width) / 2,
            y: (screen_height - height) / 2,
            width,
            height,
        }
    }

    /// This function returns the window point `local` in screen coordinates.
    pub fn to_screen(self, local: Pos2) -> Pos2 {
        Pos2::new(self.x as f32 + local.x, self.y as f32 + local.y)
    }
}

/// This implementation writes the rectangle as `640x480 at (80,60)`.
impl fmt::Display for WindowRect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}x{} at ({},{})",
            self.width, self.height, self.x, self.y
        )
    }
}

/// `InputMapper` holds the state that the mapping needs between events.
#[derive(Default)]
pub struct InputMapper {
    position: Option<Pos2>,
    modifiers: Modifiers,
    /// This is the last text that egui copies. No system clipboard exists.
    clipboard: String,
}

impl InputMapper {
    pub fn new() -> Self {
        Self::default()
    }

    /// This function keeps `text` for the next paste.
    pub fn set_clipboard(&mut self, text: String) {
        self.clipboard = text;
    }

    /// This function adds the egui events of `event` to `out`.
    pub fn map(&mut self, event: SeatEvent, out: &mut Vec<EguiEvent>) {
        match event {
            SeatEvent::Focus(FocusEvent { has_focus }) => {
                if !has_focus {
                    // egui also clears its modifiers when the window loses the
                    // focus.
                    self.modifiers = Modifiers::NONE;
                }
                out.push(EguiEvent::WindowFocused(has_focus));
            }
            SeatEvent::Key(key) => self.map_key(key, out),
            SeatEvent::PointerMotion(PointerMotionEvent { x, y }) => {
                let position = Pos2::new(x as f32, y as f32);
                self.position = Some(position);
                out.push(EguiEvent::PointerMoved(position));
            }
            SeatEvent::PointerButton(PointerButtonEvent {
                button,
                state,
                modifiers,
            }) => {
                self.change_modifiers(modifiers, out);
                // The compositor always sends a motion before a button.
                if let Some(pos) = self.position {
                    out.push(EguiEvent::PointerButton {
                        pos,
                        button: pointer_button(button),
                        pressed: state == ButtonState::Pressed,
                        modifiers: self.modifiers,
                    });
                }
            }
            SeatEvent::PointerWheel(PointerWheelEvent { steps, modifiers }) => {
                self.change_modifiers(modifiers, out);
                out.push(EguiEvent::MouseWheel {
                    unit: MouseWheelUnit::Line,
                    delta: Vec2::new(0.0, steps as f32),
                    phase: TouchPhase::Move,
                    source: MouseWheelSource::Wheel,
                    modifiers: self.modifiers,
                });
            }
            SeatEvent::PointerLeave(_) => {
                self.position = None;
                out.push(EguiEvent::PointerGone);
            }
            SeatEvent::ConfigChanged(_) => {}
        }
    }

    fn change_modifiers(&mut self, modifiers: libinput::Modifiers, out: &mut Vec<EguiEvent>) {
        let modifiers = egui_modifiers(modifiers);
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            out.push(EguiEvent::ModifiersChanged(modifiers));
        }
    }

    fn map_key(&mut self, event: KeyEvent, out: &mut Vec<EguiEvent>) {
        let KeyEvent {
            code,
            state,
            text,
            modifiers,
        } = event;
        self.change_modifiers(modifiers, out);
        let is_down = state != KeyState::Released;
        if let Some(key) = egui_key(code) {
            if is_down && self.modifiers.command {
                // egui does not turn Ctrl+C, Ctrl+X and Ctrl+V into these
                // events. It expects them from the platform.
                match key {
                    Key::C => out.push(EguiEvent::Copy),
                    Key::X => out.push(EguiEvent::Cut),
                    Key::V => out.push(EguiEvent::Paste(self.clipboard.clone())),
                    _ => {}
                }
            }
            out.push(EguiEvent::Key {
                key,
                physical_key: Some(key),
                pressed: is_down,
                repeat: state == KeyState::Repeated,
                modifiers: self.modifiers,
            });
        }
        if let Some(c) = change.typed() {
            out.push(EguiEvent::Text(c.to_string()));
        }
    }
}

/// `frame_end` returns the number of events at the start of `events` that go
/// into one frame. The other events go into the next frames.
///
/// A frame ends after the first press of Enter. A frame also ends before the
/// window loses the focus, unless that loss is the first event.
#[cfg(any(target_os = "muffin", test))]
pub(crate) fn frame_end(events: &[EguiEvent]) -> usize {
    events
        .iter()
        .enumerate()
        .find_map(|(index, event)| match event {
            // A single-line `TextEdit` loses the focus at Enter and ignores the
            // remaining events of the frame. Thus the text that the user types
            // after Enter must go into the next frame.
            EguiEvent::Key {
                key: Key::Enter,
                pressed: true,
                ..
            } => Some(index + 1),
            // The last focus event of a frame sets the window focus for the full
            // frame. A `Slider` ignores its arrow keys in a frame without the
            // window focus. Thus an arrow key from before the loss of the focus
            // must go into an earlier frame. A split at index 0 makes an empty
            // frame, and the queue then never gets shorter.
            EguiEvent::WindowFocused(false) if index > 0 => Some(index),
            _ => None,
        })
        .unwrap_or(events.len())
}

fn pointer_button(button: MouseButton) -> egui::PointerButton {
    match button {
        MouseButton::Left => egui::PointerButton::Primary,
        MouseButton::Right => egui::PointerButton::Secondary,
        MouseButton::Middle => egui::PointerButton::Middle,
    }
}

/// `egui_key` returns the egui key of the US-layout key with the evdev code
/// `code`. egui names a key by its unshifted symbol.
fn egui_key(code: KeyCode) -> Option<Key> {
    const LETTER_ROWS: [(u16, &[Key]); 3] = [
        (
            16,
            &[
                Key::Q,
                Key::W,
                Key::E,
                Key::R,
                Key::T,
                Key::Y,
                Key::U,
                Key::I,
                Key::O,
                Key::P,
            ],
        ),
        (
            30,
            &[
                Key::A,
                Key::S,
                Key::D,
                Key::F,
                Key::G,
                Key::H,
                Key::J,
                Key::K,
                Key::L,
            ],
        ),
        (
            44,
            &[Key::Z, Key::X, Key::C, Key::V, Key::B, Key::N, Key::M],
        ),
    ];
    // The digit row runs from code 2 for '1' to code 11 for '0'.
    const DIGITS: [Key; 10] = [
        Key::Num1,
        Key::Num2,
        Key::Num3,
        Key::Num4,
        Key::Num5,
        Key::Num6,
        Key::Num7,
        Key::Num8,
        Key::Num9,
        Key::Num0,
    ];
    const FUNCTION_KEYS: [Key; 10] = [
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
    ];
    let in_row = |first: u16, keys: &[Key]| {
        let offset = code.0.checked_sub(first)?;
        keys.get(usize::from(offset)).copied()
    };
    for (first, keys) in LETTER_ROWS {
        if let Some(key) = in_row(first, keys) {
            return Some(key);
        }
    }
    if let Some(key) = in_row(2, &DIGITS).or_else(|| in_row(KeyCode::F1.0, &FUNCTION_KEYS)) {
        return Some(key);
    }
    Some(match code {
        KeyCode::ESC => Key::Escape,
        KeyCode::BACKSPACE => Key::Backspace,
        KeyCode::TAB => Key::Tab,
        KeyCode::ENTER => Key::Enter,
        KeyCode::SPACE => Key::Space,
        KeyCode::UP => Key::ArrowUp,
        KeyCode::LEFT => Key::ArrowLeft,
        KeyCode::RIGHT => Key::ArrowRight,
        KeyCode::DOWN => Key::ArrowDown,
        KeyCode::DELETE => Key::Delete,
        KeyCode(12) => Key::Minus,
        KeyCode(13) => Key::Equals,
        KeyCode(26) => Key::OpenBracket,
        KeyCode(27) => Key::CloseBracket,
        KeyCode(39) => Key::Semicolon,
        KeyCode(40) => Key::Quote,
        KeyCode(41) => Key::Backtick,
        KeyCode(43) => Key::Backslash,
        KeyCode(51) => Key::Comma,
        KeyCode(52) => Key::Period,
        KeyCode(53) => Key::Slash,
        KeyCode::F11 => Key::F11,
        KeyCode::F12 => Key::F12,
        KeyCode::HOME => Key::Home,
        KeyCode::PAGE_UP => Key::PageUp,
        KeyCode::END => Key::End,
        KeyCode::PAGE_DOWN => Key::PageDown,
        KeyCode::INSERT => Key::Insert,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY_A: KeyCode = KeyCode(30);
    const KEY_C: KeyCode = KeyCode(46);
    const KEY_V: KeyCode = KeyCode(47);
    const NO_MODIFIERS: libinput::Modifiers = libinput::Modifiers {
        is_shift_down: false,
        is_ctrl_down: false,
        is_alt_down: false,
        is_caps_lock_on: false,
    };
    const CTRL: libinput::Modifiers = libinput::Modifiers {
        is_ctrl_down: true,
        ..NO_MODIFIERS
    };
    const SHIFT: libinput::Modifiers = libinput::Modifiers {
        is_shift_down: true,
        ..NO_MODIFIERS
    };
    const EGUI_CTRL: Modifiers = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };

    fn map(mapper: &mut InputMapper, event: SeatEvent) -> Vec<EguiEvent> {
        let mut out = Vec::new();
        mapper.map(event, &mut out);
        out
    }

    fn key(code: KeyCode, state: KeyState) -> KeyEvent {
        KeyEvent {
            code,
            state,
            text: None,
            modifiers: NO_MODIFIERS,
        }
    }

    fn typed(code: KeyCode, text: char) -> SeatEvent {
        SeatEvent::Key(KeyEvent {
            text: Some(text),
            ..key(code, KeyState::Pressed)
        })
    }

    fn press_with_ctrl(code: KeyCode) -> SeatEvent {
        SeatEvent::Key(KeyEvent {
            modifiers: CTRL,
            ..key(code, PRESSED)
        })
    }

    fn egui_press(key: Key, modifiers: Modifiers) -> EguiEvent {
        EguiEvent::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn motion(x: i32, y: i32) -> SeatEvent {
        SeatEvent::PointerMotion(PointerMotionEvent { x, y })
    }

    fn focus(has_focus: bool) -> SeatEvent {
        SeatEvent::Focus(FocusEvent { has_focus })
    }

    #[test]
    fn centered_window_is_clamped_to_the_screen() {
        let window = WindowRect::centered((800, 600), (640, 480));
        assert_eq!(window.to_string(), "640x480 at (80,60)");
        assert_eq!(
            WindowRect::centered((800, 600), (1000, 100)),
            WindowRect {
                x: 0,
                y: 250,
                width: 800,
                height: 100,
            }
        );
        assert_eq!(
            window.to_screen(Pos2::new(10.0, 20.0)),
            Pos2::new(90.0, 80.0)
        );
    }

    #[test]
    fn a_button_is_at_the_position_of_the_last_motion() {
        let mut mapper = InputMapper::new();
        map(&mut mapper, motion(10, 20));
        assert_eq!(
            map(&mut mapper, motion(-5, 7)),
            [EguiEvent::PointerMoved(Pos2::new(-5.0, 7.0))]
        );
        let release = SeatEvent::PointerButton(PointerButtonEvent {
            button: MouseButton::Right,
            state: ButtonState::Released,
            modifiers: CTRL,
        });
        assert_eq!(
            map(&mut mapper, release),
            [
                EguiEvent::ModifiersChanged(EGUI_CTRL),
                EguiEvent::PointerButton {
                    pos: Pos2::new(-5.0, 7.0),
                    button: egui::PointerButton::Secondary,
                    pressed: false,
                    modifiers: EGUI_CTRL,
                }
            ]
        );
    }

    #[test]
    fn wheel_maps_to_line_steps() {
        let events = map(
            &mut InputMapper::new(),
            SeatEvent::PointerWheel(PointerWheelEvent {
                steps: -2,
                modifiers: NO_MODIFIERS,
            }),
        );
        assert!(matches!(
            events.as_slice(),
            [EguiEvent::MouseWheel { unit: MouseWheelUnit::Line, delta, .. }] if *delta == Vec2::new(0.0, -2.0)
        ));
    }

    #[test]
    fn a_key_gives_its_key_event_and_its_text() {
        let mut mapper = InputMapper::new();
        assert_eq!(
            map(&mut mapper, typed(KEY_A, 'A')),
            [
                egui_press(Key::A, Modifiers::NONE),
                EguiEvent::Text("A".to_owned()),
            ]
        );
        assert_eq!(
            map(
                &mut mapper,
                SeatEvent::Key(key(KeyCode::ENTER, KeyState::Repeated))
            ),
            [EguiEvent::Key {
                key: Key::Enter,
                physical_key: Some(Key::Enter),
                pressed: true,
                repeat: true,
                modifiers: Modifiers::NONE,
            }]
        );
    }

    #[test]
    fn ctrl_gives_clipboard_events() {
        let mut mapper = InputMapper::new();
        mapper.set_clipboard("pasted".to_owned());
        let with_ctrl = |code| {
            SeatEvent::Key(KeyEvent {
                modifiers: CTRL,
                ..key(code, KeyState::Pressed)
            })
        };
        let ctrl = Modifiers::CTRL | Modifiers::COMMAND;
        assert_eq!(
            map(&mut mapper, press_with_ctrl(KeyCode::RIGHT_CTRL)),
            [EguiEvent::ModifiersChanged(EGUI_CTRL)]
        );
        assert_eq!(
            map(&mut mapper, press_with_ctrl(KEY_C)),
            [EguiEvent::Copy, egui_press(Key::C, EGUI_CTRL)]
        );
        assert_eq!(
            map(&mut mapper, with_ctrl(KEY_V)),
            [
                EguiEvent::Paste("pasted".to_owned()),
                egui_press(Key::V, ctrl)
            ]
        );
    }

    #[test]
    fn modifiers_change_again_after_the_window_lost_the_focus() {
        let mut mapper = InputMapper::new();
        let shift_down = SeatEvent::Key(KeyEvent {
            modifiers: SHIFT,
            ..key(KeyCode::LEFT_SHIFT, PRESSED)
        });
        let changed = [EguiEvent::ModifiersChanged(Modifiers::SHIFT)];
        assert_eq!(map(&mut mapper, shift_down), changed);
        assert_eq!(map(&mut mapper, shift_down), []);
        assert_eq!(
            map(&mut mapper, focus(false)),
            [EguiEvent::WindowFocused(false)]
        );
        assert_eq!(map(&mut mapper, shift_down), changed);
    }

    #[test]
    fn key_table_covers_navigation_and_punctuation() {
        assert_eq!(egui_key(KeyCode::HOME), Some(Key::Home));
        assert_eq!(egui_key(KeyCode::END), Some(Key::End));
        assert_eq!(egui_key(KeyCode(11)), Some(Key::Num0));
        assert_eq!(egui_key(KeyCode::F10), Some(Key::F10));
        assert_eq!(egui_key(KeyCode(53)), Some(Key::Slash));
        assert_eq!(egui_key(KeyCode(50)), Some(Key::M));
        assert_eq!(egui_key(KeyCode::ESC), Some(Key::Escape));
        assert_eq!(egui_key(KeyCode::LEFT_SHIFT), None);
    }

    fn frames_of(seat_events: impl IntoIterator<Item = SeatEvent>) -> Vec<Vec<EguiEvent>> {
        let mut mapper = InputMapper::new();
        let mut events = Vec::new();
        for event in seat_events {
            mapper.map(event, &mut events);
        }
        let mut frames = Vec::new();
        while !events.is_empty() {
            let end = frame_end(&events);
            frames.push(events.drain(..end).collect());
        }
        frames
    }

    #[test]
    fn each_press_and_release_of_a_key_is_the_first_event_of_its_frame() {
        let release = |code| SeatEvent::Key(key(code, KeyChange::Released));
        let press = |code| SeatEvent::Key(key(code, PRESSED));
        let egui_release = |key| EguiEvent::Key {
            key,
            physical_key: Some(key),
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let text = |text: &str| EguiEvent::Text(text.to_owned());

        let frames = frames_of([
            typed(KEY_A, 'a'),
            enter(KeyState::Pressed),
            enter(KeyState::Released),
            typed(KEY_C, 'c'),
            enter(KeyState::Pressed),
        ]);
        // Each typed key gives a key event and a text event.
        assert_eq!(frames.iter().map(Vec::len).collect::<Vec<_>>(), [3, 4]);
        assert_eq!(frame_end(&[]), 0);
    }

    #[test]
    fn a_slider_gets_an_arrow_key_from_before_the_loss_of_the_focus() {
        let context = egui::Context::default();
        let mut value = 50;
        let mut has_window_focus = false;
        let right = SeatEvent::Key(key(KeyCode::RIGHT, PRESSED));
        let frame_that_focuses_the_slider = frames_of([focus(true)]);
        let frames = frames_of([right, focus(false)]);
        for events in frame_that_focuses_the_slider.into_iter().chain(frames) {
            for event in &events {
                if let EguiEvent::WindowFocused(has_focus) = event {
                    has_window_focus = *has_focus;
                }
            }
            let input = egui::RawInput {
                focused: has_window_focus,
                events,
                ..egui::RawInput::default()
            };
            let output = context.run_ui(input, |ui| {
                ui.add(egui::Slider::new(&mut value, 0..=100))
                    .request_focus();
            });
            output.drop_without_applying_deltas();
        }
        assert!(!has_window_focus);
        assert_eq!(value, 51);
    }
}
