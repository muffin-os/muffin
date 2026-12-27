use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Context, Galley, Id, Painter, Pos2, Rect, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::key_cap;
use muffin_ui::scale::GlobalScale;
use muffin_ui::style::{self, Appearance};
use muffin_ui::tooltip::Tooltip;
use muffin_ui::{dashed, icons, probe, text};

use crate::search::{NameParts, Query, SearchResult, Target};

const ELLIPSIS: &str = "…";

const KEY_HINTS: [(&str, &str); 3] = [("Enter", "Open"), ("Tab", "More actions"), ("Esc", "Close")];

const PREFIX_TOOLTIPS: [(&str, &str); 3] = [
    (Query::COMMANDS_PREFIX, "Search the commands"),
    (Query::FILES_PREFIX, "Search the files"),
    (Query::CALCULATION_PREFIX, "Calculate"),
];

const PREFIXES_HINT: &str = "Limit the search";

/// The height of the launcher in points with `row_count` rows. Without a row, the hint row
/// is directly below the input.
pub fn height(appearance: &Appearance, row_count: usize) -> f32 {
    let results = if row_count == 0 {
        0.0
    } else {
        2.0 * appearance.length(Length::Space4)
            + row_count as f32 * appearance.length(Length::SizeRowLarge)
    };
    2.0 * appearance.length(Length::LineWindow)
        + appearance.length(Length::SizeRowInput)
        + results
        + appearance.length(Length::SizeRow)
}

/// The number of rows for which a launcher with the height `height` has space.
pub fn rows_in(appearance: &Appearance, height: f32) -> usize {
    let without_rows = self::height(appearance, 1) - appearance.length(Length::SizeRowLarge);
    let rows = (height - without_rows) / appearance.length(Length::SizeRowLarge);
    // The rounding of the lengths can make a full number a little smaller. The cast makes a
    // negative number zero.
    (rows + 0.01) as usize
}

/// The places of the parts in one frame. The input is at the top of the surface, and the
/// hint row is at its bottom. The surface gets its new height after the frame in which the
/// results change. Until then, the rows can have less or more space than they need.
pub struct Layout {
    pub surface: Rect,
    pub input: Rect,
    pub results: Rect,
    pub hints: Rect,
    space_around_rows: f32,
    row_height: f32,
    content_margin: f32,
    scale: GlobalScale,
}

impl Layout {
    pub fn new(appearance: &Appearance, surface: Rect) -> Self {
        let border = appearance.length(Length::LineWindow);
        let inside = surface.shrink(border);
        let input_bottom = inside.top() + appearance.length(Length::SizeRowInput);
        let hints_top = inside.bottom() - appearance.length(Length::SizeRow);
        // The text input adds 8 px before its icon, which is 16 px from the edge of the launcher.
        let input_margin = appearance.length(Length::Space8);
        Self {
            surface,
            input: Rect::from_x_y_ranges(
                surface.left() + input_margin..=surface.right() - input_margin,
                inside.top()..=input_bottom,
            ),
            results: Rect::from_x_y_ranges(
                inside.x_range(),
                input_bottom..=hints_top.max(input_bottom),
            ),
            hints: inside.with_min_y(hints_top),
            space_around_rows: appearance.length(Length::Space4),
            row_height: appearance.length(Length::SizeRowLarge),
            // A row starts after the border, but the design gives the distance from the edge of the
            // launcher.
            content_margin: appearance.length(Length::Space16) - border,
            scale: appearance.scale(),
        }
    }

    pub fn surface_height(appearance: &Appearance, row_count: usize) -> f32 {
        let results = if row_count == 0 {
            0.0
        } else {
            2.0 * appearance.length(Length::Space4)
                + row_count as f32 * appearance.length(Length::SizeRowLarge)
        };
        2.0 * appearance.length(Length::LineWindow)
            + appearance.length(Length::SizeRowInput)
            + results
            + appearance.length(Length::SizeRow)
    }

    pub fn max_row_count(appearance: &Appearance, max_surface_height: f32) -> usize {
        let row_height = appearance.length(Length::SizeRowLarge);
        let height_without_rows = Self::surface_height(appearance, 1) - row_height;
        // The lengths have rounding errors, so the quotient for 8 full rows can be 7.9999.
        ((max_surface_height - height_without_rows) / row_height + 0.01) as usize
    }

    pub fn row(&self, index: usize) -> Rect {
        let top = self.results.top() + self.space_around_rows + index as f32 * self.row_height;
        Rect::from_x_y_ranges(self.results.x_range(), top..=top + self.row_height)
    }

    pub fn row_index_at(&self, event_position: Pos2) -> Option<usize> {
        let position = self.scale.pixel_center(event_position);
        let rows_top = self.row(0).top();
        (self.results.contains(position) && position.y >= rows_top)
            .then(|| ((position.y - rows_top) / self.row_height) as usize)
    }

    pub fn space_below_rows(&self) -> Rect {
        let bottom = self.results.bottom();
        self.results.with_min_y(bottom - self.space_around_rows)
    }

    fn content_of(&self, row: Rect) -> Rect {
        row.shrink2(vec2(self.content_margin, 0.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowState {
    Default,
    Current,
    Pressed,
}

struct RowLook {
    highlight: Option<RowHighlight>,
    name: Role,
    end_texts: Role,
}

#[derive(Clone, Copy)]
struct RowHighlight {
    fill: Role,
    bar: Role,
}

impl RowLook {
    const fn new(state: RowState, is_enabled: bool) -> Self {
        match (state, is_enabled) {
            (RowState::Default, true) => Self {
                highlight: None,
                name: Role::Text,
                end_texts: Role::TextMuted,
            },
            (RowState::Current, true) => Self {
                highlight: Some(RowHighlight {
                    fill: Role::Accent,
                    bar: Role::OnAccent,
                }),
                name: Role::OnAccent,
                end_texts: Role::OnAccent,
            },
            (RowState::Pressed, true) => Self {
                highlight: Some(RowHighlight {
                    fill: Role::AccentPressed,
                    bar: Role::OnAccent,
                }),
                name: Role::OnAccent,
                end_texts: Role::OnAccent,
            },
            (RowState::Default, false) => Self {
                highlight: None,
                name: Role::TextDisabled,
                end_texts: Role::TextMuted,
            },
            (RowState::Current | RowState::Pressed, false) => Self {
                highlight: Some(RowHighlight {
                    fill: Role::Fill,
                    bar: Role::BorderStrong,
                }),
                name: Role::TextDisabled,
                end_texts: Role::TextMuted,
            },
        }
    }
}

impl RowHighlight {
    fn paint(self, painter: &Painter, row: Rect) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        let radius = appearance.corner_radius();
        painter.rect_filled(row, radius, style::color(ctx, self.fill));
        // We paint the full row in the color of the bar and cut it off. Thus the bar has the round
        // corners of the row.
        let bar_area = row.with_max_x(row.left() + appearance.length(Length::Space2));
        painter
            .with_clip_rect(bar_area.intersect(painter.clip_rect()))
            .rect_filled(row, radius, style::color(ctx, self.bar));
    }
}

pub fn paint_fill_and_lines(painter: &Painter, layout: &Layout) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    let fill = style::color(ctx, Role::SurfaceRaised);
    painter.rect_filled(layout.surface, appearance.corner_radius(), fill);
    let width = appearance.length(Length::LineWidth);
    let line = (width, style::color(ctx, Role::Border));
    let results = layout.results;
    painter.hline(results.x_range(), results.top() - width / 2.0, line);
    if results.height() > 0.0 {
        painter.hline(results.x_range(), results.bottom() + width / 2.0, line);
    }
}

pub fn paint_border(painter: &Painter, layout: &Layout) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    painter.rect_stroke(
        layout.surface,
        appearance.corner_radius(),
        (
            appearance.length(Length::LineWindow),
            style::color(ctx, Role::AccentBorder),
        ),
        StrokeKind::Inside,
    );
}

pub fn paint_result(
    painter: &Painter,
    layout: &Layout,
    row_index: usize,
    result: &SearchResult,
    state: RowState,
) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    let row = layout.row(row_index);
    let is_enabled = result.disabled_reason().is_none();
    let look = RowLook::new(state, is_enabled);
    if let Some(highlight) = look.highlight {
        highlight.paint(painter, row);
    }

    let content = layout.content_of(row);
    let icon_size = Vec2::splat(appearance.length(Length::SizeIcon));
    let icon = at_left(layout.scale, content, icon_size);
    icons::paint(painter, icon, result.icon, style::color(ctx, look.name));

    let mut space_for_name = content.with_min_x(icon.right() + appearance.length(Length::Space8));
    let max_end_width = content.width() / 2.0;
    let mut paint_at_end = |text: &str| {
        let parts = [(text, TextStyle::Caption)];
        let text = one_line(ctx, &parts, look.end_texts, max_end_width);
        let place = at_right(layout.scale, space_for_name, text.size());
        painter.galley(place.min, text, style::color(ctx, look.end_texts));
        space_for_name.max.x = place.left() - appearance.length(Length::Space16);
        place
    };
    let kind = paint_at_end(result.kind_or_disabled_reason());
    probe::widget(ctx, &format!("result-{row_index}-kind"), kind);
    if let Some(shortcut) = &result.shortcut {
        let shortcut = paint_at_end(shortcut);
        probe::widget(ctx, &format!("result-{row_index}-shortcut"), shortcut);
    }

    let name = lay_out_name(ctx, result, look.name, space_for_name.width().max(0.0));
    let name_place = at_left(layout.scale, space_for_name, name.size());
    painter.galley(name_place.min, name, style::color(ctx, look.name));
    if !is_enabled {
        dashed::below_label(painter, name_place);
    }

    probe::widget(ctx, &format!("result-{row_index}"), row);
    probe::widget(ctx, &format!("result-{row_index}-icon"), icon);
    probe::widget(ctx, &format!("result-{row_index}-name"), name_place);
    probe::widget(ctx, &result.probe_name(), row);
    if state != RowState::Default {
        probe::widget(ctx, "current", row);
    }
}

pub fn paint_message(painter: &Painter, layout: &Layout, message: &str) {
    let ctx = painter.ctx();
    let content = layout.content_of(layout.row(0));
    let parts = [(message, TextStyle::Body)];
    let message = one_line(ctx, &parts, Role::TextMuted, content.width());
    let place = at_left(layout.scale, content, message.size());
    painter.galley(place.min, message, style::color(ctx, Role::TextMuted));
    probe::widget(ctx, "message", place);
}

pub fn show_hints(ui: &mut Ui, layout: &Layout, shows_prefixes: bool) {
    let appearance = style::appearance(ui.ctx());
    probe::widget(ui.ctx(), "hints", layout.hints);
    let line = appearance.length(Length::LineWidth);
    let content = layout.content_of(layout.hints.with_min_y(layout.hints.top() + line));
    let mut content_ui = ui.new_child(
        UiBuilder::new()
            .scope_id(Id::unique("hints"))
            .max_rect(content),
    );
    content_ui.set_clip_rect(content.intersect(ui.clip_rect()));
    let mut hints = HintRow {
        next_left: content.left(),
        ui: content_ui,
        content,
    };
    for (key, action) in KEY_HINTS {
        hints.show_key(key, None);
        hints.paint_text(action);
    }
    if shows_prefixes {
        for (prefix, tooltip) in PREFIX_TOOLTIPS {
            hints.show_key(prefix, Some(tooltip));
        }
        hints.paint_text(PREFIXES_HINT);
    }
}

struct HintRow {
    ui: Ui,
    content: Rect,
    next_left: f32,
}

impl HintRow {
    fn show_key(&mut self, key: &str, tooltip: Option<&str>) {
        let appearance = style::appearance(self.ui.ctx());
        let origin = pos2(self.next_left, self.content.top());
        let space = Rect::from_min_size(origin, self.content.size());
        let height = appearance.length(Length::SizeKeyCap);
        let place = at_left(appearance.scale(), space, vec2(space.width(), height));
        let mut key_ui = self
            .ui
            .new_child(UiBuilder::new().id_salt(key).max_rect(place));
        let cap = key_cap::show(&mut key_ui, key);
        if let Some(tooltip) = tooltip {
            Tooltip::new(tooltip).show(&self.ui, &cap);
        }
        probe::widget(self.ui.ctx(), &format!("key-{key}"), cap.rect);
        self.next_left = cap.rect.right() + appearance.length(Length::Space8);
    }

    fn paint_text(&mut self, text: &str) {
        let ctx = self.ui.ctx();
        let appearance = style::appearance(ctx);
        let scale = appearance.scale();
        let left = self.next_left.min(self.content.right());
        let space = self.content.with_min_x(left);
        let parts = [(text, TextStyle::Caption)];
        let text = one_line(ctx, &parts, Role::TextMuted, space.width());
        let place = at_left(scale, space, text.size());
        let color = style::color(ctx, Role::TextMuted);
        self.ui.painter().galley(place.min, text, color);
        self.next_left = scale.round(place.right()) + appearance.length(Length::Space16);
    }
}

fn at_left(scale: GlobalScale, area: Rect, size: Vec2) -> Rect {
    let top = area.top() + scale.round((area.height() - size.y) / 2.0);
    Rect::from_min_size(pos2(area.left(), top), size)
}

fn at_right(scale: GlobalScale, area: Rect, size: Vec2) -> Rect {
    let left = scale.round(area.right() - size.x);
    at_left(scale, area.with_min_x(left), size)
}

fn lay_out_name(ctx: &Context, result: &SearchResult, role: Role, max_width: f32) -> Arc<Galley> {
    let parts = styled(result.name_parts());
    if !matches!(result.target, Target::File { .. }) {
        return one_line(ctx, &parts, role, max_width);
    }
    let full = one_line(ctx, &parts, role, f32::INFINITY);
    if full.size().x <= max_width {
        full
    } else {
        // The name of the file is at the end of the path, so we cut the path in its middle.
        lay_out_name_without_middle(ctx, result, role, max_width)
    }
}

fn lay_out_name_without_middle(
    ctx: &Context,
    result: &SearchResult,
    role: Role,
    max_width: f32,
) -> Arc<Galley> {
    let with_char_count = |char_count: usize| {
        let [head, tail] = result.name_ends(char_count).map(styled);
        let ellipsis = [(ELLIPSIS, TextStyle::Body)];
        let parts = [head.as_slice(), &ellipsis, &tail].concat();
        one_line(ctx, &parts, role, f32::INFINITY)
    };
    let mut fitting_count = 0;
    let mut too_large_count = result.name().chars().count();
    while fitting_count + 1 < too_large_count {
        let middle = fitting_count.midpoint(too_large_count);
        if with_char_count(middle).size().x <= max_width {
            fitting_count = middle;
        } else {
            too_large_count = middle;
        }
    }
    with_char_count(fitting_count)
}

fn styled(name: NameParts<'_>) -> [(&str, TextStyle); 3] {
    [
        (name.before_match, TextStyle::Body),
        (name.matched, TextStyle::BodyStrong),
        (name.after_match, TextStyle::Body),
    ]
}

fn one_line(ctx: &Context, parts: &[(&str, TextStyle)], role: Role, max_width: f32) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for &(part, style) in parts {
        job.append(part, 0.0, text::format(ctx, style, role));
    }
    // egui permits 0.5 points more than `truncate_at_width` gets.
    job.wrap = TextWrapping::truncate_at_width(max_width - 0.5);
    // The name of a file can contain a line break.
    job.break_on_newline = false;
    ctx.fonts_mut(|fonts| fonts.layout_job(job))
}
