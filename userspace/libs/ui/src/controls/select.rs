//! The select of `docs/design/components/select.md`.

use std::mem;

use egui::{
    Context, Event, Id, Key, PointerButton, Pos2, Rect, Response, StrokeKind, Ui, UiBuilder, Vec2,
    WidgetInfo, vec2,
};
use muffin_theme::{Length, Role};

use super::label::Label;
use super::menu::list::{Item, ItemKind, Line, List, ListState, paint_surface};
use super::pass_state;
use super::placement::{allocate_on_full_pixels, left_center_rect};
use super::scrollbar::{self, Axis, Scrollbar};
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::icons::{self, Icon};
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::scale::GlobalScale;
use crate::states::{Control, Element, Interaction, State};
use crate::style::{self, Appearance};
use crate::tooltip::Tooltip;
use crate::writing::TextKind;
use crate::{dashed, focus_ring, keys, probe};

const MAX_VISIBLE_ROWS: usize = 10;

#[derive(Debug, Clone, Copy)]
pub struct SelectOption<'a, T> {
    value: T,
    label: &'a str,
    disabled_reason: Option<&'a str>,
}

impl<'a, T> SelectOption<'a, T> {
    /// A label that is too long for the select or for the list ends with `…`
    /// there.
    pub const fn new(value: T, label: &'a str) -> Self {
        Self {
            value,
            label,
            disabled_reason: None,
        }
    }

    /// `reason` is a full sentence. The tooltip of the option shows it.
    #[must_use]
    pub fn disabled(mut self, reason: &'a str) -> Self {
        self.disabled_reason = Some(reason);
        self
    }

    const fn is_enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }

    fn has_same_initial_as(&self, typed: &str) -> bool {
        let initial = |text: &str| text.chars().next().filter(|c| c.is_alphanumeric());
        match (initial(typed), initial(self.label)) {
            (Some(typed), Some(label)) => typed.to_lowercase().eq(label.to_lowercase()),
            _ => false,
        }
    }

    fn line(&self, is_selected: bool) -> Line<'a> {
        Line::Item(Item {
            probe_name: None,
            label: self.label,
            disabled_reason: self.disabled_reason,
            kind: ItemKind::Selectable {
                is_on: Some(is_selected),
                shortcut: None,
            },
        })
    }

    fn record_label(&self, ctx: &Context) {
        audit::record(ctx, || Record::Label {
            kind: TextKind::RadioButton,
            text: self.label.to_owned(),
        });
    }

    fn record_in_open_list(&self, ctx: &Context) {
        self.record_label(ctx);
        if let Some(reason) = self.disabled_reason {
            audit::record(ctx, || {
                Record::Control(ControlRecord {
                    name: ControlName::VisibleLabel(self.label.to_owned()),
                    availability: Availability::Disabled {
                        reason: Some(reason.to_owned()),
                    },
                    shortcut: None,
                    tooltip: Some(reason.to_owned()),
                })
            });
        }
    }
}

/// A control for one of 5 options or more. For fewer options, use a
/// [`RadioGroup`](super::radio_button::RadioGroup).
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the select to the window"]
pub struct Select<'a, T> {
    label: &'a str,
    options: &'a [SelectOption<'a, T>],
    width: Option<f32>,
    disabled_reason: Option<&'a str>,
}

impl<'a, T: PartialEq + Clone> Select<'a, T> {
    /// The program shows `label` itself, next to the select. Each option has a
    /// different value. A select without options is disabled.
    pub const fn new(label: &'a str, options: &'a [SelectOption<'a, T>]) -> Self {
        Self {
            label,
            options,
            width: None,
            disabled_reason: None,
        }
    }

    /// Without this call, the select fills the available width.
    pub const fn width(mut self, points: f32) -> Self {
        self.width = Some(points);
        self
    }

    /// `Some` disables the select and shows the reason in a tooltip. In a form,
    /// also show the reason as a text next to the select, because `Tab` does not
    /// stop at a disabled control.
    pub const fn disabled_reason(mut self, reason: Option<&'a str>) -> Self {
        self.disabled_reason = reason;
        self
    }

    /// If no option has the value `selected`, the select changes it to the first
    /// enabled option, or to the first option if all options are disabled.
    /// `Response::changed` is then true, as after a change by the user.
    pub fn show(self, ui: &mut Ui, selected: &mut T) -> Response {
        let appearance = style::appearance(ui.ctx());
        let width = self.width.unwrap_or_else(|| ui.available_width());
        let width = appearance.scale().round(width).max(min_width(ui));
        let (id, place) =
            allocate_on_full_pixels(ui, vec2(width, appearance.length(Length::SizeRow)));
        let mut selected_index = self.index_of(selected).or_else(|| self.default_index());
        let mut control = Control::new(id, place)
            .enabled(self.disabled_reason.is_none() && selected_index.is_some())
            .act_on_press(ui);

        if control.is_activated {
            // When the list closes, the overlay host gives the focus back to the
            // control that had it when the list opened.
            control.response.request_focus();
        } else if control.has_focus {
            selected_index =
                selected_index.map(|index| self.apply_keys_to_closed_select(ui, index));
        }
        let list_outcome = selected_index.map_or(ListOutcome::Closed, |index| {
            self.show_list(ui, &control, index)
        });
        let is_list_open = match list_outcome {
            ListOutcome::Closed => false,
            ListOutcome::StaysOpen => true,
            ListOutcome::Selected { option_index } => {
                selected_index = Some(option_index);
                false
            }
        };
        let selected_option = selected_index.and_then(|index| self.options.get(index));
        if let Some(option) = selected_option
            && option.value != *selected
        {
            *selected = option.value.clone();
            control.response.mark_changed();
        }

        if ui.is_rect_visible(place) {
            paint(
                ui,
                &control,
                selected_option.map_or("", |option| option.label),
                is_list_open,
            );
        }
        if let Some(reason) = self.disabled_reason {
            Tooltip::new(reason).show(ui, &control.response);
        }
        let is_enabled = control.state != State::Disabled;
        self.record_control(ui.ctx(), is_enabled);
        if is_list_open {
            self.record_open_list(ui.ctx());
        } else if let Some(option) = selected_option {
            option.record_label(ui.ctx());
        }
        control
            .response
            .widget_info(|| WidgetInfo::labeled(egui::Role::ComboBox, is_enabled, self.label));
        control.response
    }

    fn index_of(&self, value: &T) -> Option<usize> {
        let mut options = self.options.iter();
        options.position(|option| option.value == *value)
    }

    fn default_index(&self) -> Option<usize> {
        let first_enabled = self.options.iter().position(SelectOption::is_enabled);
        first_enabled.or_else(|| (!self.options.is_empty()).then_some(0))
    }

    fn apply_keys_to_closed_select(&self, ui: &Ui, mut selected_index: usize) -> usize {
        let options = self.options;
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let target = match event {
                    Event::Text(typed) => {
                        let is_target = |option: &SelectOption<'a, T>| {
                            option.is_enabled() && option.has_same_initial_as(typed)
                        };
                        let Some(target) = options.iter().position(is_target) else {
                            return true;
                        };
                        Some(target)
                    }
                    event => match keys::pressed_key_without_modifiers(event) {
                        Some(Key::ArrowDown | Key::ArrowRight) => (selected_index + 1
                            ..options.len())
                            .find(|&next| options[next].is_enabled()),
                        Some(Key::ArrowUp | Key::ArrowLeft) => {
                            (0..selected_index).rfind(|&previous| options[previous].is_enabled())
                        }
                        _ => return true,
                    },
                };
                selected_index = target.unwrap_or(selected_index);
                false
            });
        });
        selected_index
    }

    fn show_list(&self, ui: &Ui, control: &Interaction, selected_index: usize) -> ListOutcome {
        let ctx = ui.ctx();
        let select_rect = control.response.rect;
        let id = control.response.id.with("list");
        let open_since_last_pass = pass_state::take_from_last_pass::<OpenList>(ctx, id)
            .filter(|_| control.state != State::Disabled);
        let mut open = match open_since_last_pass {
            Some(open) => open,
            None if control.is_activated => OpenList::new(ui, select_rect, selected_index),
            None => return ListOutcome::Closed,
        };

        let appearance = style::appearance(ctx);
        let row_count = self.options.len();
        let scrollbar_width = Rows::preferred_scrollbar_width(row_count, &appearance);
        let lines = self.lines(selected_index);
        let list = List::new(ctx, &lines, select_rect.width() - scrollbar_width);
        let overlay = Overlay {
            id,
            name: "select-list",
            kind: OverlayKind::Menu,
            place: OverlayPlace::Below {
                control: select_rect,
                gap: 0.0,
            },
            size: vec2(
                list.size().x + scrollbar_width,
                Rows::preferred_surface_height(row_count, &appearance),
            ),
        };
        // Until the popup of the list is open, the window gets the keys that the
        // user presses for the list.
        let early_keys = take_key_events(ui);
        let shown = OverlayHost::show(ui, overlay, |ui| {
            ui.input_mut(|input| {
                input.events.splice(..0, early_keys);
            });
            self.show_rows(ui, id, &list, &mut open)
        });
        match shown {
            None => ListOutcome::Closed,
            Some(Some(option_index)) => {
                // We close the list in this frame, so the select gets a key that the
                // user presses immediately after the selection.
                OverlayHost::close(ctx, id);
                ListOutcome::Selected { option_index }
            }
            Some(None) => {
                pass_state::keep(ctx, id, open);
                ListOutcome::StaysOpen
            }
        }
    }

    fn lines(&self, selected_index: usize) -> Vec<Line<'a>> {
        let options = self.options.iter().enumerate();
        options
            .map(|(index, option)| option.line(index == selected_index))
            .collect()
    }

    fn show_rows(&self, ui: &mut Ui, id: Id, list: &List, open: &mut OpenList) -> Option<usize> {
        let ctx = &ui.ctx().clone();
        let appearance = style::appearance(ctx);
        let rows = Rows::new(ui.max_rect(), self.options.len(), &appearance);
        paint_surface(ui.painter(), rows.surface);

        let is_first_frame = open.offset.is_none();
        open.keep_current_row_in(&rows);
        let position = self.apply_keys_to_open_list(ui, &rows, open.position_in(&rows));
        if open.list.current_index() != Some(position.current_row) {
            open.list.move_to_by_key(position.current_row);
        }
        scrollbar::set_wheel_step(ctx);
        let mut offset = rows.offset_after_wheel(ui, position.offset);
        // `List` makes the row below the cursor current only when the cursor
        // moves. The wheel moves the rows below a cursor at rest, so we do it here.
        if offset != position.offset
            && let Some(cursor) = ui.input(|input| input.pointer.latest_pos())
            && let Some(row) = rows.row_at(cursor, offset)
        {
            open.list.move_to_without_key(row);
        }
        rows.show_scrollbar(ui, id.with("scrollbar"), &mut offset);
        open.offset = Some(offset);

        if !is_first_frame && rows.is_clipped_padding_pressed(ui) {
            // The list does not get a press outside its clip rectangle. A new state
            // records the press, so the user can drag from the padding to a row.
            open.list = ListState::new(ui, Rect::NOTHING, open.list.current_index());
        }
        let list_ui = rows.list_ui(ui);
        let list_origin = rows.list_origin(offset);
        let selected_index = list.show(&list_ui, id, list_origin, &mut open.list);
        rows.probe_visible_rows(ctx, list, list_origin);
        selected_index
    }

    fn apply_keys_to_open_list(
        &self,
        ui: &Ui,
        rows: &Rows,
        mut position: ListPosition,
    ) -> ListPosition {
        ui.input_mut(|input| {
            input.events.retain(|event| {
                let ListPosition {
                    current_row,
                    offset,
                } = position;
                position = match event {
                    // The target can be a disabled option, so that the user can read
                    // its reason.
                    Event::Text(typed) => {
                        let mut options = self.options.iter();
                        let Some(target) =
                            options.position(|option| option.has_same_initial_as(typed))
                        else {
                            return true;
                        };
                        rows.nearest_position_that_shows(target, offset)
                    }
                    event => match keys::pressed_key_without_modifiers(event) {
                        Some(Key::ArrowDown | Key::ArrowRight) => {
                            rows.nearest_position_that_shows(current_row + 1, offset)
                        }
                        Some(Key::ArrowUp | Key::ArrowLeft) => {
                            rows.nearest_position_that_shows(current_row.saturating_sub(1), offset)
                        }
                        Some(Key::Home) => rows.nearest_position_that_shows(0, offset),
                        Some(Key::End) => rows.nearest_position_that_shows(rows.last_row(), offset),
                        Some(Key::PageDown) => rows.position_one_page_down(position),
                        Some(Key::PageUp) => rows.position_one_page_up(position),
                        Some(Key::Enter | Key::Space) => {
                            // `List` selects the current row when the key goes up. The user
                            // must see the row that the key selects, so we scroll to it now.
                            position = rows.nearest_position_that_shows(current_row, offset);
                            return true;
                        }
                        _ => return true,
                    },
                };
                false
            });
        });
        position
    }

    fn record_control(&self, ctx: &Context, is_enabled: bool) {
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(self.label.to_owned()),
                availability: if is_enabled {
                    Availability::Enabled
                } else {
                    Availability::Disabled {
                        reason: self.disabled_reason.map(str::to_owned),
                    }
                },
                shortcut: None,
                // The tooltip has only the reason, which is in `availability`.
                tooltip: None,
            })
        });
    }

    fn record_open_list(&self, ctx: &Context) {
        for option in self.options {
            option.record_in_open_list(ctx);
        }
    }
}

pub fn min_width(ui: &Ui) -> f32 {
    width_of_paddings_and_arrow(&style::appearance(ui.ctx()))
}

fn width_of_paddings_and_arrow(appearance: &Appearance) -> f32 {
    3.0 * appearance.length(Length::Space8) + appearance.length(Length::SizeIcon)
}

fn paint(ui: &Ui, control: &Interaction, selected_label: &str, is_list_open: bool) {
    let ctx = ui.ctx();
    let painter = ui.painter();
    let appearance = style::appearance(ctx);
    let place = control.response.rect;
    let padding = appearance.length(Length::Space8);
    let state = match control.state {
        State::Default | State::Hover if is_list_open => State::Pressed,
        state => state,
    };
    match Element::Fill.fill(ctx, state) {
        Some(fill) => {
            painter.rect(
                place,
                appearance.corner_radius(),
                fill,
                (
                    appearance.length(Length::LineWidth),
                    style::color(ctx, Role::BorderStrong),
                ),
                StrokeKind::Inside,
            );
        }
        None => dashed::outline(painter, place),
    }
    let label = Label::lay_out(
        ctx,
        selected_label,
        place.width() - width_of_paddings_and_arrow(&appearance),
    );
    let label_place = place.with_min_x(place.left() + padding);
    label.paint(painter, label_place, Element::Fill.text_role(state));
    let arrow_side = appearance.length(Length::SizeIcon);
    let arrow_place = place.with_min_x(place.right() - padding - arrow_side);
    icons::paint(
        painter,
        left_center_rect(painter, arrow_place, Vec2::splat(arrow_side)),
        Icon::ChevronDown,
        style::color(ctx, Element::Fill.text_role(state)),
    );
    // While the list is open, its current row shows the focus.
    if control.has_focus && !is_list_open {
        focus_ring::outside(painter, place);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ListOutcome {
    Closed,
    StaysOpen,
    Selected { option_index: usize },
}

#[derive(Debug, Clone)]
struct OpenList {
    list: ListState,
    // This is `None` until the overlay host gives the list its place, because the
    // first offset depends on the height of that place.
    offset: Option<f32>,
}

impl OpenList {
    fn new(ui: &Ui, select_rect: Rect, selected_index: usize) -> Self {
        let mut list = ListState::new(ui, select_rect, Some(selected_index));
        let is_opened_by_mouse =
            ui.input(|input| input.pointer.button_pressed(PointerButton::Primary));
        if !is_opened_by_mouse {
            // The tooltip of a disabled row shows immediately after a key.
            list.move_to_by_key(selected_index);
        }
        Self { list, offset: None }
    }

    fn clamped_current_row(&self, rows: &Rows) -> usize {
        self.list.current_index().unwrap_or(0).min(rows.last_row())
    }

    fn keep_current_row_in(&mut self, rows: &Rows) {
        // The program can remove options while the list is open.
        self.list
            .move_to_without_key(self.clamped_current_row(rows));
    }

    fn position_in(&self, rows: &Rows) -> ListPosition {
        let current_row = self.clamped_current_row(rows);
        ListPosition {
            current_row,
            offset: self.offset.map_or_else(
                || rows.offset_that_centers(current_row),
                |offset| rows.clamp_offset(offset),
            ),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct ListPosition {
    current_row: usize,
    offset: f32,
}

struct Rows {
    surface: Rect,
    view: Rect,
    track: Option<Rect>,
    row_height: f32,
    row_count: usize,
    scale: GlobalScale,
}

impl Rows {
    fn preferred_scrollbar_width(row_count: usize, appearance: &Appearance) -> f32 {
        if row_count > MAX_VISIBLE_ROWS {
            appearance.length(Length::SizeScrollbar)
        } else {
            0.0
        }
    }

    fn preferred_surface_height(row_count: usize, appearance: &Appearance) -> f32 {
        row_count.min(MAX_VISIBLE_ROWS) as f32 * appearance.length(Length::SizeRow)
            + 2.0 * appearance.length(List::VERTICAL_PADDING)
    }

    fn new(surface: Rect, row_count: usize, appearance: &Appearance) -> Self {
        let outline = appearance.length(Length::LineWidth);
        let padding = appearance.length(List::VERTICAL_PADDING);
        let mut rows = Self {
            surface,
            view: surface.shrink2(vec2(outline, padding)),
            track: None,
            row_height: appearance.length(Length::SizeRow),
            row_count,
            scale: appearance.scale(),
        };
        // A low screen makes the list lower than its rows need, so the number of the
        // rows does not tell if all of them fit.
        if !rows.scale.fits(rows.content_height(), rows.view.height()) {
            let left = rows.view.right() - appearance.length(Length::SizeScrollbar);
            rows.track = Some(rows.view.with_min_x(left));
            rows.view.max.x = left;
        }
        rows
    }

    const fn last_row(&self) -> usize {
        self.row_count.saturating_sub(1)
    }

    fn content_height(&self) -> f32 {
        self.row_count as f32 * self.row_height
    }

    fn rows_per_page(&self) -> usize {
        (((self.view.height() + self.scale.half_pixel()) / self.row_height) as usize).max(1)
    }

    fn clamp_offset(&self, offset: f32) -> f32 {
        let max_offset = (self.content_height() - self.view.height()).max(0.0);
        offset.clamp(0.0, max_offset)
    }

    fn offset_that_centers(&self, row: usize) -> f32 {
        let first_visible_row = row.saturating_sub(self.rows_per_page() / 2);
        self.clamp_offset(first_visible_row as f32 * self.row_height)
    }

    fn nearest_offset_that_shows(&self, row: usize, offset: f32) -> f32 {
        let top = row as f32 * self.row_height;
        let bottom = top + self.row_height;
        offset.max(bottom - self.view.height()).min(top)
    }

    fn nearest_position_that_shows(&self, row: usize, offset: f32) -> ListPosition {
        let current_row = row.min(self.last_row());
        ListPosition {
            current_row,
            offset: self.nearest_offset_that_shows(current_row, self.clamp_offset(offset)),
        }
    }

    fn position_one_page_down(&self, position: ListPosition) -> ListPosition {
        self.nearest_position_that_shows(
            self.first_row_of_page(position) + self.rows_per_page(),
            position.offset + self.view.height(),
        )
    }

    fn position_one_page_up(&self, position: ListPosition) -> ListPosition {
        self.nearest_position_that_shows(
            self.first_row_of_page(position)
                .saturating_sub(self.rows_per_page()),
            position.offset - self.view.height(),
        )
    }

    fn first_row_of_page(&self, position: ListPosition) -> usize {
        let ListPosition {
            current_row,
            offset,
        } = position;
        let scroll_to_current = self.nearest_offset_that_shows(current_row, offset) - offset;
        if scroll_to_current.abs() < self.scale.half_pixel() {
            current_row
        } else {
            // A drag of the scrollbar moved the current row out of the view. The page
            // starts at the first row that the user fully sees.
            ((offset - self.scale.half_pixel()) / self.row_height).ceil() as usize
        }
    }

    fn row_at(&self, cursor: Pos2, offset: f32) -> Option<usize> {
        let cursor = self.scale.pixel_center(cursor);
        if !self.view.contains(cursor) {
            return None;
        }
        let row = ((cursor.y - self.view.top() + offset) / self.row_height) as usize;
        (row < self.row_count).then_some(row)
    }

    fn offset_after_wheel(&self, ui: &Ui, offset: f32) -> f32 {
        if !ui.ctx().rect_contains_pointer(ui.layer_id(), self.surface) {
            return offset;
        }
        let wheel = ui.input(|input| input.smooth_scroll_delta.y);
        self.clamp_offset(offset - wheel)
    }

    fn list_origin(&self, offset: f32) -> Pos2 {
        self.surface.left_top() - vec2(0.0, self.scale.round(offset))
    }

    fn list_ui(&self, ui: &mut Ui) -> Ui {
        let mut list_ui = ui.new_child(UiBuilder::new().max_rect(self.surface));
        if self.track.is_some() {
            list_ui.set_clip_rect(self.view);
        }
        list_ui
    }

    fn probe_visible_rows(&self, ctx: &Context, list: &List, list_origin: Pos2) {
        for (row, line) in list.line_rects(list_origin).enumerate() {
            let visible = line.intersect(self.view);
            if visible.is_positive() {
                probe::widget(ctx, &format!("option-{row}"), visible);
            }
        }
    }

    fn show_scrollbar(&self, ui: &Ui, id: Id, offset: &mut f32) {
        let Some(track) = self.track else {
            return;
        };
        let scrollbar = Scrollbar {
            id,
            axis: Axis::Vertical,
            track,
            view_length: self.view.height(),
            content_length: self.content_height(),
        };
        if let Some(scrollbar) = scrollbar.show(ui, offset) {
            probe::widget(ui.ctx(), "select-track", scrollbar.track);
            probe::widget(ui.ctx(), "select-thumb", scrollbar.thumb);
        }
    }

    fn is_clipped_padding_pressed(&self, ui: &Ui) -> bool {
        let Some(track) = self.track else {
            return false;
        };
        let is_on_padding = |press: Pos2| {
            let press = self.scale.pixel_center(press);
            self.surface.contains(press) && !self.view.contains(press) && !track.contains(press)
        };
        ui.input(|input| {
            input.events.iter().any(|event| {
                matches!(
                    *event,
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } if is_on_padding(pos)
                )
            })
        })
    }
}

fn take_key_events(ui: &Ui) -> Vec<Event> {
    ui.input_mut(|input| {
        let is_key = |event: &Event| matches!(event, Event::Key { .. } | Event::Text(_));
        let (keys, others) = mem::take(&mut input.events).into_iter().partition(is_key);
        input.events = others;
        keys
    })
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::epaint::{ClippedShape, ColorMode, RectShape, TextShape};
    use egui::{
        Color32, FontId, Modifiers, MouseWheelSource, MouseWheelUnit, RawInput, Shape, TouchPhase,
        ViewportId, pos2,
    };
    use egui_muffin::PopupKind;
    use muffin_settings::{Choice, Scale};
    use muffin_theme::{Focus, Typeface, Weight};

    use super::*;
    use crate::controls::testing::{assert_near, painted_rects};
    use crate::overlay::popup_tests::TestCompositor;
    use crate::style::tests::{
        WINDOW, appearance_with, button_event, context, key_event, window_input_with,
    };
    use crate::{fonts, runtime};

    const COLORS: [&str; 6] = ["Peach", "Rose", "Butter", "Sage", "Sky", "Lavender"];
    const CITIES: [&str; 14] = [
        "Amsterdam",
        "Berlin",
        "Cairo",
        "Dublin",
        "Edinburgh",
        "Florence",
        "Geneva",
        "Helsinki",
        "Istanbul",
        "Jakarta",
        "Kyoto",
        "Lisbon",
        "Madrid",
        "Nairobi",
    ];
    const REASON: &str = "Your display does not support this color.";
    const WINDOW_ORIGIN_PIXELS: Pos2 = pos2(100.0, 50.0);
    const PRIMARY_BUTTON: Rect = Rect::from_min_max(pos2(500.0, 350.0), pos2(600.0, 378.0));
    const OUTSIDE: Pos2 = pos2(450.0, 200.0);
    const ROW_HEIGHT: f32 = 28.0;
    const LIST_PADDING: f32 = 4.0;
    const OUTLINE_WIDTH: f32 = 1.0;
    const ROWS_IN_VIEW: usize = 10;
    const RIGHT_OF_THE_LABELS: f32 = 150.0;

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Surface {
        Window,
        Popup(Id),
    }

    struct Window {
        ctx: Context,
        appearance: Appearance,
        compositor: Option<TestCompositor>,
        options: Vec<SelectOption<'static, usize>>,
        selected: usize,
        select_left_top: Pos2,
        select_width: f32,
        disabled_reason: Option<&'static str>,
        shows_select: bool,
        has_window_focus: bool,
        changes: Vec<usize>,
        button_activation_count: usize,
        select: Option<Response>,
        cursor_pixels: Option<Pos2>,
        mouse_surface: Surface,
        is_button_down: bool,
        keyboard_surface: Surface,
        held_keys: Vec<Key>,
        window_keys_for_next_frame: Vec<Event>,
        visible_shapes: Vec<Shape>,
        repaint_delay: Duration,
        time_secs: f64,
    }

    impl Window {
        fn new(labels: &[&'static str], selected: usize) -> Self {
            Self::with_scale(labels, selected, Scale::Percent100)
        }

        fn with_scale(labels: &[&'static str], selected: usize, scale: Scale) -> Self {
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            Self::with_appearance(labels, selected, appearance)
        }

        fn with_appearance(
            labels: &[&'static str],
            selected: usize,
            appearance: Appearance,
        ) -> Self {
            let ctx = context(appearance.clone());
            runtime::prepare_input(&ctx);
            let options = labels.iter().enumerate();
            let mut window = Self {
                ctx,
                appearance,
                compositor: None,
                options: options
                    .map(|(value, label)| SelectOption::new(value, label))
                    .collect(),
                selected,
                select_left_top: pos2(20.0, 20.0),
                select_width: 220.0,
                disabled_reason: None,
                shows_select: true,
                has_window_focus: true,
                changes: Vec::new(),
                button_activation_count: 0,
                select: None,
                cursor_pixels: None,
                mouse_surface: Surface::Window,
                is_button_down: false,
                keyboard_surface: Surface::Window,
                held_keys: Vec::new(),
                window_keys_for_next_frame: Vec::new(),
                visible_shapes: Vec::new(),
                repaint_delay: Duration::ZERO,
                time_secs: 1.0,
            };
            window.settle();
            window
        }

        fn with_list_in_popup(mut self) -> Self {
            let compositor = TestCompositor::install(&self.ctx);
            compositor.use_for_overlays(&self.ctx);
            self.compositor = Some(compositor);
            self.settle();
            self
        }

        fn with_and_without_popup(labels: &[&'static str], selected: usize) -> [Self; 2] {
            [
                Self::new(labels, selected),
                Self::new(labels, selected).with_list_in_popup(),
            ]
        }

        fn scale_factor(&self) -> f32 {
            self.appearance.scale().factor()
        }

        fn menu_popups(&self) -> Vec<(Id, Rect)> {
            let popups = self.compositor.as_ref().map(TestCompositor::popups);
            popups.map_or_else(Vec::new, |popups| {
                let menus = popups.iter().filter(|popup| popup.kind == PopupKind::Menu);
                menus
                    .map(|popup| (popup.id, popup.screen_rect_pixels))
                    .collect()
            })
        }

        fn send_to(&self, surface: Surface, mut event: Event, window_events: &mut Vec<Event>) {
            let popups = self.compositor.as_ref().map(TestCompositor::popups);
            let (Surface::Popup(id), Some(mut popups)) = (surface, popups) else {
                window_events.push(event);
                return;
            };
            let Some(popup) = popups.iter_mut().find(|popup| popup.id == id) else {
                return;
            };
            if let Event::PointerMoved(position) | Event::PointerButton { pos: position, .. } =
                &mut event
            {
                *position += WINDOW_ORIGIN_PIXELS - popup.screen_rect_pixels.min;
            }
            popup.events_in_pixels.push(event);
        }

        fn update_input_surfaces(&mut self, window_events: &mut Vec<Event>) {
            let popups = self.menu_popups();
            if let Surface::Popup(mouse_popup) = self.mouse_surface
                && !popups.iter().any(|(id, _)| *id == mouse_popup)
            {
                self.mouse_surface = Surface::Window;
                self.is_button_down = false;
            }
            if let Some(cursor) = self.cursor_pixels.filter(|_| !self.is_button_down) {
                let on_screen = cursor + WINDOW_ORIGIN_PIXELS.to_vec2();
                let popup = popups.iter().find(|(_, rect)| rect.contains(on_screen));
                let surface = popup.map_or(Surface::Window, |(id, _)| Surface::Popup(*id));
                if surface != self.mouse_surface {
                    self.send_to(self.mouse_surface, Event::PointerGone, window_events);
                    self.mouse_surface = surface;
                    self.send_to(surface, Event::PointerMoved(cursor), window_events);
                }
            }
            let last_popup = popups.last();
            let surface = last_popup.map_or(Surface::Window, |(id, _)| Surface::Popup(*id));
            if surface != self.keyboard_surface {
                for key in mem::take(&mut self.held_keys) {
                    self.send_to(
                        self.keyboard_surface,
                        key_event(key, false, Modifiers::NONE),
                        window_events,
                    );
                }
                self.keyboard_surface = surface;
            }
        }

        fn give_to_surfaces(&mut self, events: Vec<Event>) -> Vec<Event> {
            let factor = self.scale_factor();
            let mut window_events = mem::take(&mut self.window_keys_for_next_frame);
            self.update_input_surfaces(&mut window_events);
            for mut event in events {
                match &mut event {
                    Event::PointerMoved(position) => {
                        *position *= factor;
                        self.cursor_pixels = Some(*position);
                        self.update_input_surfaces(&mut window_events);
                        self.send_to(self.mouse_surface, event, &mut window_events);
                    }
                    Event::PointerButton { pos, pressed, .. } => {
                        *pos *= factor;
                        let is_down = *pressed;
                        self.send_to(self.mouse_surface, event, &mut window_events);
                        self.is_button_down = is_down;
                    }
                    Event::MouseWheel { .. } => {
                        self.send_to(self.mouse_surface, event, &mut window_events);
                    }
                    Event::Key { key, pressed, .. } => {
                        self.held_keys.retain(|held| held != key);
                        if *pressed {
                            self.held_keys.push(*key);
                        }
                        self.send_to(self.keyboard_surface, event, &mut window_events);
                    }
                    Event::Text(_) => {
                        self.send_to(self.keyboard_surface, event, &mut window_events);
                    }
                    _ => window_events.push(event),
                }
            }
            window_events
        }

        fn run(&mut self, events: Vec<Event>) {
            self.time_secs += 1.0 / 60.0;
            let mut input = RawInput {
                time: Some(self.time_secs),
                focused: self.has_window_focus,
                ..window_input_with(self.give_to_surfaces(events))
            };
            if let Some(compositor) = &self.compositor {
                let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
                viewport.inner_rect = Some(Rect::from_min_size(WINDOW_ORIGIN_PIXELS, WINDOW));
                compositor.begin_frame();
            }
            let ctx = self.ctx.clone();
            let mut output = ctx.run_ui(input, |ui| self.show(ui));
            self.repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
            let mut shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            self.remove_closed_popups();
            shapes.extend(self.popup_shapes_in_window());
            self.visible_shapes = shapes.into_iter().filter_map(visible_part).collect();
        }

        fn remove_closed_popups(&mut self) {
            let Some(compositor) = &self.compositor else {
                return;
            };
            for closed in compositor.close_popups_not_shown() {
                for event in closed.events_in_pixels {
                    if let Some(key) = keys::pressed_key_without_modifiers(&event) {
                        self.window_keys_for_next_frame
                            .extend([event, key_event(key, false, Modifiers::NONE)]);
                    }
                }
            }
        }

        fn popup_shapes_in_window(&self) -> Vec<ClippedShape> {
            let factor = self.scale_factor();
            let popups = self.compositor.as_ref().map(TestCompositor::popups);
            popups.map_or_else(Vec::new, |popups| {
                let shapes = popups.iter().flat_map(|popup| {
                    let distance = (popup.screen_rect_pixels.min - WINDOW_ORIGIN_PIXELS) / factor;
                    popup
                        .shapes_in_points
                        .iter()
                        .cloned()
                        .map(move |mut shape| {
                            shape.shape.translate(distance);
                            shape.clip_rect = shape.clip_rect.translate(distance);
                            shape
                        })
                });
                shapes.collect()
            })
        }

        fn show(&mut self, ui: &mut Ui) {
            if self.shows_select {
                let place = Rect::from_min_size(self.select_left_top, vec2(380.0, 40.0));
                let mut select_ui = ui.new_child(UiBuilder::new().max_rect(place));
                let select = Select::new("Accent color", &self.options)
                    .width(self.select_width)
                    .disabled_reason(self.disabled_reason)
                    .show(&mut select_ui, &mut self.selected);
                if select.changed() {
                    self.changes.push(self.selected);
                }
                self.select = Some(select);
            }
            let button = Control::new(Id::unique("button"), PRIMARY_BUTTON)
                .primary()
                .act_on_release(ui);
            self.button_activation_count += usize::from(button.is_activated);
        }

        fn settle(&mut self) {
            for _ in 0..3 {
                self.run(vec![]);
            }
        }

        fn wait_for_tooltip(&mut self) {
            self.time_secs += self.appearance.times().tooltip_delay.as_secs_f64();
            self.settle();
        }

        fn send(&mut self, event: Event) {
            self.run(vec![event]);
            self.settle();
        }

        fn move_to(&mut self, position: Pos2) {
            self.send(Event::PointerMoved(position));
        }

        fn send_button_event(&mut self, position: Pos2, is_pressed: bool) {
            self.send(button_event(position, is_pressed));
        }

        fn press(&mut self, position: Pos2) {
            self.move_to(position);
            self.send_button_event(position, true);
        }

        fn release(&mut self, position: Pos2) {
            self.move_to(position);
            self.send_button_event(position, false);
        }

        fn click(&mut self, position: Pos2) {
            self.press(position);
            self.send_button_event(position, false);
        }

        fn press_and_release(&mut self, key: Key) {
            self.send(key_event(key, true, Modifiers::NONE));
            self.send(key_event(key, false, Modifiers::NONE));
        }

        fn type_text(&mut self, text: &str) {
            self.send(Event::Text(text.to_owned()));
        }

        fn wheel_down(&mut self, steps: f32) {
            self.run(vec![mouse_wheel_event(vec2(0.0, -steps))]);
        }

        fn wheel_up(&mut self, steps: f32) {
            self.run(vec![mouse_wheel_event(vec2(0.0, steps))]);
        }

        fn select_rect(&self) -> Rect {
            self.select.as_ref().unwrap().rect
        }

        fn focus_select(&mut self) {
            if !self.has_focus() {
                self.press_and_release(Key::Tab);
            }
            assert!(self.has_focus());
        }

        fn has_focus(&self) -> bool {
            keys::has_focus(&self.ctx, self.select.as_ref().unwrap().id)
        }

        fn color(&self, role: Role) -> Color32 {
            let focus = if self.has_window_focus {
                Focus::Focused
            } else {
                Focus::Unfocused
            };
            self.appearance.color(role, focus)
        }

        fn rects(&self) -> impl Iterator<Item = &RectShape> {
            painted_rects(&self.visible_shapes)
        }

        fn list_rect(&self) -> Option<Rect> {
            let fill = self.color(Role::SurfaceRaised);
            let outline = self.color(Role::BorderStrong);
            self.rects()
                .find(|rect| rect.fill == fill && rect.stroke.color == outline)
                .map(|rect| rect.rect)
        }

        fn point_in_visible_row(&self, index_in_view: usize) -> Pos2 {
            let list = self.list_rect().expect("the list is open");
            point_in_row(list.left_top(), index_in_view)
        }

        fn visible_labels(&self) -> Vec<String> {
            let list = self.list_rect().expect("the list is open");
            self.texts_in(list)
                .map(|text| text.galley.text().to_owned())
                .collect()
        }

        fn texts_in(&self, area: Rect) -> impl Iterator<Item = &TextShape> {
            self.visible_shapes
                .iter()
                .filter_map(move |shape| match shape {
                    Shape::Text(text) if area.contains(text.pos) => Some(text),
                    _ => None,
                })
        }

        fn current_label_and_fill(&self) -> Option<(String, Color32)> {
            let list = self.list_rect()?;
            let bars = [Role::OnAccent, Role::BorderStrong].map(|role| self.color(role));
            let bar = self.rects().find(|rect| {
                bars.contains(&rect.fill)
                    && rect.rect.width() == 2.0
                    && rect.rect.left() == list.left() + OUTLINE_WIDTH
            })?;
            let mut texts = self.texts_in(list);
            let row = bar.rect.y_range().expand(0.5);
            let label = texts.find(|text| row.contains(text.pos.y))?;
            Some((
                label.galley.text().to_owned(),
                self.top_fill_at(bar.rect.center() + vec2(4.0, 0.0))?,
            ))
        }

        fn current_label(&self) -> String {
            let current = self.current_label_and_fill();
            current.expect("the list has a current row").0
        }

        fn top_fill_at(&self, position: Pos2) -> Option<Color32> {
            let mut rects = self.rects().collect::<Vec<_>>().into_iter().rev();
            rects
                .find(|rect| rect.rect.contains(position) && rect.fill != Color32::TRANSPARENT)
                .map(|rect| rect.fill)
        }

        fn icons_in(&self, area: Rect) -> Vec<(Rect, Color32)> {
            self.visible_shapes
                .iter()
                .filter_map(|shape| match shape {
                    Shape::Path(path) if area.contains_rect(shape.visual_bounding_rect()) => {
                        let ColorMode::Solid(color) = path.stroke.color else {
                            panic!("an icon has one color");
                        };
                        Some((shape.visual_bounding_rect(), color))
                    }
                    _ => None,
                })
                .collect()
        }

        fn focus_ring(&self) -> Option<(Rect, Color32)> {
            let select_rect = self.select_rect();
            self.rects()
                .find(|rect| {
                    rect.fill == Color32::TRANSPARENT && rect.rect.contains_rect(select_rect)
                })
                .map(|rect| (rect.rect, rect.stroke.color))
        }

        fn has_text(&self, content: &str) -> bool {
            let mut texts = self.texts_in(Rect::EVERYTHING);
            texts.any(|text| text.galley.text() == content)
        }

        fn drag_thumb_to_the_end(&mut self) {
            let thumb_center = self
                .thumb_rect()
                .expect("the list has a scrollbar")
                .center();
            self.press(thumb_center);
            self.release(thumb_center + vec2(0.0, 300.0));
        }

        fn thumb_rect(&self) -> Option<Rect> {
            let list = self.list_rect()?;
            let roles = [Role::BorderStrong, Role::AccentBorder].map(|role| self.color(role));
            self.rects()
                .find(|rect| {
                    roles.contains(&rect.fill)
                        && rect.rect.right() == list.right() - OUTLINE_WIDTH - 2.0
                })
                .map(|rect| rect.rect)
        }
    }

    fn visible_part(shape: ClippedShape) -> Option<Shape> {
        let bounds = shape.shape.visual_bounding_rect();
        if !bounds.intersect(shape.clip_rect).is_positive() {
            return None;
        }
        Some(match shape.shape {
            Shape::Rect(mut rect) => {
                rect.rect = rect.rect.intersect(shape.clip_rect);
                Shape::Rect(rect)
            }
            other => other,
        })
    }

    fn mouse_wheel_event(delta_in_steps: Vec2) -> Event {
        scroll_event(
            MouseWheelSource::Wheel,
            MouseWheelUnit::Line,
            delta_in_steps,
        )
    }

    fn trackpad_event(delta_in_points: Vec2) -> Event {
        scroll_event(
            MouseWheelSource::Trackpad,
            MouseWheelUnit::Point,
            delta_in_points,
        )
    }

    fn scroll_event(source: MouseWheelSource, unit: MouseWheelUnit, delta: Vec2) -> Event {
        Event::MouseWheel {
            unit,
            delta,
            phase: TouchPhase::Move,
            source,
            modifiers: Modifiers::NONE,
        }
    }

    fn point_in_row(list_left_top: Pos2, index_in_view: usize) -> Pos2 {
        let center_y = LIST_PADDING + ROW_HEIGHT * (index_in_view as f32 + 0.5);
        list_left_top + vec2(RIGHT_OF_THE_LABELS, center_y)
    }

    fn assert_body_text(text: &TextShape, factor: f32) {
        let format = &text.galley.job.sections[0].format;
        let font: FontId = fonts::font_id(Typeface::Ui, Weight::Regular, 14.0);
        assert_eq!(format.font_id, font);
        assert_near(
            text.galley.size().y * factor,
            (20.0 * factor).round(),
            "line height",
        );
    }

    #[test]
    fn given_each_scale_when_closed_then_sizes_of_the_design() {
        for &scale in Scale::ALL {
            let mut window = Window::with_scale(&COLORS, 0, scale);
            let factor = window.scale_factor();
            let pixels = |length: f32| (length * factor).round();
            let select = window.select_rect() * factor;

            assert_near(select.height(), pixels(28.0), "height");
            assert_near(select.width(), pixels(window.select_width), "width");
            let outline = window.rects().next().unwrap();
            assert_near(outline.stroke.width * factor, factor.round(), "outline");
            assert_eq!(outline.stroke_kind, StrokeKind::Inside);

            let text = window.texts_in(window.select_rect()).next().unwrap();
            assert_body_text(text, factor);
            assert_near(text.pos.x * factor, select.left() + pixels(8.0), "text");
            let space_above = ((pixels(28.0) - pixels(20.0)) / 2.0).round();
            assert_near(text.pos.y * factor, select.top() + space_above, "text");

            let icons = window.icons_in(window.select_rect());
            let [(icon, _)] = icons[..] else {
                panic!("the select has one icon: {icons:?}");
            };
            let square = Rect::from_min_size(
                pos2(
                    select.right() - pixels(8.0) - pixels(16.0),
                    select.top() + ((pixels(28.0) - pixels(16.0)) / 2.0).round(),
                ),
                Vec2::splat(pixels(16.0)),
            );
            let icon = icon * factor;
            assert!(square.contains_rect(icon), "{icon} is not in {square}");
            assert_near(
                (icon.center().x - square.center().x).abs().max(1.0),
                1.0,
                "center",
            );

            window.focus_select();
            let ring = window.focus_ring().unwrap().0 * factor;
            let distance = 2.0 * pixels(2.0);
            assert_near(ring.left(), select.left() - distance, "ring");
        }
    }

    #[test]
    fn given_each_state_when_shown_then_colors_of_the_design() {
        let mut window = Window::new(&COLORS, 0);
        let look = |window: &Window| {
            let select_rect = window.select_rect();
            let text = window.texts_in(select_rect).next().unwrap();
            let color = text.override_text_color.unwrap();
            assert_eq!(window.icons_in(select_rect)[0].1, color);
            (
                window.top_fill_at(select_rect.left_top() + vec2(4.0, 4.0)),
                color,
            )
        };
        let expected = |window: &Window, fill| (Some(window.color(fill)), window.color(Role::Text));
        assert_eq!(look(&window), expected(&window, Role::Fill));
        let outline = window.rects().next().unwrap().stroke.color;
        assert_eq!(outline, window.color(Role::BorderStrong));

        window.move_to(window.select_rect().center());
        assert_eq!(look(&window), expected(&window, Role::FillHover));
        assert_eq!(window.focus_ring(), None);

        window.send_button_event(window.select_rect().center(), true);
        assert_eq!(look(&window), expected(&window, Role::FillPressed));
        window.release(window.select_rect().center());
        window.move_to(OUTSIDE);
        assert_eq!(look(&window), expected(&window, Role::FillPressed));
        assert_eq!(window.focus_ring(), None, "the current row has the focus");

        window.press_and_release(Key::Escape);
        assert_eq!(look(&window), expected(&window, Role::Fill));
        let ring = window.select_rect().expand(4.0);
        assert_eq!(
            window.focus_ring(),
            Some((ring, window.color(Role::AccentBorder)))
        );
        window.has_window_focus = false;
        window.settle();
        assert_eq!(
            window.focus_ring(),
            Some((ring, window.color(Role::AccentBorder)))
        );
        assert_ne!(
            window.appearance.color(Role::AccentBorder, Focus::Focused),
            window.color(Role::AccentBorder)
        );

        window.has_window_focus = true;
        window.disabled_reason = Some(REASON);
        window.move_to(window.select_rect().center());
        assert_eq!(look(&window), (None, window.color(Role::TextDisabled)));
        assert_eq!(window.focus_ring(), None);
        let select_rect = window.select_rect();
        let has_closed_outline = window.rects().any(|rect| rect.rect == select_rect);
        assert!(!has_closed_outline);
        let color = window.color(Role::BorderStrong);
        let has_dashes = window.visible_shapes.iter().any(|shape| match shape {
            Shape::Mesh(mesh) => {
                let mut vertices = mesh.vertices.iter();
                mesh.calc_bounds() == select_rect && vertices.all(|vertex| vertex.color == color)
            }
            _ => false,
        });
        assert!(has_dashes);
        window.wait_for_tooltip();
        assert!(window.has_text(REASON));
        window.click(select_rect.center());
        window.press_and_release(Key::Tab);
        window.press_and_release(Key::Space);
        assert_eq!(window.list_rect(), None);
        assert!(!window.has_focus());
    }

    #[test]
    fn given_each_scale_when_list_opens_then_parts_of_the_design() {
        for &scale in Scale::ALL {
            for labels in [&COLORS[..], &CITIES[..ROWS_IN_VIEW], &CITIES[..]] {
                let visible_row_count = labels.len().min(ROWS_IN_VIEW);
                let mut window = Window::with_scale(labels, 0, scale).with_list_in_popup();
                let factor = window.scale_factor();
                let pixels = |length: f32| (length * factor).round();
                window.focus_select();
                window.press_and_release(Key::Space);

                let select = window.select_rect() * factor;
                let list = window.list_rect().unwrap() * factor;
                assert_near(list.left(), select.left(), "left");
                assert_near(list.top(), select.bottom(), "top");
                assert_near(list.width(), select.width(), "width");
                let height = visible_row_count as f32 * pixels(28.0) + 2.0 * pixels(4.0);
                assert_near(list.height(), height, "height");
                assert_eq!(window.visible_labels(), labels[..visible_row_count]);

                let area = window.list_rect().unwrap();
                let line = factor.round();
                let left = list.left() + line + pixels(12.0);
                for (row, text) in window.texts_in(area).enumerate() {
                    assert_body_text(text, factor);
                    assert_near(text.pos.x * factor, left + pixels(24.0), "label");
                    let space_above = ((pixels(28.0) - pixels(20.0)) / 2.0).round();
                    let top = list.top() + pixels(4.0) + row as f32 * pixels(28.0);
                    assert_near(text.pos.y * factor, top + space_above, "label");
                }
                let check_marks = window.icons_in(area);
                assert_eq!(check_marks.len(), 1);
                let check = check_marks[0].0 * factor;
                assert!(check.left() >= left && check.right() <= left + pixels(16.0));
                assert!(check.bottom() < list.top() + pixels(4.0) + pixels(28.0));

                let accent = window.color(Role::Accent);
                let row = window.rects().find(|rect| rect.fill == accent).unwrap();
                let row = row.rect * factor;
                let is_long = labels.len() > ROWS_IN_VIEW;
                let scrollbar = if is_long { pixels(12.0) } else { 0.0 };
                assert_near(row.left(), list.left() + line, "row");
                assert_near(row.right(), list.right() - line - scrollbar, "row");
                assert_near(row.height(), pixels(28.0), "row");
                let gray = window.color(Role::BorderStrong);
                let thumbs: Vec<_> = window
                    .rects()
                    .filter(|rect| rect.fill == gray)
                    .map(|rect| rect.rect * factor)
                    .collect();
                assert_eq!(thumbs.len(), usize::from(is_long));
                for thumb in thumbs {
                    assert_near(thumb.width(), pixels(4.0), "thumb");
                    let right = list.right() - line - pixels(2.0);
                    assert_near(thumb.right(), right, "thumb");
                    let top = list.top() + pixels(4.0) + pixels(2.0);
                    assert_near(thumb.top(), top, "thumb");
                }
            }
        }
    }

    #[test]
    fn given_long_label_in_a_narrow_select_when_shown_then_label_ends_before_the_arrow() {
        const LONG: &str = "A color that has a very long name in each language of the system";
        let mut window = Window::new(&[LONG, "Rose"], 0);
        window.select_width = 160.0;
        window.settle();
        let select_rect = window.select_rect();
        let text = window.texts_in(select_rect).next().unwrap();
        assert!(text.galley.elided);
        assert!(text.pos.x + text.galley.size().x <= select_rect.right() - 32.0);
        window.click(select_rect.center());
        assert_eq!(window.list_rect().unwrap().width(), 360.0);
    }

    #[test]
    fn given_width_zero_when_shown_then_select_as_wide_as_its_paddings_and_arrow() {
        let mut window = Window::new(&COLORS, 0);
        window.select_width = 0.0;
        window.settle();
        assert_eq!(window.select_rect().size(), vec2(40.0, 28.0));
    }

    #[test]
    fn given_narrow_select_when_list_has_a_scrollbar_then_rows_as_wide_as_a_menu() {
        let mut window = Window::new(&CITIES, 0);
        window.select_width = 150.0;
        window.settle();
        window.click(window.select_rect().center());
        assert_eq!(window.list_rect().unwrap().width(), 212.0);
    }

    #[test]
    fn given_open_list_when_row_clicked_then_release_selects_it() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            let select_center = window.select_rect().center();
            window.move_to(select_center);
            window.run(vec![button_event(select_center, true)]);
            window.settle();
            let accent = window.color(Role::Accent);
            assert_eq!(
                window.current_label_and_fill(),
                Some(("Rose".to_owned(), accent))
            );
            assert_eq!(
                window.list_rect().unwrap().min,
                window.select_rect().left_bottom()
            );

            window.send_button_event(select_center, false);
            assert!(
                window.list_rect().is_some(),
                "the release of the press that opened the list"
            );
            window.move_to(window.point_in_visible_row(3));
            assert_eq!(
                window.current_label_and_fill(),
                Some(("Sage".to_owned(), accent))
            );
            assert_eq!(window.selected, 1);
            window.send_button_event(window.point_in_visible_row(3), true);
            let pressed = window.color(Role::AccentPressed);
            assert_eq!(
                window.current_label_and_fill(),
                Some(("Sage".to_owned(), pressed))
            );
            assert!(window.changes.is_empty());
            window.send_button_event(window.point_in_visible_row(3), false);
            assert_eq!(window.changes, [3]);
            assert_eq!(window.list_rect(), None);
            assert!(window.has_focus());
        }
    }

    #[test]
    fn given_press_on_the_select_when_dragged_to_a_row_then_release_selects_it() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            window.press(window.select_rect().center());
            window.move_to(window.point_in_visible_row(0));
            window.release(window.point_in_visible_row(0));
            assert_eq!(window.changes, [0]);
        }
    }

    #[test]
    fn given_press_on_the_select_when_released_outside_then_list_stays_open_without_a_change() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            window.press(window.select_rect().center());
            window.move_to(window.point_in_visible_row(4));
            window.release(OUTSIDE);
            assert_eq!(window.current_label(), "Sky");
            assert!(window.changes.is_empty());
        }
    }

    #[test]
    fn given_open_list_when_select_or_outside_pressed_then_list_only_closes() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            let select_center = window.select_rect().center();
            for position in [select_center, PRIMARY_BUTTON.center()] {
                window.click(select_center);
                assert!(window.list_rect().is_some());
                window.click(position);
                assert_eq!(window.list_rect(), None);
            }
            assert!(window.changes.is_empty());
            assert_eq!(window.button_activation_count, 0);
        }
    }

    #[test]
    fn given_open_list_when_selected_option_clicked_then_no_change() {
        for mut window in Window::with_and_without_popup(&COLORS, 0) {
            window.click(window.select_rect().center());
            window.click(window.point_in_visible_row(0));
            assert_eq!(window.list_rect(), None);
            assert!(window.changes.is_empty());
        }
    }

    #[test]
    fn given_open_list_when_keys_pressed_then_current_row_moves() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            window.focus_select();
            window.press_and_release(Key::Space);
            assert_eq!(window.current_label(), "Rose");
            for (key, label) in [
                (Key::ArrowDown, "Butter"),
                (Key::ArrowRight, "Sage"),
                (Key::ArrowUp, "Butter"),
                (Key::ArrowLeft, "Rose"),
                (Key::End, "Lavender"),
                (Key::ArrowDown, "Lavender"),
                (Key::Home, "Peach"),
                (Key::ArrowUp, "Peach"),
                (Key::PageDown, "Lavender"),
                (Key::PageUp, "Peach"),
            ] {
                window.press_and_release(key);
                assert_eq!(window.current_label(), label, "{key:?}");
            }
            for (letter, label) in [
                ("s", "Sage"),
                ("s", "Sage"),
                ("L", "Lavender"),
                ("x", "Lavender"),
                ("s", "Sage"),
            ] {
                window.type_text(letter);
                assert_eq!(window.current_label(), label, "{letter}");
            }
            window.press_and_release(Key::Escape);
            assert_eq!(window.list_rect(), None);
            assert!(window.changes.is_empty());
            assert!(window.has_focus());

            for (index, key) in [(2, Key::Enter), (3, Key::Space)] {
                window.press_and_release(Key::Space);
                window.press_and_release(Key::ArrowDown);
                window.send(key_event(key, true, Modifiers::NONE));
                let pressed = window.color(Role::AccentPressed);
                assert_eq!(window.current_label_and_fill().unwrap().1, pressed);
                assert_ne!(window.selected, index);
                window.send(key_event(key, false, Modifiers::NONE));
                assert_eq!(window.selected, index);
                assert_eq!(window.list_rect(), None);
            }
            assert_eq!(window.button_activation_count, 0);
        }
    }

    #[test]
    fn given_closed_select_with_focus_when_keys_pressed_then_selection_changes() {
        let mut window = Window::new(&COLORS, 0);
        window.press_and_release(Key::ArrowDown);
        window.type_text("s");
        assert!(window.changes.is_empty(), "the select has no focus");

        window.options[2] = window.options[2].disabled(REASON);
        window.focus_select();
        for (key, index) in [
            (Key::ArrowDown, 1),
            (Key::ArrowDown, 3),
            (Key::ArrowUp, 1),
            (Key::ArrowRight, 3),
            (Key::ArrowLeft, 1),
            (Key::ArrowUp, 0),
            (Key::ArrowUp, 0),
        ] {
            window.press_and_release(key);
            assert_eq!(window.selected, index, "{key:?}");
            assert_eq!(window.list_rect(), None);
        }
        assert_eq!(window.changes, [1, 3, 1, 3, 1, 0]);
        for (letter, index) in [
            ("s", 3),
            ("s", 3),
            ("b", 3),
            ("l", 5),
            ("s", 3),
            ("P", 0),
            ("1", 0),
        ] {
            window.type_text(letter);
            assert_eq!(window.selected, index, "{letter}");
        }
        window.send(key_event(Key::ArrowDown, true, Modifiers::SHIFT));
        assert_eq!(window.selected, 0);
        window.press_and_release(Key::Enter);
        assert_eq!(window.button_activation_count, 1);
        assert_eq!(window.list_rect(), None);
    }

    #[test]
    fn given_disabled_option_when_current_then_reason_and_no_selection() {
        for mut window in Window::with_and_without_popup(&COLORS, 2) {
            window.options[2] = window.options[2].disabled(REASON);
            window.focus_select();
            window.press_and_release(Key::Space);
            let gray = window.color(Role::Fill);
            assert_eq!(
                window.current_label_and_fill(),
                Some(("Butter".to_owned(), gray))
            );
            assert!(window.has_text(REASON), "the reason shows immediately");
            window.press_and_release(Key::Enter);
            window.click(window.point_in_visible_row(2));
            assert_eq!(window.current_label(), "Butter");
            assert!(window.changes.is_empty());

            window.press_and_release(Key::ArrowDown);
            assert!(!window.has_text(REASON));
            window.type_text("b");
            assert_eq!(window.current_label(), "Butter");
            assert!(window.has_text(REASON));

            window.press_and_release(Key::Escape);
            window.click(window.select_rect().center());
            assert_eq!(window.current_label(), "Butter");
            assert!(!window.has_text(REASON), "a mouse press shows no reason");
        }
    }

    #[test]
    fn given_long_list_when_it_opens_then_selected_option_is_visible() {
        for (selected, first) in [(0, 0), (4, 0), (7, 2), (13, 4)] {
            let mut window = Window::new(&CITIES, selected);
            let select_center = window.select_rect().center();
            window.move_to(select_center);
            window.run(vec![button_event(select_center, true)]);
            assert_eq!(window.visible_labels(), CITIES[first..first + ROWS_IN_VIEW]);
            assert_eq!(window.current_label(), CITIES[selected]);
            assert!(window.thumb_rect().is_some());
        }
    }

    #[test]
    fn given_long_list_when_keys_pressed_then_rows_follow_the_current_row() {
        for mut window in Window::with_and_without_popup(&CITIES, 0) {
            window.focus_select();
            window.press_and_release(Key::Space);
            for (key, current, first) in [
                (Key::PageDown, 10, 4),
                (Key::ArrowUp, 9, 4),
                (Key::PageUp, 0, 0),
                (Key::End, 13, 4),
                (Key::Home, 0, 0),
                (Key::PageDown, 10, 4),
                (Key::PageDown, 13, 4),
            ] {
                window.run(vec![key_event(key, true, Modifiers::NONE)]);
                assert_eq!(window.current_label(), CITIES[current], "{key:?}");
                assert_eq!(
                    window.visible_labels(),
                    CITIES[first..first + ROWS_IN_VIEW],
                    "{key:?}"
                );
                window.send(key_event(key, false, Modifiers::NONE));
            }
            window.press_and_release(Key::Home);
            for _ in 0..ROWS_IN_VIEW {
                window.press_and_release(Key::ArrowDown);
            }
            assert_eq!(window.visible_labels(), CITIES[1..11]);
            window.type_text("n");
            assert_eq!(window.visible_labels(), CITIES[4..14]);
            window.type_text("b");
            assert_eq!(window.visible_labels(), CITIES[1..11]);
            window.press_and_release(Key::Enter);
            assert_eq!(window.changes, [1]);
        }
    }

    #[test]
    fn given_long_list_when_wheel_turned_then_rows_move_and_cursor_selects() {
        for mut window in Window::with_and_without_popup(&CITIES, 0) {
            let list_left_top = window.select_rect().left_bottom();
            let place = point_in_row(list_left_top, 2);
            window.move_to(place);
            window.focus_select();
            window.press_and_release(Key::Space);
            assert_eq!(window.current_label(), CITIES[0]);
            window.wheel_down(1.0);
            assert_eq!(
                window.visible_labels(),
                CITIES[3..13],
                "one step is three rows"
            );
            window.settle();
            assert_eq!(window.current_label(), CITIES[5]);
            window.wheel_down(5.0);
            window.settle();
            assert_eq!(window.visible_labels(), CITIES[4..14]);
            assert_eq!(window.current_label(), CITIES[6]);
            window.send_button_event(place, true);
            window.send_button_event(place, false);
            assert_eq!(window.changes, [6]);

            window.click(window.select_rect().center());
            window.move_to(OUTSIDE);
            let labels = window.visible_labels();
            window.wheel_up(1.0);
            window.settle();
            assert_eq!(window.visible_labels(), labels, "the cursor is outside");
        }
    }

    #[test]
    fn given_disabled_option_when_wheel_moves_it_to_the_cursor_then_reason_after_the_delay() {
        for mut window in Window::with_and_without_popup(&CITIES, 0) {
            window.options[5] = window.options[5].disabled(REASON);
            window.click(window.select_rect().center());
            let place = window.point_in_visible_row(2);
            window.move_to(place);
            window.wheel_down(1.0);
            assert_eq!(window.current_label(), CITIES[5]);
            assert!(!window.has_text(REASON));
            window.settle();
            assert!(!window.has_text(REASON));
            window.wait_for_tooltip();
            assert!(window.has_text(REASON));

            window.press_and_release(Key::Home);
            assert_eq!(window.current_label(), CITIES[0]);
            window.send_button_event(place, true);
            window.send_button_event(place, false);
            assert_eq!(window.changes, [2]);
        }
    }

    #[test]
    fn given_current_row_out_of_the_view_when_key_pressed_then_user_sees_the_current_row() {
        let labels = CITIES.repeat(2);
        for mut window in Window::with_and_without_popup(&labels, 0) {
            for (key, current, first) in [(Key::PageDown, 27, 18), (Key::PageUp, 8, 8)] {
                window.click(window.select_rect().center());
                window.drag_thumb_to_the_end();
                assert_eq!(window.current_label_and_fill(), None);
                assert_eq!(window.visible_labels(), labels[18..28]);
                window.press_and_release(key);
                assert_eq!(
                    window.visible_labels(),
                    labels[first..first + ROWS_IN_VIEW],
                    "{key:?}"
                );
                assert_eq!(window.current_label(), labels[current], "{key:?}");
                window.press_and_release(Key::Escape);
            }

            for key in [Key::Enter, Key::Space] {
                window.click(window.select_rect().center());
                window.drag_thumb_to_the_end();
                window.run(vec![key_event(key, true, Modifiers::NONE)]);
                assert_eq!(window.visible_labels(), labels[..ROWS_IN_VIEW], "{key:?}");
                let pressed = window.color(Role::AccentPressed);
                assert_eq!(
                    window.current_label_and_fill(),
                    Some((labels[0].to_owned(), pressed))
                );
                window.send(key_event(key, false, Modifiers::NONE));
                assert_eq!(window.list_rect(), None);
            }
        }
    }

    #[test]
    fn given_each_scale_and_row_height_when_page_key_pressed_then_ten_rows() {
        let labels = CITIES.repeat(2);
        for &scale in Scale::ALL {
            for height in 24u8..=40 {
                let mut appearance = appearance_with(&format!("size.row: {height}"));
                appearance.settings.scale = scale;
                let mut window =
                    Window::with_appearance(&labels, 0, appearance).with_list_in_popup();
                window.move_to(OUTSIDE);
                window.focus_select();
                window.press_and_release(Key::Space);
                window.press_and_release(Key::PageDown);
                window.press_and_release(Key::Enter);
                assert_eq!(window.changes, [10], "{scale:?}, {height}");

                window.selected = 0;
                window.press_and_release(Key::Space);
                let list = window.list_rect().unwrap();
                let last_visible_row = list.bottom() - LIST_PADDING - f32::from(height) / 2.0;
                window.move_to(pos2(list.center().x, last_visible_row));
                window.press_and_release(Key::PageDown);
                window.press_and_release(Key::Enter);
                assert_eq!(window.changes, [10, 19], "{scale:?}, {height}");

                window.selected = 0;
                window.press_and_release(Key::Space);
                let list = window.list_rect().unwrap();
                let thumb = list.right_top() + vec2(-6.0, 14.0);
                window.press(thumb);
                window.release(thumb + vec2(0.0, 2000.0));
                window.press_and_release(Key::PageUp);
                window.press_and_release(Key::Enter);
                let page_before_row_18 = 8;
                assert_eq!(
                    window.changes,
                    [10, 19, page_before_row_18],
                    "{scale:?}, {height}"
                );
            }
        }
    }

    #[test]
    fn given_long_list_when_cursor_on_the_first_pixel_after_the_rows_then_no_hidden_row() {
        for mut window in Window::with_and_without_popup(&CITIES, 0) {
            window.click(window.select_rect().center());
            window.move_to(window.point_in_visible_row(9));
            assert_eq!(window.current_label(), CITIES[9]);

            let list = window.list_rect().unwrap();
            let first_pixel_of_padding = pos2(list.center().x, list.bottom() - LIST_PADDING);
            window.move_to(first_pixel_of_padding);
            assert_eq!(window.current_label(), CITIES[9]);
            assert_eq!(window.visible_labels(), CITIES[..ROWS_IN_VIEW]);
            window.wheel_down(1.0);
            window.settle();
            assert_eq!(window.current_label(), CITIES[9]);
            window.wheel_up(1.0);

            let first_pixel_of_row_2 = list.top() + LIST_PADDING + 2.0 * ROW_HEIGHT;
            window.move_to(pos2(list.center().x, first_pixel_of_row_2));
            assert_eq!(window.current_label(), CITIES[2]);
            window.move_to(pos2(list.center().x, first_pixel_of_row_2 - 1.0));
            assert_eq!(window.current_label(), CITIES[1]);

            window.press(first_pixel_of_padding);
            window.release(window.point_in_visible_row(3));
            assert_eq!(window.changes, [3]);
        }
    }

    #[test]
    fn given_ten_options_when_place_is_not_on_a_full_point_then_no_scrollbar() {
        for &scale in Scale::ALL {
            for row_height_token in ["", "size.row: 25", "size.row: 27"] {
                let mut appearance = appearance_with(row_height_token);
                appearance.settings.scale = scale;
                let mut window = Window::with_appearance(&CITIES[..ROWS_IN_VIEW], 0, appearance);
                window.focus_select();
                let first_top = window.select_left_top.y;
                for step in 0..20u8 {
                    window.select_left_top.y = first_top + 0.37 * f32::from(step);
                    window.settle();
                    window.press_and_release(Key::Space);
                    assert!(window.list_rect().is_some());
                    let gray = window.color(Role::BorderStrong);
                    let has_thumb = window.rects().any(|rect| rect.fill == gray);
                    assert!(!has_thumb, "{scale:?}, {row_height_token:?}, step {step}");
                    window.press_and_release(Key::Escape);
                }
            }
        }
    }

    #[test]
    fn given_long_list_when_scrollbar_used_then_no_selection_and_rows_move() {
        for mut window in Window::with_and_without_popup(&CITIES, 0) {
            window.click(window.select_rect().center());
            let thumb = window.thumb_rect().unwrap();
            assert_eq!(thumb.width(), 4.0);
            window.move_to(thumb.center());
            assert_eq!(window.thumb_rect().unwrap().width(), 8.0);
            window.send_button_event(thumb.center(), true);
            window.release(thumb.center() + vec2(0.0, 200.0));
            assert_eq!(window.visible_labels(), CITIES[4..14]);
            assert_eq!(
                window.current_label_and_fill(),
                None,
                "the current row is above the view"
            );
            let list = window.list_rect().unwrap();
            let above_the_thumb = pos2(thumb.center().x, list.top() + 8.0);
            window.click(above_the_thumb);
            assert_eq!(window.visible_labels(), CITIES[..ROWS_IN_VIEW]);
            assert!(window.changes.is_empty());
            assert_eq!(window.current_label(), CITIES[0]);

            let scroll_distance = 7.0;
            window.send(trackpad_event(vec2(0.0, -scroll_distance)));
            let accent = window.color(Role::Accent);
            let row = window.rects().find(|rect| rect.fill == accent).unwrap();
            assert_eq!(
                row.rect.top(),
                list.top() + LIST_PADDING,
                "the padding is visible"
            );
            assert_eq!(row.rect.height(), ROW_HEIGHT - scroll_distance);

            let padding_above_the_rows =
                list.left_top() + vec2(RIGHT_OF_THE_LABELS, LIST_PADDING / 2.0);
            window.press(padding_above_the_rows);
            window.move_to(window.point_in_visible_row(5));
            window.release(window.point_in_visible_row(5));
            assert_eq!(window.changes, [5]);
        }
    }

    #[test]
    fn given_fast_keys_when_list_opens_or_closes_then_no_key_is_lost() {
        for mut window in Window::with_and_without_popup(&COLORS, 0) {
            window.focus_select();
            window.run(vec![key_event(Key::Space, true, Modifiers::NONE)]);
            window.run(vec![key_event(Key::ArrowDown, true, Modifiers::NONE)]);
            window.run(vec![key_event(Key::Enter, true, Modifiers::NONE)]);
            window.run(vec![key_event(Key::Enter, false, Modifiers::NONE)]);
            assert_eq!(window.changes, [1]);
            window.run(vec![key_event(Key::ArrowDown, true, Modifiers::NONE)]);
            window.settle();
            assert_eq!(window.changes, [1, 2]);

            window.click(window.select_rect().center());
            let row = window.point_in_visible_row(5);
            window.press(row);
            window.run(vec![button_event(row, false)]);
            window.run(vec![key_event(Key::ArrowUp, true, Modifiers::NONE)]);
            window.settle();
            assert_eq!(window.changes, [1, 2, 5, 4]);
        }
    }

    #[test]
    fn given_two_keys_in_one_frame_when_the_first_opens_the_popup_then_the_list_gets_the_second() {
        let mut window = Window::new(&COLORS, 0).with_list_in_popup();
        window.focus_select();
        window.run(vec![
            key_event(Key::Space, true, Modifiers::NONE),
            key_event(Key::ArrowDown, true, Modifiers::NONE),
        ]);
        window.settle();
        assert_eq!(window.current_label(), "Rose");
    }

    #[test]
    fn given_open_list_when_program_changes_the_select_then_list_closes_or_clamps_its_row() {
        for mut window in Window::with_and_without_popup(&CITIES, 13) {
            let select_center = window.select_rect().center();
            window.click(select_center);
            window.disabled_reason = Some(REASON);
            window.settle();
            assert_eq!(window.list_rect(), None);
            window.disabled_reason = None;
            window.settle();
            assert_eq!(window.list_rect(), None);

            window.click(select_center);
            window.shows_select = false;
            window.settle();
            assert_eq!(window.list_rect(), None);
            window.shows_select = true;
            window.settle();
            assert_eq!(window.list_rect(), None);

            window.click(select_center);
            window.options[2] = window.options[2].disabled(REASON);
            window.options.truncate(3);
            window.settle();
            assert_eq!(window.visible_labels(), CITIES[..3]);
            assert_eq!(window.current_label(), CITIES[2]);
            assert!(!window.has_text(REASON), "no key reached the row");
            assert_eq!(window.changes, [0], "the first option is the selected one");
            window.send(Event::WindowFocused(false));
            assert_eq!(window.list_rect(), None);
        }
    }

    #[test]
    fn given_value_without_an_option_when_shown_then_first_enabled_option() {
        let mut window = Window::new(&COLORS, 0);
        window.options[0] = window.options[0].disabled(REASON);
        window.settle();
        assert!(
            window.changes.is_empty(),
            "a disabled option can be selected"
        );
        window.selected = 99;
        window.settle();
        assert_eq!(window.changes, [1]);
        for option in &mut window.options {
            *option = option.disabled(REASON);
        }
        window.selected = 99;
        window.settle();
        assert_eq!(window.changes, [1, 0]);
    }

    #[test]
    fn given_no_option_when_used_then_disabled_select_without_a_change() {
        let mut window = Window::new(&[], 7);
        let color = window.color(Role::TextDisabled);
        assert_eq!(window.icons_in(window.select_rect())[0].1, color);

        window.click(window.select_rect().center());
        window.press_and_release(Key::Tab);
        window.press_and_release(Key::ArrowDown);
        window.press_and_release(Key::Space);

        assert_eq!(window.list_rect(), None);
        assert!(!window.has_focus());
        assert!(window.changes.is_empty());
        assert_eq!(window.selected, 7);
    }

    #[test]
    fn given_open_list_when_program_removes_all_options_then_list_closes() {
        for mut window in Window::with_and_without_popup(&COLORS, 1) {
            window.click(window.select_rect().center());
            assert!(window.list_rect().is_some());

            window.options.clear();
            window.settle();

            assert_eq!(window.list_rect(), None);
            assert_eq!(window.selected, 1);
        }
    }

    #[test]
    fn given_select_when_nothing_occurs_then_no_more_frames() {
        for mut window in Window::with_and_without_popup(&CITIES, 5) {
            assert_eq!(window.repaint_delay, Duration::MAX);
            window.click(window.select_rect().center());
            assert!(window.list_rect().is_some());
            assert_eq!(window.repaint_delay, Duration::MAX);
            window.press_and_release(Key::ArrowDown);
            assert_eq!(window.repaint_delay, Duration::MAX);
        }
    }
}
