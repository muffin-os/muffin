use egui::{Id, Painter, Rect, Ui, Vec2, pos2};

use crate::style;

pub(super) fn allocate_on_full_pixels(ui: &mut Ui, size: Vec2) -> (Id, Rect) {
    let (id, space) = ui.allocate_space(size);
    let place = ui.layout().align_size_within_rect(size, space);
    let scale = style::appearance(ui.ctx()).scale();
    (id, scale.round_rect(place))
}

pub(super) fn left_center_rect(painter: &Painter, place: Rect, size: Vec2) -> Rect {
    let scale = style::appearance(painter.ctx()).scale();
    let top = place.top() + scale.round((place.height() - size.y) / 2.0);
    Rect::from_min_size(pos2(place.left(), top), size)
}
