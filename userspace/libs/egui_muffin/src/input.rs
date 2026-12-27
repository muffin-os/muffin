use std::fmt;

use compositor_protocol::seat::{
    FocusEvent, KeyChange, KeyEvent, PointerButtonEvent, PointerMotionEvent, PointerWheelEvent,
    SeatEvent,
};
use compositor_protocol::window::{ConfigureEvent, ScreenRect};
use egui::{
    Event as EguiEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, TouchPhase, Vec2,
};
use gfx::api::Rect;
use libinput::{ButtonState, KeyCode, MouseButton};

/// `WindowRect` is the position of the window on the screen, in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

impl WindowRect {
    /// This function returns the window point `local` in screen coordinates.
    pub fn to_screen(self, local: Pos2) -> Pos2 {
        Pos2::new(self.x as f32 + local.x, self.y as f32 + local.y)
    }

    pub fn screen_origin(self) -> Pos2 {
        self.to_screen(Pos2::ZERO)
    }

    pub fn size(self) -> Vec2 {
        Vec2::new(self.width as f32, self.height as f32)
    }
}

impl From<ConfigureEvent> for WindowRect {
    fn from(event: ConfigureEvent) -> Self {
        let ScreenRect {
            x,
            y,
            width,
            height,
        } = event.content;
        Self {
            x,
            y,
            width,
            height,
        }
    }
}

impl From<WindowRect> for egui::Rect {
    fn from(rect: WindowRect) -> Self {
        Self::from_min_size(rect.screen_origin(), rect.size())
    }
}

impl From<Rect> for WindowRect {
    fn from(rect: Rect) -> Self {
        let Rect {
            x,
            y,
            width,
            height,
        } = rect;
        Self {
            x,
            y,
            width,
            height,
        }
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
}

impl InputMapper {
    pub fn new() -> Self {
        Self::default()
    }

    /// The text of [`Paste`](EguiEvent::Paste) is empty, because the mapper does not know the
    /// clipboard.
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
                serial: _,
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

    #[cfg(any(target_os = "muffin", test))]
    pub(crate) fn move_pointer(&mut self, offset: Vec2) {
        if let Some(position) = &mut self.position {
            *position += offset;
        }
    }

    fn change_modifiers(&mut self, modifiers: libinput::Modifiers, out: &mut Vec<EguiEvent>) {
        let modifiers = egui_modifiers(modifiers);
        if modifiers != self.modifiers {
            self.modifiers = modifiers;
            out.push(EguiEvent::ModifiersChanged(modifiers));
        }
    }

    #[cfg(any(target_os = "muffin", test))]
    pub(crate) fn cancel_key(&mut self, event: KeyEvent, out: &mut Vec<EguiEvent>) {
        // A control can start its command at the release of a key, so a canceled key must give
        // no release. Only a loss of the window focus makes egui forget its keys without a
        // release.
        const FORGET_KEYS: [EguiEvent; 2] = [
            EguiEvent::WindowFocused(false),
            EguiEvent::WindowFocused(true),
        ];
        let did_egui_get_press = logical_key(&event).is_some();
        if !did_egui_get_press {
            self.map_key(event, out);
        } else if !out.ends_with(&FORGET_KEYS) {
            self.modifiers = Modifiers::NONE;
            out.extend(FORGET_KEYS);
        }
    }

    fn map_key(&mut self, event: KeyEvent, out: &mut Vec<EguiEvent>) {
        let KeyEvent {
            code,
            change,
            unmodified_character: _,
            modifiers,
            serial: _,
        } = event;
        self.change_modifiers(modifiers, out);
        let is_down = matches!(
            change,
            KeyChange::Pressed { .. } | KeyChange::Repeated { .. }
        );
        if let Some(key) = logical_key(&event) {
            if is_down && self.modifiers.command {
                // egui does not turn Ctrl+C, Ctrl+X and Ctrl+V into these
                // events. It expects them from the platform.
                match key {
                    Key::C => out.push(EguiEvent::Copy),
                    Key::X => out.push(EguiEvent::Cut),
                    Key::V => out.push(EguiEvent::Paste(String::new())),
                    _ => {}
                }
            }
            out.push(EguiEvent::Key {
                key,
                physical_key: physical_key(code),
                pressed: is_down,
                repeat: matches!(change, KeyChange::Repeated { .. }),
                modifiers: self.modifiers,
            });
        }
        if let Some(c) = change.typed() {
            out.push(EguiEvent::Text(c.to_string()));
        }
    }
}

/// `frame_end` returns the number of events at the start of `events` that go
/// into one frame.
#[cfg(any(target_os = "muffin", test))]
pub(crate) fn frame_end(events: &[EguiEvent]) -> usize {
    // The first event is always in this frame. If the frame is empty, the queue never gets
    // shorter.
    (1..events.len())
        .find(|&index| must_follow_frame(&events[index], &events[..index]))
        .unwrap_or(events.len())
}

#[cfg(any(target_os = "muffin", test))]
fn must_follow_frame(event: &EguiEvent, frame: &[EguiEvent]) -> bool {
    match event {
        // Tab, Esc, Enter, and a click can change the control that gets the next event, and
        // the change is complete only at the end of the frame. A control also does its action
        // at most one time in a frame, so two clicks need two frames.
        EguiEvent::Key { .. } | EguiEvent::PointerButton { .. } => true,
        // For a press, egui uses the pointer position and the modifier keys at the end of the
        // frame. With a later motion in the same frame, the press reaches a neighbor. With the
        // release of Shift in the same frame, Shift+click is a plain click.
        EguiEvent::PointerMoved(_) | EguiEvent::ModifiersChanged(_) => has_pointer_button(frame),
        // A paste reads the clipboard before its frame, and egui gives the copied text at the
        // end of a frame. Thus a paste must be in a later frame than a copy.
        EguiEvent::Copy | EguiEvent::Cut | EguiEvent::Paste(_) => true,
        // The last focus event of a frame sets the window focus for the full frame, and a
        // `Slider` ignores its arrow keys without the window focus. Thus an arrow key from
        // before the loss of the focus must be in an earlier frame.
        EguiEvent::WindowFocused(false) => true,
        _ => false,
    }
}

#[cfg(any(target_os = "muffin", test))]
fn has_pointer_button(frame: &[EguiEvent]) -> bool {
    // A mouse button is always the first event of its frame.
    matches!(frame, [EguiEvent::PointerButton { .. }, ..])
}

fn pointer_button(button: MouseButton) -> egui::PointerButton {
    match button {
        MouseButton::Left => egui::PointerButton::Primary,
        MouseButton::Right => egui::PointerButton::Secondary,
        MouseButton::Middle => egui::PointerButton::Middle,
    }
}

fn egui_modifiers(modifiers: libinput::Modifiers) -> Modifiers {
    Modifiers {
        alt: modifiers.is_alt_down,
        ctrl: modifiers.is_ctrl_down,
        shift: modifiers.is_shift_down,
        mac_cmd: false,
        command: modifiers.is_ctrl_down,
    }
}

fn logical_key(event: &KeyEvent) -> Option<Key> {
    event
        .unmodified_character
        .and_then(key_with_character)
        .or_else(|| physical_key(event.code))
}

fn key_with_character(unshifted: char) -> Option<Key> {
    // egui names a letter by its capital letter.
    let name = unshifted.to_ascii_uppercase();
    Key::from_name(name.encode_utf8(&mut [0; 4]))
}

fn physical_key(code: KeyCode) -> Option<Key> {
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
    use compositor_protocol::seat::InputSerial;
    use libinput::{Event, KeyState, Keyboard};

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

    const PRESSED: KeyChange = KeyChange::Pressed { typed: None };

    fn key(code: KeyCode, change: KeyChange) -> KeyEvent {
        let press = Event::Key {
            code,
            state: KeyState::Pressed,
        };
        KeyEvent {
            code,
            change,
            unmodified_character: Keyboard::new().apply(press).filter(|c| !c.is_control()),
            modifiers: NO_MODIFIERS,
            serial: InputSerial(1),
        }
    }

    fn typed(code: KeyCode, text: char) -> SeatEvent {
        SeatEvent::Key(key(code, KeyChange::Pressed { typed: Some(text) }))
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

    fn button(state: ButtonState) -> SeatEvent {
        SeatEvent::PointerButton(PointerButtonEvent {
            button: MouseButton::Left,
            state,
            modifiers: NO_MODIFIERS,
            serial: InputSerial(1),
        })
    }

    fn focus(has_focus: bool) -> SeatEvent {
        SeatEvent::Focus(FocusEvent { has_focus })
    }

    #[test]
    fn a_window_point_moves_by_the_position_of_the_window() {
        let window = WindowRect {
            x: 80,
            y: 60,
            width: 640,
            height: 480,
        };
        assert_eq!(window.to_string(), "640x480 at (80,60)");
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
            serial: InputSerial(1),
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
                SeatEvent::Key(key(KeyCode::ENTER, KeyChange::Repeated { typed: None }))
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
        assert_eq!(
            map(&mut mapper, press_with_ctrl(KeyCode::RIGHT_CTRL)),
            [EguiEvent::ModifiersChanged(EGUI_CTRL)]
        );
        assert_eq!(
            map(&mut mapper, press_with_ctrl(KEY_C)),
            [EguiEvent::Copy, egui_press(Key::C, EGUI_CTRL)]
        );
        assert_eq!(
            map(&mut mapper, press_with_ctrl(KEY_V)),
            [
                EguiEvent::Paste(String::new()),
                egui_press(Key::V, EGUI_CTRL)
            ]
        );
    }

    #[test]
    fn the_character_of_a_key_selects_the_key_and_the_clipboard_event() {
        let us_i_and_dvorak_c = KeyCode(23);
        let press = SeatEvent::Key(KeyEvent {
            unmodified_character: Some('c'),
            modifiers: CTRL,
            ..key(us_i_and_dvorak_c, PRESSED)
        });
        assert_eq!(
            map(&mut InputMapper::new(), press),
            [
                EguiEvent::ModifiersChanged(EGUI_CTRL),
                EguiEvent::Copy,
                EguiEvent::Key {
                    key: Key::C,
                    physical_key: Some(Key::I),
                    pressed: true,
                    repeat: false,
                    modifiers: EGUI_CTRL,
                }
            ]
        );
    }

    #[test]
    fn each_character_of_a_us_keyboard_gives_the_key_at_its_position() {
        for code in (0..=57).map(KeyCode) {
            if let Some(unshifted) = key(code, PRESSED).unmodified_character {
                let key = key_with_character(unshifted);
                assert_eq!(key, physical_key(code), "{unshifted:?}");
            }
        }
    }

    #[test]
    fn egui_forgets_a_canceled_key_and_sees_no_release() {
        let mut mapper = InputMapper::new();
        let mut events = map(&mut mapper, SeatEvent::Key(key(KeyCode::SPACE, PRESSED)));
        for code in [KeyCode::LEFT_SHIFT, KeyCode::SPACE, KeyCode::RIGHT] {
            mapper.cancel_key(key(code, KeyChange::Canceled), &mut events);
        }
        assert_eq!(
            events,
            [
                egui_press(Key::Space, Modifiers::NONE),
                EguiEvent::WindowFocused(false),
                EguiEvent::WindowFocused(true),
            ]
        );

        let ctx = egui::Context::default();
        while !events.is_empty() {
            let input = egui::RawInput {
                events: events.drain(..frame_end(&events)).collect(),
                ..egui::RawInput::default()
            };
            ctx.run_ui(input, |ui| {
                assert!(!ui.input(|input| input.key_released(Key::Space)));
            })
            .drop_without_applying_deltas();
        }
        assert!(!ctx.input(|input| input.key_down(Key::Space)));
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
        assert_eq!(physical_key(KeyCode::HOME), Some(Key::Home));
        assert_eq!(physical_key(KeyCode::END), Some(Key::End));
        assert_eq!(physical_key(KeyCode(11)), Some(Key::Num0));
        assert_eq!(physical_key(KeyCode::F10), Some(Key::F10));
        assert_eq!(physical_key(KeyCode(53)), Some(Key::Slash));
        assert_eq!(physical_key(KeyCode(50)), Some(Key::M));
        assert_eq!(physical_key(KeyCode::ESC), Some(Key::Escape));
        assert_eq!(physical_key(KeyCode::LEFT_SHIFT), None);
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
            press(KeyCode::TAB),
            typed(KEY_C, 'c'),
            press(KeyCode::ENTER),
            release(KeyCode::ENTER),
            motion(10, 20),
            press(KeyCode::ESC),
        ]);

        let none = Modifiers::NONE;
        assert_eq!(
            frames,
            [
                vec![egui_press(Key::A, none), text("a")],
                vec![egui_press(Key::Tab, none)],
                vec![egui_press(Key::C, none), text("c")],
                vec![egui_press(Key::Enter, none)],
                vec![
                    egui_release(Key::Enter),
                    EguiEvent::PointerMoved(Pos2::new(10.0, 20.0)),
                ],
                vec![egui_press(Key::Escape, none)],
            ]
        );
        assert_eq!(frame_end(&[]), 0);
    }

    #[test]
    fn each_press_and_release_of_a_mouse_button_is_the_first_event_of_its_frame() {
        let (down, up) = (ButtonState::Pressed, ButtonState::Released);
        let frames = frames_of([
            motion(1, 1),
            motion(2, 2),
            button(down),
            motion(3, 3),
            button(up),
            button(down),
            button(up),
        ]);
        let button_presses: Vec<Vec<Option<bool>>> = frames
            .iter()
            .map(|events| {
                let is_pressed = |event: &EguiEvent| match event {
                    EguiEvent::PointerButton { pressed, .. } => Some(*pressed),
                    _ => None,
                };
                events.iter().map(is_pressed).collect()
            })
            .collect();
        assert_eq!(
            button_presses,
            [
                vec![None, None],
                vec![Some(true)],
                vec![None],
                vec![Some(false)],
                vec![Some(true)],
                vec![Some(false)],
            ]
        );
    }

    #[test]
    fn a_change_of_the_modifier_keys_is_in_a_later_frame_than_the_mouse_button_before_it() {
        let shift_key = |change, modifiers| {
            SeatEvent::Key(KeyEvent {
                modifiers,
                ..key(KeyCode::LEFT_SHIFT, change)
            })
        };
        let press = SeatEvent::PointerButton(PointerButtonEvent {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
            modifiers: SHIFT,
            serial: InputSerial(1),
        });
        let frames = frames_of([
            motion(1, 1),
            shift_key(PRESSED, SHIFT),
            press,
            shift_key(KeyChange::Released, NO_MODIFIERS),
        ]);

        let shift_changes: Vec<Vec<Option<bool>>> = frames
            .iter()
            .map(|events| {
                let is_shift_down = |event: &EguiEvent| match event {
                    EguiEvent::ModifiersChanged(modifiers) => Some(modifiers.shift),
                    _ => None,
                };
                events.iter().map(is_shift_down).collect()
            })
            .collect();
        assert_eq!(
            shift_changes,
            [vec![None, Some(true)], vec![None], vec![Some(false)]]
        );
    }

    #[test]
    fn a_motion_is_in_a_later_frame_than_the_mouse_button_before_it() {
        let event_that_stays_in_the_frame = SeatEvent::PointerWheel(PointerWheelEvent {
            steps: 1,
            modifiers: NO_MODIFIERS,
        });
        let frames = frames_of([
            motion(1, 0),
            button(ButtonState::Pressed),
            event_that_stays_in_the_frame,
            motion(2, 0),
            motion(3, 0),
            button(ButtonState::Released),
            motion(4, 0),
            motion(5, 0),
        ]);

        let motion_xs: Vec<Vec<f32>> = frames
            .iter()
            .map(|events| {
                let x = |event: &EguiEvent| match event {
                    EguiEvent::PointerMoved(position) => Some(position.x),
                    _ => None,
                };
                events.iter().filter_map(x).collect()
            })
            .collect();
        assert_eq!(
            motion_xs,
            [vec![1.0], vec![], vec![2.0, 3.0], vec![], vec![4.0, 5.0]],
            "{frames:?}"
        );
    }

    #[derive(Debug, PartialEq)]
    struct TextsAndSlider {
        texts: [String; 2],
        slider_value: i32,
    }

    impl TextsAndSlider {
        fn new() -> Self {
            Self {
                texts: ["one two".to_owned(), String::new()],
                slider_value: 0,
            }
        }

        fn show(&mut self, context: &egui::Context, events: Vec<EguiEvent>) -> [egui::Rect; 3] {
            let Self {
                texts,
                slider_value,
            } = self;
            let mut places = [egui::Rect::NOTHING; 3];
            let input = egui::RawInput {
                focused: true,
                events,
                ..egui::RawInput::default()
            };
            let output = context.run_ui(input, |ui| {
                let [first, second] = texts.each_mut();
                let slider = egui::Slider::new(&mut *slider_value, 0..=100).show_value(false);
                places = [
                    ui.text_edit_singleline(first).rect,
                    ui.text_edit_singleline(second).rect,
                    ui.add(slider).rect,
                ];
            });
            output.drop_without_applying_deltas();
            places
        }

        fn after(events: &[SeatEvent], events_per_read: usize) -> Self {
            let context = egui::Context::default();
            let mut controls = Self::new();
            controls.show(&context, vec![]);
            let mut mapper = InputMapper::new();
            let mut pending = Vec::new();
            for read in events.chunks(events_per_read) {
                for &event in read {
                    mapper.map(event, &mut pending);
                }
                while !pending.is_empty() {
                    let end = frame_end(&pending);
                    controls.show(&context, pending.drain(..end).collect());
                }
            }
            controls
        }
    }

    #[test]
    fn a_motion_after_a_press_or_a_release_does_not_change_its_result() {
        let [input, _, slider] = TextsAndSlider::new().show(&egui::Context::default(), vec![]);
        let at = |position: Pos2| motion(position.x as i32, position.y as i32);
        let right = |distance| Vec2::new(distance, 0.0);
        let down = button(ButtonState::Pressed);
        let up = button(ButtonState::Released);

        let edge = input.left_bottom() + Vec2::new(20.0, -2.0);
        let below = edge + Vec2::new(0.0, 14.0);
        let press_that_leaves_the_input = [at(edge), down, at(below), up, typed(KEY_A, 'a')];

        let start = input.left_center() + right(4.0);
        let end = start + right(40.0);
        let text_selection = [at(start), down, at(end), up, typed(KEY_A, 'a')];

        let start = slider.left_center() + right(20.0);
        let end = start + right(30.0);
        let slider_drag_and_motion = [at(start), down, at(end), up, at(end + right(8.0))];

        for events in [
            press_that_leaves_the_input,
            text_selection,
            slider_drag_and_motion,
        ] {
            let after_single_reads = TextsAndSlider::after(&events, 1);
            let after_one_read = TextsAndSlider::after(&events, events.len());
            assert_ne!(after_single_reads, TextsAndSlider::new());
            assert_eq!(after_single_reads, after_one_read);
        }
    }

    #[test]
    fn a_paste_is_in_a_later_frame_than_the_copy_and_than_enter() {
        let enter = SeatEvent::Key(key(KeyCode::ENTER, PRESSED));
        let frames = frames_of([press_with_ctrl(KEY_C), enter, press_with_ctrl(KEY_V)]);
        let frame_of = |event| {
            frames
                .iter()
                .position(|events| events.contains(&event))
                .unwrap()
        };
        let copy = frame_of(EguiEvent::Copy);
        let enter = frame_of(egui_press(Key::Enter, Modifiers::NONE));
        let paste = frame_of(EguiEvent::Paste(String::new()));
        assert!(copy < enter && enter < paste, "{frames:?}");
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
