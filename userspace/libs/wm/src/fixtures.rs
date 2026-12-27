use crate::layout::{Geometry, Rect, Spacing, WindowId};
use crate::workspace::{ApplicationId, NewWindow, OpenedBy, WindowDescription};

pub(crate) const A: WindowId = WindowId(1);
pub(crate) const B: WindowId = WindowId(2);
pub(crate) const C: WindowId = WindowId(3);
pub(crate) const D: WindowId = WindowId(4);

pub(crate) const GEOMETRY: Geometry = Geometry {
    work_area: rect(0, 28, 1280, 772),
    spacing: Spacing { gap: 4, border: 2 },
};

pub(crate) const fn rect(x: u32, y: u32, width: u32, height: u32) -> Rect {
    Rect {
        x,
        y,
        width,
        height,
    }
}

pub(crate) fn new_window(id: WindowId, application: &str, opened_by: OpenedBy) -> NewWindow {
    NewWindow {
        id,
        description: WindowDescription {
            application: ApplicationId(application.to_owned()),
            title: format!("{application} {}", id.0),
        },
        opened_by,
    }
}
