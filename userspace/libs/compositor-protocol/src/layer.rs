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
//! 1. The last shown of the visible surfaces with [`KeyboardMode::Exclusive`].
//! 2. The activated surface, while it is visible. [`KeyboardMode::OnActivation`]
//!    tells when the activation of a surface starts and ends.
//! 3. The focused window.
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
    /// An [`ActivateEvent`] activates the surface. The activation ends when the
    /// surface hides or closes, when the client sends [`ReleaseKeyboardRequest`],
    /// when a window gets a press, when the user opens a window, when the user does a
    /// shortcut for the windows or the workspaces, and when a different surface with
    /// this mode gets an [`ActivateEvent`]. The activated surface has the keyboard while
    /// it is visible, no surface with [`KeyboardMode::Exclusive`] is visible, and no popup
    /// takes the keyboard.
    OnActivation,
    /// The surface has the keyboard for the full time that it is visible, with the
    /// exception of the time in which a popup takes the keyboard. When more surfaces
    /// with this mode are visible, only the last shown one has the keyboard. A shortcut
    /// for the windows or the workspaces hides the surface.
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
    /// This is the screen without the exclusive zones of the visible surfaces. Each
    /// window of `OpenWindow` has its place in the work area.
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

/// Ends the activation of the surface, as [`KeyboardMode::OnActivation`] tells. It
/// has no effect on a surface that is not activated.
///
/// A client with the mode [`KeyboardMode::OnActivation`] that got an [`ActivateEvent`]
/// also sends this request when it does not show its hidden surface. Otherwise the
/// surface can take the keyboard at a later `Show`.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKeyboardRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseKeyboardResponse {}

/// A rectangle on the screen, in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Sends [`ActivateEvent`] to one layer surface with the role `role`: to the
/// visible surface that its client showed last. When all of them are hidden, the
/// surface that its client opened or showed last gets the event. The request has
/// no effect when no surface has the role.
///
/// Each client can send this request, also a client without a surface.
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
/// The user can type immediately after the activation. Thus the compositor keeps the keys
/// for a hidden surface that can take the keyboard, and the surface gets them after its
/// `Show`. When the client sends [`ReleaseKeyboardRequest`] or does not answer for 2 seconds,
/// the keys go to the surface that has the keyboard.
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
