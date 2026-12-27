use std::sync::Arc;

use egui::text::LayoutJob;
use egui::{Color32, Context, Galley, Painter, Rect, Vec2, pos2};
use muffin_theme::{Focus, Length, Role, TextStyle};
use muffin_ui::icons::{self, Icon};
use muffin_ui::scale::GlobalScale;
use muffin_ui::states::{Element, State};
use muffin_ui::style::{self, Appearance};
use muffin_ui::text;

// The functions of `muffin_ui::text` need a role. `PlacedText::paint` replaces its color.
pub const PLACEHOLDER_ROLE: Role = Role::Text;

pub fn color(ctx: &Context, role: Role) -> Color32 {
    // The cell of the active workspace has the accent also while a window has the keyboard.
    // `style::color` gives a gray color then.
    style::appearance(ctx).color(role, Focus::Focused)
}

pub fn fill(painter: &Painter, rect: Rect, element: Element, state: State) {
    if let Some(role) = element.fill_role(state) {
        let radius = style::appearance(painter.ctx()).corner_radius();
        painter.rect_filled(rect, radius, color(painter.ctx(), role));
    }
}

pub fn line_inside_bottom_edge(painter: &Painter, rect: Rect, width: Length, role: Role) {
    let width = style::appearance(painter.ctx()).length(width);
    let center = rect.bottom() - width / 2.0;
    painter.hline(rect.x_range(), center, (width, color(painter.ctx(), role)));
}

pub fn single_line(ctx: &Context, text: &str, style: TextStyle) -> Arc<Galley> {
    lay_out_single_line(
        ctx,
        text::tabular_numbers(ctx, text, style, PLACEHOLDER_ROLE),
    )
}

pub fn strong_caption(ctx: &Context, text: &str) -> Arc<Galley> {
    let mut job = text::tabular_numbers(ctx, text, TextStyle::Caption, PLACEHOLDER_ROLE);
    let strong = text::format(ctx, TextStyle::BodyStrong, PLACEHOLDER_ROLE);
    for section in &mut job.sections {
        section.format.font_id.family = strong.font_id.family.clone();
    }
    lay_out_single_line(ctx, job)
}

fn lay_out_single_line(ctx: &Context, mut job: LayoutJob) -> Arc<Galley> {
    job.break_on_newline = false;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}

pub fn vertically_centered(appearance: &Appearance, area: Rect, left: f32, size: Vec2) -> Rect {
    let top = area.top() + appearance.scale().round((area.height() - size.y) / 2.0);
    Rect::from_min_size(pos2(left, top), size)
}

pub fn icon_square(appearance: &Appearance, area: Rect, left: f32) -> Rect {
    let size = Vec2::splat(appearance.length(Length::SizeIcon));
    vertically_centered(appearance, area, left, size)
}

pub fn round_up_to_pixel(scale: GlobalScale, length: f32) -> f32 {
    (length * scale.factor()).ceil() / scale.factor()
}

pub fn round_down_to_pixel(scale: GlobalScale, length: f32) -> f32 {
    (length * scale.factor()).floor() / scale.factor()
}

pub fn text_width(appearance: &Appearance, galley: &Galley) -> f32 {
    // `GlobalScale::round` can make the width smaller than the text, and the text then uses a
    // part of its padding.
    round_up_to_pixel(appearance.scale(), galley.size().x)
}

pub struct PlacedText {
    left_in_cell: f32,
    galley: Arc<Galley>,
}

impl PlacedText {
    pub fn text(&self) -> &str {
        self.galley.text()
    }

    pub fn paint(&self, painter: &Painter, cell: Rect, color: Color32) -> Rect {
        let appearance = style::appearance(painter.ctx());
        let left = cell.left() + self.left_in_cell;
        let place = vertically_centered(&appearance, cell, left, self.galley.size());
        painter.galley_with_override_text_color(place.min, Arc::clone(&self.galley), color);
        place
    }
}

pub struct PlacedIcon {
    left_in_cell: f32,
    pub icon: Icon,
}

impl PlacedIcon {
    pub fn square(&self, appearance: &Appearance, cell: Rect) -> Rect {
        icon_square(appearance, cell, cell.left() + self.left_in_cell)
    }

    pub fn paint(&self, painter: &Painter, cell: Rect, color: Color32) -> Rect {
        let square = self.square(&style::appearance(painter.ctx()), cell);
        icons::paint(painter, square, self.icon, color);
        square
    }
}

pub struct CellLayout<'a> {
    appearance: &'a Appearance,
    right_in_cell: f32,
}

impl<'a> CellLayout<'a> {
    const PADDING: Length = Length::Space8;

    pub fn new(appearance: &'a Appearance) -> Self {
        Self {
            appearance,
            right_in_cell: appearance.length(Self::PADDING),
        }
    }

    pub fn gap(&mut self, length: Length) {
        self.right_in_cell += self.appearance.length(length);
    }

    pub fn text(&mut self, galley: Arc<Galley>) -> PlacedText {
        let width = text_width(self.appearance, &galley);
        self.text_with_reserved_width(galley, width)
    }

    pub fn text_with_reserved_width(&mut self, galley: Arc<Galley>, width: f32) -> PlacedText {
        let left_in_cell = self.right_in_cell;
        self.right_in_cell += width;
        PlacedText {
            left_in_cell,
            galley,
        }
    }

    pub fn icon(&mut self, icon: Icon) -> PlacedIcon {
        let left_in_cell = self.right_in_cell;
        self.right_in_cell += self.appearance.length(Length::SizeIcon);
        PlacedIcon { left_in_cell, icon }
    }

    pub fn width(&self) -> f32 {
        self.right_in_cell + self.appearance.length(Self::PADDING)
    }
}
