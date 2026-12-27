#[cfg(any(target_os = "muffin", test))]
use compositor_protocol::seat::CursorShape;
#[cfg(any(target_os = "muffin", test))]
use egui::CursorIcon;
use egui::{Context, Id};

fn progress_request_id() -> Id {
    Id::unique("egui_muffin progress cursor")
}

/// The cursor has the shape `progress` above all surfaces of the app for one frame, also when
/// egui asks for a different cursor icon.
pub fn request_progress_cursor(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(progress_request_id(), true));
}

#[cfg(any(target_os = "muffin", test))]
pub(crate) fn take_progress_request(ctx: &Context) -> bool {
    ctx.data_mut(|data| data.remove_temp(progress_request_id()))
        .unwrap_or(false)
}

#[cfg(any(target_os = "muffin", test))]
pub(crate) fn cursor_shape(is_progress_requested: bool, icon: CursorIcon) -> CursorShape {
    if is_progress_requested {
        CursorShape::Progress
    } else {
        shape_of(icon)
    }
}

#[cfg(any(target_os = "muffin", test))]
fn shape_of(icon: CursorIcon) -> CursorShape {
    match icon {
        CursorIcon::PointingHand => CursorShape::Link,
        CursorIcon::Text | CursorIcon::VerticalText => CursorShape::Text,
        CursorIcon::ResizeHorizontal
        | CursorIcon::ResizeEast
        | CursorIcon::ResizeWest
        | CursorIcon::ResizeColumn => CursorShape::ResizeHorizontal,
        CursorIcon::ResizeVertical
        | CursorIcon::ResizeNorth
        | CursorIcon::ResizeSouth
        | CursorIcon::ResizeRow => CursorShape::ResizeVertical,
        CursorIcon::Move | CursorIcon::Grabbing => CursorShape::Move,
        CursorIcon::NoDrop | CursorIcon::NotAllowed => CursorShape::NotAllowed,
        CursorIcon::Progress | CursorIcon::Wait => CursorShape::Progress,
        CursorIcon::Default
        | CursorIcon::None
        | CursorIcon::ContextMenu
        | CursorIcon::Help
        | CursorIcon::Cell
        | CursorIcon::Crosshair
        | CursorIcon::Alias
        | CursorIcon::Copy
        | CursorIcon::Grab
        | CursorIcon::AllScroll
        | CursorIcon::ResizeNeSw
        | CursorIcon::ResizeNwSe
        | CursorIcon::ResizeSouthEast
        | CursorIcon::ResizeSouthWest
        | CursorIcon::ResizeNorthWest
        | CursorIcon::ResizeNorthEast
        | CursorIcon::ZoomIn
        | CursorIcon::ZoomOut => CursorShape::Arrow,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_progress_request_counts_for_one_frame() {
        let ctx = Context::default();
        request_progress_cursor(&ctx);
        assert!(take_progress_request(&ctx));
        assert!(!take_progress_request(&ctx));
        assert_eq!(cursor_shape(true, CursorIcon::Text), CursorShape::Progress);
        assert_eq!(cursor_shape(false, CursorIcon::Text), CursorShape::Text);
    }
}
