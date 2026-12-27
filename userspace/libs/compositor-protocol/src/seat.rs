//! The messages of the `seat` area. The seat is the keyboard and the mouse of the user.
//!
//! The compositor reads the input devices and sends each event to one surface. A
//! surface is a window, a layer surface, or a popup. In this area, the word `window`
//! is for the three kinds. The key events go to the window that has the focus. The
//! [`layer`](crate::layer) area and the [`popup`](crate::popup) area give the rules for
//! the focus of their surfaces. The pointer events go to the top window below the
//! cursor that is not a tooltip. While a button is down, they stay with the window that
//! got the first press. A press outside the menus closes them, and a press outside the
//! launcher hides it. A press of the left button on a gap between two windows, or on a
//! border next to the gap, starts a drag of the gap. No window gets such a press or its
//! release.
//!
//! The compositor uses some presses itself, for example to close a menu, to hide the launcher, or
//! to move a window at its title bar. No surface gets such a press or its release.

use std::io;
use std::os::unix::net::UnixStream;

use libinput::{ButtonState, KeyCode, Modifiers, MouseButton};
use serde::{Deserialize, Serialize};

use crate::Request;

/// The client stored new settings or a new theme. The compositor sends [`ConfigChangedEvent`] to
/// all clients, also to this one.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyConfigChangedRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyConfigChangedResponse {}

/// The cursor has the shape while the pointer is on the surface of the client.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCursorRequest {
    pub shape: CursorShape,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCursorResponse {}

// JSON writes one byte of text as six bytes or less, so each clipboard fits into one message.
pub const MAX_CLIPBOARD_BYTES: usize = 128 * 1024;

/// The compositor ends the connection for a text that is longer than [`MAX_CLIPBOARD_BYTES`].
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetClipboardRequest {
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetClipboardResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetClipboardRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetClipboardResponse {
    /// The text is empty before the first [`SetClipboardRequest`].
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatRequest {
    SetCursor(SetCursorRequest),
    SetClipboard(SetClipboardRequest),
    GetClipboard(GetClipboardRequest),
    NotifyConfigChanged(NotifyConfigChangedRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatResponse {
    SetCursor(SetCursorResponse),
    SetClipboard(SetClipboardResponse),
    GetClipboard(GetClipboardResponse),
    NotifyConfigChanged(NotifyConfigChangedResponse),
}

/// Drops the events that arrive before the response, as [`crate::call`] does.
pub fn call(stream: &UnixStream, request: SeatRequest) -> io::Result<SeatResponse> {
    crate::call(stream, &Request::Seat(request))?.try_into()
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CursorShape {
    /// Controls, for example buttons, also have the arrow.
    #[default]
    Arrow,
    Link,
    Text,
    /// The pointer is on the gap between two parts that are side by side.
    ResizeHorizontal,
    /// The pointer is on the gap between two parts, one above the other.
    ResizeVertical,
    Move,
    NotAllowed,
    /// The program works, but the user can continue.
    Progress,
}

impl CursorShape {
    pub const ALL: [Self; 8] = [
        Self::Arrow,
        Self::Link,
        Self::Text,
        Self::ResizeHorizontal,
        Self::ResizeVertical,
        Self::Move,
        Self::NotAllowed,
        Self::Progress,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Arrow => "arrow",
            Self::Link => "link",
            Self::Text => "text",
            Self::ResizeHorizontal => "resize-horizontal",
            Self::ResizeVertical => "resize-vertical",
            Self::Move => "move",
            Self::NotAllowed => "not-allowed",
            Self::Progress => "progress",
        }
    }
}

/// The number of one input of the user: a press, a repeat, or a release of a key, or a press or a
/// release of a mouse button. A later input has a larger number. A client gives the number back in
/// [`WindowCause::Input`](crate::window::WindowCause::Input).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InputSerial(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusEvent {
    pub has_focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyChange {
    Pressed,
    /// The key stays down, and the keyboard repeats the press.
    Repeated,
    Released,
    /// The user still holds the key, but the surface must forget it. A control that starts its
    /// command at the release must not start it.
    Canceled,
}

impl KeyChange {
    /// Returns `None` for a release and a cancel, for a key without a character, for a control
    /// character such as Enter, and while `Ctrl` or `Alt` is down.
    #[must_use]
    pub fn typed(self) -> Option<char> {
        match self {
            Self::Pressed { typed } | Self::Repeated { typed } => typed,
            Self::Released | Self::Canceled => None,
        }
    }
}

/// A key changes while the window has the focus.
///
/// The client gets one release for each press. When the window loses the focus
/// or the user presses Super, the compositor sends the release of each key that
/// is down at that time. Such a release is [`KeyChange::Canceled`], and its
/// `modifiers` have no modifier key.
/// The client gets no event for a key that the user presses together with
/// Super.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub change: KeyChange,
    /// The character that the key has in the keyboard layout of the user without a modifier key.
    /// A shortcut such as `Ctrl+C` names its key by this character. This is `None` for a key
    /// without a character, for example an arrow key, and for a control character such as Enter.
    pub unmodified_character: Option<char>,
    /// The state after the change of the key. A canceled key has no modifier key here, also when
    /// the user still holds one.
    pub modifiers: Modifiers,
    /// The cancel of a key is not an input of the user, so it has the serial of the last input.
    pub serial: InputSerial,
}

/// The position is relative to the top-left corner of the surface. While a button is down, it can
/// be outside the surface. The button events and the wheel events after this event are at this
/// position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerMotionEvent {
    pub x: i32,
    pub y: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerButtonEvent {
    pub button: MouseButton,
    pub state: ButtonState,
    pub modifiers: Modifiers,
    pub serial: InputSerial,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerWheelEvent {
    /// A positive number turns the wheel away from the user.
    pub steps: i32,
    pub modifiers: Modifiers,
}

/// The surface gets no release for a button that is down at this time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PointerLeaveEvent {}

/// See [`NotifyConfigChangedRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigChangedEvent {}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatEvent {
    Focus(FocusEvent),
    Key(KeyEvent),
    PointerMotion(PointerMotionEvent),
    PointerButton(PointerButtonEvent),
    PointerWheel(PointerWheelEvent),
    PointerLeave(PointerLeaveEvent),
    ConfigChanged(ConfigChangedEvent),
}
