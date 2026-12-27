//! The messages of the `seat` area. The seat is the keyboard and the mouse of
//! the user.
//!
//! The compositor reads the input devices and sends each event to one window.
//! The key events go to the window that has the focus. The pointer events go to
//! the top window below the cursor. While a button is down, they stay with the
//! window of the press.
//!
//! The compositor uses some presses itself, for example to close a menu, to hide the launcher, or
//! to move a window at its title bar. No surface gets such a press or its release.

use std::io;
use std::os::unix::net::UnixStream;

use libinput::{ButtonState, KeyCode, Modifiers, MouseButton};
use serde::{Deserialize, Serialize};

use crate::{Request, Response, unexpected_area};

/// Asks the compositor to send [`ConfigChangedEvent`] to all clients. The client
/// sends this request after it stores the settings or the theme.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyConfigChangedRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotifyConfigChangedResponse {}

/// Selects the shape of the cursor for the time that the pointer is on the
/// window of the client. The shape is [`CursorShape::Arrow`] until the first
/// request.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCursorRequest {
    pub shape: CursorShape,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCursorResponse {}

/// The clipboard holds a text of this number of bytes or less. JSON writes one
/// byte as six bytes or less, so each such text fits into one message.
pub const MAX_CLIPBOARD_BYTES: usize = 128 * 1024;

/// Puts `text` into the clipboard of the system in place of the old text. The
/// compositor ends the connection for a text that is longer than
/// [`MAX_CLIPBOARD_BYTES`].
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetClipboardRequest {
    pub text: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetClipboardResponse {}

/// Asks for the text that a client put into the clipboard last.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetClipboardRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetClipboardResponse {
    /// This is empty before the first [`SetClipboardRequest`].
    pub text: String,
}

/// A request of the `seat` area.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatRequest {
    SetCursor(SetCursorRequest),
    SetClipboard(SetClipboardRequest),
    GetClipboard(GetClipboardRequest),
    NotifyConfigChanged(NotifyConfigChangedRequest),
}

/// The answer to the [`SeatRequest`] with the same name.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeatResponse {
    SetCursor(SetCursorResponse),
    SetClipboard(SetClipboardResponse),
    GetClipboard(GetClipboardResponse),
    NotifyConfigChanged(NotifyConfigChangedResponse),
}

impl TryFrom<Response> for SeatResponse {
    type Error = io::Error;

    fn try_from(response: Response) -> io::Result<Self> {
        match response {
            Response::Seat(response) => Ok(response),
            other => Err(unexpected_area(&other)),
        }
    }
}

/// Sends `request` and reads the response, as [`crate::call`] does.
pub fn call(stream: &UnixStream, request: SeatRequest) -> io::Result<SeatResponse> {
    crate::call(stream, &Request::Seat(request))?.try_into()
}

/// The shape of the cursor shows what a press does at its position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum CursorShape {
    /// The cursor has this shape above each element that has no other shape, for
    /// example above a button.
    #[default]
    Arrow,
    /// A link in text.
    Link,
    /// Text that the user can edit or select.
    Text,
    /// The gap between two parts that are side by side.
    ResizeHorizontal,
    /// The gap between two parts when one part is above the other part.
    ResizeVertical,
    /// The user drags the thing below the cursor.
    Move,
    /// The user cannot put the dragged thing at this place.
    NotAllowed,
    /// The window does a command of the user. The user can continue to work.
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

    /// Returns the name of the shape in the design.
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

/// This is the number of an input of the user. A client gives it back in a request that
/// answers the input, for example in [`OpenWindowRequest`]. A later input has a larger
/// number.
///
/// [`OpenWindowRequest`]: crate::window::OpenWindowRequest
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct InputSerial(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusEvent {
    pub has_focus: bool,
}

/// A key changes while the window has the focus.
///
/// The client gets one release for each press. When the window loses the focus
/// or the user presses Super, the compositor sends the release of each key that
/// is down at that time. The `modifiers` of such a release have no modifier key.
/// The client gets no event for a key that the user presses together with
/// Super.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyEvent {
    pub code: KeyCode,
    pub state: KeyState,
    /// This is the character that the press or the repeat types. It is `None`
    /// for a release, for a key without a character, for a control character
    /// such as Enter, and while Ctrl or Alt is down.
    pub text: Option<char>,
    /// This is the state after the change of the key.
    pub modifiers: Modifiers,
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

/// The files of the settings or the theme changed. Each client gets this event,
/// also a client without a window and the client that sent the request.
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
}
