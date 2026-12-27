//! The messages of the `popup` area. A popup is a surface next to a rectangle of its parent
//! surface, for example a menu, the list of a select, or a tooltip. It can extend out of its
//! parent.
//!
//! A client opens a popup with these steps:
//!
//! 1. The client sends [`GetSurfaceIdRequest`] on the connection of the parent. The parent is a
//!    window, a visible layer surface, or an open menu.
//! 2. The client opens a new connection and sends [`OpenPopupRequest`] on it.
//! 3. The compositor sends the size and the place with [`ConfigureEvent`].
//! 4. The client draws a frame with [`NewBufferRequest`], [`DamageRequest`], and
//!    [`FinishRequest`]. The popup is then on the screen.
//!
//! The parent is a window, a visible layer surface, or an open popup with
//! [`PopupKind::Menu`]. The `Destroy` of the `window` area removes the popup, and also
//! the end of its connection does. The compositor sends no `Ping` for a popup.
//!
//! # How a popup closes
//!
//! The compositor closes a popup and sends [`ClosedEvent`] in these cases:
//!
//! - The user presses outside the popups. This closes each popup with
//!   [`PopupKind::Menu`], and no surface gets the press or its release. A press is
//!   outside when no popup has the pointer. A child popup is a part of its parent
//!   popup: a press in one of the two closes neither.
//! - The parent closes or hides, or a window in the full screen covers it.
//! - The focused window changes, also when no window has the focus after that. This closes
//!   each popup with [`PopupKind::Menu`] that is not on the new focused window.
//! - The user does a shortcut for the windows or the workspaces. This closes each popup
//!   with [`PopupKind::Menu`].
//! - A different popup takes its place, as [`PopupKind`] tells.
//! - The parent cannot have the popup when `OpenPopup` arrives, because the parent
//!   closed, is hidden, or is below a window in the full screen.
//!
//! A closed popup is not on the screen, gets no input, and does not appear again. Its
//! connection stays. The client can still send each request about the popup. Thus a
//! request that crosses the event is not an error.
//!
//! The compositor does not close a popup at Esc. The popup with the keyboard gets the
//! key, and its client closes it.
//!
//! # Keyboard
//!
//! The open popup with [`PopupKind::Menu`] that opened last has the keyboard, also
//! before a layer surface with an exclusive keyboard and before the first frame of the
//! popup. When it closes, the keyboard goes back to its parent popup. After the last
//! popup, the keyboard goes to the surface that the [`layer`](crate::layer) area gives.
//!
//! The compositor ends the connection when a client without a popup sends a request
//! about its popup.

use serde::{Deserialize, Serialize};

/// Identifies the surface of one connection. The id stays the same when the client replaces the
/// surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PopupKind {
    /// The menu takes the keyboard, also before its first frame. The screen shows one menu and
    /// one child menu at most, and a new menu closes each menu that is not its parent.
    ///
    /// The compositor does not close a menu at `Esc`. The client must close it when it gets the
    /// key.
    Menu,
    /// A tooltip takes no input, so the surface below it gets the pointer. A new tooltip closes
    /// the older tooltip of the same parent.
    Tooltip,
}

impl PopupKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Menu => "menu",
            Self::Tooltip => "tooltip",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Above,
    Below,
    Left,
    Right,
}

/// The position is relative to the top-left corner of the parent. The rectangle can be outside
/// the parent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnchorRect {
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

/// Above and below the anchor, the left edges of the popup and the anchor align. At the left and
/// at the right, the top edges align.
///
/// The popup is always fully on the screen. When it does not fit on its side, the compositor
/// tries the opposite side, and then moves the popup or makes it smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct PopupPlacement {
    pub anchor: AnchorRect,
    pub side: Side,
    pub gap: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetSurfaceIdRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetSurfaceIdResponse {
    pub id: SurfaceId,
}

/// The compositor ends the connection when the parent is a tooltip, and when a menu has a parent
/// menu that is itself a child menu.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPopupRequest {
    pub parent: SurfaceId,
    pub kind: PopupKind,
    pub placement: PopupPlacement,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenPopupResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPopupPlacementRequest {
    pub placement: PopupPlacement,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPopupPlacementResponse {}

/// The compositor closed the popup. This occurs in these cases:
///
/// - The parent closes, hides, or is below a window in the full screen. This can also occur
///   before [`OpenPopupRequest`] arrives.
/// - A new popup takes its place, as [`PopupKind`] tells.
///
/// A menu also closes in these cases:
///
/// - The user presses outside the menus.
/// - The user uses a shortcut for the windows or the workspaces.
/// - A client sends [`FocusWindowRequest`](crate::shell::FocusWindowRequest) or
///   [`GoToWorkspaceRequest`](crate::shell::GoToWorkspaceRequest).
/// - The focused window changes, and the menu does not belong to the new one.
/// - A layer surface takes the keyboard.
///
/// A closed popup does not appear again. The client can still send requests about it, because a
/// request can cross this event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClosedEvent {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PopupRequest {
    GetSurfaceId(GetSurfaceIdRequest),
    OpenPopup(OpenPopupRequest),
    SetPopupPlacement(SetPopupPlacementRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PopupResponse {
    GetSurfaceId(GetSurfaceIdResponse),
    OpenPopup(OpenPopupResponse),
    SetPopupPlacement(SetPopupPlacementResponse),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PopupEvent {
    Closed(ClosedEvent),
}
