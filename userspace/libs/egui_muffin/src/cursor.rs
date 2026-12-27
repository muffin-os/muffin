#[cfg(any(target_os = "muffin", test))]
use compositor_protocol::seat::CursorShape;
#[cfg(any(target_os = "muffin", test))]
use egui::CursorIcon;
use egui::{Context, Id};

fn progress_request_id() -> Id {
    Id::unique("egui_muffin progress cursor")
}

/// `request_progress_cursor` gives the cursor the shape `progress` above the
/// window of an [`App`](crate::App) for the current frame. It has priority over
/// the cursor icon of egui. Call it in the UI code of each frame while the app
/// does a command of the user.
pub fn request_progress_cursor(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(progress_request_id(), true));
}

/// `take_cursor_shape` returns the shape for the frame that `ctx` just ran with
/// the result `icon`.
#[cfg(any(target_os = "muffin", test))]
pub(crate) fn take_cursor_shape(ctx: &Context, icon: CursorIcon) -> CursorShape {
    let is_progress = ctx
        .data_mut(|data| data.remove_temp(progress_request_id()))
        .unwrap_or(false);
    if is_progress {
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
        assert_eq!(
            take_cursor_shape(&ctx, CursorIcon::Text),
            CursorShape::Progress
        );
        assert_eq!(take_cursor_shape(&ctx, CursorIcon::Text), CursorShape::Text);
    }
}
