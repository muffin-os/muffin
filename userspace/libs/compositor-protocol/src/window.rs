//! The messages of the `window` area. One connection has one surface at most: a
//! window or a layer surface of the [`layer`](crate::layer) area.
//!
//! A client opens its window with these steps:
//!
//! 1. The client sends [`OpenWindowRequest`].
//! 2. The compositor sends the size and the place with [`ConfigureEvent`].
//! 3. The client sends [`NewBufferRequest`] and gets a buffer of that size.
//! 4. The client draws into the buffer and sends [`DamageRequest`] and [`FinishRequest`].
//!
//! The compositor can send `Configure` again at any time. The client then does
//! the steps 3 and 4 again. The old buffer stays on the screen until the
//! `Finish` for the new buffer. Such a `Configure` comes when a layer surface
//! changes the work area, because `OpenWindow` gives a place in the work area.
//!
//! `Configure`, `NewBuffer`, `Damage`, `Finish` and `Destroy` are also for a layer
//! surface. They then apply to it in place of a window. The other messages with a
//! window are only for a window.
//!
//! A new client uses `OpenWindow`. The request `NewWindow` is for a client
//! that decides the place of its window itself. It gives a window with its first
//! buffer, and no `Configure` follows it.
//!
//! After `WindowResponse::NewBuffer` and `WindowResponse::NewWindow`, the
//! compositor sends one descriptor of the buffer with `SCM_RIGHTS`, attached to
//! the one byte that follows the response. A client takes it with `recvmsg` on
//! that byte; a plain read of the byte closes the descriptor.
//!
//! A buffer has `height` rows of `width` pixels with no padding between rows.
//! Each pixel is one `u32` in `0xAARRGGBB` form.

use std::io;
use std::os::unix::net::UnixStream;

use serde::{Deserialize, Serialize};

use crate::seat::InputSerial;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoResponse {
    pub width: u32,
    pub height: u32,
}

/// Asks for a window above all older windows. The window replaces the surface
/// that the client has. The compositor decides its size and its place on the screen
/// and sends them with [`ConfigureEvent`] after the response.
///
/// The window has no buffer yet. It is on the screen after the first `Finish`
/// that follows a [`NewBufferRequest`] and a `Damage`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWindowRequest {
    /// The name of the document or the place that the window shows.
    pub title: String,
    /// All windows of one application have the same id.
    pub app_id: String,
    /// The name of the icon of the application, for example `terminal`.
    pub icon: String,
    /// The compositor can give a different size. The two sides are in pixels.
    pub preferred_width: u32,
    pub preferred_height: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWindowResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetTitleRequest {
    pub title: String,
    /// The title bar then shows the mark `•` before the title. This is `false` for a new
    /// window.
    pub has_unsaved_changes: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetTitleResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCommandsRequest {
    pub commands: Vec<WindowCommand>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetCommandsResponse {}

/// Starts or ends the full screen of the window. In the full screen, the content covers the
/// screen and the surfaces of [`Layer::Bar`](crate::layer::Layer::Bar), and the other
/// windows are hidden. A start has no effect when the window is not the focused window of
/// its workspace.
///
/// The compositor can also end the full screen itself, for example when a different window
/// of the workspace gets the focus. No event names this end. The client gets only the
/// [`ConfigureEvent`] with the new size.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetFullScreenRequest {
    pub is_full_screen: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetFullScreenResponse {}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowCommand {
    /// Each command of a window has a different id.
    pub id: String,
    pub label: String,
    /// A search finds the command by these names and by its label.
    pub other_names: Vec<String>,
    /// The text of the keys, for example `Ctrl+S`.
    pub shortcut: Option<String>,
    /// The user can start only a command without a reason.
    pub disabled_reason: Option<String>,
}

impl WindowCommand {
    #[must_use]
    pub fn is_enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }
}

/// The buffer has the size of the last [`ConfigureEvent`]. The surface shows the old buffer until
/// the first `Finish` that follows a `Damage` of the new one.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewBufferRequest {}

/// The size can be newer than the last [`ConfigureEvent`] that the client read. That event then
/// follows.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewBufferResponse {
    pub width: u32,
    pub height: u32,
}

/// Asks for a window with exactly this place and with its first buffer. The
/// window is above all older windows and replaces the surface that the client has.
/// It is on the screen after the first `Finish` that follows a `Damage`.
///
/// A new client uses [`OpenWindowRequest`].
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

/// Answers the [`PingEvent`] with the same `serial`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PongRequest {
    pub serial: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PongResponse {}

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
    OpenWindow(OpenWindowRequest),
    SetTitle(SetTitleRequest),
    SetCommands(SetCommandsRequest),
    Pong(PongRequest),
    NewBuffer(NewBufferRequest),
    NewWindow(NewWindowRequest),
    Damage(DamageRequest),
    Finish(FinishRequest),
    Destroy(DestroyRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowResponse {
    DisplayInfo(DisplayInfoResponse),
    OpenWindow(OpenWindowResponse),
    SetTitle(SetTitleResponse),
    SetCommands(SetCommandsResponse),
    Pong(PongResponse),
    NewBuffer(NewBufferResponse),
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

/// Drops the events that arrive before the response, as [`crate::call`] does.
pub fn call(stream: &UnixStream, request: WindowRequest) -> io::Result<WindowResponse> {
    crate::call(stream, &Request::Window(request))?.try_into()
}
