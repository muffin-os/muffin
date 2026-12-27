//! This module turns libinput events into egui events. The mapping has no device code.

use std::fmt;

use compositor_cursor::pointer::{Pointer, PointerChange};
use egui::{
    Event as EguiEvent, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Pos2, TouchPhase, Vec2,
};
use libinput::{
    BACKSPACE, ButtonState, ENTER, Event, KeyCode, KeyState, Keyboard, MouseButton, TAB,
};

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

    /// This function returns the screen point `(x, y)` in window coordinates,
    /// or `None` when the point is outside the window.
    fn to_window(self, (x, y): (u32, u32)) -> Option<Pos2> {
        let local_x = x.checked_sub(self.x).filter(|&local| local < self.width)?;
        let local_y = y.checked_sub(self.y).filter(|&local| local < self.height)?;
        Some(Pos2::new(local_x as f32, local_y as f32))
    }

    /// This function returns the window point that is nearest to the screen point `(x, y)`.
    fn clamp_to_window(self, (x, y): (u32, u32)) -> Pos2 {
        let local = |screen: u32, origin: u32, extent: u32| {
            screen.saturating_sub(origin).min(extent.saturating_sub(1)) as f32
        };
        Pos2::new(local(x, self.x, self.width), local(y, self.y, self.height))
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
/// This state is the pointer position, the modifier and Caps Lock state of the
/// US keymap, and an in-process clipboard.
pub struct InputMapper {
    window: WindowRect,
    /// The pointer uses the same model as the compositor. As a result, the
    /// egui pointer is at the position where the user sees the cursor.
    pointer: Pointer,
    /// This is the pointer position in window coordinates. It is `None` when
    /// the pointer is outside the window.
    position: Option<Pos2>,
    keyboard: Keyboard,
    /// This is the last text that egui copies. No system clipboard exists.
    clipboard: String,
}

impl InputMapper {
    /// `InputMapper::new` makes a mapper for a window at `window` on a screen
    /// of `screen_width` by `screen_height` pixels. The pointer starts at the
    /// screen center, as the compositor pointer does.
    pub fn new(window: WindowRect, screen_width: u32, screen_height: u32) -> Self {
        let pointer = Pointer::new(screen_width, screen_height);
        Self {
            window,
            position: window.to_window(pointer.position()),
            pointer,
            keyboard: Keyboard::new(),
            clipboard: String::new(),
        }
    }

    /// This function returns the pointer position in window coordinates, or `None` outside the window.
    pub fn pointer_position(&self) -> Option<Pos2> {
        self.position
    }

    pub fn modifiers(&self) -> Modifiers {
        let ctrl = self.keyboard.is_ctrl_down();
        Modifiers {
            alt: self.keyboard.is_alt_down(),
            ctrl,
            shift: self.keyboard.is_shift_down(),
            mac_cmd: false,
            command: ctrl,
        }
    }

    /// This function keeps `text` for the next paste.
    pub fn set_clipboard(&mut self, text: String) {
        self.clipboard = text;
    }

    /// This function adds the egui events of `event` to `out`.
    pub fn map(&mut self, event: Event, out: &mut Vec<EguiEvent>) {
        match event {
            Event::Motion { .. } | Event::Button { .. } | Event::Position { .. } => {
                self.map_pointer(event, out);
            }
            Event::Wheel { delta } => {
                if self.position.is_some() {
                    out.push(EguiEvent::MouseWheel {
                        unit: MouseWheelUnit::Line,
                        delta: Vec2::new(0.0, delta as f32),
                        phase: TouchPhase::Move,
                        source: MouseWheelSource::Wheel,
                        modifiers: self.modifiers(),
                    });
                }
            }
            Event::Key { code, state } => self.map_key(code, state, out),
        }
    }

    fn map_pointer(&mut self, event: Event, out: &mut Vec<EguiEvent>) {
        match self.pointer.apply(event) {
            None => {}
            Some(PointerChange::Moved) => {
                let position = self.window.to_window(self.pointer.position());
                match position {
                    Some(pos) => out.push(EguiEvent::PointerMoved(pos)),
                    None if self.position.is_some() => out.push(EguiEvent::PointerGone),
                    None => {}
                }
                self.position = position;
            }
            Some(PointerChange::Button { button, state }) => {
                let is_pressed = state == ButtonState::Pressed;
                // A release outside the window still goes to egui, so that a
                // drag that leaves the window ends.
                let pos = match self.position {
                    Some(pos) => pos,
                    None if !is_pressed => self.window.clamp_to_window(self.pointer.position()),
                    None => return,
                };
                out.push(EguiEvent::PointerButton {
                    pos,
                    button: pointer_button(button),
                    pressed: is_pressed,
                    modifiers: self.modifiers(),
                });
            }
        }
    }

    fn map_key(&mut self, code: KeyCode, state: KeyState, out: &mut Vec<EguiEvent>) {
        let is_down = state != KeyState::Released;
        let before = self.modifiers();
        let typed = self.keyboard.apply(Event::Key { code, state });
        let modifiers = self.modifiers();
        if modifiers != before || code.is_modifier() {
            out.push(EguiEvent::ModifiersChanged(modifiers));
        }
        if let Some(key) = egui_key(code) {
            if is_down && modifiers.command {
                // egui takes these from the platform and not from the key events.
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
                modifiers,
            });
        }
        if let Some(c) = typed
            && !modifiers.ctrl
            && !modifiers.alt
            && ![ENTER, BACKSPACE, TAB].contains(&c)
        {
            out.push(EguiEvent::Text(c.to_string()));
        }
    }
}

/// `frame_end` returns the number of events at the start of `events` that go
/// into one frame. These are all the events, or the events up to and including
/// the first press of Enter. A single-line `TextEdit` loses the focus at
/// Enter and ignores the remaining events of the frame. Because of this, the next frame
/// must get the text that the user types after Enter.
#[cfg(any(target_os = "muffin", test))]
pub(crate) fn frame_end(events: &[EguiEvent]) -> usize {
    events
        .iter()
        .position(|event| {
            matches!(
                event,
                EguiEvent::Key {
                    key: Key::Enter,
                    pressed: true,
                    ..
                }
            )
        })
        .map_or(events.len(), |enter| enter + 1)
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
    // F1 to F10 have the codes 59 to 68.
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
    if let Some(key) = in_row(2, &DIGITS).or_else(|| in_row(59, &FUNCTION_KEYS)) {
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
        KeyCode(87) => Key::F11,
        KeyCode(88) => Key::F12,
        KeyCode(102) => Key::Home,
        KeyCode(104) => Key::PageUp,
        KeyCode(107) => Key::End,
        KeyCode(109) => Key::PageDown,
        KeyCode(110) => Key::Insert,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: WindowRect = WindowRect {
        x: 100,
        y: 50,
        width: 600,
        height: 500,
    };
    const KEY_A: KeyCode = KeyCode(30);
    const KEY_C: KeyCode = KeyCode(46);
    const KEY_V: KeyCode = KeyCode(47);
    const KEY_1: KeyCode = KeyCode(2);

    fn mapper() -> InputMapper {
        InputMapper::new(WINDOW, 800, 600)
    }

    fn map(mapper: &mut InputMapper, event: Event) -> Vec<EguiEvent> {
        let mut out = Vec::new();
        mapper.map(event, &mut out);
        out
    }

    fn key(code: KeyCode, state: KeyState) -> Event {
        Event::Key { code, state }
    }

    fn texts(events: &[EguiEvent]) -> Vec<&str> {
        events
            .iter()
            .filter_map(|event| match event {
                EguiEvent::Text(text) => Some(text.as_str()),
                _ => None,
            })
            .collect()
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
    fn absolute_positions_do_not_move_the_pointer() {
        let mut mapper = mapper();
        assert_eq!(map(&mut mapper, Event::Position { x: 0, y: 0 }), []);
        assert_eq!(mapper.pointer_position(), Some(Pos2::new(300.0, 250.0)));
    }

    #[test]
    fn pointer_starts_at_the_screen_centre_in_window_coordinates() {
        assert_eq!(mapper().pointer_position(), Some(Pos2::new(300.0, 250.0)));
    }

    #[test]
    fn motion_subtracts_the_window_origin_and_leaving_gives_pointer_gone() {
        let mut mapper = mapper();
        assert_eq!(
            map(&mut mapper, Event::Motion { dx: -290, dy: -240 }),
            [EguiEvent::PointerMoved(Pos2::new(10.0, 10.0))]
        );
        assert_eq!(
            map(&mut mapper, Event::Motion { dx: -20, dy: 0 }),
            [EguiEvent::PointerGone]
        );
        assert_eq!(mapper.pointer_position(), None);
        assert_eq!(map(&mut mapper, Event::Motion { dx: -5, dy: 0 }), []);
        assert_eq!(
            map(&mut mapper, Event::Motion { dx: 15, dy: 0 }),
            [EguiEvent::PointerMoved(Pos2::new(0.0, 10.0))]
        );
    }

    #[test]
    fn buttons_map_to_pointer_buttons_at_the_pointer() {
        let mut mapper = mapper();
        let press = Event::Button {
            button: MouseButton::Left,
            state: ButtonState::Pressed,
        };
        assert_eq!(
            map(&mut mapper, press),
            [EguiEvent::PointerButton {
                pos: Pos2::new(300.0, 250.0),
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::NONE,
            }]
        );
        // The pointer leaves the window with the button down, and the
        // release still reaches egui at the nearest window point.
        map(&mut mapper, Event::Motion { dx: -10_000, dy: 0 });
        let release = Event::Button {
            button: MouseButton::Left,
            state: ButtonState::Released,
        };
        assert_eq!(
            map(&mut mapper, release),
            [EguiEvent::PointerButton {
                pos: Pos2::new(0.0, 250.0),
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: Modifiers::NONE,
            }]
        );
        // A press outside the window does not reach egui.
        assert_eq!(map(&mut mapper, press), []);
    }

    #[test]
    fn wheel_maps_to_line_steps_inside_the_window() {
        let mut mapper = mapper();
        let events = map(&mut mapper, Event::Wheel { delta: -2 });
        assert!(matches!(
            events.as_slice(),
            [EguiEvent::MouseWheel { unit: MouseWheelUnit::Line, delta, .. }] if *delta == Vec2::new(0.0, -2.0)
        ));
        map(&mut mapper, Event::Motion { dx: 10_000, dy: 0 });
        assert_eq!(map(&mut mapper, Event::Wheel { delta: 1 }), []);
    }

    #[test]
    fn keys_give_key_and_text_events_with_shift() {
        let mut mapper = mapper();
        let events = map(&mut mapper, key(KEY_A, KeyState::Pressed));
        assert_eq!(texts(&events), ["a"]);
        assert!(events.contains(&EguiEvent::Key {
            key: Key::A,
            physical_key: Some(Key::A),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }));

        map(&mut mapper, key(KeyCode::LEFT_SHIFT, KeyState::Pressed));
        assert_eq!(mapper.modifiers(), Modifiers::SHIFT);
        assert_eq!(
            texts(&map(&mut mapper, key(KEY_1, KeyState::Pressed))),
            ["!"]
        );
        assert_eq!(
            texts(&map(&mut mapper, key(KEY_A, KeyState::Repeated))),
            ["A"]
        );
        assert_eq!(
            texts(&map(&mut mapper, key(KEY_A, KeyState::Released))),
            Vec::<&str>::new()
        );
    }

    #[test]
    fn enter_backspace_and_tab_are_keys_and_not_text() {
        let mut mapper = mapper();
        for (code, expected) in [
            (KeyCode::ENTER, Key::Enter),
            (KeyCode::BACKSPACE, Key::Backspace),
            (KeyCode::TAB, Key::Tab),
        ] {
            let events = map(&mut mapper, key(code, KeyState::Pressed));
            assert_eq!(texts(&events), Vec::<&str>::new());
            assert!(
                events
                    .iter()
                    .any(|event| matches!(event, EguiEvent::Key { key, pressed: true, .. } if *key == expected))
            );
        }
    }

    #[test]
    fn ctrl_suppresses_text_and_gives_clipboard_events() {
        let mut mapper = mapper();
        mapper.set_clipboard("pasted".to_owned());
        let events = map(&mut mapper, key(KeyCode::RIGHT_CTRL, KeyState::Pressed));
        assert_eq!(
            events,
            [EguiEvent::ModifiersChanged(
                Modifiers::CTRL | Modifiers::COMMAND
            )]
        );
        let events = map(&mut mapper, key(KEY_C, KeyState::Pressed));
        assert_eq!(texts(&events), Vec::<&str>::new());
        assert!(events.contains(&EguiEvent::Copy));
        let events = map(&mut mapper, key(KEY_V, KeyState::Pressed));
        assert!(events.contains(&EguiEvent::Paste("pasted".to_owned())));
        map(&mut mapper, key(KeyCode::RIGHT_CTRL, KeyState::Released));
        assert_eq!(mapper.modifiers(), Modifiers::NONE);
        assert_eq!(
            texts(&map(&mut mapper, key(KEY_C, KeyState::Pressed))),
            ["c"]
        );
    }

    #[test]
    fn key_table_covers_navigation_and_punctuation() {
        assert_eq!(egui_key(KeyCode(102)), Some(Key::Home));
        assert_eq!(egui_key(KeyCode(107)), Some(Key::End));
        assert_eq!(egui_key(KeyCode(11)), Some(Key::Num0));
        assert_eq!(egui_key(KeyCode(68)), Some(Key::F10));
        assert_eq!(egui_key(KeyCode(53)), Some(Key::Slash));
        assert_eq!(egui_key(KeyCode(50)), Some(Key::M));
        assert_eq!(egui_key(KeyCode::LEFT_SHIFT), None);
    }

    #[test]
    fn escape_is_a_key_and_not_text() {
        let events = map(&mut mapper(), key(KeyCode::ESC, KeyState::Pressed));
        assert_eq!(
            events,
            [EguiEvent::Key {
                key: Key::Escape,
                physical_key: Some(Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: Modifiers::NONE,
            }]
        );
    }

    #[test]
    fn frame_ends_after_the_first_enter_press() {
        let mut mapper = mapper();
        let mut events = Vec::new();
        for (code, state) in [
            (KEY_A, KeyState::Pressed),
            (KeyCode::ENTER, KeyState::Pressed),
            (KeyCode::ENTER, KeyState::Released),
            (KEY_C, KeyState::Pressed),
            (KeyCode::ENTER, KeyState::Pressed),
        ] {
            mapper.map(key(code, state), &mut events);
        }

        let end = frame_end(&events);

        assert_eq!(texts(&events[..end]), ["a"]);
        assert!(matches!(
            events[end - 1],
            EguiEvent::Key {
                key: Key::Enter,
                pressed: true,
                ..
            }
        ));
        let rest = &events[end..];
        assert_eq!(texts(rest), ["c"]);
        assert_eq!(frame_end(rest), rest.len());
        assert_eq!(frame_end(&[]), 0);
    }
}
