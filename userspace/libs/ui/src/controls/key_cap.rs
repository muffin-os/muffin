use egui::{Rect, Response, Sense, Ui, Vec2};
use muffin_theme::Length;

use crate::style;
use crate::tooltip::Caption;

/// [`crate::format::key`] and `Modifier::label` give the name of a key.
pub fn show(ui: &mut Ui, key_name: &str) -> Response {
    let caption = Caption::new(ui.ctx(), key_name, Length::SizeKeyCap);
    let (rect, response) = ui.allocate_exact_size(caption.size(), Sense::hover());
    if ui.is_rect_visible(rect) {
        caption.paint(ui.painter(), rect.min);
    }
    response
}

/// Adds one key cap for each name, in the direction of the layout of `ui`. The names of a
/// shortcut come from [`crate::format::key_names`]. Returns the place of each key cap.
pub fn show_keys(ui: &mut Ui, key_names: &[impl AsRef<str>]) -> Vec<Rect> {
    let gap = style::appearance(ui.ctx()).length(Length::Space4);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(gap);
        key_names
            .iter()
            .map(|name| show(ui, name.as_ref()).rect)
            .collect()
    })
    .inner
}
