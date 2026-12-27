//! This module selects the window that gets each input event.

use std::collections::BTreeSet;
use std::mem;

use compositor_cursor::pointer::{Pointer, PointerChange};
use compositor_protocol::seat::{
    FocusEvent, KeyEvent, PointerButtonEvent, PointerLeaveEvent, PointerMotionEvent,
    PointerWheelEvent, SeatEvent,
};
use libinput::{ButtonState, Event, KeyCode, KeyState, Keyboard, Modifiers, MouseButton};

/// The seat asks these questions about the windows on the screen. Each position
/// is a pixel of the screen.
pub trait Windows {
    type Id: Copy + Eq;

    /// Returns the window that the user sees at `position`.
    fn at(&self, position: (u32, u32)) -> Option<Self::Id>;

    /// Returns the window above all other windows. This can be a window that is
    /// not visible yet.
    fn top(&self) -> Option<Self::Id>;

    /// Returns the position of the top-left corner of a window. The seat asks
    /// only for a window that [`Windows::at`] returned and that is not closed.
    fn origin(&self, window: Self::Id) -> (u32, u32);
}

/// The pointer is on this window.
#[derive(Clone, Copy, PartialEq, Eq)]
struct PointerFocus<Id> {
    window: Id,
    /// This is the position of the last motion event for the window.
    motion: PointerMotionEvent,
}

/// `Seat` holds the state of the mouse and the keyboard, and the windows that
/// have the pointer and the focus. Each function returns the events for the
/// windows in sequence.
///
/// The owner of the seat calls [`Seat::window_opened`],
/// [`Seat::window_shown`] and [`Seat::window_closed`] after it changes the
/// windows. While one or more windows are open, one of them has the focus.
pub struct Seat<Id> {
    pointer: Pointer,
    pointer_focus: Option<PointerFocus<Id>>,
    keyboard: Keyboard,
    keyboard_focus: Option<Id>,
    /// The focused window has the press of these keys and not their release.
    held_keys: BTreeSet<KeyCode>,
    /// The user typed text after the last movement of the mouse.
    is_typing: bool,
}

impl<Id: Copy + Eq> Seat<Id> {
    #[must_use]
    pub fn new(pointer: Pointer) -> Self {
        Self {
            pointer,
            pointer_focus: None,
            keyboard: Keyboard::new(),
            keyboard_focus: None,
            focused_window: None,
            activated_layers_oldest_first: Vec::new(),
            held_arrow: None,
            is_typing: false,
            last_serial: InputSerial(0),
        }
    }

    #[must_use]
    pub fn pointer(&self) -> Pointer {
        self.pointer
    }

    /// Returns the surface that gets the pointer events.
    #[must_use]
    pub fn pointer_surface(&self) -> Option<Id> {
        self.pointer_focus.map(|focus| focus.surface)
    }

    #[must_use]
    pub fn is_cursor_visible(&self) -> bool {
        !self.has_typed_since_mouse_motion
    }

    /// Selects the windows that get one event of an input device.
    pub fn route_input(
        &mut self,
        event: Event,
        windows: &impl Windows<Id = Id>,
    ) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        if let Event::Motion { .. } = event {
            self.has_typed_since_mouse_motion = false;
        }
        match event {
            Event::Key { code, state } => self.change_key(code, state, &mut events),
            Event::Wheel { delta } => self.send_to_pointer_focus(
                SeatEvent::PointerWheel(PointerWheelEvent {
                    steps: delta,
                    modifiers: self.keyboard.modifiers(),
                }),
                &mut events,
            ),
            Event::Motion { .. } | Event::Button { .. } | Event::Position { .. } => {
                let was_any_button_down = self.pointer.buttons().is_any_down();
                match self.pointer.apply(event) {
                    Some(PointerChange::Moved) => self.update_pointer_focus(windows, &mut events),
                    Some(PointerChange::Button { button, state }) => {
                        self.change_button(button, state, windows, &mut events);
                    }
                    None => {}
                }
            }
        }
        events
    }

    /// The new window gets the focus when no window has it.
    pub fn window_opened(&mut self, window: Id) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        if self.keyboard_focus.is_none() {
            self.focus_window(Some(window), &mut events);
        }
        events
    }

    /// A new window becomes visible. It can be below the cursor.
    pub fn window_shown(&mut self, windows: &impl Windows<Id = Id>) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        self.update_pointer_focus(windows, &mut events);
        events
    }

    /// `window` is no longer one of the `windows`. When it had the focus, the
    /// top window gets it.
    ///
    /// A new window can have the id of the closed one. For the seat, it is a
    /// different window.
    pub fn window_closed(
        &mut self,
        window: Id,
        windows: &impl Windows<Id = Id>,
    ) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        if self
            .pointer_focus
            .is_some_and(|focus| focus.window == window)
        {
            self.pointer_focus = None;
            events.push((window, SeatEvent::PointerLeave(PointerLeaveEvent {})));
        }
        self.update_pointer_focus(windows, &mut events);
        if self.keyboard_focus == Some(window) {
            self.focus_window(windows.top(), &mut events);
        }
        events
    }

    /// Sends the pointer to the window below the cursor. While a button is
    /// down, the pointer stays with the window of the press. When the press was
    /// outside all windows, no window gets the pointer.
    fn update_pointer_focus(
        &mut self,
        windows: &impl Windows<Id = Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        let position = self.pointer.position();
        let surface = if self.pointer.buttons().is_any_down() {
            before.map(|focus| focus.surface)
        } else {
            windows.at(position)
        };
        self.pointer_focus = window.map(|window| PointerFocus {
            window,
            motion: motion_in_window(position, windows.origin(window)),
        });
        if self.pointer_focus == before {
            return;
        }
        if surface != self.pointer_surface() {
            self.leave_pointer_focus(events);
        }
        self.pointer_focus = after;
        if let Some(PointerFocus { surface, motion }) = after {
            events.push((surface, SeatEvent::PointerMotion(motion)));
        }
        events.push((surface, SeatEvent::PointerMotion(motion)));
    }

    fn leave_pointer_focus(&mut self, events: &mut Vec<(Id, SeatEvent)>) {
        self.send_to_pointer_focus(SeatEvent::PointerLeave(PointerLeaveEvent {}), events);
        self.pointer_focus = None;
        self.held_buttons.clear();
    }

    /// Returns the surfaces that this press closes or hides. No surface gets such a press
    /// or its release. The same is true for a press that starts a drag of the window
    /// management, and for a press on the frame of a window. The pointer stays with the
    /// surface that has the press of an earlier button. Without an earlier button, no surface
    /// gets the pointer until the release.
    fn press_button(
        &mut self,
        button: MouseButton,
        surfaces: &impl Surfaces<Id = Id>,
        windows: &mut impl WindowManagement<Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) -> Vec<Id> {
        let pressed = self.pointer_surface();
        let dismissed = surfaces.dismissed_by_press(pressed);
        if !dismissed.is_empty() {
            if self.held_buttons.is_empty() {
                self.leave_pointer_focus(events);
            }
            return dismissed;
        }
        if button == MouseButton::Left
            && self.held_buttons.is_empty()
            && windows.start_drag(self.pointer.position())
        {
            events.push((left, SeatEvent::PointerLeave(PointerLeaveEvent {})));
        }
        if let Some(PointerFocus { window, motion }) = self.pointer_focus {
            events.push((window, SeatEvent::PointerMotion(motion)));
        }
    }

    fn change_button(
        &mut self,
        button: MouseButton,
        state: ButtonState,
        windows: &impl Windows<Id = Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        // The window gets the focus before the press.
        if state == ButtonState::Pressed
            && let Some(PointerFocus { window, .. }) = self.pointer_focus
        {
            self.focus_window(Some(window), events);
        }
        self.send_to_pointer_focus(
            SeatEvent::PointerButton(PointerButtonEvent {
                button,
                state,
                modifiers: self.keyboard.modifiers(),
            }),
            events,
        );
        // The release of the last button can leave the cursor on a different
        // window.
        self.update_pointer_focus(windows, events);
    }

    fn change_key(&mut self, code: KeyCode, state: KeyState, events: &mut Vec<(Id, SeatEvent)>) {
        let typed = self.keyboard.apply(Event::Key { code, state });
        let pressed = PressedKey {
            code,
            unshifted: self.unshifted(code),
            modifiers: self.keyboard.modifiers(),
        };
        if self.keyboard.is_super_down() {
            self.cancel_pressed_keys(events);
            if state == KeyState::Pressed {
                windows.press_with_super(pressed);
            }
            return;
        }
        let Some(window) = self.keyboard_focus else {
            return;
        };
        // A window gets a repeat or a release only for a key that it got the
        // press of.
        let is_for_window = match state {
            KeyState::Pressed => {
                focus.pressed_keys.insert(code);
                if matches!(code, KeyCode::UP | KeyCode::DOWN) {
                    let root = surfaces.popup_root(surface);
                    self.held_arrow = root.map(|root| HeldArrow { code, root });
                }
                true
            }
            KeyState::Repeated => {
                if self.held_arrow.is_some_and(|held| held.code == code) {
                    self.held_keys.insert(code);
                }
                self.held_keys.contains(&code)
            }
            KeyState::Released => focus.pressed_keys.remove(&code),
        };
        if !is_for_window {
            return;
        }
        let modifiers = self.keyboard.modifiers();
        let key = KeyEvent {
            code,
            state,
            text: typed
                .filter(|c| !c.is_control() && !modifiers.is_ctrl_down && !modifiers.is_alt_down),
            modifiers,
        };
        self.is_typing |= key.change.typed().is_some();
        events.push((surface, SeatEvent::Key(key)));
    }

    fn focus_window(&mut self, window: Option<Id>, events: &mut Vec<(Id, SeatEvent)>) {
        if window == self.keyboard_focus {
            return;
        }
        self.release_held_keys(events);
        let focus = |has_focus| SeatEvent::Focus(FocusEvent { has_focus });
        events.extend(self.keyboard_focus.map(|window| (window, focus(false))));
        events.extend(window.map(|window| (window, focus(true))));
        self.keyboard_focus = window;
    }

    /// Sends the release of each key that the focused window thinks is down.
    fn release_held_keys(&mut self, events: &mut Vec<(Id, SeatEvent)>) {
        let Some(window) = self.keyboard_focus else {
            return;
        };
        let surface = focus.surface;
        for code in mem::take(&mut focus.pressed_keys) {
            let canceled = KeyEvent {
                code,
                state: KeyState::Released,
                text: None,
                modifiers: Modifiers {
                    is_caps_lock_on: self.keyboard.is_caps_lock_on(),
                    ..Modifiers::default()
                },
            };
            events.push((window, SeatEvent::Key(release)));
        }
    }

    fn send_to_pointer_focus(&self, event: SeatEvent, events: &mut Vec<(Id, SeatEvent)>) {
        events.extend(self.pointer_focus.map(|focus| (focus.window, event)));
    }
}

/// Returns the screen position `(x, y)` relative to the corner of a window.
///
/// The corner is on the screen, because the user sees the window at one or more
/// positions. Thus each difference fits into an `i32`.
fn motion_in_window((x, y): (u32, u32), (left, top): (u32, u32)) -> PointerMotionEvent {
    PointerMotionEvent {
        x: x.cast_signed() - left.cast_signed(),
        y: y.cast_signed() - top.cast_signed(),
    }
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::*;

    const KEY_A: KeyCode = KeyCode(30);
    const KEY_B: KeyCode = KeyCode(48);

    /// This is one window of the test. The last window of a list is on top.
    #[derive(Clone, Copy)]
    struct Window {
        name: &'static str,
        left: u32,
        top: u32,
        side: u32,
    }

    impl Surface {
        fn columns(&self) -> Range<u32> {
            self.left..self.left + self.side
        }

        fn contains(&self, (x, y): (u32, u32)) -> bool {
            self.columns().contains(&x) && (self.top..self.top + self.side).contains(&y)
        }

        fn title_bar_contains(&self, (x, y): (u32, u32)) -> bool {
            self.kind == Kind::Window
                && self.columns().contains(&x)
                && (self.top - TITLE_BAR_HEIGHT..self.top).contains(&y)
        }

        fn dismissed(&self) -> Dismissed<&'static str> {
            if self.kind == Kind::Menu {
                Dismissed {
                    popup: Some(self.name),
                    layer: None,
                }
            } else {
                Dismissed {
                    popup: None,
                    layer: Some(self.name),
                }
            }
        }
    }

    fn surface_named<'a>(surfaces: &'a [Surface], name: &str) -> Option<&'a Surface> {
        surfaces.iter().find(|surface| surface.name == name)
    }

    fn kind_of(surfaces: &[Surface], name: &str) -> Option<Kind> {
        surface_named(surfaces, name).map(|surface| surface.kind)
    }

    const LOWER: Window = Window {
        name: "lower",
        left: 100,
        top: 100,
        side: 200,
    };
    const UPPER: Window = Window {
        name: "upper",
        left: 200,
        top: 200,
        side: 200,
    };
    const BAR: Surface = Surface {
        name: "bar",
        kind: Kind::Bar,
        left: 0,
        top: 0,
        size: 50,
    };
    const NOTIFICATION: Surface = Surface {
        name: "notification",
        kind: Kind::Notification,
        left: 0,
        top: 500,
        size: 50,
    };
    const LAUNCHER: Surface = Surface {
        name: "launcher",
        kind: Kind::Launcher,
        left: 250,
        top: 250,
        size: 100,
    };
    const MENU: Surface = Surface {
        name: "menu",
        kind: Kind::Menu,
        left: 220,
        top: 220,
        size: 60,
    };

    /// The title bar of a window is above the window.
    const TITLE_BAR_HEIGHT: u32 = 10;
    /// This point is on the title bar of `UPPER`.
    const UPPER_TITLE: (u32, u32) = (350, 195);
    /// This point is on the title bar of `LOWER`.
    const LOWER_TITLE: (u32, u32) = (150, 95);

    impl Surfaces for Vec<Surface> {
        type Id = &'static str;

        fn at(&self, (x, y): (u32, u32)) -> Option<&'static str> {
            let covers = |window: &&Window| {
                (window.left..window.left + window.size).contains(&x)
                    && (window.top..window.top + window.size).contains(&y)
            };
            self.iter().rfind(covers).map(|window| window.name)
        }

        fn top(&self) -> Option<&'static str> {
            self.last().map(|window| window.name)
        }

        fn origin_on_screen(&self, name: &'static str) -> (u32, u32) {
            let surface = self.iter().find(|surface| surface.name == name).unwrap();
            (surface.left, surface.top)
        }

        fn is_window(&self, name: &'static str) -> bool {
            kind_of(self, name) == Some(Kind::Window)
        }

        fn is_visible_layer(&self, name: &'static str) -> bool {
            matches!(
                kind_of(self, name),
                Some(Kind::Bar | Kind::Notification | Kind::Launcher)
            )
        }

        fn is_menu_bar(&self, name: &'static str) -> bool {
            kind_of(self, name) == Some(Kind::Bar)
        }

        fn exclusive_keyboard(&self) -> Option<&'static str> {
            self.iter()
                .find(|surface| surface.kind == Kind::Launcher)
                .map(|surface| surface.name)
        }

        fn popup_keyboard(&self) -> Option<&'static str> {
            self.iter()
                .rfind(|surface| surface.kind == Kind::Menu)
                .map(|surface| surface.name)
        }

        fn popup_root(&self, name: &'static str) -> Option<&'static str> {
            let is_menu = kind_of(self, name) == Some(Kind::Menu);
            let root = if name == BAR_MENU.name { BAR } else { LOWER };
            is_menu.then_some(root.name)
        }

        fn dismissed_by_press(
            &self,
            pressed_surface: Option<&'static str>,
        ) -> Dismissed<&'static str> {
            let is_outside = |&surface: &&'static str| pressed_surface != Some(surface);
            Dismissed {
                popup: self.popup_keyboard().filter(is_outside),
                layer: self.exclusive_keyboard().filter(is_outside),
            }
        }
    }

    #[derive(Default)]
    struct TestWindows {
        pressed_windows: Vec<&'static str>,
        frame_presses: Vec<(&'static str, (u32, u32))>,
        keys_with_super: Vec<PressedKey>,
        used_key: Option<KeyCode>,
        gap_position: Option<(u32, u32)>,
        is_dragging: bool,
    }

    impl WindowManagement<&'static str> for TestWindows {
        fn press_with_super(&mut self, key: PressedKey) {
            self.keys_with_super.push(key);
        }

        fn try_use_key(&mut self, key: PressedKey) -> bool {
            self.used_key == Some(key.code)
        }

        fn press_window(&mut self, window: &'static str) {
            self.pressed_windows.push(window);
        }

        fn press_left_button_on_frame(
            &mut self,
            window: &'static str,
            _: FramePart,
            position: (u32, u32),
        ) {
            self.frame_presses.push((window, position));
        }

        fn try_start_drag(&mut self, position: (u32, u32)) -> bool {
            self.is_dragging = self.gap_position == Some(position);
            self.is_dragging
        }

        fn release_left_button(&mut self) {
            self.is_dragging = false;
        }
    }

    /// `Desk` is a seat with its windows. The screen has 800 x 600 pixels.
    struct Desk {
        seat: Seat<&'static str>,
        windows: Vec<Window>,
    }

    type Events = Vec<(&'static str, SeatEvent)>;

    impl Desk {
        /// The pointer is at (400, 300), and `lower` has the focus.
        fn with_two_windows() -> Self {
            let mut desk = Self {
                seat: Seat::new(Pointer::new(800, 600)),
                windows: Vec::new(),
            };
            for window in [LOWER, UPPER] {
                desk.open(window);
            }
            desk
        }

        fn open(&mut self, window: Window) -> Events {
            self.windows.push(window);
            let mut events = self.seat.window_opened(window.name);
            events.extend(self.seat.window_shown(&self.windows));
            events
        }

        fn close(&mut self, name: &'static str) -> Events {
            self.windows.retain(|window| window.name != name);
            self.seat.window_closed(name, &self.windows)
        }

        fn input(&mut self, event: Event) -> Events {
            self.seat.route_input(event, &self.windows)
        }

        fn move_to(&mut self, (x, y): (u32, u32)) -> Events {
            let (from_x, from_y) = self.seat.pointer().position();
            self.input(Event::Motion {
                dx: x.cast_signed() - from_x.cast_signed(),
                dy: y.cast_signed() - from_y.cast_signed(),
            })
        }

        fn button(&mut self, button: MouseButton, state: ButtonState) -> Events {
            self.input(Event::Button { button, state })
        }

        fn press(&mut self) -> Events {
            self.input(LEFT_PRESS)
        }

        fn release(&mut self) -> Events {
            self.button(MouseButton::Left, ButtonState::Released)
        }

        fn key(&mut self, code: KeyCode, state: KeyState) -> Events {
            self.input(Event::Key { code, state })
        }

        fn type_key(&mut self, code: KeyCode) -> Vec<(&'static str, Option<char>)> {
            let events = self.key(code, KeyState::Pressed);
            self.key(code, KeyState::Released);
            events
                .into_iter()
                .filter_map(|(surface, event)| match event {
                    SeatEvent::Key(key) => Some((surface, key.change.typed())),
                    _ => None,
                })
                .collect()
        }
    }

    fn focus(has_focus: bool) -> SeatEvent {
        SeatEvent::Focus(FocusEvent { has_focus })
    }

    fn motion(x: i32, y: i32) -> SeatEvent {
        SeatEvent::PointerMotion(PointerMotionEvent { x, y })
    }

    const LEFT_PRESS: Event = Event::Button {
        button: MouseButton::Left,
        state: ButtonState::Pressed,
    };

    fn left_button(state: ButtonState) -> SeatEvent {
        SeatEvent::PointerButton(PointerButtonEvent {
            button: MouseButton::Left,
            state,
            modifiers: Modifiers::default(),
        })
    }

    fn released(code: KeyCode) -> SeatEvent {
        SeatEvent::Key(KeyEvent {
            code,
            state: KeyState::Released,
            text: None,
            modifiers: Modifiers::default(),
        })
    }

    const LEAVE: SeatEvent = SeatEvent::PointerLeave(PointerLeaveEvent {});

    #[test]
    fn the_first_window_gets_the_focus_and_the_second_does_not() {
        let mut desk = Desk {
            seat: Seat::new(Pointer::new(800, 600)),
            windows: Vec::new(),
        };
        assert_eq!(desk.type_key(KEY_A), [], "no window gets the key");
        assert_eq!(desk.open(LOWER), [("lower", focus(true))]);
        assert_eq!(desk.open(UPPER), []);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn a_press_moves_the_focus_before_the_window_gets_the_press() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.move_to((250, 260)), [("upper", motion(50, 60))]);
        assert_eq!(
            desk.press(),
            [
                ("lower", focus(false)),
                ("upper", focus(true)),
                ("upper", left_button(ButtonState::Pressed)),
            ]
        );
        assert_eq!(
            desk.release(),
            [("upper", left_button(ButtonState::Released))]
        );
        assert_eq!(desk.type_key(KEY_A), [("upper", Some('a'))]);

        desk.move_to((0, 0));
        assert_eq!(desk.press(), []);
        desk.release();
        assert_eq!(desk.type_key(KEY_A), [("upper", Some('a'))]);
    }

    #[test]
    fn the_pointer_goes_to_the_top_window_below_it() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.move_to((110, 120)), [("lower", motion(10, 20))]);
        assert_eq!(
            desk.move_to((210, 220)),
            [("lower", LEAVE), ("upper", motion(10, 20))]
        );
        assert_eq!(desk.move_to((500, 500)), [("upper", LEAVE)]);
        assert_eq!(desk.move_to((501, 500)), []);
        assert_eq!(desk.input(Event::Wheel { delta: 1 }), []);
    }

    #[test]
    fn pointer_events_stay_with_the_window_of_the_press() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((110, 110));
        desk.press();
        assert_eq!(desk.move_to((210, 90)), [("lower", motion(110, -10))]);
        desk.button(MouseButton::Right, ButtonState::Pressed);
        assert_eq!(
            desk.release(),
            [("lower", left_button(ButtonState::Released))],
            "the right button is still down"
        );
        assert_eq!(desk.move_to((210, 210)), [("lower", motion(110, 110))]);
        let events = desk.button(MouseButton::Right, ButtonState::Released);
        assert_eq!(events[1..], [("lower", LEAVE), ("upper", motion(10, 10))]);
    }

    #[test]
    fn a_press_outside_all_windows_stays_outside() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((0, 0));
        desk.press();
        assert_eq!(desk.move_to((110, 110)), []);
        assert_eq!(desk.release(), [("lower", motion(10, 10))]);
    }

    #[test]
    fn a_window_that_opens_or_closes_below_the_cursor_changes_the_pointer() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((210, 210));
        assert_eq!(
            desk.close("upper"),
            [("upper", LEAVE), ("lower", motion(110, 110))]
        );
        assert_eq!(
            desk.open(UPPER),
            [("lower", LEAVE), ("upper", motion(10, 10))]
        );
    }

    #[test]
    fn the_top_window_gets_the_focus_of_a_closed_window() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(
            desk.close("lower"),
            [("lower", focus(false)), ("upper", focus(true))]
        );
        assert_eq!(desk.close("upper"), [("upper", focus(false))]);
        assert_eq!(desk.open(LOWER), [("lower", focus(true))]);
    }

    #[test]
    fn a_release_after_the_window_closed_goes_to_no_window() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((210, 210));
        desk.press();
        assert_eq!(
            desk.close("upper"),
            [
                ("upper", LEAVE),
                ("upper", focus(false)),
                ("lower", focus(true)),
            ]
        );
        assert_eq!(desk.release(), [("lower", motion(110, 110))]);
    }

    #[test]
    fn a_window_in_place_of_the_closed_one_keeps_the_focus() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((110, 110));
        desk.windows.retain(|window| window.name != "lower");
        desk.windows.push(LOWER);
        assert_eq!(
            desk.seat.window_closed("lower", &desk.windows),
            [("lower", LEAVE), ("lower", motion(10, 10))]
        );
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn a_key_with_super_goes_to_no_window() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.key(KeyCode::LEFT_SUPER, KeyState::Pressed), []);
        assert_eq!(desk.key(KEY_A, KeyState::Pressed), []);
        assert_eq!(desk.key(KeyCode::LEFT_SUPER, KeyState::Released), []);
        assert_eq!(desk.key(KEY_A, KeyState::Repeated), []);
        assert_eq!(desk.key(KEY_A, KeyState::Released), []);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn super_releases_the_keys_that_are_down() {
        let mut desk = Desk::with_two_windows();
        desk.key(KeyCode::LEFT_SHIFT, KeyState::Pressed);
        desk.key(KEY_A, KeyState::Pressed);
        assert_eq!(
            desk.key(KeyCode::RIGHT_SUPER, KeyState::Pressed),
            [
                ("lower", released(KEY_A)),
                ("lower", released(KeyCode::LEFT_SHIFT)),
            ]
        );
        assert_eq!(desk.key(KEY_A, KeyState::Released), []);
    }

    #[test]
    fn a_new_focus_does_not_get_the_rest_of_an_old_key() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((210, 210));
        desk.key(KEY_A, KeyState::Pressed);
        assert_eq!(
            desk.press()[..3],
            [
                ("lower", released(KEY_A)),
                ("lower", focus(false)),
                ("upper", focus(true)),
            ]
        );
        assert_eq!(desk.key(KEY_A, KeyState::Repeated), []);
        assert_eq!(desk.key(KEY_A, KeyState::Released), []);
        assert_eq!(desk.type_key(KEY_B), [("upper", Some('b'))]);
    }

    #[test]
    fn typed_text_hides_the_cursor_until_the_mouse_moves() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((0, 0));
        desk.type_key(KeyCode::ENTER);
        assert!(desk.seat.is_cursor_visible(), "Enter gives no text");
        desk.type_key(KEY_A);
        assert!(!desk.seat.is_cursor_visible());
        desk.press();
        desk.release();
        assert!(!desk.seat.is_cursor_visible(), "the mouse did not move");
        desk.input(Event::Motion { dx: -1, dy: 0 });
        assert!(desk.seat.is_cursor_visible(), "also at the screen edge");

        desk.close("lower");
        desk.close("upper");
        desk.type_key(KEY_A);
        assert!(desk.seat.is_cursor_visible(), "no window gets the text");
    }

    #[test]
    fn only_a_key_that_types_a_character_has_text() {
        let mut desk = Desk::with_two_windows();
        desk.key(KeyCode::LEFT_SHIFT, KeyState::Pressed);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('A'))]);
        desk.key(KeyCode::LEFT_SHIFT, KeyState::Released);
        for code in [KeyCode::ENTER, KeyCode::BACKSPACE, KeyCode::TAB] {
            assert_eq!(desk.type_key(code), [("lower", None)]);
        }
        for modifier in [KeyCode::RIGHT_CTRL, KeyCode::LEFT_ALT] {
            desk.key(modifier, KeyState::Pressed);
            assert_eq!(desk.type_key(KEY_A), [("lower", None)]);
            desk.key(modifier, KeyState::Released);
        }
    }
}
