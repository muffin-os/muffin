use std::collections::BTreeSet;
use std::mem;

use compositor_cursor::pointer::{Pointer, PointerChange};
use compositor_protocol::seat::{
    FocusEvent, InputSerial, KeyChange, KeyEvent, PointerButtonEvent, PointerLeaveEvent,
    PointerMotionEvent, PointerWheelEvent, SeatEvent,
};
use libinput::{
    ButtonState, Event, KeyCode, KeyState, Keyboard, Modifiers, MouseButton, UnknownLayout,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePart {
    Border,
    TitleBar,
    CloseButton,
    /// The compositor fills the content area itself, because the buffer of the client can be
    /// absent or too small.
    EmptyContent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerTarget<Id> {
    Surface(Id),
    /// The compositor draws the frame, so no surface gets the pointer there.
    Frame {
        window: Id,
        part: FramePart,
    },
}

pub trait Surfaces {
    type Id: Copy + Eq;

    fn at(&self, screen_position: (u32, u32)) -> Option<PointerTarget<Self::Id>>;

    /// The seat asks only for a surface that has or gets the pointer, and that is not closed.
    fn origin_on_screen(&self, surface: Self::Id) -> (u32, u32);

    fn is_window(&self, surface: Self::Id) -> bool;

    fn is_visible_layer(&self, surface: Self::Id) -> bool;

    fn is_menu_bar(&self, surface: Self::Id) -> bool;

    fn popup_with_keyboard(&self) -> Option<Self::Id>;

    /// Returns the window or the layer surface that the chain of popups with `surface` starts
    /// at. The result is `None` for a surface that is not an open popup.
    fn popup_root(&self, surface: Self::Id) -> Option<Self::Id>;

    fn visible_layer_with_exclusive_keyboard(&self) -> Option<Self::Id>;

    fn dismissed_by_press(&self, pressed_surface: Option<Self::Id>) -> Dismissed<Self::Id>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dismissed<Id> {
    pub popup: Option<Id>,
    pub layer: Option<Id>,
}

impl<Id> Dismissed<Id> {
    pub const NONE: Self = Self {
        popup: None,
        layer: None,
    };

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.popup.is_none() && self.layer.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PressedKey {
    pub code: KeyCode,
    /// This is `None` for a key without a character and for a control character such as Enter.
    pub unmodified_character: Option<char>,
    pub modifiers: Modifiers,
}

pub trait WindowManagement<Id> {
    /// The repeats of the key give no call.
    fn press_with_super(&mut self, key: PressedKey);

    /// Takes a press or a repeat of a key for the focused window. When the result is `true`, no
    /// surface gets the key.
    fn try_use_key(&mut self, key: PressedKey) -> bool;

    /// The seat gives the focus to `window` itself, so that the window has the keyboard before
    /// it gets the press. The window management must select the same window.
    fn press_window(&mut self, window: Id);

    fn press_left_button_on_frame(&mut self, window: Id, part: FramePart, position: (u32, u32));

    /// Takes a press of the left button. When the result is `true`, no surface has the pointer
    /// until the release.
    fn try_start_drag(&mut self, position: (u32, u32)) -> bool;

    fn release_left_button(&mut self);
}

#[derive(Debug, PartialEq, Eq)]
pub struct Routing<Id> {
    pub events: Vec<(Id, SeatEvent)>,
    pub dismissed: Dismissed<Id>,
}

struct PointerFocus<Id> {
    surface: Id,
    last_motion: PointerMotionEvent,
    // The surface got the press of these buttons, so it must also get their release.
    pressed_buttons: Vec<MouseButton>,
}

struct KeyboardFocus<Id> {
    surface: Id,
    // The surface got the press or a repeat of these keys, so it must also get their release.
    pressed_keys: BTreeSet<KeyCode>,
}

#[derive(Clone, Copy)]
struct HeldArrow<Id> {
    code: KeyCode,
    popup_root: Id,
}

const FIRST_SERIAL: InputSerial = InputSerial(1);

/// `Seat` selects the surfaces that have the pointer and the keyboard.
///
/// The keyboard goes to the first of these that is present: the popup that takes the
/// keyboard, the layer surface with the exclusive keyboard, the last activated layer
/// surface that is visible, and the focused window. The last three stay selected while one
/// before them has the keyboard. Thus the keyboard goes back when a popup closes and when a
/// layer surface becomes hidden.
///
/// The functions without a result only change the selection. [`Seat::surfaces_changed`]
/// returns the events that follow from it.
pub struct Seat<Id> {
    pointer: Pointer,
    pointer_focus: Option<PointerFocus<Id>>,
    keyboard: Keyboard,
    keyboard_focus: Option<KeyboardFocus<Id>>,
    focused_window: Option<Id>,
    activated_layers_oldest_first: Vec<Id>,
    // The user can hold an arrow key to move past a menu item whose submenu opens and takes
    // the keyboard. Thus the repeats of this key also go to the other popups with this root.
    held_arrow: Option<HeldArrow<Id>>,
    has_typed_since_mouse_motion: bool,
    last_serial: Option<InputSerial>,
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
            has_typed_since_mouse_motion: false,
            last_serial: None,
        }
    }

    /// See [`Keyboard::set_layout`].
    pub fn set_keyboard_layout(&mut self, name: &str) -> Result<(), UnknownLayout> {
        self.keyboard.set_layout(name)
    }

    #[must_use]
    pub fn pointer(&self) -> Pointer {
        self.pointer
    }

    #[must_use]
    pub fn pointer_surface(&self) -> Option<Id> {
        self.pointer_focus.as_ref().map(|focus| focus.surface)
    }

    #[must_use]
    pub fn is_cursor_visible(&self) -> bool {
        !self.has_typed_since_mouse_motion
    }

    #[must_use]
    pub fn keyboard_surface(&self) -> Option<Id> {
        self.keyboard_focus.as_ref().map(|focus| focus.surface)
    }

    #[must_use]
    pub fn focused_window_has_keyboard(&self) -> bool {
        self.focused_window.is_some() && self.focused_window == self.keyboard_surface()
    }

    /// Some inputs have no serial, for example a key together with `Super`.
    #[must_use]
    pub fn last_input_serial(&self) -> Option<InputSerial> {
        self.last_serial
    }

    #[must_use]
    pub fn is_input_serial(&self, serial: InputSerial) -> bool {
        self.last_serial
            .is_some_and(|last| (FIRST_SERIAL..=last).contains(&serial))
    }

    pub fn route_input(
        &mut self,
        event: Event,
        surfaces: &impl Surfaces<Id = Id>,
        windows: &mut impl WindowManagement<Id>,
    ) -> Routing<Id> {
        let mut events = Vec::new();
        let mut dismissed = Dismissed::NONE;
        if let Event::Motion { .. } = event {
            self.has_typed_since_mouse_motion = false;
        }
        match event {
            Event::Key { code, state } => {
                self.change_key(code, state, surfaces, windows, &mut events);
            }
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
                    Some(PointerChange::Moved) => self.update_pointer_focus(surfaces, &mut events),
                    Some(PointerChange::Button {
                        button,
                        state: ButtonState::Pressed,
                    }) => {
                        dismissed = self.press_button(
                            button,
                            was_any_button_down,
                            surfaces,
                            windows,
                            &mut events,
                        );
                    }
                    Some(PointerChange::Button {
                        button,
                        state: ButtonState::Released,
                    }) => {
                        if button == MouseButton::Left {
                            windows.release_left_button();
                        }
                        self.release_button(button, surfaces, &mut events);
                    }
                    None => {}
                }
            }
        }
        Routing { events, dismissed }
    }

    pub fn focus_window(&mut self, window: Option<Id>) {
        self.focused_window = window;
    }

    pub fn end_all_activations(&mut self) {
        self.activated_layers_oldest_first.clear();
    }

    pub fn retain_activations(&mut self, should_keep: impl Fn(Id) -> bool) {
        self.activated_layers_oldest_first
            .retain(|&layer| should_keep(layer));
    }

    /// Selects the surfaces again after a surface opened, closed, moved, or changed its
    /// visibility, and after a function without a result changed the selection.
    pub fn surfaces_changed(&mut self, surfaces: &impl Surfaces<Id = Id>) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        self.update_pointer_focus(surfaces, &mut events);
        self.update_keyboard_focus(surfaces, &mut events);
        events
    }

    /// Forgets the surface `closed`. A later surface with the same id is a different surface for
    /// the seat.
    ///
    /// No other surface gets its place before the next [`Seat::surfaces_changed`]. Thus the owner
    /// can close more surfaces, and none of them gets the pointer or the keyboard for a short
    /// time.
    pub fn surface_closed(&mut self, closed: Id) -> Vec<(Id, SeatEvent)> {
        let mut events = Vec::new();
        if self.pointer_surface() == Some(closed) {
            self.leave_pointer_focus(&mut events);
        }
        self.focused_window.take_if(|window| *window == closed);
        self.remove_activation(closed);
        if self.keyboard_surface() == Some(closed) {
            self.give_keyboard_to(None, &mut events);
        }
        events
    }

    /// Returns `true` when `layer` has an activation and no layer surface that is visible now
    /// has a later one.
    #[must_use]
    pub fn is_last_activated_when_visible(
        &self,
        layer: Id,
        surfaces: &impl Surfaces<Id = Id>,
    ) -> bool {
        let last = self
            .activated_layers_oldest_first
            .iter()
            .rfind(|&&other| other == layer || surfaces.is_visible_layer(other));
        last == Some(&layer)
    }

    /// Selects `layer` for the keyboard. A hidden layer surface gets the keyboard when it becomes
    /// visible. A later activation of a different surface does not end this one, so the keyboard
    /// can go back to `layer`.
    pub fn activate(
        &mut self,
        layer: Id,
        surfaces: &impl Surfaces<Id = Id>,
    ) -> Vec<(Id, SeatEvent)> {
        self.remove_activation(layer);
        self.activated_layers_oldest_first.push(layer);
        let mut events = Vec::new();
        self.update_keyboard_focus(surfaces, &mut events);
        events
    }

    /// Ends the activation of `layer` at the request of its client. When the menu bar gives the
    /// keyboard back, all activations end, because the user goes from the menu bar back to the
    /// focused window.
    pub fn release_keyboard(
        &mut self,
        layer: Id,
        surfaces: &impl Surfaces<Id = Id>,
    ) -> Vec<(Id, SeatEvent)> {
        if surfaces.is_menu_bar(layer)
            && surfaces.is_visible_layer(layer)
            && self.is_last_activated_when_visible(layer, surfaces)
        {
            self.end_all_activations();
        }
        self.end_activation(layer, surfaces)
    }

    pub fn end_activation(
        &mut self,
        layer: Id,
        surfaces: &impl Surfaces<Id = Id>,
    ) -> Vec<(Id, SeatEvent)> {
        self.remove_activation(layer);
        let mut events = Vec::new();
        self.update_keyboard_focus(surfaces, &mut events);
        events
    }

    fn remove_activation(&mut self, layer: Id) {
        self.activated_layers_oldest_first
            .retain(|&other| other != layer);
    }

    fn update_pointer_focus(
        &mut self,
        surfaces: &impl Surfaces<Id = Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        let position = self.pointer.position();
        let surface = if self.pointer.buttons().is_any_down() {
            // The user can drag out of a surface, so the pointer stays with the place of the
            // first press. No surface gets the pointer when that place was outside all surfaces.
            self.pointer_surface()
        } else {
            match surfaces.at(position) {
                Some(PointerTarget::Surface(surface)) => Some(surface),
                Some(PointerTarget::Frame { .. }) | None => None,
            }
        };
        if surface != self.pointer_surface() {
            self.leave_pointer_focus(events);
        }
        let Some(surface) = surface else {
            return;
        };
        let motion = motion_in_surface(position, surfaces.origin_on_screen(surface));
        match &mut self.pointer_focus {
            Some(focus) if focus.last_motion == motion => return,
            Some(focus) => focus.last_motion = motion,
            None => {
                self.pointer_focus = Some(PointerFocus {
                    surface,
                    last_motion: motion,
                    pressed_buttons: Vec::new(),
                });
            }
        }
        events.push((surface, SeatEvent::PointerMotion(motion)));
    }

    fn leave_pointer_focus(&mut self, events: &mut Vec<(Id, SeatEvent)>) {
        self.send_to_pointer_focus(SeatEvent::PointerLeave(PointerLeaveEvent {}), events);
        self.pointer_focus = None;
    }

    fn press_button(
        &mut self,
        button: MouseButton,
        was_any_button_down: bool,
        surfaces: &impl Surfaces<Id = Id>,
        windows: &mut impl WindowManagement<Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) -> Dismissed<Id> {
        let position = self.pointer.position();
        let has_earlier_press = self
            .pointer_focus
            .as_ref()
            .is_some_and(|focus| !focus.pressed_buttons.is_empty());
        let dismissed = surfaces.dismissed_by_press(self.pointer_surface());
        if !dismissed.is_empty()
            || button == MouseButton::Left && !has_earlier_press && windows.try_start_drag(position)
        {
            if !has_earlier_press {
                self.leave_pointer_focus(events);
            }
            return dismissed;
        }
        let target = match self.pointer_surface() {
            Some(surface) => Some(PointerTarget::Surface(surface)),
            None if was_any_button_down => None,
            None => surfaces.at(position),
        };
        match target {
            Some(PointerTarget::Surface(surface)) if surfaces.is_window(surface) => {
                self.press_window(surface, surfaces, windows, events);
            }
            Some(PointerTarget::Frame { window, part }) => {
                self.press_window(window, surfaces, windows, events);
                if button == MouseButton::Left {
                    windows.press_left_button_on_frame(window, part, position);
                }
            }
            Some(PointerTarget::Surface(_)) | None => {}
        }
        if let Some(focus) = &mut self.pointer_focus {
            focus.pressed_buttons.push(button);
        }
        self.send_button(button, ButtonState::Pressed, events);
        Dismissed::NONE
    }

    fn press_window(
        &mut self,
        window: Id,
        surfaces: &impl Surfaces<Id = Id>,
        windows: &mut impl WindowManagement<Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        self.focus_window(Some(window));
        self.end_all_activations();
        self.update_keyboard_focus(surfaces, events);
        windows.press_window(window);
    }

    fn release_button(
        &mut self,
        button: MouseButton,
        surfaces: &impl Surfaces<Id = Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        if let Some(focus) = &mut self.pointer_focus
            && let Some(index) = focus
                .pressed_buttons
                .iter()
                .position(|&pressed| pressed == button)
        {
            focus.pressed_buttons.swap_remove(index);
            self.send_button(button, ButtonState::Released, events);
        }
        self.update_pointer_focus(surfaces, events);
    }

    fn send_button(
        &mut self,
        button: MouseButton,
        state: ButtonState,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        let serial = self.next_serial();
        self.send_to_pointer_focus(
            SeatEvent::PointerButton(PointerButtonEvent {
                button,
                state,
                modifiers: self.keyboard.modifiers(),
                serial,
            }),
            events,
        );
    }

    fn next_serial(&mut self) -> InputSerial {
        let serial = self
            .last_serial
            .map_or(FIRST_SERIAL, |last| InputSerial(last.0 + 1));
        self.last_serial = Some(serial);
        serial
    }

    fn change_key(
        &mut self,
        code: KeyCode,
        state: KeyState,
        surfaces: &impl Surfaces<Id = Id>,
        windows: &mut impl WindowManagement<Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        self.held_arrow.take_if(|held| match state {
            KeyState::Pressed => true,
            KeyState::Repeated => false,
            KeyState::Released => held.code == code,
        });
        let typed = self.keyboard.apply(Event::Key { code, state });
        let key = PressedKey {
            code,
            unmodified_character: self.unmodified_character(code),
            modifiers: self.keyboard.modifiers(),
        };
        if self.keyboard.is_super_down() {
            self.cancel_pressed_keys(events);
            if state == KeyState::Pressed {
                windows.press_with_super(key);
            }
            return;
        }
        if state != KeyState::Released
            && self.focused_window_has_keyboard()
            && windows.try_use_key(key)
        {
            return;
        }
        if state == KeyState::Pressed && matches!(code, KeyCode::UP | KeyCode::DOWN) {
            self.held_arrow = self
                .keyboard_surface()
                .and_then(|surface| surfaces.popup_root(surface))
                .map(|popup_root| HeldArrow { code, popup_root });
        }
        self.send_key_to_focus(key, state, typed, events);
    }

    fn send_key_to_focus(
        &mut self,
        key: PressedKey,
        state: KeyState,
        typed: Option<char>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        let PressedKey {
            code,
            unmodified_character,
            modifiers,
        } = key;
        let is_held_arrow = self.held_arrow.is_some_and(|held| held.code == code);
        let Some(focus) = &mut self.keyboard_focus else {
            return;
        };
        let surface = focus.surface;
        if state == KeyState::Pressed || state == KeyState::Repeated && is_held_arrow {
            focus.pressed_keys.insert(code);
        }
        // The press can belong to a surface that lost the keyboard before the release.
        let is_key_of_surface = focus.pressed_keys.contains(&code);
        if state == KeyState::Released {
            focus.pressed_keys.remove(&code);
        }
        if !is_key_of_surface {
            return;
        }
        let typed = typed.filter(|c| !c.is_control() && !modifiers.is_ctrl_or_alt_down());
        self.has_typed_since_mouse_motion |= typed.is_some();
        let event = KeyEvent {
            code,
            change: match state {
                KeyState::Pressed => KeyChange::Pressed { typed },
                KeyState::Repeated => KeyChange::Repeated { typed },
                KeyState::Released => KeyChange::Released,
            },
            unmodified_character,
            modifiers,
            serial: self.next_serial(),
        };
        events.push((surface, SeatEvent::Key(event)));
    }

    fn unmodified_character(&self, code: KeyCode) -> Option<char> {
        self.keyboard
            .unmodified_char(code)
            .filter(|c| !c.is_control())
    }

    fn update_keyboard_focus(
        &mut self,
        surfaces: &impl Surfaces<Id = Id>,
        events: &mut Vec<(Id, SeatEvent)>,
    ) {
        let last_activated_layer = self
            .activated_layers_oldest_first
            .iter()
            .copied()
            .rfind(|&layer| surfaces.is_visible_layer(layer));
        let surface = surfaces
            .popup_with_keyboard()
            .or_else(|| surfaces.visible_layer_with_exclusive_keyboard())
            .or(last_activated_layer)
            .or(self.focused_window);
        let popup_root = surface.and_then(|surface| surfaces.popup_root(surface));
        self.held_arrow
            .take_if(|held| popup_root != Some(held.popup_root));
        if surface != self.keyboard_surface() {
            self.give_keyboard_to(surface, events);
        }
    }

    fn give_keyboard_to(&mut self, surface: Option<Id>, events: &mut Vec<(Id, SeatEvent)>) {
        self.cancel_pressed_keys(events);
        let focus = |has_focus| SeatEvent::Focus(FocusEvent { has_focus });
        events.extend(self.keyboard_surface().map(|before| (before, focus(false))));
        events.extend(surface.map(|surface| (surface, focus(true))));
        self.keyboard_focus = surface.map(|surface| KeyboardFocus {
            surface,
            pressed_keys: BTreeSet::new(),
        });
    }

    fn cancel_pressed_keys(&mut self, events: &mut Vec<(Id, SeatEvent)>) {
        let (Some(focus), Some(serial)) = (&mut self.keyboard_focus, self.last_serial) else {
            return;
        };
        let surface = focus.surface;
        for code in mem::take(&mut focus.pressed_keys) {
            let canceled = KeyEvent {
                code,
                change: KeyChange::Canceled,
                unmodified_character: self.unmodified_character(code),
                modifiers: Modifiers {
                    is_caps_lock_on: self.keyboard.is_caps_lock_on(),
                    ..Modifiers::default()
                },
                serial,
            };
            events.push((surface, SeatEvent::Key(canceled)));
        }
    }

    fn send_to_pointer_focus(&self, event: SeatEvent, events: &mut Vec<(Id, SeatEvent)>) {
        events.extend(self.pointer_surface().map(|surface| (surface, event)));
    }
}

fn motion_in_surface((x, y): (u32, u32), (left, top): (u32, u32)) -> PointerMotionEvent {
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

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Kind {
        Window,
        Bar,
        Notification,
        Launcher,
        Menu,
    }

    #[derive(Clone, Copy)]
    struct Surface {
        name: &'static str,
        kind: Kind,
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

    const LOWER: Surface = Surface {
        name: "lower",
        kind: Kind::Window,
        left: 100,
        top: 100,
        side: 200,
    };
    const UPPER: Surface = Surface {
        name: "upper",
        kind: Kind::Window,
        left: 200,
        top: 200,
        side: 200,
    };
    const BAR: Surface = Surface {
        name: "bar",
        kind: Kind::Bar,
        left: 0,
        top: 0,
        side: 50,
    };
    const NOTIFICATION: Surface = Surface {
        name: "notification",
        kind: Kind::Notification,
        left: 0,
        top: 500,
        side: 50,
    };
    const LAUNCHER: Surface = Surface {
        name: "launcher",
        kind: Kind::Launcher,
        left: 250,
        top: 250,
        side: 100,
    };
    const MENU: Surface = Surface {
        name: "menu",
        kind: Kind::Menu,
        left: 220,
        top: 220,
        side: 60,
    };
    const SUBMENU: Surface = Surface {
        name: "submenu",
        ..MENU
    };
    const BAR_MENU: Surface = Surface {
        name: "bar menu",
        ..MENU
    };

    const TITLE_BAR_HEIGHT: u32 = 10;
    const ON_UPPER_TITLE_BAR: (u32, u32) = (350, 195);
    const ON_LOWER_TITLE_BAR: (u32, u32) = (150, 95);

    impl Surfaces for Vec<Surface> {
        type Id = &'static str;

        fn at(&self, screen_position: (u32, u32)) -> Option<PointerTarget<&'static str>> {
            let surface = self
                .iter()
                .rfind(|surface| surface.contains(screen_position));
            let frame = || {
                self.iter()
                    .rfind(|surface| surface.title_bar_contains(screen_position))
            };
            surface
                .map(|surface| PointerTarget::Surface(surface.name))
                .or_else(|| {
                    frame().map(|window| PointerTarget::Frame {
                        window: window.name,
                        part: FramePart::TitleBar,
                    })
                })
        }

        fn origin_on_screen(&self, name: &'static str) -> (u32, u32) {
            let surface = surface_named(self, name).unwrap();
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

        fn visible_layer_with_exclusive_keyboard(&self) -> Option<&'static str> {
            self.iter()
                .find(|surface| surface.kind == Kind::Launcher)
                .map(|surface| surface.name)
        }

        fn popup_with_keyboard(&self) -> Option<&'static str> {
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
                popup: self.popup_with_keyboard().filter(is_outside),
                layer: self
                    .visible_layer_with_exclusive_keyboard()
                    .filter(is_outside),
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

    struct Desk {
        seat: Seat<&'static str>,
        surfaces: Vec<Surface>,
        windows: TestWindows,
    }

    type Events = Vec<(&'static str, SeatEvent)>;

    impl Desk {
        fn empty() -> Self {
            Self {
                seat: Seat::new(Pointer::new(800, 600)),
                surfaces: Vec::new(),
                windows: TestWindows::default(),
            }
        }

        fn with_two_windows() -> Self {
            let mut desk = Self::empty();
            for window in [LOWER, UPPER] {
                desk.open(window);
            }
            desk
        }

        fn open(&mut self, surface: Surface) -> Events {
            self.surfaces.push(surface);
            self.update()
        }

        fn update(&mut self) -> Events {
            if self.seat.focused_window.is_none() {
                let mut windows = self.surfaces.iter();
                let top = windows.rfind(|surface| surface.kind == Kind::Window);
                self.seat.focus_window(top.map(|window| window.name));
            }
            without_serials(self.seat.surfaces_changed(&self.surfaces))
        }

        fn close(&mut self, name: &'static str) -> Events {
            self.remove_from_screen(name);
            let mut events = without_serials(self.seat.surface_closed(name));
            events.extend(self.update());
            events
        }

        fn hide(&mut self, name: &'static str) -> Events {
            self.remove_from_screen(name);
            self.seat.surfaces_changed(&self.surfaces)
        }

        fn remove_from_screen(&mut self, name: &'static str) {
            self.surfaces.retain(|surface| surface.name != name);
        }

        fn route(&mut self, event: Event) -> Routing<&'static str> {
            self.seat
                .route_input(event, &self.surfaces, &mut self.windows)
        }

        fn input(&mut self, event: Event) -> Events {
            without_serials(self.input_with_serials(event))
        }

        fn input_with_serials(&mut self, event: Event) -> Events {
            let Routing { events, dismissed } = self.route(event);
            assert_eq!(dismissed, Dismissed::NONE);
            events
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

    fn unmodified_us_character(code: KeyCode) -> Option<char> {
        match code {
            KEY_A => Some('a'),
            KEY_B => Some('b'),
            KeyCode::SPACE => Some(' '),
            _ => None,
        }
    }

    fn without_serials(mut events: Events) -> Events {
        for (_, event) in &mut events {
            match event {
                SeatEvent::Key(key) => key.serial = InputSerial(0),
                SeatEvent::PointerButton(button) => button.serial = InputSerial(0),
                _ => {}
            }
        }
        events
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
            serial: InputSerial(0),
        })
    }

    fn canceled(code: KeyCode) -> SeatEvent {
        SeatEvent::Key(KeyEvent {
            code,
            change: KeyChange::Canceled,
            unmodified_character: unmodified_us_character(code),
            modifiers: Modifiers::default(),
            serial: InputSerial(0),
        })
    }

    const LEAVE: SeatEvent = SeatEvent::PointerLeave(PointerLeaveEvent {});

    #[test]
    fn a_press_on_a_frame_gives_the_focus_and_goes_to_no_surface() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(desk.move_to(ON_UPPER_TITLE_BAR), []);
        assert_eq!(
            desk.press(),
            [("bar", focus(false)), ("upper", focus(true))]
        );
        assert_eq!(desk.windows.pressed_windows, ["upper"]);
        assert_eq!(desk.windows.frame_presses, [("upper", ON_UPPER_TITLE_BAR)]);

        let on_upper = (350, 250);
        assert_eq!(desk.move_to(on_upper), [], "the button is still down");
        assert_eq!(desk.release(), [("upper", motion(150, 50))]);
    }

    #[test]
    fn a_button_other_than_the_left_one_gives_only_the_focus_on_a_frame() {
        let mut desk = Desk::with_two_windows();
        desk.move_to(ON_UPPER_TITLE_BAR);
        desk.button(MouseButton::Right, ButtonState::Pressed);
        assert_eq!(desk.windows.pressed_windows, ["upper"]);
        assert_eq!(desk.windows.frame_presses, []);

        desk.move_to(ON_LOWER_TITLE_BAR);
        assert_eq!(desk.press(), [], "the right button is still down");
        assert_eq!(desk.windows.pressed_windows, ["upper"]);
        assert_eq!(desk.windows.frame_presses, []);
    }

    #[test]
    fn a_press_on_a_frame_below_an_open_menu_only_closes_the_menu() {
        let mut desk = Desk::with_two_windows();
        desk.open(MENU);
        desk.move_to(ON_UPPER_TITLE_BAR);
        assert_eq!(desk.route(LEFT_PRESS).dismissed, MENU.dismissed());
        assert_eq!(desk.windows.pressed_windows, Vec::<&str>::new());
        assert_eq!(desk.windows.frame_presses, []);
    }

    #[test]
    fn only_the_selected_window_gets_the_keys() {
        let mut desk = Desk::empty();
        assert_eq!(desk.type_key(KEY_A), [], "no window gets the key");
        assert_eq!(desk.open(LOWER), [("lower", focus(true))]);
        assert_eq!(desk.open(UPPER), []);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);

        desk.seat.focus_window(Some("upper"));
        assert_eq!(
            desk.seat.surfaces_changed(&desk.surfaces),
            [("lower", focus(false)), ("upper", focus(true))]
        );
        assert_eq!(desk.type_key(KEY_A), [("upper", Some('a'))]);

        desk.seat.focus_window(None);
        assert_eq!(
            desk.seat.surfaces_changed(&desk.surfaces),
            [("upper", focus(false))]
        );
        assert_eq!(desk.type_key(KEY_A), []);
    }

    #[test]
    fn each_input_has_a_new_serial() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.seat.last_input_serial(), None);
        assert!(!desk.seat.is_input_serial(InputSerial(0)));
        assert!(!desk.seat.is_input_serial(InputSerial(1)));
        desk.move_to((210, 210));
        let left_release = Event::Button {
            button: MouseButton::Left,
            state: ButtonState::Released,
        };
        let press = |code| Event::Key {
            code,
            state: KeyState::Pressed,
        };
        let serials: Vec<_> = [
            LEFT_PRESS,
            left_release,
            press(KEY_A),
            press(KeyCode::LEFT_SUPER),
        ]
        .into_iter()
        .flat_map(|event| desk.input_with_serials(event))
        .filter_map(|(_, event)| match event {
            SeatEvent::PointerButton(button) => Some(button.serial.0),
            SeatEvent::Key(key) => Some(key.serial.0),
            _ => None,
        })
        .collect();
        assert_eq!(serials, [1, 2, 3, 3], "Super cancels the key");
        assert_eq!(desk.seat.last_input_serial(), Some(InputSerial(3)));
        assert!(!desk.seat.is_input_serial(InputSerial(0)));
        assert!(desk.seat.is_input_serial(InputSerial(3)));
        assert!(!desk.seat.is_input_serial(InputSerial(4)));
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
    fn no_surface_has_the_pointer_during_a_drag_of_the_window_management() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((150, 150));
        desk.windows.gap_position = Some((150, 150));
        assert_eq!(desk.press(), [("lower", LEAVE)]);
        assert!(desk.windows.is_dragging);
        assert_eq!(desk.move_to((350, 350)), []);
        assert_eq!(desk.button(MouseButton::Right, ButtonState::Pressed), []);
        assert_eq!(desk.button(MouseButton::Right, ButtonState::Released), []);
        assert!(desk.windows.is_dragging);
        assert_eq!(desk.release(), [("upper", motion(150, 150))]);
        assert!(!desk.windows.is_dragging);
        assert_eq!(desk.windows.pressed_windows, Vec::<&str>::new());
    }

    #[test]
    fn a_press_during_an_earlier_press_starts_no_drag() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((150, 150));
        desk.windows.gap_position = Some((150, 150));
        desk.button(MouseButton::Right, ButtonState::Pressed);
        assert_eq!(desk.press(), [("lower", left_button(ButtonState::Pressed))]);
        assert!(!desk.windows.is_dragging);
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
    fn a_window_in_place_of_the_closed_one_is_a_new_surface() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((110, 110));
        desk.remove_from_screen("lower");
        desk.surfaces.push(LOWER);
        assert_eq!(
            desk.seat.surface_closed("lower"),
            [("lower", LEAVE), ("lower", focus(false))]
        );
        desk.seat.focus_window(Some("lower"));
        assert_eq!(
            desk.seat.surfaces_changed(&desk.surfaces),
            [("lower", motion(10, 10)), ("lower", focus(true))]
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
                ("lower", canceled(KEY_A)),
                ("lower", canceled(KeyCode::LEFT_SHIFT)),
            ]
        );
        assert_eq!(desk.key(KEY_A, KeyState::Released), []);
    }

    #[test]
    fn the_window_management_gets_each_press_with_super_one_time() {
        let mut desk = Desk::with_two_windows();
        for modifier in [KeyCode::LEFT_SUPER, KeyCode::LEFT_SHIFT] {
            desk.key(modifier, KeyState::Pressed);
        }
        desk.windows.keys_with_super.clear();
        for state in [KeyState::Pressed, KeyState::Repeated, KeyState::Released] {
            assert_eq!(desk.key(KEY_A, state), []);
        }
        let pressed = PressedKey {
            code: KEY_A,
            unmodified_character: Some('a'),
            modifiers: Modifiers {
                is_shift_down: true,
                ..Modifiers::default()
            },
        };
        assert_eq!(desk.windows.keys_with_super, [pressed]);
    }

    #[test]
    fn a_window_does_not_get_a_key_that_the_window_management_uses() {
        let mut desk = Desk::with_two_windows();
        desk.windows.used_key = Some(KEY_A);
        for state in [KeyState::Pressed, KeyState::Repeated, KeyState::Released] {
            assert_eq!(desk.key(KEY_A, state), []);
        }
        assert_eq!(desk.type_key(KEY_B), [("lower", Some('b'))]);
        desk.open(MENU);
        assert_eq!(
            desk.type_key(KEY_A),
            [("menu", Some('a'))],
            "the key is not for a window"
        );
    }

    #[test]
    fn a_new_focus_does_not_get_the_rest_of_an_old_key() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((210, 210));
        desk.key(KEY_A, KeyState::Pressed);
        assert_eq!(
            desk.press()[..3],
            [
                ("lower", canceled(KEY_A)),
                ("lower", focus(false)),
                ("upper", focus(true)),
            ]
        );
        assert_eq!(desk.key(KEY_A, KeyState::Repeated), []);
        assert_eq!(desk.key(KEY_A, KeyState::Released), []);
        assert_eq!(desk.type_key(KEY_B), [("upper", Some('b'))]);
    }

    #[test]
    fn an_exclusive_overlay_takes_the_keyboard_until_it_is_hidden() {
        let mut desk = Desk::with_two_windows();
        desk.key(KEY_B, KeyState::Pressed);
        assert_eq!(
            desk.open(LAUNCHER),
            [
                ("lower", canceled(KEY_B)),
                ("lower", focus(false)),
                ("launcher", focus(true)),
            ]
        );
        assert_eq!(desk.key(KEY_B, KeyState::Released), []);
        assert_eq!(desk.type_key(KEY_A), [("launcher", Some('a'))]);
        assert_eq!(
            desk.hide("launcher"),
            [("launcher", focus(false)), ("lower", focus(true))]
        );
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn a_window_that_opens_or_closes_below_an_overlay_gets_no_focus_event() {
        let mut desk = Desk::empty();
        desk.move_to((0, 0));
        assert_eq!(desk.open(LAUNCHER), [("launcher", focus(true))]);
        assert_eq!(desk.open(LOWER), []);
        assert_eq!(desk.open(UPPER), []);
        assert_eq!(desk.close("lower"), []);
        assert_eq!(
            desk.close("launcher"),
            [("launcher", focus(false)), ("upper", focus(true))]
        );
    }

    #[test]
    fn a_press_outside_the_launcher_has_no_other_effect() {
        let mut desk = Desk::with_two_windows();
        desk.open(LAUNCHER);
        desk.move_to((210, 210));
        assert_eq!(
            desk.route(LEFT_PRESS),
            Routing {
                events: vec![("upper", LEAVE)],
                dismissed: LAUNCHER.dismissed(),
            }
        );
        assert_eq!(
            desk.hide("launcher"),
            [("launcher", focus(false)), ("lower", focus(true))]
        );
        assert_eq!(desk.move_to((211, 211)), []);
        assert_eq!(desk.release(), [("upper", motion(11, 11))]);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn a_press_that_dismisses_a_surface_does_not_end_an_earlier_press() {
        for (dismissed, release_order) in [
            (LAUNCHER, [MouseButton::Left, MouseButton::Right]),
            (LAUNCHER, [MouseButton::Right, MouseButton::Left]),
            (MENU, [MouseButton::Left, MouseButton::Right]),
            (MENU, [MouseButton::Right, MouseButton::Left]),
        ] {
            let mut desk = Desk::with_two_windows();
            desk.move_to((210, 210));
            desk.press();
            desk.open(dismissed);
            let right_press = Event::Button {
                button: MouseButton::Right,
                state: ButtonState::Pressed,
            };
            assert_eq!(
                desk.route(right_press),
                Routing {
                    events: Vec::new(),
                    dismissed: dismissed.dismissed(),
                }
            );
            desk.close(dismissed.name);
            assert_eq!(desk.move_to((211, 211)), [("upper", motion(11, 11))]);
            let events = release_order.map(|button| desk.button(button, ButtonState::Released));
            assert_eq!(
                events.concat(),
                [("upper", left_button(ButtonState::Released))],
                "{} {release_order:?}",
                dismissed.name
            );
        }
    }

    fn key_changes(events: Events) -> Vec<(&'static str, KeyChange)> {
        events
            .into_iter()
            .filter_map(|(surface, event)| match event {
                SeatEvent::Key(key) => Some((surface, key.change)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_held_arrow_key_goes_through_the_menu_and_its_submenu() {
        use KeyChange::{Canceled, Released};
        const PRESSED: KeyChange = KeyChange::Pressed { typed: None };
        const REPEATED: KeyChange = KeyChange::Repeated { typed: None };

        for code in [KeyCode::DOWN, KeyCode::UP] {
            let mut desk = Desk::with_two_windows();
            desk.open(MENU);
            let mut change = |state| key_changes(desk.key(code, state));
            assert_eq!(change(KeyState::Pressed), [("menu", PRESSED)]);
            assert_eq!(change(KeyState::Repeated), [("menu", REPEATED)]);

            assert_eq!(key_changes(desk.open(SUBMENU)), [("menu", Canceled)]);
            let mut change = |state| key_changes(desk.key(code, state));
            assert_eq!(change(KeyState::Repeated), [("submenu", REPEATED)]);
            assert_eq!(change(KeyState::Repeated), [("submenu", REPEATED)]);

            assert_eq!(key_changes(desk.close("submenu")), [("submenu", Canceled)]);
            let mut change = |state| key_changes(desk.key(code, state));
            assert_eq!(change(KeyState::Repeated), [("menu", REPEATED)]);
            assert_eq!(change(KeyState::Released), [("menu", Released)]);
            assert_eq!(change(KeyState::Repeated), [], "the key is up");
        }
    }

    #[test]
    fn a_popup_gets_no_release_without_a_press_or_a_repeat() {
        let mut desk = Desk::with_two_windows();
        desk.open(MENU);
        desk.key(KeyCode::DOWN, KeyState::Pressed);
        desk.open(SUBMENU);
        assert_eq!(desk.key(KeyCode::DOWN, KeyState::Released), []);
        assert_eq!(desk.key(KeyCode::DOWN, KeyState::Repeated), []);
    }

    #[test]
    fn a_different_held_key_stays_with_the_popup_that_got_the_press() {
        // Each press of `Esc` closes one level, so a held `Esc` must not close the next menu.
        for code in [KeyCode::ESC, KeyCode::ENTER, KeyCode::RIGHT, KEY_A] {
            let mut desk = Desk::with_two_windows();
            desk.open(MENU);
            desk.key(code, KeyState::Pressed);
            desk.open(SUBMENU);
            assert_eq!(desk.key(code, KeyState::Repeated), []);
        }
    }

    #[test]
    fn a_held_arrow_key_does_not_leave_the_chain_of_its_popups() {
        type Change = fn(&mut Desk);
        let changes: [(&str, Change); 6] = [
            ("the menu closes", |desk| {
                desk.close("menu");
            }),
            ("a menu of a different surface opens", |desk| {
                desk.close("menu");
                desk.open(BAR_MENU);
            }),
            ("the menu closes, and the next one opens", |desk| {
                desk.close("menu");
                desk.open(SUBMENU);
            }),
            ("the bar has the keyboard", |desk| {
                desk.open(BAR);
                desk.seat.activate("bar", &desk.surfaces);
                desk.close("menu");
            }),
            ("a different key goes down", |desk| {
                desk.key(KEY_A, KeyState::Pressed);
                desk.open(SUBMENU);
            }),
            ("Super goes down", |desk| {
                desk.key(KeyCode::LEFT_SUPER, KeyState::Pressed);
                desk.key(KeyCode::LEFT_SUPER, KeyState::Released);
                desk.open(SUBMENU);
            }),
        ];
        for (name, change) in changes {
            let mut desk = Desk::with_two_windows();
            desk.open(MENU);
            desk.key(KeyCode::DOWN, KeyState::Pressed);
            change(&mut desk);
            assert_eq!(desk.key(KeyCode::DOWN, KeyState::Repeated), [], "{name}");
        }
    }

    #[test]
    fn an_arrow_key_that_a_window_got_does_not_repeat_in_its_menu() {
        let mut desk = Desk::with_two_windows();
        desk.key(KeyCode::DOWN, KeyState::Pressed);
        desk.open(MENU);
        assert_eq!(desk.key(KeyCode::DOWN, KeyState::Repeated), []);
    }

    #[test]
    fn a_popup_has_the_keyboard_before_each_other_surface() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(
            desk.open(MENU),
            [("bar", focus(false)), ("menu", focus(true))]
        );
        assert_eq!(desk.open(LAUNCHER), [], "the launcher opens below the menu");
        assert_eq!(desk.type_key(KEY_A), [("menu", Some('a'))]);
        assert_eq!(
            desk.close("menu"),
            [("menu", focus(false)), ("launcher", focus(true))]
        );
        desk.hide("launcher");
        assert_eq!(desk.type_key(KEY_A), [("bar", Some('a'))]);
    }

    #[test]
    fn a_press_outside_a_popup_has_no_other_effect() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((210, 210));
        desk.open(MENU);
        assert_eq!(
            desk.route(LEFT_PRESS),
            Routing {
                events: vec![("upper", LEAVE)],
                dismissed: MENU.dismissed(),
            }
        );
        assert_eq!(
            desk.close("menu"),
            [("menu", focus(false)), ("lower", focus(true))],
            "the pressed window does not get the focus"
        );
        assert_eq!(desk.release(), [("upper", motion(10, 10))]);
    }

    #[test]
    fn a_press_on_a_popup_keeps_the_focused_window() {
        let mut desk = Desk::with_two_windows();
        desk.move_to((230, 230));
        assert_eq!(
            desk.open(MENU),
            [
                ("upper", LEAVE),
                ("menu", motion(10, 10)),
                ("lower", focus(false)),
                ("menu", focus(true)),
            ]
        );
        assert_eq!(desk.press(), [("menu", left_button(ButtonState::Pressed))]);
        assert_eq!(
            desk.close("menu"),
            [
                ("menu", LEAVE),
                ("menu", focus(false)),
                ("lower", focus(true)),
            ]
        );
        assert_eq!(
            desk.release(),
            [("upper", motion(30, 30))],
            "the window did not get the press"
        );
    }

    #[test]
    fn a_press_on_the_launcher_goes_to_the_launcher() {
        let mut desk = Desk::with_two_windows();
        desk.open(LAUNCHER);
        desk.move_to((260, 260));
        assert_eq!(
            desk.press(),
            [("launcher", left_button(ButtonState::Pressed))]
        );
    }

    #[test]
    fn a_layer_surface_gets_a_press_without_the_keyboard() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        assert_eq!(desk.move_to((10, 10)), [("bar", motion(10, 10))]);
        assert_eq!(desk.press(), [("bar", left_button(ButtonState::Pressed))]);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
    }

    #[test]
    fn an_activated_layer_surface_has_the_keyboard_until_a_press_in_a_window() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        assert_eq!(
            desk.seat.activate("bar", &desk.surfaces),
            [("lower", focus(false)), ("bar", focus(true))]
        );
        assert_eq!(desk.type_key(KEY_A), [("bar", Some('a'))]);

        desk.move_to((210, 210));
        assert_eq!(
            desk.press(),
            [
                ("bar", focus(false)),
                ("upper", focus(true)),
                ("upper", left_button(ButtonState::Pressed)),
            ]
        );
        desk.release();

        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(
            desk.seat.end_activation("lower", &desk.surfaces),
            [],
            "a different surface"
        );
        assert_eq!(
            desk.seat.end_activation("bar", &desk.surfaces),
            [("bar", focus(false)), ("upper", focus(true))]
        );
    }

    #[test]
    fn the_keyboard_goes_back_to_the_activated_surface_below_an_overlay() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(
            desk.open(LAUNCHER),
            [("bar", focus(false)), ("launcher", focus(true))]
        );
        assert_eq!(
            desk.hide("launcher"),
            [("launcher", focus(false)), ("bar", focus(true))]
        );
        assert_eq!(
            desk.close("bar"),
            [("bar", focus(false)), ("lower", focus(true))]
        );
        assert_eq!(desk.open(BAR), [], "the activation ended");
    }

    #[test]
    fn a_hidden_surface_gets_the_keyboard_of_its_activation_when_it_is_visible() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.seat.activate("bar", &desk.surfaces), []);
        assert_eq!(desk.type_key(KEY_A), [("lower", Some('a'))]);
        assert_eq!(
            desk.open(BAR),
            [("lower", focus(false)), ("bar", focus(true))]
        );
    }

    #[test]
    fn the_keyboard_goes_back_to_the_surface_that_was_activated_before() {
        let ends: [fn(&mut Desk) -> Events; 2] = [
            |desk| {
                desk.remove_from_screen("notification");
                desk.seat.end_activation("notification", &desk.surfaces)
            },
            |desk| desk.close("notification"),
        ];
        for end in ends {
            let mut desk = Desk::with_two_windows();
            desk.open(BAR);
            desk.open(NOTIFICATION);
            desk.seat.activate("bar", &desk.surfaces);
            assert_eq!(
                desk.seat.activate("notification", &desk.surfaces),
                [("bar", focus(false)), ("notification", focus(true))]
            );
            assert_eq!(
                end(&mut desk),
                [("notification", focus(false)), ("bar", focus(true))]
            );
        }
    }

    #[test]
    fn a_hidden_surface_that_releases_the_keyboard_does_not_take_it_from_the_bar() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(desk.seat.activate("notification", &desk.surfaces), []);
        assert!(
            desk.seat
                .is_last_activated_when_visible("notification", &desk.surfaces)
        );
        assert_eq!(
            desk.seat.release_keyboard("notification", &desk.surfaces),
            []
        );
        assert_eq!(desk.open(NOTIFICATION), [], "the activation ended");
        assert_eq!(desk.type_key(KEY_A), [("bar", Some('a'))]);
    }

    #[test]
    fn the_visible_bar_that_releases_the_keyboard_gives_it_to_the_window() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.open(NOTIFICATION);
        desk.seat.activate("notification", &desk.surfaces);
        desk.seat.activate("bar", &desk.surfaces);
        assert!(
            !desk
                .seat
                .is_last_activated_when_visible("notification", &desk.surfaces)
        );
        assert_eq!(
            desk.seat.release_keyboard("bar", &desk.surfaces),
            [("bar", focus(false)), ("lower", focus(true))]
        );

        desk.seat.activate("notification", &desk.surfaces);
        desk.seat.activate("bar", &desk.surfaces);
        assert_eq!(
            desk.seat.release_keyboard("notification", &desk.surfaces),
            [],
            "the bar has the keyboard"
        );
    }

    #[test]
    fn the_role_and_the_end_of_a_surface_select_the_next_keyboard() {
        type End = fn(&mut Desk, &'static str);
        let release: End = |desk, name| {
            desk.seat.release_keyboard(name, &desk.surfaces);
        };
        let hide: End = |desk, name| {
            desk.remove_from_screen(name);
            desk.seat.end_activation(name, &desk.surfaces);
        };
        let close: End = |desk, name| {
            desk.close(name);
        };
        let older = Surface {
            name: "older",
            ..NOTIFICATION
        };
        for (before, surface, [after_release, after_hide, after_close]) in [
            (older, BAR, ["lower", "older", "older"]),
            (BAR, NOTIFICATION, ["bar"; 3]),
            (older, NOTIFICATION, ["older"; 3]),
            (BAR, LAUNCHER, ["launcher", "bar", "bar"]),
        ] {
            for (end, after) in [
                (release, after_release),
                (hide, after_hide),
                (close, after_close),
            ] {
                let mut desk = Desk::with_two_windows();
                desk.open(before);
                desk.seat.activate(before.name, &desk.surfaces);
                desk.open(surface);
                if surface.kind != Kind::Launcher {
                    desk.seat.activate(surface.name, &desk.surfaces);
                }
                assert_eq!(desk.seat.keyboard_surface(), Some(surface.name));
                end(&mut desk, surface.name);
                assert_eq!(
                    desk.seat.keyboard_surface(),
                    Some(after),
                    "{} above {}",
                    surface.name,
                    before.name
                );
            }
        }
    }

    #[test]
    fn only_the_kept_activations_stay() {
        let mut desk = Desk::with_two_windows();
        desk.open(BAR);
        desk.open(NOTIFICATION);
        desk.seat.activate("bar", &desk.surfaces);
        desk.seat.activate("notification", &desk.surfaces);
        desk.seat.retain_activations(|layer| layer == "bar");
        assert_eq!(
            desk.update(),
            [("notification", focus(false)), ("bar", focus(true))]
        );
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
    fn a_key_has_the_character_of_the_layout_also_with_a_modifier_key() {
        let mut desk = Desk::with_two_windows();
        assert_eq!(desk.seat.set_keyboard_layout("Dvorak"), Ok(()));
        desk.key(KeyCode::LEFT_SHIFT, KeyState::Pressed);
        let characters = |events: Events| {
            events
                .into_iter()
                .filter_map(|(_, event)| match event {
                    SeatEvent::Key(key) => Some((key.unmodified_character, key.change.typed())),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        let dvorak_x = KEY_B;
        let events = desk.key(dvorak_x, KeyState::Pressed);
        assert_eq!(characters(events), [(Some('x'), Some('X'))]);
        let events = desk.key(dvorak_x, KeyState::Released);
        assert_eq!(characters(events), [(Some('x'), None)]);
        let events = desk.key(KeyCode::ENTER, KeyState::Pressed);
        assert_eq!(characters(events), [(None, None)]);

        assert_eq!(
            desk.seat.set_keyboard_layout("dvorak"),
            Err(UnknownLayout),
            "a name with a different case"
        );
        let events = desk.key(dvorak_x, KeyState::Repeated);
        assert_eq!(characters(events), []);
        let events = desk.key(dvorak_x, KeyState::Pressed);
        assert_eq!(characters(events), [(Some('x'), Some('X'))]);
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
