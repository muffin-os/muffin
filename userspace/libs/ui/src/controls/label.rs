use std::sync::Arc;

use egui::{Context, Galley, Painter, Rect};
use muffin_theme::{Role, TextStyle};

use super::placement::left_center_rect;
use crate::scale::GlobalScale;
use crate::{style, text};

pub(super) struct Label(Arc<Galley>);

impl Label {
    pub fn lay_out(ctx: &Context, text: &str, max_width: f32) -> Self {
        // `paint` replaces this color. A control knows its state, and thus the color
        // of its label, only after the layout.
        let role = Role::Text;
        Self(text::cut_end(
            ctx,
            text,
            TextStyle::Body,
            role,
            max_width.max(0.0),
        ))
    }

    pub fn width_on_full_pixels(&self, scale: GlobalScale) -> f32 {
        scale.round_up(self.0.size().x)
    }

    pub fn paint(self, painter: &Painter, place: Rect, role: Role) {
        painter.galley_with_override_text_color(
            left_center_rect(painter, place, self.0.size()).min,
            self.0,
            style::color(painter.ctx(), role),
        );
    }
}
