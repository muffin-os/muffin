//! The popup surfaces of the compositor, and the state that a plugin of egui keeps for
//! each viewport.

use std::mem;

use egui::{Id, Rect, Vec2, ViewportId, ViewportIdMap, pos2};
use egui_muffin::{PopupKind, Side};

#[cfg(target_os = "muffin")]
pub(super) use self::surface::Compositor;
#[cfg(test)]
pub(super) use super::popup_tests::TestCompositor as Compositor;
use super::{Overlay, OverlayPlace};

// `egui_muffin::Popup` has the same fields, but it exists only in a build for muffin. The
// tests run on the host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PopupRequest {
    pub id: Id,
    pub kind: PopupKind,
    pub anchor_in_parent_pixels: Rect,
    pub side: Side,
    pub gap_pixels: u32,
    pub size_pixels: Vec2,
}

impl PopupRequest {
    pub fn from_overlay(overlay: &Overlay, pixels_per_point: f32) -> Option<Self> {
        const POINTS_ABOVE_EACH_SCREEN: f32 = 100_000.0;

        let kind = overlay.kind.popup_kind()?;
        let (anchor, side, gap) = match overlay.place {
            OverlayPlace::Below { control, gap } => (control, Side::Below, gap),
            OverlayPlace::Beside { item, gap } => (item, Side::Right, gap),
            OverlayPlace::TopLeftAt(position) => {
                // The compositor puts a popup that does not fit below its anchor above the
                // anchor. That move can be larger than necessary. No popup fits above this
                // anchor, so the compositor moves the popup the smallest distance.
                let top = pos2(position.x, position.y - POINTS_ABOVE_EACH_SCREEN);
                (Rect::from_min_max(top, position), Side::Below, 0.0)
            }
        };
        Some(Self {
            id: overlay.id,
            kind,
            anchor_in_parent_pixels: anchor * pixels_per_point,
            side,
            gap_pixels: (gap * pixels_per_point).round() as u32,
            size_pixels: (overlay.size * pixels_per_point).round(),
        })
    }
}

#[cfg(target_os = "muffin")]
mod surface {
    use std::sync::OnceLock;

    use egui::{Context, Ui};
    use egui_muffin::{Popup, screen_size_px};

    use super::PopupRequest;

    impl From<PopupRequest> for Popup {
        fn from(request: PopupRequest) -> Self {
            Self {
                id: request.id,
                kind: request.kind,
                anchor_px: request.anchor_in_parent_pixels,
                side: request.side,
                gap_px: request.gap_pixels,
                size_px: request.size_pixels,
            }
        }
    }

    pub struct Compositor;

    impl Compositor {
        pub const fn of(_ctx: &Context) -> Option<Self> {
            Some(Self)
        }

        pub fn screen_width_pixels(&self) -> Option<f32> {
            static WIDTH: OnceLock<Option<f32>> = OnceLock::new();
            *WIDTH.get_or_init(|| screen_size_px().ok().map(|(width, _)| width as f32))
        }

        pub fn show<R>(
            &self,
            ctx: &Context,
            request: PopupRequest,
            contents: impl FnOnce(&mut Ui) -> R,
        ) -> Option<R> {
            let output = Popup::from(request).show(ctx, contents)?;
            Some(output.inner)
        }
    }
}

#[cfg(not(any(target_os = "muffin", test)))]
pub(super) enum Compositor {}

#[cfg(not(any(target_os = "muffin", test)))]
impl Compositor {
    pub const fn of(_ctx: &egui::Context) -> Option<Self> {
        None
    }

    pub const fn screen_width_pixels(&self) -> Option<f32> {
        match *self {}
    }

    pub fn show<R>(
        &self,
        _ctx: &egui::Context,
        _request: PopupRequest,
        _contents: impl FnOnce(&mut egui::Ui) -> R,
    ) -> Option<R> {
        match *self {}
    }

    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.entries.values_mut().map(|entry| &mut entry.value)
    }
}
