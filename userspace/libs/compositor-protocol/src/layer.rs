//! The messages of the `layer` area. A layer surface is a part of the system that is not a
//! window, for example the menu bar or the launcher.
//!
//! A client shows its layer surface with these steps:
//!
//! 1. The client sends [`OpenLayerSurfaceRequest`]. The surface is hidden.
//! 2. The compositor sends the size and the place with [`ConfigureEvent`].
//! 3. The client draws a frame with [`NewBufferRequest`], [`DamageRequest`], and
//!    [`FinishRequest`].
//! 4. The client sends [`ShowRequest`].
//!
//! The client can also draw while the surface is hidden. The next `Show` then puts the last
//! finished frame on the screen.
//!
//! # Keyboard
//!
//! The keyboard goes to the first of these that is present:
//!
//! 1. The open menu that opened last.
//! 2. The visible surface with [`KeyboardMode::Exclusive`] that appeared last.
//! 3. The visible surface with [`KeyboardMode::OnActivation`] that was activated last.
//! 4. The focused window.
//!
//! A surface below a window in the full screen does not get the keyboard.
//!
//! [`ConfigureEvent`]: crate::window::ConfigureEvent
//! [`NewBufferRequest`]: crate::window::NewBufferRequest
//! [`DamageRequest`]: crate::window::DamageRequest
//! [`FinishRequest`]: crate::window::FinishRequest

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::window::ScreenRect;

pub const MAX_FADE_TIME: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerRole {
    Desktop,
    Bar,
    Launcher,
    ShortcutSheet,
    Notification,
}

impl LayerRole {
    pub fn name(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Bar => "bar",
            Self::Launcher => "launcher",
            Self::ShortcutSheet => "shortcut-sheet",
            Self::Notification => "notification",
        }
    }
}

/// The layers are in the order from the bottom to the top. The windows are between
/// [`Layer::Background`] and [`Layer::Bar`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Layer {
    Background,
    Bar,
    Notification,
    Overlay,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeyboardMode {
    Never,
    /// An [`ActivateEvent`] activates the surface. The surface takes the keyboard at that
    /// time, or at its `Show` when it was hidden and no visible surface was activated after
    /// it. Then the open menus close, and the visible surfaces with
    /// [`KeyboardMode::Exclusive`] hide if no window covers them.
    ///
    /// Three types of surfaces can take the keyboard from this surface later: a menu, a
    /// surface with [`KeyboardMode::Exclusive`], and a surface with this mode that gets an
    /// [`ActivateEvent`]. When that surface hides or closes, the keyboard goes back to this
    /// surface.
    ///
    /// The activation of the surface ends in these cases:
    ///
    /// - The surface hides or closes, or a window in the full screen covers it.
    /// - A window gets a press, or the user opens a window.
    /// - The user does a shortcut for the windows or the workspaces.
    /// - A client sends [`FocusWindowRequest`](crate::shell::FocusWindowRequest). With the
    ///   exception of [`LayerRole::Bar`], this is also true for
    ///   [`GoToWorkspaceRequest`](crate::shell::GoToWorkspaceRequest).
    /// - A client sends [`ReleaseKeyboardRequest`], which can also end the activation of
    ///   different surfaces.
    OnActivation,
    /// The surface takes the keyboard when it appears.
    Exclusive,
}

/// The start is the left edge or the top edge of the [`Bounds`]. The compositor makes a length
/// or a margin that does not fit into the bounds smaller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Anchor {
    Start { margin: u32, length: u32 },
    Center { length: u32 },
    End { margin: u32, length: u32 },
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
}

/// This strip at an edge of the screen is not a part of the work area. When more visible
/// surfaces have a zone at one edge, the deepest zone counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExclusiveZone {
    pub edge: Edge,
    pub depth: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bounds {
    Screen {
        exclusive_zone: Option<ExclusiveZone>,
    },
    /// This is the screen without the exclusive zones of the visible surfaces.
    WorkArea,
}

impl Bounds {
    #[must_use]
    pub fn exclusive_zone(self) -> Option<ExclusiveZone> {
        match self {
            Self::Screen { exclusive_zone } => exclusive_zone,
            Self::WorkArea => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Placement {
    pub bounds: Bounds,
    pub horizontal: Anchor,
    pub vertical: Anchor,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LayerOptions {
    pub role: LayerRole,
    pub layer: Layer,
    pub placement: Placement,
    pub keyboard_mode: KeyboardMode,
    /// The surface goes from invisible to visible in this time each time that it appears. It
    /// takes input from the start of the fade. The compositor uses [`MAX_FADE_TIME`] for a
    /// longer time.
    pub fade_time: Duration,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenLayerSurfaceRequest {
    pub options: LayerOptions,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OpenLayerSurfaceResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPlacementRequest {
    pub placement: Placement,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetPlacementResponse {}

/// A hidden surface needs a finished frame before its `Show`. Otherwise the compositor ends the
/// connection.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShowResponse {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HideResponse {}

/// Ends the activation of the surface, as [`KeyboardMode::OnActivation`] tells. When the
/// activated surface is visible and no visible surface was activated after it, this ends each
/// activation. The keyboard then goes to the focused window. In all other cases, the
/// activations of the other surfaces stay.
///
/// The request also ends the wait of the keys for the surface, as [`ActivateEvent`] tells.
///
/// A client that got an [`ActivateEvent`] also sends this request when it does not show its
/// hidden surface. Otherwise the keys of the user wait for the surface, as [`ActivateEvent`]
/// tells, and a surface with the mode [`KeyboardMode::OnActivation`] can take the keyboard at
/// a later `Show`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKeyboardRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKeyboardResponse {}

/// Sends [`ActivateEvent`] to the surface with the role. When more surfaces have the role, the
/// visible one that appeared last gets the event. When all of them are hidden, the one that its
/// client opened or showed last gets it. The request has no effect when no surface has the role,
/// or when a window in the full screen covers the surface.
///
/// A client without a surface can also send this request.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivateRoleRequest {
    pub role: LayerRole,
    pub activation: ActivateEvent,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivateRoleResponse {}

/// With this [`ActivateEvent::action`], the surface with [`LayerRole::Notification`] opens or
/// closes the list of all notifications.
pub const NOTIFICATION_LIST_ACTION: &str = "list";

/// The user wants to use the surface. The compositor does not show a hidden surface. Its client
/// must send [`ShowRequest`] or [`ReleaseKeyboardRequest`].
///
/// The user can type before the client answers. The compositor keeps these keys for a surface
/// that takes the keyboard at its `Show`, but only for a short time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActivateEvent {
    /// The role defines the actions, for example `list`. `None` is the main function of the
    /// surface.
    pub action: Option<String>,
    /// The surface can appear next to this place, for example next to an item of the menu bar.
    /// `None` means that the activation has no place, for example after a shortcut.
    pub anchor: Option<ScreenRect>,
}

/// The compositor hid the surface. This occurs in these cases:
///
/// - The user presses outside the launcher and the popups on it.
/// - A different launcher or shortcut sheet appears, because only one of them can be visible.
///
/// A surface with [`KeyboardMode::Exclusive`] also hides in these cases, if no window in the full
/// screen covers it:
///
/// - An activated surface takes the keyboard.
/// - The user uses a shortcut for the windows or the workspaces.
/// - A client sends [`FocusWindowRequest`](crate::shell::FocusWindowRequest) or
///   [`GoToWorkspaceRequest`](crate::shell::GoToWorkspaceRequest).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HiddenEvent {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerRequest {
    OpenLayerSurface(OpenLayerSurfaceRequest),
    SetPlacement(SetPlacementRequest),
    Show(ShowRequest),
    Hide(HideRequest),
    ReleaseKeyboard(ReleaseKeyboardRequest),
    ActivateRole(ActivateRoleRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerResponse {
    OpenLayerSurface(OpenLayerSurfaceResponse),
    SetPlacement(SetPlacementResponse),
    Show(ShowResponse),
    Hide(HideResponse),
    ReleaseKeyboard(ReleaseKeyboardResponse),
    ActivateRole(ActivateRoleResponse),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LayerEvent {
    Activate(ActivateEvent),
    Hidden(HiddenEvent),
}
