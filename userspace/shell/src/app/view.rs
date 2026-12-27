use std::collections::VecDeque;
use std::mem;
use std::ops::Range;
use std::sync::Arc;

use egui::epaint::text::PlacedRow;
use egui::text::{CCursor, CharIndex, LayoutJob, LayoutSection};
use egui::{
    Align2, Color32, CursorIcon, Event, Galley, Id, Key, Mesh, Modifiers, Painter, PointerButton,
    Pos2, Rect, Response, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::controls::progress_bar::{Progress, ProgressBar, Work};
use muffin_ui::controls::scrollbar::ScrollView;
use muffin_ui::keys::{self, OwnKeys};
use muffin_ui::states::Element;
use muffin_ui::style::Appearance;
use muffin_ui::{focus_ring, probe, style, text};
use shell_core::session::Line;

use crate::document::{Document, LineId, LineSelection, Motion, Position};

// `docs/design/mocks/overview-light.svg` draws the caret of a terminal with this height.
const CARET_HEIGHT_POINTS: f32 = 16.0;

/// While the user drags the mouse above or below the view, the view moves in one second by its
/// distance from the mouse times this number.
const DRAG_SCROLL_RATE: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollTarget {
    Start,
    End,
    Caret,
    SelectionHead,
}

pub struct View {
    rows: RowCounts,
    last_viewport: Viewport,
    scroll_target: Option<ScrollTarget>,
    is_mouse_selecting: bool,
    needs_focus: bool,
}

impl View {
    pub fn new() -> Self {
        Self {
            rows: RowCounts::default(),
            last_viewport: Viewport::default(),
            scroll_target: None,
            is_mouse_selecting: false,
            needs_focus: true,
        }
    }

    pub const fn scroll_to(&mut self, target: ScrollTarget) {
        self.scroll_target = Some(target);
    }

    fn id() -> Id {
        Id::unique("terminal")
    }

    /// Applies the keys to the command line and to the selection. Returns `true` if the user
    /// pressed `Enter`.
    ///
    /// The scroll view gets the keys that this function does not take, for example `Page Up`.
    /// It also gets `Home` and `End` if the caret is already there.
    pub fn apply_keys(&mut self, ui: &Ui, document: &mut Document) -> bool {
        if !keys::has_focus(ui.ctx(), Self::id()) {
            return None;
        }
        let mut is_entered = false;
        // The scroll view applies the keys that stay in the list, for example `Page Up`.
        let mut events = ui.input_mut(|input| mem::take(&mut input.events));
        events.retain(|event| {
            let target = match event {
                Event::Text(text) => {
                    document.insert(text);
                    ScrollTarget::Caret
                }
                Event::Key {
                    key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    if *key == Key::Enter && *modifiers == Modifiers::NONE {
                        is_entered = true;
                        ScrollTarget::Caret
                    } else if self.try_extend_selection(ui, document, *key, *modifiers) {
                        ScrollTarget::SelectionHead
                    } else if self.try_edit(ui, document, *key, *modifiers) {
                        ScrollTarget::Caret
                    } else {
                        return true;
                    }
                }
                _ => return true,
            };
            self.scroll_to(target);
            false
        });
        ui.input_mut(|input| input.events = events);
        is_entered.then(|| document.take_input())
    }

    fn try_edit(&self, ui: &Ui, document: &mut Document, key: Key, modifiers: Modifiers) -> bool {
        if modifiers.alt {
            return false;
        }
        let deletion_motion = match key {
            Key::Backspace => motion_of_key(Key::ArrowLeft, modifiers),
            Key::Delete => motion_of_key(Key::ArrowRight, modifiers),
            _ => None,
        };
        if let Some(motion) = deletion_motion {
            document.delete_selected_input_or(motion);
            return true;
        }
        let old = document.caret();
        document.move_caret(step);
        !matches!(step, Step::Start | Step::End) || document.caret() != old
    }

    fn try_extend_selection(
        &mut self,
        ui: &Ui,
        document: &mut Document,
        key: Key,
        modifiers: Modifiers,
    ) -> bool {
        if !modifiers.shift || modifiers.alt {
            return false;
        }
        let row_delta = match key {
            Key::ArrowUp if !modifiers.ctrl => Some(-1),
            Key::ArrowDown if !modifiers.ctrl => Some(1),
            Key::PageUp if !modifiers.ctrl => Some(-self.page_row_count(ui)),
            Key::PageDown if !modifiers.ctrl => Some(self.page_row_count(ui)),
            _ => None,
        };
        if let Some(row_delta) = row_delta {
            self.rows.update(ui, document);
            let head = document.selection_head_or_caret();
            if let Some(head) = self
                .rows
                .position_moved_by_rows(ui, document, head, row_delta)
            {
                document.extend_selection_to(head);
            }
            return true;
        }
        match key {
            Key::Home if modifiers.ctrl => document.extend_selection_to(document.start()),
            Key::End if modifiers.ctrl => document.extend_selection_to(document.end()),
            _ => {
                let Some(motion) = motion_of_key(key, modifiers) else {
                    return false;
                };
                document.extend_selection(motion);
            }
        }
        true
    }

    fn page_row_count(&self, ui: &Ui) -> isize {
        let view_height = self.last_viewport.size.y;
        let spacing = Spacing::new(&style::appearance(ui.ctx()), view_height);
        (view_height / spacing.row_height).max(1.0) as isize
    }

    pub fn show(&mut self, ui: &mut Ui, document: &mut Document, work: Option<&Work>) -> Response {
        let ctx = ui.ctx().clone();
        let id = Self::id();
        let area = ui.available_rect_before_wrap();
        fill_sharp_rect(ui.painter(), area, style::color(&ctx, Role::SurfaceSunken));
        // egui gives a press to the last control at its place. The scrollbar comes after this
        // control, so a press on the scrollbar selects no text.
        let response = ui
            .interact(area, id, Sense::click_and_drag())
            .on_hover_cursor(CursorIcon::Text);
        let own_keys = OwnKeys {
            uses_enter: true,
            uses_tab: false,
        };
        keys::add_stop(ui, &response, own_keys);
        let is_pressed = ui.input(|input| input.pointer.any_pressed());
        if self.needs_focus || is_pressed && response.is_pointer_button_down_on() {
            self.needs_focus = false;
            response.request_focus();
        }

        let spacing = Spacing::new(&style::appearance(&ctx), area.height());
        if area.height() < spacing.content_height(1) + ui.spacing().item_spacing.y {
            // egui adds this space to the place to which it scrolls, and a low view has no
            // space for it.
            ui.spacing_mut().item_spacing.y = 0.0;
        }
        let output = ScrollView::vertical("output").part_of(id).show(ui, |ui| {
            let wrap_width = spacing.wrap_width(ui.available_width());
            self.rows.update_to_width(ui, document, wrap_width);
            let contents_size = vec2(
                ui.available_width(),
                spacing.content_height(self.rows.total()),
            );
            let (_, contents) = ui.allocate_space(contents_size);
            let layout = Layout {
                area,
                contents_min: contents.min,
                contents_size,
                spacing,
            };
            self.apply_mouse(ui, &layout, &response, document);
            self.paint(ui, &layout, document);
            if let Some(work) = work {
                show_progress(ui, &layout, work);
            }
            self.scroll(ui, &layout, document);
            layout
        });
        self.last_viewport = Viewport {
            offset: output.offset.y,
            ..output.inner.viewport()
        };
        if keys::has_focus(&ctx, id) {
            focus_ring::inside(ui.painter(), area, Element::NoFill);
        }
        probe::widget(&ctx, "output-area", area);
        if let Some(scrollbar) = output.vertical {
            probe::widget(&ctx, "scrollbar-thumb", scrollbar.thumb);
        }
        response
    }

    /// Returns the height of the contents.
    fn show_contents(
        &mut self,
        ui: &mut Ui,
        area: Rect,
        response: &Response,
        document: &mut Document,
        work: Option<&Work>,
    ) -> f32 {
        let appearance = style::appearance(ui.ctx());
        let padding = appearance.length(Length::Space12);
        let width = (ui.available_width() - 2.0 * padding).max(1.0);
        let row_height = row_height(&appearance);
        self.rows.update(ui, document, width);
        self.page_row_count = ((area.height() / row_height) as usize).max(1);
        let vertical_padding = vertical_padding(&appearance, area.height());
        let height = self.rows.count() as f32 * row_height + 2.0 * vertical_padding;
        let (_, contents) = ui.allocate_space(vec2(ui.available_width(), height));
        let layout = Layout {
            origin: contents.min + vec2(padding, vertical_padding),
            row_height,
            width,
        };

        self.follow_mouse(ui, &layout, response, document);
        let visible = ui.clip_rect().intersect(area);
        let caret = self.paint(ui, &layout, visible, document);
        if let Some(work) = work {
            let bar_height = appearance.length(Length::SizeProgress);
            let gap = appearance.length(Length::Space4);
            let bottom = contents.bottom() - vertical_padding;
            // In a low view, the bar is at the end of the contents and can cover the last row.
            let top = (bottom + gap).min(contents.bottom() - bar_height);
            let place = Rect::from_min_size(pos2(layout.origin.x, top), vec2(width, bar_height));
            let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(place));
            if let Some(shown) =
                work.show(&mut bar_ui, ProgressBar::new("Command", Progress::Unknown))
            {
                probe::widget(ui.ctx(), "progress", shown.response.rect);
            }
        }

        let removed_rows = mem::take(&mut self.rows.removed_row_count);
        // The row of the caret has this space above and below the caret.
        let row_margin = (row_height - caret.height()) / 2.0;
        let (caret, end) = if area.height() < row_height {
            // A view that is lower than a row can still have space for the full caret.
            (caret, caret)
        } else {
            let end = contents.with_min_y(contents.bottom() - vertical_padding);
            let margin = vec2(0.0, row_margin + vertical_padding);
            (caret.expand2(margin), end)
        };
        let hidden_height = if self.size.y < row_height {
            row_margin
        } else {
            0.0
        };
        let place = match self.target.take() {
            Some(Target::Start) => Some(contents.with_max_y(contents.top() + vertical_padding)),
            Some(Target::End) => Some(end),
            Some(Target::Caret) => Some(caret),
            Some(Target::SelectionHead) => {
                let row = self.rows.row_of(ui, document, document.selection_head());
                let top = layout.row_top(row);
                let place = contents.with_min_y(top).with_max_y(top + row_height);
                Some(place.expand2(vec2(0.0, vertical_padding)))
            }
            None if self.was_at_end(area.top() - contents.top(), hidden_height) => {
                let is_changed = (area.size(), height) != (self.size, self.content_height);
                is_changed.then_some(end)
            }
            None => {
                if removed_rows > 0 {
                    // When the oldest lines go, the lines below them move up. We move the
                    // contents down by the same height, so the user sees the same text.
                    ui.scroll_with_delta(vec2(0.0, removed_rows as f32 * row_height));
                }
                None
            }
        };
        if let Some(place) = place {
            ui.scroll_to_rect(place, None);
        }
        height
    }

    /// Tells if the view was at the end of the contents in the last frame, and the user did
    /// not move it up. `offset` is the place after the mouse wheel and the keys of this
    /// frame. A part of the contents with the height `hidden_height` can be below a view that
    /// is at the end.
    fn was_at_end(&self, offset: f32, hidden_height: f32) -> bool {
        let shown_end = self.offset + self.size.y + hidden_height;
        let was_at_end = shown_end >= self.content_height - 0.5;
        was_at_end && offset >= self.offset - 0.5
    }

    fn follow_mouse(
        &mut self,
        ui: &Ui,
        layout: &Layout,
        response: &Response,
        document: &mut Document,
    ) {
        let (press_modifiers, is_down, pointer) = ui.input(|input| {
            // The user can release a modifier key in the frame of the press, so we take the
            // modifier keys from the event.
            let press_modifiers = input.events.iter().find_map(|event| match event {
                Event::PointerButton {
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                    ..
                } => Some(*modifiers),
                _ => None,
            });
            (
                press_modifiers,
                input.pointer.primary_down(),
                input.pointer.interact_pos(),
            )
        });
        let press_modifiers = press_modifiers.filter(|_| response.is_pointer_button_down_on());
        self.is_mouse_selecting = is_down && (self.is_mouse_selecting || press_modifiers.is_some());
        let Some(pointer) = pointer else {
            return;
        };
        let position = || self.rows.position_at(ui, layout, document, pointer);
        if let Some(modifiers) = press {
            let position = position();
            document.press(position, modifiers.shift);
        } else if response.triple_clicked_by(PointerButton::Primary) {
            let position = position_at(pointer);
            document.select_line_at(position.line);
        } else if response.double_clicked_by(PointerButton::Primary) {
            let position = position_at(pointer);
            document.select_word_at(position);
        } else if self.is_selecting && area.is_positive() {
            // If the mouse is above or below the view, the selection ends at the edge that the
            // user sees.
            let y = pointer.y.clamp(area.top(), area.bottom());
            let position = position_at(pos2(pointer.x, y));
            document.drag(position);
        }
    }

    fn caret_rect(&self, ui: &Ui, layout: &Layout, document: &Document) -> Rect {
        let origin = layout.row_origin(self.rows.output_row_count());
        let in_line = self
            .rows
            .lay_out(ui, document.command_line())
            .pos_from_cursor(cursor(document.caret().column));
        let left_center = in_line.translate(origin.to_vec2()).left_center();
        let scale = style::appearance(ui.ctx()).scale();
        let width = ui.visuals().text_cursor.stroke.width;
        let size = vec2(width, scale.round(CARET_HEIGHT_POINTS));
        scale.round_rect(Align2::LEFT_CENTER.anchor_size(left_center, size))
    }

    fn paint(&self, ui: &Ui, layout: &Layout, document: &Document) {
        let ctx = ui.ctx();
        let painter = ui.painter();
        let visible = ui.clip_rect().intersect(layout.area);
        let scale = style::appearance(ctx).scale();
        let selected_range = document.selected_range();
        for PlacedLine { id, line, rows } in self.rows.lines(document) {
            let origin = layout.row_origin(rows.start);
            let is_visible =
                origin.y < visible.bottom() && layout.row_origin(rows.end).y > visible.top();
            if !is_visible && id != LineId::Command {
                continue;
            }
            let galley = self.rows.lay_out(ui, line);
            if let Some(range) = &selected_range
                && let Some(selection) = LineSelection::of_line(id, line, range)
            {
                for rect in selected_rects(&galley, &selection, layout.spacing.row_height) {
                    let rect = scale.round_rect(rect.translate(origin.to_vec2()));
                    fill_sharp_rect(painter, rect, ui.visuals().selection.bg_fill);
                }
            }
            if id == LineId::Command {
                let caret = self.caret_rect(ui, layout, document);
                // While a different control has the focus, typed text does not go to the
                // command line, and a caret would tell the user that it does.
                if keys::has_focus(ctx, Self::id()) {
                    fill_sharp_rect(painter, caret, ui.visuals().text_cursor.stroke.color);
                }
                probe::widget(ctx, "caret", caret);
                let prompt_end = galley
                    .pos_from_cursor(cursor(line.prompt_char_count()))
                    .left_bottom();
                let prompt = Rect::from_min_max(origin, origin + prompt_end.to_vec2());
                probe::widget(ctx, "prompt", prompt);
            }
            painter.galley(origin, galley, style::color(ctx, Role::Text));
        }
    }

    fn scroll(&mut self, ui: &Ui, layout: &Layout, document: &Document) {
        let Spacing {
            row_height,
            padding,
        } = layout.spacing;
        let vertical_padding = vec2(0.0, padding.y);
        let viewport = layout.viewport();
        let caret = self.caret_rect(ui, layout, document);
        let caret_margin = layout.spacing.caret_margin(caret.height());
        let (caret_target, end_target) = if viewport.is_lower_than_row(row_height) {
            // A view that is lower than a row can still have space for the full caret.
            (caret, caret)
        } else {
            (
                caret.expand2(vec2(0.0, caret_margin + padding.y)),
                layout.padding_below_text(),
            )
        };
        let removed_height = self.rows.take_removed_row_count() as f32 * row_height;
        let drag_delta = self.drag_scroll_delta(ui, layout);
        if drag_delta.is_some() {
            ui.ctx().request_repaint();
        }
        let target = match self.scroll_target.take() {
            Some(ScrollTarget::Start) => Some(layout.padding_above_text()),
            Some(ScrollTarget::End) => Some(end_target),
            Some(ScrollTarget::Caret) => Some(caret_target),
            Some(ScrollTarget::SelectionHead) => self
                .rows
                .row_of(ui, document, document.selection_head_or_caret())
                .map(|row| layout.row_rect(row).expand2(vertical_padding)),
            None if drag_delta.is_none()
                && self.last_viewport.is_at_end(layout.spacing, caret.height())
                && !viewport.is_scrolled_toward_start_since(&self.last_viewport) =>
            {
                viewport
                    .is_view_or_contents_resized_since(&self.last_viewport)
                    .then_some(end_target)
            }
            None => {
                // When the oldest lines go, the lines below them move up. We move the
                // contents down by the same height, so the user sees the same text.
                let delta = drag_delta.unwrap_or(0.0) + removed_height;
                ui.scroll_with_delta(vec2(0.0, delta));
                None
            }
        };
        if let Some(target) = target {
            ui.scroll_to_rect(target, None);
        }
    }

    fn drag_scroll_delta(&self, ui: &Ui, layout: &Layout) -> Option<f32> {
        // egui runs a second pass for a frame when the contents move. The first pass already
        // moved them for the time of the frame.
        if !self.is_mouse_selecting || ui.ctx().current_pass_index() > 0 {
            return None;
        }
        let pointer = ui.input(|input| input.pointer.interact_pos())?;
        let area = layout.area;
        let viewport = layout.viewport();
        let distance_toward_start = if pointer.y < area.top() && viewport.has_contents_above() {
            area.top() - pointer.y
        } else if pointer.y > area.bottom() && viewport.has_contents_below() {
            area.bottom() - pointer.y
        } else {
            return None;
        };
        let seconds = ui
            .input(|input| input.stable_dt)
            .min(MAX_DRAG_SCROLL_STEP_SECONDS);
        Some(distance_toward_start * seconds * DRAG_SCROLL_RATE_PER_SECOND)
    }
}

fn motion_of_key(key: Key, modifiers: Modifiers) -> Option<Motion> {
    match key {
        Key::ArrowLeft if modifiers.ctrl => Some(Motion::PreviousWord),
        Key::ArrowLeft => Some(Motion::PreviousCharacter),
        Key::ArrowRight if modifiers.ctrl => Some(Motion::NextWord),
        Key::ArrowRight => Some(Motion::NextCharacter),
        Key::Home if !modifiers.ctrl => Some(Motion::LineStart),
        Key::End if !modifiers.ctrl => Some(Motion::LineEnd),
        _ => None,
    }
}

fn show_progress(ui: &mut Ui, layout: &Layout, work: &Work) {
    let appearance = style::appearance(ui.ctx());
    let bar_height = appearance.length(Length::SizeProgress);
    let gap = appearance.length(Length::Space4);
    let bar = layout.bar_below_text(gap, bar_height);
    let mut bar_ui = ui.new_child(UiBuilder::new().max_rect(bar));
    let progress_bar = ProgressBar::new("Command", Progress::Unknown);
    if let Some(shown) = work.show(&mut bar_ui, progress_bar) {
        probe::widget(ui.ctx(), "progress", shown.response.rect);
    }
}

#[derive(Default)]
struct Viewport {
    size: Vec2,
    content_height: f32,
    offset: f32,
}

impl Viewport {
    fn hidden_height_below(&self) -> f32 {
        self.content_height - (self.offset + self.size.y)
    }

    fn has_contents_above(&self) -> bool {
        self.offset > MAX_ROUNDING_ERROR_POINTS
    }

    fn has_contents_below(&self) -> bool {
        self.hidden_height_below() > MAX_ROUNDING_ERROR_POINTS
    }

    fn is_lower_than_row(&self, row_height: f32) -> bool {
        self.size.y < row_height
    }

    fn is_at_end(&self, spacing: Spacing, caret_height: f32) -> bool {
        // A view that is lower than a row shows the caret at its end, and the margin below the
        // caret stays hidden.
        let hidden_height_at_end = if self.is_lower_than_row(spacing.row_height) {
            spacing.caret_margin(caret_height)
        } else {
            0.0
        };
        self.hidden_height_below() <= hidden_height_at_end + MAX_ROUNDING_ERROR_POINTS
    }

    fn is_scrolled_toward_start_since(&self, last: &Self) -> bool {
        self.offset < last.offset - MAX_ROUNDING_ERROR_POINTS
    }

    fn is_view_or_contents_resized_since(&self, last: &Self) -> bool {
        self.size != last.size || self.content_height != last.content_height
    }
}

#[derive(Clone, Copy)]
struct Spacing {
    row_height: f32,
    padding: Vec2,
}

impl Spacing {
    fn new(appearance: &Appearance, view_height: f32) -> Self {
        let scale = appearance.scale();
        let row_height = appearance.line_height(TextStyle::Code);
        let padding = appearance.length(Length::Space12);
        // With the full padding, a low view at the end of the contents does not show the full
        // last row.
        let free_height = (view_height - row_height).max(0.0);
        let max_vertical_padding = (free_height / 2.0 * scale.factor()).floor() / scale.factor();
        Self {
            row_height,
            padding: vec2(padding, padding.min(max_vertical_padding)),
        }
    }

    fn caret_margin(self, caret_height: f32) -> f32 {
        (self.row_height - caret_height) / 2.0
    }

    fn content_height(self, row_count: usize) -> f32 {
        row_count as f32 * self.row_height + 2.0 * self.padding.y
    }

    fn wrap_width(self, content_width: f32) -> f32 {
        (content_width - 2.0 * self.padding.x).max(1.0)
    }
}

struct Layout {
    area: Rect,
    contents_min: Pos2,
    contents_size: Vec2,
    spacing: Spacing,
}

impl Layout {
    fn viewport(&self) -> Viewport {
        Viewport {
            size: self.area.size(),
            content_height: self.contents_size.y,
            offset: self.area.top() - self.contents_min.y,
        }
    }

    fn contents(&self) -> Rect {
        Rect::from_min_size(self.contents_min, self.contents_size)
    }

    fn row_origin(&self, row: usize) -> Pos2 {
        let text_origin = self.contents_min + self.spacing.padding;
        text_origin + vec2(0.0, row as f32 * self.spacing.row_height)
    }

    fn row_rect(&self, row: usize) -> Rect {
        let top = self.row_origin(row).y;
        self.contents()
            .with_min_y(top)
            .with_max_y(top + self.spacing.row_height)
    }

    fn text_bottom(&self) -> f32 {
        self.contents().bottom() - self.spacing.padding.y
    }

    fn padding_above_text(&self) -> Rect {
        self.contents().with_max_y(self.row_origin(0).y)
    }

    fn padding_below_text(&self) -> Rect {
        self.contents().with_min_y(self.text_bottom())
    }

    fn bar_below_text(&self, gap: f32, height: f32) -> Rect {
        // A low view has too little space below the text, so the bar covers a part of the last
        // row there.
        let top = (self.text_bottom() + gap).min(self.contents().bottom() - height);
        let width = self.spacing.wrap_width(self.contents_size.x);
        Rect::from_min_size(pos2(self.row_origin(0).x, top), vec2(width, height))
    }
}

struct PlacedLine<'a> {
    id: LineId,
    line: &'a Line,
    rows: Range<usize>,
}

#[derive(Default)]
struct RowCounts {
    first_output_number: u64,
    output_row_counts: VecDeque<usize>,
    command_line_row_count: usize,
    removed_row_count: usize,
    wrap_width: f32,
    appearance: Option<Arc<Appearance>>,
}

impl RowCounts {
    fn update(&mut self, ui: &Ui, document: &Document) {
        self.update_to_width(ui, document, self.wrap_width);
    }

    fn update_to_width(&mut self, ui: &Ui, document: &Document, wrap_width: f32) {
        let first_output_number = document.first_output_number();
        let removed_line_count = usize::try_from(first_output_number - self.first_output_number)
            .unwrap_or(usize::MAX)
            .min(self.output_row_counts.len());
        self.removed_row_count += self
            .output_row_counts
            .drain(..removed_line_count)
            .sum::<usize>();
        self.first_output_number = first_output_number;
        let appearance = style::appearance(ui.ctx());
        let is_same_appearance = self
            .appearance
            .as_ref()
            .is_some_and(|old| Arc::ptr_eq(old, &appearance));
        if !is_same_appearance || self.wrap_width != wrap_width {
            self.output_row_counts.clear();
            self.wrap_width = wrap_width;
            self.appearance = Some(appearance);
        }
        let row_count = |line| lay_out(ui, line, wrap_width).rows.len();
        let new_lines = document.output().range(self.output_row_counts.len()..);
        self.output_row_counts.extend(new_lines.map(row_count));
        self.command_line_row_count = row_count(document.command_line());
    }

    fn take_removed_row_count(&mut self) -> usize {
        mem::take(&mut self.removed_row_count)
    }

    fn output_row_count(&self) -> usize {
        self.output_row_counts.iter().sum()
    }

    fn total(&self) -> usize {
        self.output_row_count() + self.command_line_row_count
    }

    fn lay_out(&self, ui: &Ui, line: &Line) -> Arc<Galley> {
        lay_out(ui, line, self.wrap_width)
    }

    fn lines<'a>(&'a self, document: &'a Document) -> impl Iterator<Item = PlacedLine<'a>> {
        let row_counts = self
            .output_row_counts
            .iter()
            .chain([&self.command_line_row_count]);
        let mut first_row = 0;
        document
            .lines()
            .zip(row_counts)
            .map(move |((id, line), row_count)| {
                let rows = first_row..first_row + row_count;
                first_row = rows.end;
                PlacedLine { id, line, rows }
            })
    }

    fn row_of(&self, ui: &Ui, document: &Document, position: Position) -> Option<usize> {
        let placed = self
            .lines(document)
            .find(|placed| placed.id == position.line)?;
        let galley = self.lay_out(ui, placed.line);
        Some(placed.rows.start + galley.layout_from_cursor(cursor(position.column)).row)
    }

    fn position_moved_by_rows(
        &self,
        ui: &Ui,
        document: &Document,
        from: Position,
        row_delta: isize,
    ) -> Option<Position> {
        let from_row = self.row_of(ui, document, from)?;
        let Some(row) = from_row.checked_add_signed(row_delta) else {
            return Some(document.start());
        };
        let from_line = self.lay_out(ui, document.line(from.line)?);
        let x = from_line.pos_from_cursor(cursor(from.column)).left();
        let Some(placed) = self
            .lines(document)
            .find(|placed| placed.rows.contains(&row))
        else {
            return Some(document.end());
        };
        let galley = self.lay_out(ui, placed.line);
        Some(Position {
            line: placed.id,
            column: column_at_x(&galley, row - placed.rows.start, x)?,
        })
    }

    fn position_at(
        &self,
        ui: &Ui,
        layout: &Layout,
        document: &Document,
        pointer: Pos2,
    ) -> Position {
        if pointer.y < layout.row_origin(0).y {
            return document.start();
        }
        let Some(placed) = self
            .lines(document)
            .find(|placed| pointer.y < layout.row_origin(placed.rows.end).y)
        else {
            return document.end();
        };
        let galley = self.lay_out(ui, placed.line);
        let in_line = pointer - layout.row_origin(placed.rows.start);
        Position {
            line: placed.id,
            column: galley.cursor_from_pos(in_line).index.0,
        }
    }
}

fn lay_out(ui: &Ui, line: &Line, wrap_width: f32) -> Arc<Galley> {
    let ctx = ui.ctx();
    let mut job = LayoutJob::default();
    if let Some(prompt) = &line.prompt {
        // JetBrains Mono draws `/>` as one ligature, and we want the slash of the path and the
        // `>` of the prompt as two characters. The font joins no characters across two
        // sections, but `LayoutJob::append` merges two texts with the same format into one
        // section, so we add the sections ourselves.
        let format = text::strong(ctx, TextStyle::Code, Role::Text);
        for part in prompt.directory_and_sign() {
            let begin = job.text.len();
            job.text.push_str(part);
            job.sections.push(LayoutSection {
                leading_space: 0.0,
                byte_range: begin.into()..job.text.len().into(),
                format: format.clone(),
            });
        }
    }
    let format = text::format(ctx, TextStyle::Code, Role::Text);
    job.append(&line.text, 0.0, format);
    // A file name can contain a line break. With a second line, one name looks like two files.
    job.break_on_newline = false;
    job.keep_trailing_whitespace = true;
    job.wrap.max_width = wrap_width;
    job.wrap.break_anywhere = true;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

fn fill_sharp_rect(painter: &Painter, rect: Rect, color: Color32) {
    // `Painter::rect_filled` needs a corner radius, and the design lint accepts only the radius of
    // the theme there.
    let mut mesh = Mesh::default();
    mesh.add_colored_rect(rect, color);
    painter.add(mesh);
}

fn cursor(column: usize) -> CCursor {
    CCursor {
        index: CharIndex(column),
        prefer_next_row: true,
    }
}

fn rows_with_columns(galley: &Galley) -> impl Iterator<Item = (&PlacedRow, Range<usize>)> {
    let mut first_column = 0;
    galley.rows.iter().map(move |row| {
        let columns = first_column..first_column + row.char_count_excluding_newline().0;
        first_column = columns.end;
        (row, columns)
    })
}

fn column_at_x(galley: &Galley, row_index: usize, x: f32) -> Option<usize> {
    let (row, columns) = rows_with_columns(galley).nth(row_index)?;
    let column = columns.start + row.char_at(x - row.pos.x).0;
    let is_wrapped = row_index + 1 < galley.rows.len();
    Some(if is_wrapped {
        // The column after the last character of this row is also the first column of the next
        // row, and egui shows the cursor there.
        column.min(columns.end.saturating_sub(1))
    } else {
        column
    })
}

fn selected_rects(
    galley: &Galley,
    selection: &LineSelection,
    row_height: f32,
) -> impl Iterator<Item = Rect> {
    let row_count = galley.rows.len();
    rows_with_columns(galley)
        .enumerate()
        .filter_map(move |(index, (row, columns))| {
            let x_of = |column: usize| {
                let column_in_row = column.clamp(columns.start, columns.end) - columns.start;
                row.pos.x + row.x_offset(CharIndex(column_in_row))
            };
            let is_last_row = index + 1 == row_count;
            let line_break_width = if selection.includes_line_break && is_last_row {
                row_height / 2.0
            } else {
                0.0
            };
            let top = index as f32 * row_height;
            let rect = Rect::from_min_max(
                pos2(x_of(selection.columns.start), top),
                pos2(
                    x_of(selection.columns.end) + line_break_width,
                    top + row_height,
                ),
            );
            rect.is_positive().then_some(rect)
        })
}
