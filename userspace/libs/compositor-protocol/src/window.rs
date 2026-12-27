//! The messages of the `window` area. One connection has one window at most.
//!
//! After `WindowResponse::NewWindow`, the compositor sends one descriptor of
//! the window memory with `SCM_RIGHTS`, attached to the one byte that follows
//! the response. A client takes it with `recvmsg` on that byte; a plain read
//! of the byte closes the descriptor.
//!
//! The compositor ends the connection when a client without a window sends a
//! request about its window.

use std::io;
use std::os::unix::net::UnixStream;

use serde::{Deserialize, Serialize};

use crate::{Request, Response};

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoResponse {
    pub width: u32,
    pub height: u32,
}

/// Asks for a window above all older windows. The window replaces the one that
/// the client has. It is on the screen after the first `Finish` that follows a
/// `Damage`.
///
/// The window memory has `height` rows of `width` pixels with no padding
/// between rows. Each pixel is one `u32` in `0xAARRGGBB` form.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWindowRequest {
    /// The screen column of the left edge of the window, in pixels.
    pub x: u32,
    /// The screen row of the top edge of the window, in pixels.
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewWindowResponse {}

/// Marks a window rectangle as changed. The next `Finish` shows it. The
/// compositor can show it earlier, when a different surface changes at the same
/// place. The part outside the window is ignored. The compositor ends the
/// connection of a client that has no buffer.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageRequest {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DamageResponse {}

/// Ends a frame: every rectangle marked by `Damage` since the last `Finish`
/// reaches the screen before the response. The part of the window outside
/// the screen is not shown.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishRequest {
    /// `fence` is the GPU fence id of the last submit that wrote the window.
    /// `0` means that no GPU work is pending, for example when the client
    /// wrote the window only with the CPU and a completed transfer.
    pub fence: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FinishResponse {}

/// Removes the surface of the client. The response comes after the surface is off
/// the screen. The client can then ask for a new one.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestroyRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DestroyResponse {}

/// The compositor decided the size and the place of the content. The client asks
/// for a new buffer when the size is different from the size of its buffer. Each side is
/// one pixel or more, also for a window that has no space on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigureEvent {
    /// The screen column of the left edge of the content, in pixels. A client can use
    /// the position, for example to report where a part of the content is, or to adapt
    /// a pointer motion that arrived before this event. A press or a release that
    /// arrived before this event is for the control at the old place.
    pub x: u32,
    /// The screen row of the top edge of the content, in pixels.
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Asks whether the client still handles its events. The client answers with
/// [`PongRequest`]. A window whose client does not answer for 2 seconds gets the
/// flag `no answer`. The title bar then shows `(no answer)` after the title, and the close
/// button removes the window and ends the connection. The window loses the flag when the
/// client answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingEvent {
    pub serial: u32,
}

/// The user wants to close the window with the close button, with the shortcut, or in a system
/// client. The client decides what it does. It does not get this event while it has the flag
/// `no answer`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseRequestedEvent {}

/// The user started a command of the window in a system client, for example in the
/// launcher. The client does the command as if the user started it in the window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRequestedEvent {
    /// This is the [`WindowCommand::id`] of a command that is not disabled.
    pub id: String,
    /// The last key event or button event of the user that has a serial. A window that the
    /// command opens for the user has this serial in [`WindowCause::Input`].
    pub input: InputSerial,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowRequest {
    DisplayInfo(DisplayInfoRequest),
    NewWindow(NewWindowRequest),
    Damage(DamageRequest),
    Finish(FinishRequest),
    Destroy(DestroyRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowResponse {
    DisplayInfo(DisplayInfoResponse),
    NewWindow(NewWindowResponse),
    Damage(DamageResponse),
    Finish(FinishResponse),
    Destroy(DestroyResponse),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowEvent {
    Configure(ConfigureEvent),
    Ping(PingEvent),
    CloseRequested(CloseRequestedEvent),
    CommandRequested(CommandRequestedEvent),
}

impl TryFrom<Response> for WindowResponse {
    type Error = io::Error;

    fn try_from(response: Response) -> io::Result<Self> {
        match response {
            Response::Window(response) => Ok(response),
            other => Err(unexpected_area(&other)),
        }
    }
}

/// Drops the events that arrive before the response, as [`crate::call`] does.
pub fn call(stream: &UnixStream, request: WindowRequest) -> io::Result<WindowResponse> {
    let Response::Window(response) = crate::call(stream, &Request::Window(request))?;
    Ok(response)
}
