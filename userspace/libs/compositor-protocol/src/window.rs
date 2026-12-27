//! The messages of the `window` area.
//!
//! A client opens its window with these steps:
//!
//! 1. The client sends [`OpenWindowRequest`].
//! 2. The compositor sends the size and the place with [`ConfigureEvent`].
//! 3. The client sends [`NewBufferRequest`] and gets a buffer of that size.
//! 4. The client draws into the buffer and sends [`DamageRequest`] and [`FinishRequest`].
//!
//! The compositor can send `Configure` again at any time, for example when a different window
//! opens and takes a part of the space. The client then does the steps 3 and 4 again.
//!
//! The compositor draws the border and the title bar of a window. The buffer has only the content.
//!
//! `Configure`, `NewBuffer`, `Damage`, `Finish` and `Destroy` are also for a layer surface and for
//! a popup.
//!
//! After [`WindowResponse::NewBuffer`], the compositor sends one descriptor of the
//! buffer with `SCM_RIGHTS`, attached to the one byte that follows the response. A
//! client takes it with `recvmsg` on that byte; a plain read of the byte closes the
//! descriptor.
//!
//! A buffer has `height` rows of `width` pixels with no padding between rows.
//! Each pixel is one `u32` in `0xAARRGGBB` form.

use std::io;
use std::os::unix::net::UnixStream;

use serde::{Deserialize, Serialize};

use crate::Request;
use crate::seat::InputSerial;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DisplayInfoResponse {
    pub width: u32,
    pub height: u32,
}

/// The window gets key events before its first `Finish`. The client must not drop them, because the
/// user can type immediately after the window opens.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWindowRequest {
    /// The name of the document or the place that the window shows, without the name of the
    /// application.
    pub title: String,
    /// All windows of one application have the same id.
    pub app_id: String,
    /// The name of an icon in the icon set of the system, for example `terminal`. An unknown name
    /// gives the icon `window`.
    pub icon: String,
    pub cause: WindowCause,
}

/// A window that the user opens gets the focus. A window that a program opens by itself does not
/// take the focus from a different window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowCause {
    /// The user started the program, and this is its first window. A later window of the same
    /// connection has the effect of [`WindowCause::Program`].
    ProgramStart,
    /// The program answers this input of the user. An unknown serial has the effect of
    /// [`WindowCause::Program`].
    Input(InputSerial),
    Program,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenWindowResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetTitleRequest {
    pub title: String,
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

/// A start of the full screen has no effect when the window is not the focused window of its
/// workspace.
///
/// The compositor can end the full screen itself, for example when a different window gets the
/// focus. The client then gets only the [`ConfigureEvent`] with the new size.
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
/// the screen is not shown. The frame of a surface that the user cannot see, for example a hidden
/// layer surface or a window on a different workspace, reaches the screen when the surface
/// appears.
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigureEvent {
    /// The screen column of the left edge of the content, in pixels. A client can use
    /// the position, for example to report where a part of the content is, or to adapt
    /// a pointer motion that arrived before this event. A press or a release that
    /// arrived before this event is for the control at the old place.
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A client whose buffer has a different size must ask for a new buffer. When a request changes the
/// place, this event comes after the response.
///
/// A pointer motion that arrived before this event is relative to the old place. A press or a
/// release that arrived before this event is for the control at the old place.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfigureEvent {
    /// The place of the surface without the frame of a window. Each side is one pixel or more,
    /// also for a window that has no space on the screen.
    pub content: ScreenRect,
}

/// The client answers with [`PongRequest`]. If it does not answer in time, the title bar shows that
/// the window gives no answer. When the user then closes the window, the compositor removes it and
/// ends the connection, because the client cannot answer a [`CloseRequestedEvent`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PingEvent {
    pub serial: u32,
}

/// The user wants to close the window. The window stays open until the client removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseRequestedEvent {}

/// The user started a command of the window in a system client, for example in the launcher.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CommandRequestedEvent {
    pub command_id: String,
    /// The last input of the user, or `None` before the first one. A window that the command opens
    /// has this serial in [`WindowCause::Input`].
    pub input: Option<InputSerial>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowRequest {
    DisplayInfo(DisplayInfoRequest),
    OpenWindow(OpenWindowRequest),
    SetTitle(SetTitleRequest),
    SetCommands(SetCommandsRequest),
    SetFullScreen(SetFullScreenRequest),
    Pong(PongRequest),
    NewBuffer(NewBufferRequest),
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
    SetFullScreen(SetFullScreenResponse),
    Pong(PongResponse),
    NewBuffer(NewBufferResponse),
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
