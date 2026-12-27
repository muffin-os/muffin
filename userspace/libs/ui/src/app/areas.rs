use egui::{Align, Context, Layout, Rect, Ui, UiBuilder, UiKind, UiStackInfo, Vec2, pos2, vec2};
use muffin_theme::{Length, Role};

use crate::scale::GlobalScale;
use crate::style::Appearance;
use crate::{probe, style};

const MIN_MEDIUM_WIDTH_POINTS: f32 = 480.0;
const MIN_WIDE_WIDTH_POINTS: f32 = 960.0;

/// The class of a window by its width in points. A larger global scale can thus make a
/// window narrower.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum WidthClass {
    /// The frame hides the sidebar, and the buttons of the toolbar show only their icons.
    Narrow,
    /// The application hides the least important columns of its tables.
    Medium,
    Wide,
}

impl WidthClass {
    #[must_use]
    pub fn of(ctx: &Context) -> Self {
        match ctx.content_rect().width() {
            width if width < MIN_MEDIUM_WIDTH_POINTS => Self::Narrow,
            width if width < MIN_WIDE_WIDTH_POINTS => Self::Medium,
            _ => Self::Wide,
        }
    }
}

pub(super) struct FreeSpace<'a> {
    rect: Rect,
    appearance: &'a Appearance,
}

impl<'a> FreeSpace<'a> {
    pub fn new(rect: Rect, appearance: &'a Appearance) -> Self {
        // A window that is lower than the menu row has a negative height below that row.
        let bottom = rect.bottom().max(rect.top());
        Self {
            rect: rect.with_max_y(bottom),
            appearance,
        }
    }

    pub const fn rect(&self) -> Rect {
        self.rect
    }

    pub fn take_row_at_top(&mut self, height: Length) -> Rect {
        let row = self.row_at(self.rect.top(), height);
        self.rect.min.y = row.bottom();
        self.rect.max.y = self.rect.bottom().max(row.bottom());
        row
    }

    pub fn take_row_at_bottom(&mut self, height: Length) -> Rect {
        let top = self.rect.bottom() - self.appearance.length(height);
        let row = self.row_at(top.max(self.rect.top()), height);
        self.rect.max.y = row.top();
        row
    }

    fn row_at(&self, top: f32, height: Length) -> Rect {
        let size = vec2(self.rect.width(), self.appearance.length(height));
        Rect::from_min_size(pos2(self.rect.left(), top), size)
    }

    pub fn take_sidebar(&mut self) -> Rect {
        let quarter = self.appearance.scale().round(self.rect.width() / 4.0);
        // `f32::clamp` panics if a theme makes the minimum larger than the maximum.
        let width = quarter
            .min(self.appearance.length(Length::SizeSidebarMax))
            .max(self.appearance.length(Length::SizeSidebarMin));
        let (sidebar, rest) = self.rect.split_left_right_at_x(self.rect.left() + width);
        self.rect = rest;
        sidebar
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LineEdge {
    Top,
    Bottom,
    Right,
}

impl LineEdge {
    pub fn line_in(self, area: Rect, appearance: &Appearance) -> Rect {
        let width = appearance.length(Length::LineWidth);
        match self {
            Self::Top => area.with_max_y(area.top() + width),
            Self::Bottom => area.with_min_y(area.bottom() - width),
            Self::Right => area.with_min_x(area.right() - width),
        }
    }
}

pub(super) fn paint_and_probe_area(
    ui: &Ui,
    name: &'static str,
    area: Rect,
    fill: Role,
    line: Option<LineEdge>,
) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    painter.rect_filled(area, 0.0, style::color(ctx, fill));
    if let Some(edge) = line {
        let line = edge.line_in(area, &style::appearance(ctx));
        painter.rect_filled(line, 0.0, style::color(ctx, Role::Border));
    }
    probe::widget(ctx, name, area);
}

pub(super) fn show_top_bar<R>(
    ui: &mut Ui,
    name: &'static str,
    area: Rect,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> R {
    let appearance = style::appearance(ui.ctx());
    paint_and_probe_area(ui, name, area, Role::Surface, Some(LineEdge::Bottom));
    let contents = area.shrink2(vec2(
        appearance.length(Length::Space8),
        appearance.length(Length::Space4),
    ));
    let row = Layout::left_to_right(Align::Min);
    let mut bar_ui = area_ui(ui, name, UiKind::TopPanel, area, contents, row);
    add_contents(&mut bar_ui)
}

pub(super) fn area_ui(
    ui: &mut Ui,
    name: &str,
    kind: UiKind,
    area: Rect,
    contents: Rect,
    layout: Layout,
) -> Ui {
    // In a window that is too small, the padding can move an edge of the contents past the
    // opposite edge.
    let contents = Rect::from_min_max(contents.min, contents.max.max(contents.min));
    let mut area_ui = ui.new_child(
        UiBuilder::new()
            // The controls keep their ids when a different area appears or disappears.
            .scope_id(ui.scope_id().with(name))
            // `Tab` goes through all controls of one panel before it goes to the next one.
            .ui_stack_info(UiStackInfo::new(kind))
            .max_rect(contents)
            .layout(layout),
    );
    area_ui.shrink_clip_rect(area);
    area_ui.expand_to_include_rect(contents);
    area_ui
}

pub(super) fn vertically_centered(scale: GlobalScale, area: Rect, left: f32, size: Vec2) -> Rect {
    let space_above = scale.round((area.height() - size.y) / 2.0);
    Rect::from_min_size(pos2(left, area.top() + space_above), size)
}
