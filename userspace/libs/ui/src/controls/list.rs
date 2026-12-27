//! The list and the table of `docs/design/components/list.md`.
//!
//! The list is as high as all its rows. Put a list that is longer than its view
//! into a scroll area. The header row of a table then stays at the top of the view.
//!
//! ```ignore
//! let rows = [
//!     Row::new(Place::Pictures, "Pictures").icon(Icon::Folder),
//!     Row::new(Place::Backup, "Backup").disabled("Connect the backup disk first."),
//! ];
//! let empty = "There are no folders. Press Ctrl+N to make a folder.";
//! let output = List::new(Id::unique("places"), &rows, empty).show(ui, &mut self.places);
//! if let Some(place) = output.opened {
//!     self.open(place);
//! }
//! ```

use std::borrow::Cow;
use std::cmp::Ordering;
use std::collections::HashSet;
use std::fmt::Debug;
use std::hash::Hash;
use std::ops::Range;
use std::sync::Arc;
use std::{iter, mem};

use egui::text::TextWrapping;
use egui::{
    Align, Context, Event, Galley, Id, InputState, Key, Modifiers, Painter, PointerButton, Pos2,
    Rangef, Rect, Response, Sense, Ui, Vec2, pos2, vec2,
};
use muffin_theme::{Focus, Length, Role, TextStyle};

use crate::app::WidthClass;
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::controls::scrollbar;
use crate::icons::{self, Icon};
use crate::scale::GlobalScale;
use crate::states::{Control, Element, Interaction, State};
use crate::style::Appearance;
use crate::tooltip::Tooltip;
use crate::writing::TextKind;
use crate::{dashed, focus_ring, keys, style, text};

/// The identity of a row. It stays the same when the program adds, removes, or
/// moves rows. Two rows of one list have different keys.
pub trait RowKey: Clone + Eq + Hash + Debug {}

impl<T: Clone + Eq + Hash + Debug> RowKey for T {}

#[derive(Debug, Clone)]
pub struct Row<'a, K> {
    key: K,
    label: Cow<'a, str>,
    is_file_name: bool,
    icon: Option<Icon>,
    cells: Vec<Cell<'a>>,
    disabled_reason: Option<Cow<'a, str>>,
}

impl<'a, K> Row<'a, K> {
    pub fn new(key: K, label: impl Into<Cow<'a, str>>) -> Self {
        Self {
            key,
            label: label.into(),
            is_file_name: false,
            icon: None,
            cells: Vec::new(),
            disabled_reason: None,
        }
    }

    #[must_use]
    pub const fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// The label is the name of a file. If it is too long for its place, the
    /// list cuts it in the middle, so that its end stays visible.
    #[must_use]
    pub const fn file_name(mut self) -> Self {
        self.is_file_name = true;
        self
    }

    /// Adds the cell of the next [`Column`]. If a row has fewer cells than the
    /// table has columns, it shows no text in the last columns.
    #[must_use]
    pub fn cell(mut self, cell: Cell<'a>) -> Self {
        self.cells.push(cell);
        self
    }

    /// The user cannot select the row. `reason` is one sentence that tells why.
    /// It is in the tooltip of the row.
    #[must_use]
    pub fn disabled(mut self, reason: impl Into<Cow<'a, str>>) -> Self {
        self.disabled_reason = Some(reason.into());
        self
    }

    /// Paints the icon and the label without the cells. This is for a program that
    /// shows a picture of each state of a row. All other programs use [`List`].
    pub fn paint(&self, painter: &Painter, rect: Rect, look: RowLook) {
        let columns = ColumnPlaces::new(painter.ctx(), rect.x_range(), &[]);
        self.paint_in_columns(painter, rect, &columns, look);
    }

    fn paint_in_columns(
        &self,
        painter: &Painter,
        rect: Rect,
        columns: &ColumnPlaces,
        look: RowLook,
    ) {
        look.paint_background(painter, rect);
        self.paint_icon_and_label(painter, rect, columns.label_x, look);
        self.paint_cells(painter, rect, columns, look);
    }

    fn paint_icon_and_label(&self, painter: &Painter, rect: Rect, mut x: Rangef, look: RowLook) {
        let ctx = painter.ctx();
        let role = look.label_role();
        if let Some(icon) = self.icon {
            let appearance = style::appearance(ctx);
            let side = appearance.length(Length::SizeIcon);
            let top = rect.top() + appearance.scale().round((rect.height() - side) / 2.0);
            let square = Rect::from_min_size(pos2(x.min, top), Vec2::splat(side));
            icons::paint(painter, square, icon, style::color(ctx, role));
            x.min += side + appearance.length(Length::Space8);
        }
        let label = if self.is_file_name {
            text::cut_middle(ctx, &self.label, TextStyle::Body, role, x.span())
        } else {
            text::cut_end(ctx, &*self.label, TextStyle::Body, role, x.span())
        };
        let place = Rect::from_x_y_ranges(x, rect.y_range());
        paint_line(painter, place, Align::Min, label, look.state());
    }

    fn paint_cells(&self, painter: &Painter, rect: Rect, columns: &ColumnPlaces, look: RowLook) {
        for cell_place in &columns.cells {
            if let Some(cell) = self.cells.get(cell_place.column_index) {
                cell_place.paint(painter, cell, rect.y_range(), look);
            }
        }
    }

    fn starts_with_typed_letter_or_digit(&self, typed: &str) -> bool {
        let first = |text: &str| text.chars().next().filter(|c| c.is_alphanumeric());
        match (first(typed), first(&self.label)) {
            (Some(typed), Some(letter)) => typed.to_lowercase().eq(letter.to_lowercase()),
            _ => false,
        }
    }

    fn compare_by(&self, column: SortColumn, other: &Self) -> Ordering {
        match column {
            SortColumn::Label => compare_ignoring_case(&self.label, &other.label),
            SortColumn::Cell { column_index } => {
                match (self.cells.get(column_index), other.cells.get(column_index)) {
                    (Some(cell), Some(other)) => cell.compare(other),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => Ordering::Equal,
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct Cell<'a> {
    text: Cow<'a, str>,
    sort_value: Option<f64>,
}

impl<'a> Cell<'a> {
    /// A cell that the table sorts by its letters.
    pub fn text(text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            sort_value: None,
        }
    }

    /// A cell that the table sorts by `sort_value`, for example a size or a date.
    /// `text` is the value as the user sees it. The cell comes before each cell of
    /// [`Self::text`].
    pub fn value(sort_value: f64, text: impl Into<Cow<'a, str>>) -> Self {
        Self {
            text: text.into(),
            sort_value: Some(sort_value),
        }
    }

    fn compare(&self, other: &Self) -> Ordering {
        match (self.sort_value, other.sort_value) {
            (Some(value), Some(other)) => value.total_cmp(&other),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => compare_ignoring_case(&self.text, &other.text),
        }
    }
}

fn compare_ignoring_case(a: &str, b: &str) -> Ordering {
    let a = a.chars().flat_map(char::to_lowercase);
    a.cmp(b.chars().flat_map(char::to_lowercase))
}

/// A column of a table, other than the first column. The first column has the
/// labels of the rows.
#[derive(Debug, Clone, Copy)]
pub struct Column<'a> {
    title: &'a str,
    width: f32,
    is_number: bool,
    is_least_important: bool,
}

impl<'a> Column<'a> {
    /// A column with its text at the left. `width` is in points, without the
    /// distance to the next column. The first column of the table gets the rest
    /// of the width.
    #[must_use]
    pub const fn text(title: &'a str, width: f32) -> Self {
        Self {
            title,
            width,
            is_number: false,
            is_least_important: false,
        }
    }

    /// A column with its title and its text at the right. `width` is as for
    /// [`Self::text`].
    #[must_use]
    pub const fn number(title: &'a str, width: f32) -> Self {
        Self {
            is_number: true,
            ..Self::text(title, width)
        }
    }

    /// The table shows the column only in a window of [`WidthClass::Wide`].
    #[must_use]
    pub const fn least_important(mut self) -> Self {
        self.is_least_important = true;
        self
    }

    const fn align(&self) -> Align {
        if self.is_number {
            Align::Max
        } else {
            Align::Min
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Table<'a> {
    label_title: &'a str,
    columns: &'a [Column<'a>],
}

/// The state of one list. The program keeps it from frame to frame.
///
/// The current row is the row from which the arrow keys start. It has the focus ring
/// while the list has the focus.
#[derive(Debug, Clone)]
pub struct ListState<K> {
    selected: HashSet<K>,
    current: Option<CurrentRow<K>>,
    range_anchor: Option<K>,
    sort_column: Option<SortColumn>,
    last_press: Option<RowPress<K>>,
    visible_rows: Vec<(K, Rect)>,
    last_window: Option<WindowSize>,
    scroll_request: ScrollRequest,
}

#[derive(Debug, Clone)]
struct CurrentRow<K> {
    key: K,
    position_in_last_frame: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct WindowSize {
    points: Vec2,
    scale: GlobalScale,
}

impl WindowSize {
    fn of(ctx: &Context) -> Self {
        Self {
            points: ctx.content_rect().size(),
            scale: style::appearance(ctx).scale(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum ScrollRequest {
    #[default]
    None,
    KeepCurrentVisible,
    ShowCurrent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SortColumn {
    Label,
    Cell { column_index: usize },
}

#[derive(Debug, Clone)]
struct RowPress<K> {
    row: K,
    device: PressDevice,
}

#[derive(Debug, Clone, Copy)]
enum PressDevice {
    Mouse(MousePress),
    Key(ActivationKey),
}

#[derive(Debug, Clone, Copy)]
enum MousePress {
    CanStartDoublePress { time_secs: f64 },
    CannotStartDoublePress,
}

impl<K: PartialEq> RowPress<K> {
    fn starts_double_press_on(&self, row: &K, now_secs: f64, max_delay_secs: f64) -> bool {
        match self.device {
            PressDevice::Mouse(MousePress::CanStartDoublePress { time_secs }) => {
                self.row == *row && now_secs - time_secs < max_delay_secs
            }
            PressDevice::Mouse(MousePress::CannotStartDoublePress) | PressDevice::Key(_) => false,
        }
    }

    fn is_held_on(&self, row: &K, ui: &Ui, is_below_cursor: bool) -> bool {
        self.row == *row
            && match self.device {
                PressDevice::Mouse(_) => is_below_cursor,
                PressDevice::Key(key) => ui.input(|input| input.key_down(key.into())),
            }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionChange {
    ReplaceWithRow,
    ToggleRow,
    ReplaceWithRange,
    AddRange,
    MoveOnlyCurrentRow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionMode {
    Single,
    Multiple,
}

impl SelectionMode {
    fn change_by_arrow_key(self, modifiers: Modifiers) -> Option<SelectionChange> {
        if modifiers == Modifiers::NONE {
            return Some(SelectionChange::ReplaceWithRow);
        }
        if self == Self::Single || modifiers.alt {
            return None;
        }
        Some(match (modifiers.command, modifiers.shift) {
            (true, false) => SelectionChange::MoveOnlyCurrentRow,
            (true, true) => SelectionChange::AddRange,
            (false, _) => SelectionChange::ReplaceWithRange,
        })
    }

    const fn change_by_mouse_press(self, modifiers: Modifiers) -> SelectionChange {
        match (self, modifiers.command, modifiers.shift) {
            (Self::Single, _, _) | (Self::Multiple, false, false) => {
                SelectionChange::ReplaceWithRow
            }
            (Self::Multiple, true, false) => SelectionChange::ToggleRow,
            (Self::Multiple, false, true) => SelectionChange::ReplaceWithRange,
            (Self::Multiple, true, true) => SelectionChange::AddRange,
        }
    }
}

impl<K> Default for ListState<K> {
    fn default() -> Self {
        Self {
            selected: HashSet::new(),
            current: None,
            range_anchor: None,
            sort_column: None,
            last_press: None,
            visible_rows: Vec::new(),
            last_window: None,
            scroll_request: ScrollRequest::None,
        }
    }
}

impl<K: RowKey> ListState<K> {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes `row` the only selected row and the current row. The next frame asks
    /// each scroll view around the list to scroll to the row. Call this only for a
    /// change, because the user cannot scroll if it occurs in each frame.
    pub fn select(&mut self, row: K) {
        self.selected = HashSet::from([row.clone()]);
        self.range_anchor = Some(row.clone());
        self.current = Some(CurrentRow {
            key: row,
            position_in_last_frame: None,
        });
        self.scroll_request = ScrollRequest::ShowCurrent;
    }

    /// Removes all rows from the selection. The current row stays.
    pub fn clear_selection(&mut self) {
        self.selected.clear();
    }

    #[must_use]
    pub fn is_selected(&self, row: &K) -> bool {
        self.selected.contains(row)
    }

    /// The keys of the selected rows in the order of `rows`, which are the rows
    /// that the program gives to the list. The order stays the same when the
    /// user sorts the list.
    pub fn selected<'r>(&self, rows: &'r [Row<K>]) -> impl Iterator<Item = &'r K> {
        rows.iter()
            .map(|row| &row.key)
            .filter(|key| self.selected.contains(*key))
    }

    /// The rows that the last frame shows, from the top to the bottom, with the
    /// visible part of each row. Use it to put a control on a row.
    #[must_use]
    pub fn visible_rows(&self) -> &[(K, Rect)] {
        &self.visible_rows
    }

    /// The row that the last frame shows at `position`, with its visible part. `position` is
    /// the position of a pointer event.
    #[must_use]
    pub fn visible_row_at(&self, ctx: &Context, position: Pos2) -> Option<&(K, Rect)> {
        let pixel_center = style::appearance(ctx).scale().pixel_center(position);
        let mut rows = self.visible_rows.iter();
        rows.find(|(_, visible_part)| visible_part.contains(pixel_center))
    }

    /// Asks the next frame to scroll to the current row, as after a new size of the
    /// window. Call this for a different change that can move the row out of the view,
    /// for example a new status line or a new row above it. The list does not scroll if
    /// it does not have the focus, or if the last frame did not show the current row.
    /// If the list has no current row, the list with the focus scrolls to its focus ring,
    /// which is around all rows or around the message of an empty list.
    pub const fn keep_current_visible(&mut self) {
        if matches!(self.scroll_request, ScrollRequest::None) {
            self.scroll_request = ScrollRequest::KeepCurrentVisible;
        }
    }

    /// Asks the next frame to scroll to the current row, also if the last frame did not
    /// show it. Without a row that the user can select, the frame scrolls to the full
    /// list. Call this after the program gives the focus to the list, because the user
    /// must see the focus. As with [`Self::select`], do not call this in each frame.
    pub const fn show_current(&mut self) {
        self.scroll_request = ScrollRequest::ShowCurrent;
    }

    fn was_visible(&self, key: &K) -> bool {
        self.visible_rows.iter().any(|(visible, _)| visible == key)
    }

    fn position_at(&self, rows: &SortedRows<K>, ctx: &Context, place: Pos2) -> Option<usize> {
        // The user presses on a row of the last frame. In this frame, the rows can have
        // different places.
        let (key, _) = self.visible_row_at(ctx, place)?;
        rows.position_of(key)
    }

    fn forget_missing_rows(&mut self, rows: &[Row<K>]) {
        if self.selected.is_empty() {
            return;
        }
        let is_selected = |row: &&Row<K>| self.selected.contains(&row.key);
        if rows.iter().filter(is_selected).count() != self.selected.len() {
            let selected = rows.iter().filter(is_selected);
            self.selected = selected.map(|row| row.key.clone()).collect();
        }
    }

    fn current_position(&self, rows: &SortedRows<K>) -> Option<usize> {
        // The program can remove or disable the current row. The arrow keys must then continue
        // near its old place.
        let begin = self
            .current
            .as_ref()
            .and_then(|current| {
                rows.position_of(&current.key)
                    .or(current.position_in_last_frame)
            })
            .unwrap_or(0);
        rows.first_enabled_from(begin)
            .or_else(|| rows.last_enabled_before(begin))
    }

    fn nearest_enabled_position(&self, rows: &SortedRows<K>, position: usize) -> Option<usize> {
        let below = rows.first_enabled_from(position);
        let above = rows.last_enabled_before(position);
        // The row gets the focus ring, so a row that the user sees has priority.
        below.into_iter().chain(above).min_by_key(|&candidate| {
            let is_hidden = !self.was_visible(&rows.row(candidate).key);
            (is_hidden, candidate.abs_diff(position))
        })
    }

    fn change_selection(
        &mut self,
        rows: &SortedRows<K>,
        position: usize,
        change: SelectionChange,
        fallback_anchor: Option<usize>,
    ) -> SelectionEffect {
        self.set_current(rows, position);
        let key = &rows.row(position).key;
        let selected = match change {
            SelectionChange::MoveOnlyCurrentRow => return SelectionEffect::Unchanged,
            SelectionChange::ReplaceWithRow => {
                self.range_anchor = Some(key.clone());
                HashSet::from([key.clone()])
            }
            SelectionChange::ToggleRow => {
                self.range_anchor = Some(key.clone());
                if !self.selected.remove(key) {
                    self.selected.insert(key.clone());
                }
                return SelectionEffect::Changed;
            }
            SelectionChange::ReplaceWithRange | SelectionChange::AddRange => {
                let anchor = self
                    .range_anchor
                    .as_ref()
                    .and_then(|anchor| rows.position_of(anchor))
                    .or(fallback_anchor)
                    .unwrap_or(position);
                self.range_anchor = Some(rows.row(anchor).key.clone());
                let range = rows.enabled_keys(anchor.min(position)..anchor.max(position) + 1);
                if change == SelectionChange::AddRange {
                    range.chain(self.selected.iter().cloned()).collect()
                } else {
                    range.collect()
                }
            }
        };
        if self.selected == selected {
            return SelectionEffect::Unchanged;
        }
        self.selected = selected;
        SelectionEffect::Changed
    }

    fn set_current(&mut self, rows: &SortedRows<K>, position: usize) {
        self.current = Some(CurrentRow {
            key: rows.row(position).key.clone(),
            position_in_last_frame: Some(position),
        });
    }

    fn apply_keys(
        &mut self,
        input: &InputState,
        rows: &SortedRows<K>,
        mode: SelectionMode,
    ) -> SelectionEffect {
        let mut effect = SelectionEffect::Unchanged;
        for event in &input.events {
            let Some(current_position) = self.current_position(rows) else {
                return effect;
            };
            let (target, change) = match event {
                Event::Key {
                    key: key @ (Key::ArrowUp | Key::ArrowDown),
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    let Some(change) = mode.change_by_arrow_key(*modifiers) else {
                        continue;
                    };
                    let target = if *key == Key::ArrowDown {
                        rows.first_enabled_from(current_position + 1)
                    } else {
                        rows.last_enabled_before(current_position)
                    };
                    (target.unwrap_or(current_position), change)
                }
                Event::Key {
                    key: Key::Space,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if mode == SelectionMode::Multiple && modifiers.command_only() => {
                    (current_position, SelectionChange::ToggleRow)
                }
                Event::Text(text) => {
                    let Some(target) = rows.first_enabled_with(text) else {
                        continue;
                    };
                    (target, SelectionChange::ReplaceWithRow)
                }
                _ => continue,
            };
            effect = effect.or(self.change_selection(rows, target, change, Some(current_position)));
            self.scroll_request = ScrollRequest::ShowCurrent;
            self.last_press = None;
        }
        effect
    }

    fn keep_current_visible_after_resize(&mut self, window: WindowSize) {
        if self.last_window.replace(window) != Some(window) {
            self.keep_current_visible();
        }
    }

    fn must_scroll_to_current(
        &self,
        request: ScrollRequest,
        has_focus: bool,
        current_position: Option<usize>,
    ) -> bool {
        // If the user moved the view away from the current row, the view stays at its place.
        // Without a current row, the focus ring is around the full list, and the user must see
        // it also after a move of the view.
        let was_ring_visible = || {
            current_position.is_none()
                || self
                    .current
                    .as_ref()
                    .is_some_and(|current| self.was_visible(&current.key))
        };
        match request {
            ScrollRequest::None => false,
            ScrollRequest::KeepCurrentVisible => has_focus && was_ring_visible(),
            ScrollRequest::ShowCurrent => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SelectionEffect {
    Unchanged,
    Changed,
}

impl SelectionEffect {
    const fn or(self, other: Self) -> Self {
        match self {
            Self::Unchanged => other,
            Self::Changed => Self::Changed,
        }
    }
}

struct SortedRows<'a, K> {
    rows: &'a [Row<'a, K>],
    sorted_indexes: Option<Vec<usize>>,
    is_list_enabled: bool,
}

impl<'a, K: RowKey> SortedRows<'a, K> {
    fn new(rows: &'a [Row<'a, K>], sort_column: Option<SortColumn>, is_list_enabled: bool) -> Self {
        let sorted_indexes = sort_column.map(|column| {
            let mut indexes: Vec<usize> = (0..rows.len()).collect();
            indexes.sort_by(|&a, &b| rows[a].compare_by(column, &rows[b]));
            indexes
        });
        Self {
            rows,
            sorted_indexes,
            is_list_enabled,
        }
    }

    const fn len(&self) -> usize {
        self.rows.len()
    }

    fn row(&self, position: usize) -> &'a Row<'a, K> {
        let index = self
            .sorted_indexes
            .as_ref()
            .map_or(position, |indexes| indexes[position]);
        &self.rows[index]
    }

    fn position_of(&self, key: &K) -> Option<usize> {
        (0..self.len()).find(|&position| self.row(position).key == *key)
    }

    fn is_enabled(&self, position: usize) -> bool {
        self.is_list_enabled && self.row(position).disabled_reason.is_none()
    }

    fn first_enabled_from(&self, begin: usize) -> Option<usize> {
        (begin..self.len()).find(|&position| self.is_enabled(position))
    }

    fn last_enabled_before(&self, end: usize) -> Option<usize> {
        (0..end.min(self.len()))
            .rev()
            .find(|&position| self.is_enabled(position))
    }

    fn first_enabled_with(&self, typed: &str) -> Option<usize> {
        (0..self.len()).find(|&position| {
            self.row(position).starts_with_typed_letter_or_digit(typed) && self.is_enabled(position)
        })
    }

    fn enabled_keys(&self, positions: Range<usize>) -> impl Iterator<Item = K> {
        positions
            .filter(|&position| self.is_enabled(position))
            .map(|position| self.row(position).key.clone())
    }
}

#[derive(Debug, Clone)]
pub struct ListOutput<K> {
    /// The response of the area with the rows, without the header row. Call its
    /// `request_focus` to give the list the focus.
    pub response: Response,
    /// The row that the user opened with a double press or with `Enter`.
    pub opened: Option<K>,
    /// `true` only when the user changed the selection. A call of
    /// [`ListState::select`] does not count.
    pub is_selection_changed: bool,
}

/// A list, or a table after [`Self::columns`].
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the list to the window"]
pub struct List<'a, K> {
    id: Id,
    rows: &'a [Row<'a, K>],
    empty_message: &'a str,
    table: Option<Table<'a>>,
    selection_mode: SelectionMode,
}

enum Activation {
    MousePress { place: Pos2, modifiers: Modifiers },
    Key(ActivationKey),
}

#[derive(Debug, Clone, Copy)]
enum ActivationKey {
    Space,
    Enter,
}

impl From<ActivationKey> for Key {
    fn from(key: ActivationKey) -> Self {
        match key {
            ActivationKey::Space => Self::Space,
            ActivationKey::Enter => Self::Enter,
        }
    }
}

impl Activation {
    fn last_in(input: &InputState) -> Option<Self> {
        // The keyboard rules remove `Space` and `Enter` from `InputState::events`.
        // The raw input still has them.
        input
            .raw
            .events
            .iter()
            .rev()
            .find_map(|event| match *event {
                Event::PointerButton {
                    pos: place,
                    button: PointerButton::Primary,
                    pressed: true,
                    modifiers,
                } => Some(Self::MousePress { place, modifiers }),
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                    ..
                } => match key {
                    Key::Space => Some(Self::Key(ActivationKey::Space)),
                    Key::Enter => Some(Self::Key(ActivationKey::Enter)),
                    _ => None,
                },
                _ => None,
            })
    }
}

impl<'a, K: RowKey> List<'a, K> {
    /// A list in which the user can select more than one row.
    ///
    /// The list shows `empty_message` when it has no rows. The sentence tells
    /// why the list is empty and what the user can do.
    pub const fn new(id: Id, rows: &'a [Row<'a, K>], empty_message: &'a str) -> Self {
        Self {
            id,
            rows,
            empty_message,
            table: None,
            selection_mode: SelectionMode::Multiple,
        }
    }

    /// The user can select only one row. `Ctrl` and `Shift` do not change a
    /// press, and the list does not use an arrow key with one of them. This is
    /// for a sidebar.
    pub const fn single_selection(mut self) -> Self {
        self.selection_mode = SelectionMode::Single;
        self
    }

    /// Makes the list a table with a header row. `label_title` is the title of
    /// the first column, which has the labels of the rows. A press on a title
    /// sorts the rows by that column.
    pub const fn columns(mut self, label_title: &'a str, columns: &'a [Column<'a>]) -> Self {
        self.table = Some(Table {
            label_title,
            columns,
        });
        self
    }

    /// The list has the full width of `ui`.
    pub fn show(self, ui: &mut Ui, state: &mut ListState<K>) -> ListOutput<K> {
        let ctx = ui.ctx().clone();
        state.forget_missing_rows(self.rows);
        let contents = self.lay_out_contents(ui);
        let area = Area::allocate(ui, &contents, self.table);

        let body = Control::new(self.id, area.uncovered_body)
            .activated_by_enter()
            .with_rows()
            .act_on_press(ui);
        if let Some(pressed_column) = self.show_header(ui, &area, state.sort_column) {
            state.sort_column = Some(pressed_column);
            if body.has_focus {
                state.show_current();
            }
        }
        if body.arrival.is_some() {
            state.show_current();
        }

        let is_enabled = body.state != State::Disabled;
        let rows = SortedRows::new(self.rows, state.sort_column, is_enabled);
        let mut output = ListOutput {
            response: body.response,
            opened: None,
            is_selection_changed: false,
        };
        if body.is_activated
            && let Some(activation) = ctx.input(Activation::last_in)
        {
            self.activate(state, &rows, activation, body.has_focus, &mut output);
        }
        if body.has_focus && is_enabled {
            let effect = ctx.input(|input| state.apply_keys(input, &rows, self.selection_mode));
            output.is_selection_changed |= effect == SelectionEffect::Changed;
        }

        let shows_focus = is_enabled && keys::has_focus(&ctx, self.id);
        let current_position = state.current_position(&rows);
        if (shows_focus || state.current.is_some())
            && let Some(position) = current_position
        {
            state.set_current(&rows, position);
        }
        state.keep_current_visible_after_resize(WindowSize::of(&ctx));
        let request = mem::take(&mut state.scroll_request);
        if state.must_scroll_to_current(request, shows_focus, current_position) {
            scrollbar::scroll_to(ui, area.place_to_show(current_position));
        }

        let row_with_ring = current_position.filter(|_| shows_focus);
        match contents {
            Contents::Rows { .. } => {
                self.show_rows(ui, state, &rows, &area, body.state, row_with_ring);
            }
            Contents::EmptyMessage(message) => {
                state.visible_rows.clear();
                self.show_empty_message(ui, &area, message);
            }
        }
        if shows_focus && row_with_ring.is_none() {
            focus_ring::inside(ui.painter(), area.uncovered_body, Element::NoFill);
        }
        output
    }

    fn lay_out_contents(&self, ui: &Ui) -> Contents {
        if !self.rows.is_empty() {
            return Contents::Rows {
                count: self.rows.len(),
            };
        }
        let ctx = ui.ctx();
        let appearance = style::appearance(ctx);
        let mut job = text::job(ctx, self.empty_message, TextStyle::Body, Role::TextMuted);
        job.wrap.max_width = ui.available_width() - 2.0 * horizontal_padding(&appearance);
        Contents::EmptyMessage(EmptyMessage {
            galley: ctx.fonts_mut(|fonts| fonts.layout_job(job)),
            vertical_padding: appearance.length(Length::Space4),
        })
    }

    fn activate(
        &self,
        state: &mut ListState<K>,
        rows: &SortedRows<K>,
        activation: Activation,
        had_focus: bool,
        output: &mut ListOutput<K>,
    ) {
        let last_press = state.last_press.take();
        let current_position = state.current_position(rows);
        match activation {
            Activation::MousePress { place, modifiers } => {
                output.response.request_focus();
                let Some(position) = state.position_at(rows, &output.response.ctx, place) else {
                    return;
                };
                if !rows.is_enabled(position) {
                    if state.current.is_none()
                        && let Some(nearest) = state.nearest_enabled_position(rows, position)
                    {
                        state.set_current(rows, nearest);
                    }
                    return;
                }
                let change = self.selection_mode.change_by_mouse_press(modifiers);
                // The current row has a ring only while the list has the focus. A
                // range must not start at a row that the user does not see as the
                // current row.
                let fallback_anchor = current_position.filter(|_| had_focus);
                let effect = state.change_selection(rows, position, change, fallback_anchor);
                output.is_selection_changed = effect == SelectionEffect::Changed;

                let row = rows.row(position).key.clone();
                let mut press = MousePress::CannotStartDoublePress;
                if change == SelectionChange::ReplaceWithRow {
                    let ctx = &output.response.ctx;
                    let time_secs = ctx.input(|input| input.time);
                    let max_delay_secs =
                        ctx.options(|options| options.input_options.max_double_click_delay);
                    if last_press.is_some_and(|last| {
                        last.starts_double_press_on(&row, time_secs, max_delay_secs)
                    }) {
                        output.opened = Some(row.clone());
                    } else {
                        press = MousePress::CanStartDoublePress { time_secs };
                    }
                }
                state.last_press = Some(RowPress {
                    row,
                    device: PressDevice::Mouse(press),
                });
            }
            Activation::Key(key) => {
                let Some(position) = current_position else {
                    return;
                };
                let row = rows.row(position).key.clone();
                match key {
                    ActivationKey::Enter => output.opened = Some(row.clone()),
                    ActivationKey::Space => {
                        let change = SelectionChange::ReplaceWithRow;
                        let effect = state.change_selection(rows, position, change, None);
                        output.is_selection_changed = effect == SelectionEffect::Changed;
                    }
                }
                state.last_press = Some(RowPress {
                    row,
                    device: PressDevice::Key(key),
                });
            }
        }
    }

    fn show_header(
        &self,
        ui: &Ui,
        area: &Area,
        sort_column: Option<SortColumn>,
    ) -> Option<SortColumn> {
        let line = area.header.as_ref()?.line();
        ui.painter()
            .rect_filled(line, 0.0, style::color(ui.ctx(), Role::Border));

        let mut pressed_column = None;
        for title in area.titles() {
            let is_sorted = sort_column == Some(title.column);
            let control = title.show(ui, self.id, area.list, is_sorted);
            if control.is_some_and(|control| control.is_activated) {
                pressed_column = Some(title.column);
            }
        }
        pressed_column
    }

    fn show_rows(
        &self,
        ui: &Ui,
        state: &mut ListState<K>,
        rows: &SortedRows<K>,
        area: &Area,
        body_state: State,
        row_with_ring: Option<usize>,
    ) {
        let ctx = ui.ctx();
        let painter = ui.painter().with_clip_rect(area.uncovered_body);
        let view = painter.clip_rect();
        let cursor = ui
            .input(|input| input.pointer.latest_pos())
            .map(|cursor| area.scale.pixel_center(cursor));
        let last_press = state.last_press.as_ref();
        state.visible_rows.clear();
        for position in area.visible_positions(view, rows.len()) {
            let row = rows.row(position);
            let rect = area.row(position);
            let visible_part = rect.intersect(view);
            let is_below_cursor = cursor.is_some_and(|cursor| visible_part.contains(cursor));
            let is_pressed =
                last_press.is_some_and(|press| press.is_held_on(&row.key, ui, is_below_cursor));
            let is_selected = state.is_selected(&row.key);
            let look = if rows.is_enabled(position) {
                RowLook::Enabled {
                    state: match body_state {
                        State::Pressed if is_pressed => EnabledState::Pressed,
                        State::Hover if is_below_cursor => EnabledState::Hover,
                        _ => EnabledState::Default,
                    },
                    is_selected,
                    has_focus: row_with_ring == Some(position),
                }
            } else {
                RowLook::Disabled { is_selected }
            };
            row.paint_in_columns(&painter, rect, &area.columns, look);

            let reason = row.disabled_reason.as_deref();
            audit_control(ctx, &row.label, look.state(), reason);
            if let Some(reason) = reason {
                let place = ui.interact(visible_part, self.id.with(&row.key), Sense::hover());
                Tooltip::new(reason).show(ui, &place);
            }
            state.visible_rows.push((row.key.clone(), visible_part));
        }
    }

    fn show_empty_message(&self, ui: &Ui, area: &Area, message: EmptyMessage) {
        audit::record(ui.ctx(), || Record::Label {
            kind: TextKind::Message,
            text: self.empty_message.to_owned(),
        });
        let painter = ui.painter().with_clip_rect(area.uncovered_body);
        message.paint(&painter, area.body_text_min());
    }
}

struct Title<'a> {
    column: SortColumn,
    text: &'a str,
    target: Rect,
    text_place: Rect,
    align: Align,
}

impl Title<'_> {
    fn show(&self, ui: &Ui, list_id: Id, list_rect: Rect, is_sorted: bool) -> Option<Interaction> {
        let ctx = ui.ctx();
        let is_cut_off_by_window = !self.target.is_positive();
        if is_cut_off_by_window {
            return None;
        }
        let control = Control::new(list_id.with(("header", self.column)), self.target)
            .in_group(list_id.with("header"), is_sorted)
            .act_on_press(ui);
        if control.arrival.is_some() {
            ui.scroll_to_rect(self.target, None);
        }
        audit_control(ctx, self.text, control.state, None);

        let painter = ui.painter().with_clip_rect(list_rect);
        if let Some(fill) = Element::NoFill.fill(ctx, control.state) {
            let radius = style::appearance(ctx).corner_radius();
            painter.rect_filled(self.target, radius, fill);
        }
        let role = match control.state {
            State::Default => Role::TextMuted,
            state => Element::NoFill.text_role(state),
        };
        let width = self.text_place.width();
        let text = text::cut_end(ctx, self.text, TextStyle::Caption, role, width);
        paint_line(&painter, self.text_place, self.align, text, control.state);
        if control.has_focus {
            focus_ring::inside(&painter, self.target, Element::NoFill);
        }
        Some(control)
    }
}

fn horizontal_padding(appearance: &Appearance) -> f32 {
    appearance.length(Length::Space12)
}

enum Contents {
    Rows { count: usize },
    EmptyMessage(EmptyMessage),
}

impl Contents {
    fn height(&self, row_height: f32, scale: GlobalScale) -> f32 {
        match self {
            Self::Rows { count } => *count as f32 * row_height,
            Self::EmptyMessage(message) => scale.round(message.height()).max(row_height),
        }
    }
}

struct EmptyMessage {
    galley: Arc<Galley>,
    vertical_padding: f32,
}

impl EmptyMessage {
    fn height(&self) -> f32 {
        self.galley.size().y + 2.0 * self.vertical_padding
    }

    fn paint(self, painter: &Painter, min: Pos2) {
        let color = style::color(painter.ctx(), Role::TextMuted);
        let text_min = min + vec2(0.0, self.vertical_padding);
        painter.galley(text_min, self.galley, color);
    }
}

struct Header<'a> {
    label_title: &'a str,
    titles: Rect,
    height: f32,
}

impl Header<'_> {
    fn line(&self) -> Rect {
        let bottom = self.titles.top() + self.height;
        Rect::from_min_max(self.titles.left_bottom(), pos2(self.titles.right(), bottom))
    }
}

struct Area<'a> {
    list: Rect,
    header: Option<Header<'a>>,
    uncovered_body: Rect,
    row_height: f32,
    columns: ColumnPlaces<'a>,
    scale: GlobalScale,
}

impl<'a> Area<'a> {
    fn allocate(ui: &mut Ui, contents: &Contents, table: Option<Table<'a>>) -> Self {
        let appearance = style::appearance(ui.ctx());
        let scale = appearance.scale();
        let row_height = appearance.length(Length::SizeRow);
        let header_height = if table.is_some() {
            row_height + appearance.length(Length::LineWidth)
        } else {
            0.0
        };
        let size = vec2(
            ui.available_width(),
            header_height + contents.height(row_height, scale),
        );
        let (_, space) = ui.allocate_space(size);
        let top = scale.round(space.top());
        let list = Rect::from_min_max(
            pos2(scale.round(space.left()), top),
            pos2(scale.round(space.right()), top + size.y),
        );

        // The header row stays at the top of the view until the list ends.
        let header_top = scale
            .round(ui.clip_rect().top())
            .min(list.bottom() - header_height)
            .max(top);
        Self {
            list,
            header: table.map(|table| Header {
                label_title: table.label_title,
                titles: Rect::from_x_y_ranges(list.x_range(), header_top..=header_top + row_height),
                height: header_height,
            }),
            uncovered_body: list.with_min_y(header_top + header_height),
            row_height,
            columns: ColumnPlaces::new(
                ui.ctx(),
                list.x_range(),
                table.map_or(&[][..], |table| table.columns),
            ),
            scale,
        }
    }

    fn titles(&self) -> impl Iterator<Item = Title<'a>> {
        self.header.iter().flat_map(move |header| {
            let titles_y = header.titles.y_range();
            self.columns.titles(header.label_title, self.list, titles_y)
        })
    }

    fn header_height(&self) -> f32 {
        self.header.as_ref().map_or(0.0, |header| header.height)
    }

    fn body_top(&self) -> f32 {
        self.list.top() + self.header_height()
    }

    fn body_text_min(&self) -> Pos2 {
        pos2(self.columns.label_x.min, self.body_top())
    }

    fn row(&self, position: usize) -> Rect {
        let top = self.body_top() + position as f32 * self.row_height;
        Rect::from_min_size(
            pos2(self.list.left(), top),
            vec2(self.list.width(), self.row_height),
        )
    }

    fn place_to_show(&self, current_position: Option<usize>) -> Rect {
        let ring = current_position.map_or_else(
            || self.uncovered_body.with_min_y(self.body_top()),
            |position| self.row(position),
        );
        // The header row covers the top of the view.
        ring.with_min_y(ring.top() - self.header_height())
    }

    fn visible_positions(&self, view: Rect, row_count: usize) -> Range<usize> {
        if !view.is_positive() {
            return 0..0;
        }
        let position_at = |y: f32| ((y - self.body_top()) / self.row_height).max(0.0);
        // The places of the rows have rounding errors. Without this tolerance, a row that is
        // beside the view can count as visible.
        let tolerance = self.scale.half_pixel();
        let begin = position_at(view.top() + tolerance).floor() as usize;
        let end = position_at(view.bottom() - tolerance).ceil() as usize;
        begin.min(row_count)..end.min(row_count)
    }
}

struct ColumnPlaces<'a> {
    gap: f32,
    label_x: Rangef,
    cells: Vec<CellPlace<'a>>,
}

struct CellPlace<'a> {
    column_index: usize,
    column: Column<'a>,
    x: Rangef,
}

impl<'a> ColumnPlaces<'a> {
    fn new(ctx: &Context, list_x: Rangef, columns: &'a [Column<'a>]) -> Self {
        let appearance = style::appearance(ctx);
        let scale = appearance.scale();
        let padding = horizontal_padding(&appearance);
        let gap = appearance.length(Length::Space16);
        let is_wide = WidthClass::of(ctx) == WidthClass::Wide;
        let visible = || {
            columns
                .iter()
                .enumerate()
                .filter(move |(_, column)| is_wide || !column.is_least_important)
        };

        let cells_width: f32 = visible()
            .map(|(_, column)| gap + scale.round(column.width))
            .sum();
        // If the window is too small for all columns, it cuts off the last ones,
        // and the user can still read the labels.
        let min_label_width = if columns.is_empty() {
            0.0
        } else {
            2.0 * appearance.length(Length::Space48)
        };
        let label_width = list_x.span() - 2.0 * padding - cells_width;
        let left = list_x.min + padding;
        let label_x = Rangef::new(left, left + label_width.max(min_label_width));
        let mut right = label_x.max;
        let cells = visible()
            .map(|(column_index, column)| {
                let left = right + gap;
                right = left + scale.round(column.width);
                CellPlace {
                    column_index,
                    column: *column,
                    x: Rangef::new(left, right),
                }
            })
            .collect();
        Self {
            gap,
            label_x,
            cells,
        }
    }

    fn titles(
        &self,
        label_title: &'a str,
        list: Rect,
        titles_y: Rangef,
    ) -> impl Iterator<Item = Title<'a>> {
        let half_gap = self.gap / 2.0;
        let target_end = move |next_cell_index: usize| {
            self.cells
                .get(next_cell_index)
                .map_or(list.right(), |next| next.x.min - half_gap)
        };
        let title_rect = move |x: Rangef| Rect::from_x_y_ranges(x, titles_y);
        let target = move |x: Rangef| title_rect(x).intersect(list);
        let label = Title {
            column: SortColumn::Label,
            text: label_title,
            target: target(Rangef::new(list.left(), target_end(0))),
            text_place: title_rect(self.label_x),
            align: Align::Min,
        };
        let cell_titles = self
            .cells
            .iter()
            .enumerate()
            .map(move |(index, cell)| Title {
                column: SortColumn::Cell {
                    column_index: cell.column_index,
                },
                text: cell.column.title,
                target: target(Rangef::new(cell.x.min - half_gap, target_end(index + 1))),
                text_place: title_rect(cell.x),
                align: cell.column.align(),
            });
        iter::once(label).chain(cell_titles)
    }
}

impl CellPlace<'_> {
    fn paint(&self, painter: &Painter, cell: &Cell, row_y: Rangef, look: RowLook) {
        let ctx = painter.ctx();
        let mut job = text::tabular_numbers(ctx, &cell.text, TextStyle::Body, look.cell_role());
        // egui permits 0.5 points more than this width.
        job.wrap = TextWrapping::truncate_at_width(self.x.span() - 0.5);
        let text = ctx.fonts_mut(|fonts| fonts.layout_job(job));
        let place = Rect::from_x_y_ranges(self.x, row_y);
        paint_line(painter, place, self.column.align(), text, look.state());
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowLook {
    Enabled {
        state: EnabledState,
        is_selected: bool,
        has_focus: bool,
    },
    Disabled {
        is_selected: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnabledState {
    Default,
    Hover,
    Pressed,
}

impl RowLook {
    const fn state(self) -> State {
        match self {
            Self::Enabled { state, .. } => match state {
                EnabledState::Default => State::Default,
                EnabledState::Hover => State::Hover,
                EnabledState::Pressed => State::Pressed,
            },
            Self::Disabled { .. } => State::Disabled,
        }
    }

    const fn is_selected(self) -> bool {
        match self {
            Self::Enabled { is_selected, .. } | Self::Disabled { is_selected } => is_selected,
        }
    }

    const fn element(self) -> Element {
        if self.is_selected() {
            Element::Accent
        } else {
            Element::NoFill
        }
    }

    const fn fill_role(self) -> Option<Role> {
        match self {
            // The mock of the design shows a gray fill for this state, but `Element::fill_role`
            // gives no fill to a disabled element.
            Self::Disabled { is_selected: true } => Some(Role::Fill),
            _ => self.element().fill_role(self.state()),
        }
    }

    const fn label_role(self) -> Role {
        self.element().text_role(self.state())
    }

    const fn cell_role(self) -> Role {
        match self {
            Self::Enabled {
                state: EnabledState::Default,
                is_selected: false,
                ..
            } => Role::TextMuted,
            _ => self.label_role(),
        }
    }

    fn paint_background(self, painter: &Painter, rect: Rect) {
        let ctx = painter.ctx();
        let radius = style::appearance(ctx).corner_radius();
        if let Some(role) = self.fill_role() {
            painter.rect_filled(rect, radius, style::color(ctx, role));
        }
        if let Self::Enabled {
            has_focus: true, ..
        } = self
        {
            focus_ring::inside(painter, rect, self.element());
        }
        // The bar must be above the ring, because it is the second sign of the selection.
        if self.is_selected() {
            self.paint_selection_bar(painter, rect);
        }
    }

    fn paint_selection_bar(self, painter: &Painter, rect: Rect) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        let is_gray =
            matches!(self, Self::Disabled { .. }) || style::window_focus(ctx) == Focus::Unfocused;
        let role = if is_gray {
            Role::BorderStrong
        } else {
            Role::OnAccent
        };
        let bar = Rect::from_min_size(
            rect.min,
            vec2(appearance.length(Length::Space2), rect.height()),
        );
        // We cut the bar out of a rectangle of the full row, so that the bar has the round
        // corners of the row.
        painter.with_clip_rect(bar).rect_filled(
            rect,
            appearance.corner_radius(),
            style::color(ctx, role),
        );
    }
}

fn paint_line(painter: &Painter, place: Rect, align: Align, text: Arc<Galley>, state: State) {
    if !place.is_positive() {
        return;
    }
    let ctx = painter.ctx();
    let scale = style::appearance(ctx).scale();
    let space = place.size() - text.size();
    let left = match align {
        Align::Max => scale.round(place.left() + space.x),
        _ => place.left(),
    };
    let top = place.top() + scale.round(space.y / 2.0);
    let line = Rect::from_min_size(pos2(left, top), text.size());
    painter.galley(line.min, text, style::color(ctx, Role::Text));
    if state == State::Disabled && line.is_positive() {
        dashed::below_label(painter, line);
    }
}

fn audit_control(ctx: &Context, name: &str, state: State, disabled_reason: Option<&str>) {
    audit::record(ctx, || {
        Record::Control(ControlRecord {
            name: ControlName::VisibleLabel(name.to_owned()),
            availability: if state == State::Disabled {
                Availability::Disabled {
                    reason: disabled_reason.map(str::to_owned),
                }
            } else {
                Availability::Enabled
            },
            shortcut: None,
            tooltip: None,
        })
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use egui::epaint::ClippedShape;
    use egui::{Color32, MouseWheelUnit, RawInput, ScrollArea, Shape, UiBuilder, ViewportId};
    use muffin_settings::{Choice, Scale};

    use super::*;
    use crate::controls::scrollbar::ScrollView;
    use crate::style::Appearance;
    use crate::style::tests::{WINDOW, appearance_with, context, window_input};

    const NAMES: [&str; 5] = ["Archive", "Pictures", "Music", "Projects", "Bin"];
    const EMPTY: &str = "There are no folders. Press Ctrl+N to make a folder.";
    const COLUMNS: [Column; 2] = [
        Column::text("Kind", 120.0).least_important(),
        Column::number("Size", 80.0),
    ];
    const CTRL: Modifiers = Modifiers {
        ctrl: true,
        command: true,
        ..Modifiers::NONE
    };
    const CTRL_SHIFT: Modifiers = Modifiers {
        shift: true,
        ..CTRL
    };

    const DISABLED_REASON: &str = "Connect the disk first.";
    const WIDE_WINDOW_WIDTH: f32 = 960.0;
    // With the cursor here, the wheel moves the page around the list. Above the list, it
    // moves the view of the list.
    const PAGE_SCROLLBAR: Pos2 = pos2(WINDOW.x - 2.0, 50.0);
    const SECS_LONGER_THAN_DOUBLE_PRESS: f64 = 1.0;

    struct Window {
        ctx: Context,
        time_secs: f64,
        size: Vec2,
        rows: Vec<Row<'static, usize>>,
        columns: Option<&'static [Column<'static>]>,
        selection_mode: SelectionMode,
        is_list_enabled: bool,
        scroll_area: Option<ListScrollArea>,
        list: ListState<usize>,
    }

    #[derive(Clone, Copy)]
    struct ListScrollArea {
        height: f32,
        space_below_list: f32,
    }

    impl ListScrollArea {
        const fn with_height(height: f32) -> Self {
            Self {
                height,
                space_below_list: 0.0,
            }
        }
    }

    struct Frame {
        opened: Option<usize>,
        is_selection_changed: bool,
        has_focus: bool,
        is_button_activated: bool,
        painted: Painted,
    }

    struct Painted(Vec<ClippedShape>);

    impl Window {
        fn new() -> Self {
            Self::with_appearance(appearance_with(""))
        }

        fn with_appearance(appearance: Appearance) -> Self {
            Self {
                ctx: context(appearance),
                time_secs: 0.0,
                size: WINDOW,
                rows: (0..)
                    .zip(NAMES)
                    .map(|(key, name)| Row::new(key, name))
                    .collect(),
                columns: None,
                selection_mode: SelectionMode::Multiple,
                is_list_enabled: true,
                scroll_area: None,
                list: ListState::new(),
            }
        }

        fn table_with_sizes_in_different_order_than_names() -> Self {
            let mut window = Self::new();
            window.columns = Some(&COLUMNS);
            let sizes = [
                ("9 KB", 9.0),
                ("80 KB", 80.0),
                ("700 KB", 700.0),
                ("5 KB", 5.0),
            ];
            window.rows = window
                .rows
                .into_iter()
                .zip(sizes)
                .map(|(row, (text, size))| {
                    row.cell(Cell::text("Folder")).cell(Cell::value(size, text))
                })
                .collect();
            window
        }

        fn disable(&mut self, key: usize) {
            let row = self.rows.iter_mut().find(|row| row.key == key).unwrap();
            *row = row.clone().disabled(DISABLED_REASON);
        }

        fn enable(&mut self, key: usize) {
            let row = self.rows.iter_mut().find(|row| row.key == key).unwrap();
            row.disabled_reason = None;
        }

        fn run(&mut self, events: Vec<Event>) -> Frame {
            self.run_after(SECS_LONGER_THAN_DOUBLE_PRESS, events)
        }

        fn run_after(&mut self, delay_secs: f64, events: Vec<Event>) -> Frame {
            self.time_secs += delay_secs;
            self.run_with(RawInput {
                time: Some(self.time_secs),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
                events,
                ..window_input()
            })
        }

        fn run_with(&mut self, input: RawInput) -> Frame {
            let ctx = self.ctx.clone();
            let mut frame = None;
            let mut output = ctx.run_ui(input, |ui| {
                let mut list = List::new(Id::unique("list"), &self.rows, EMPTY);
                if let Some(columns) = self.columns {
                    list = list.columns("Name", columns);
                }
                if self.selection_mode == SelectionMode::Single {
                    list = list.single_selection();
                }
                let place = Rect::from_min_size(
                    Pos2::ZERO,
                    vec2(
                        self.size.x,
                        self.scroll_area.map_or(self.size.y, |area| area.height),
                    ),
                );
                let state = &mut self.list;
                let mut content = ui.new_child(UiBuilder::new().max_rect(place));
                if !self.is_list_enabled {
                    content.disable();
                }
                let output = if let Some(area) = self.scroll_area {
                    ScrollArea::vertical()
                        .auto_shrink(false)
                        .show(&mut content, |ui| {
                            let output = list.show(ui, state);
                            ui.allocate_space(vec2(1.0, area.space_below_list));
                            output
                        })
                        .inner
                } else {
                    list.show(&mut content, state)
                };
                let button = Rect::from_min_size(pos2(500.0, 360.0), vec2(80.0, 28.0));
                let button = Control::new(Id::unique("button"), button)
                    .primary()
                    .act_on_press(ui);
                frame = Some(Frame {
                    opened: output.opened,
                    is_selection_changed: output.is_selection_changed,
                    has_focus: keys::has_focus(ui.ctx(), output.response.id),
                    is_button_activated: button.is_activated,
                    painted: Painted(Vec::new()),
                });
            });
            let shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            Frame {
                painted: Painted(shapes),
                ..frame.unwrap()
            }
        }

        fn key(&mut self, key: Key) -> Frame {
            self.key_with(key, Modifiers::NONE)
        }

        fn key_with(&mut self, key: Key, modifiers: Modifiers) -> Frame {
            let frame = self.run(vec![key_event(key, modifiers, true)]);
            self.run(vec![key_event(key, modifiers, false)]);
            frame
        }

        fn settle(&mut self) -> Frame {
            // The scroll area of egui moves its contents only some frames after a request.
            for _ in 0..4 {
                self.run(vec![]);
            }
            self.run(vec![])
        }

        fn turn_wheel_up(&mut self, lines: f32) {
            self.run(vec![Event::PointerMoved(pos2(20.0, 20.0))]);
            self.run(vec![wheel_event(lines)]);
            self.settle();
        }

        fn turn_wheel_down(&mut self, lines: f32) {
            self.turn_wheel_up(-lines);
        }

        fn type_text(&mut self, text: &str) -> Frame {
            self.run(vec![Event::Text(text.to_owned())])
        }

        fn place(&self, key: usize) -> Rect {
            let (_, rect) = self
                .list
                .visible_rows()
                .iter()
                .find(|(row, _)| *row == key)
                .unwrap_or_else(|| panic!("row {key} is not visible"));
            *rect
        }

        fn click(&mut self, key: usize, modifiers: Modifiers) -> Frame {
            let position = self.place(key).center();
            self.click_at(position, modifiers)
        }

        fn click_at(&mut self, position: Pos2, modifiers: Modifiers) -> Frame {
            let frame = self.run(vec![
                Event::PointerMoved(position),
                button(position, modifiers, true),
            ]);
            self.run(vec![button(position, modifiers, false)]);
            frame
        }

        fn selected(&self) -> Vec<usize> {
            self.list.selected(&self.rows).copied().collect()
        }

        fn current(&self) -> Option<usize> {
            self.list.current.as_ref().map(|current| current.key)
        }

        fn visible_keys(&self) -> Vec<usize> {
            self.list
                .visible_rows()
                .iter()
                .map(|(key, _)| *key)
                .collect()
        }

        fn color(&self, role: Role) -> Color32 {
            style::appearance(&self.ctx).color(role, Focus::Focused)
        }
    }

    impl Painted {
        fn fill(&self, rect: Rect) -> Option<Color32> {
            self.0.iter().find_map(|shape| match &shape.shape {
                Shape::Rect(fill)
                    if fill.rect == rect
                        && fill.stroke.width == 0.0
                        && shape.clip_rect != selection_bar(rect) =>
                {
                    Some(fill.fill)
                }
                _ => None,
            })
        }

        fn selection_bar(&self, row: Rect) -> Option<Color32> {
            self.0.iter().find_map(|shape| match &shape.shape {
                Shape::Rect(fill) if shape.clip_rect == selection_bar(row) && fill.rect == row => {
                    Some(fill.fill)
                }
                _ => None,
            })
        }

        fn rings(&self) -> Vec<(Rect, Color32)> {
            let rings = self.0.iter().filter_map(|shape| match &shape.shape {
                Shape::Rect(ring) if ring.stroke.width == 2.0 => {
                    Some((ring.rect, ring.stroke.color))
                }
                _ => None,
            });
            rings.collect()
        }

        fn text(&self, text: &str) -> (Rect, Color32) {
            self.0
                .iter()
                .find_map(|shape| match &shape.shape {
                    Shape::Text(shape) if shape.galley.text() == text => Some((
                        Rect::from_min_size(shape.pos, shape.galley.size()),
                        shape.galley.job.sections[0].format.color,
                    )),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("the text {text:?} is not in the window"))
        }

        fn has_text(&self, text: &str) -> bool {
            self.0.iter().any(
                |shape| matches!(&shape.shape, Shape::Text(shape) if shape.galley.text() == text),
            )
        }

        fn dashes(&self) -> Vec<Rect> {
            let meshes = self.0.iter().filter_map(|shape| match &shape.shape {
                Shape::Mesh(mesh) => Some(mesh.calc_bounds()),
                _ => None,
            });
            meshes.collect()
        }
    }

    fn selection_bar(row: Rect) -> Rect {
        Rect::from_min_size(row.min, vec2(2.0, row.height()))
    }

    fn notes(count: usize) -> Vec<Row<'static, usize>> {
        (0..count)
            .map(|key| Row::new(key, format!("Note {key}")))
            .collect()
    }

    fn wheel_event(lines_up: f32) -> Event {
        Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, lines_up),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }
    }

    fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
        Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    fn button(pos: Pos2, modifiers: Modifiers, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers,
        }
    }

    #[test]
    fn given_rows_when_shown_then_sizes_of_the_design() {
        let mut window = Window::new();
        window.rows[1] = Row::new(1, "Pictures").icon(Icon::Folder);

        let frame = window.run(vec![]);

        for (position, name) in (0u8..).zip(NAMES) {
            let row = window.place(position.into());
            let top = 28.0 * f32::from(position);
            assert_eq!(row, Rect::from_x_y_ranges(0.0..=640.0, top..=top + 28.0));
            let (text, _) = frame.painted.text(name);
            let left = if name == "Pictures" { 36.0 } else { 12.0 };
            assert_eq!((text.min, text.height()), (pos2(left, top + 4.0), 20.0));
        }
    }

    #[test]
    fn given_scale_when_shown_then_rows_and_text_on_full_display_pixels() {
        let mut appearance = appearance_with("");
        appearance.settings.scale = Scale::Percent125;
        let mut window = Window::with_appearance(appearance);
        window.run(vec![]);

        let frame = window.run(vec![]);

        let row = window.place(3);
        assert_eq!((row.top() * 1.25, row.height() * 1.25), (105.0, 35.0));
        let text = frame.painted.text("Projects").0.min * 1.25;
        assert_eq!(text, text.round());
    }

    struct RowColors {
        fill: Option<Role>,
        text: Role,
        bar: Option<Role>,
        ring: Option<Role>,
    }

    fn assert_row_painted(is_window_focused: bool, look: RowLook, colors: &RowColors) {
        let rect = Rect::from_min_size(pos2(8.0, 8.0), vec2(120.0, 28.0));
        let window = Window::new();
        let input = RawInput {
            focused: is_window_focused,
            ..window_input()
        };
        let mut output = window.ctx.run_ui(input, |ui| {
            Row::new(0, "Pictures").paint(ui.painter(), rect, look);
        });
        let painted = Painted(mem::take(&mut output.shapes));
        output.drop_without_applying_deltas();

        let color = |role| window.color(role);
        let case = format!("{look:?} with window focus {is_window_focused}");
        assert_eq!(painted.fill(rect), colors.fill.map(color), "{case}");
        assert_eq!(painted.text("Pictures").1, color(colors.text), "{case}");
        assert_eq!(painted.selection_bar(rect), colors.bar.map(color), "{case}");
        let rings: Vec<_> = colors
            .ring
            .map(|role| (rect, color(role)))
            .into_iter()
            .collect();
        assert_eq!(painted.rings(), rings, "{case}");
        let dashes = painted.dashes();
        if matches!(look, RowLook::Disabled { .. }) {
            let label = painted.text("Pictures").0;
            assert_eq!(dashes.len(), 1, "{case}");
            assert_eq!(dashes[0].bottom(), label.bottom(), "{case}");
            assert_eq!((dashes[0].left(), dashes[0].height()), (label.left(), 1.0));
        } else {
            assert!(dashes.is_empty(), "{case}");
        }
    }

    #[test]
    fn given_each_state_when_row_painted_then_colors_of_the_design() {
        use Role::{
            Accent, AccentBorder, AccentHover, AccentPressed, BorderStrong, Fill, FillHover,
            FillPressed, OnAccent, Text, TextDisabled,
        };
        let normal = [
            (EnabledState::Default, None),
            (EnabledState::Hover, Some(Fill)),
            (EnabledState::Pressed, Some(FillHover)),
        ];
        let selected = [
            (EnabledState::Default, Some(Accent)),
            (EnabledState::Hover, Some(AccentHover)),
            (EnabledState::Pressed, Some(AccentPressed)),
        ];
        let selected_without_focus = [
            (EnabledState::Default, Some(Fill)),
            (EnabledState::Hover, Some(FillHover)),
            (EnabledState::Pressed, Some(FillPressed)),
        ];
        for (is_window_focused, is_selected, text, bar, ring, fills) in [
            (true, false, Text, None, AccentBorder, normal),
            (true, true, OnAccent, Some(OnAccent), OnAccent, selected),
            (false, false, Text, None, BorderStrong, normal),
            (
                false,
                true,
                Text,
                Some(BorderStrong),
                Text,
                selected_without_focus,
            ),
        ] {
            for (state, fill) in fills {
                for has_focus in [false, true] {
                    let look = RowLook::Enabled {
                        state,
                        is_selected,
                        has_focus,
                    };
                    let colors = RowColors {
                        fill,
                        text,
                        bar,
                        ring: has_focus.then_some(ring),
                    };
                    assert_row_painted(is_window_focused, look, &colors);
                }
            }
            let disabled_colors = RowColors {
                fill: is_selected.then_some(Fill),
                text: TextDisabled,
                bar: is_selected.then_some(BorderStrong),
                ring: None,
            };
            let look = RowLook::Disabled { is_selected };
            assert_row_painted(is_window_focused, look, &disabled_colors);
        }
    }

    #[test]
    fn given_press_when_button_still_down_then_row_selected_and_list_has_focus() {
        let mut window = Window::new();
        window.run(vec![]);
        let place = window.place(2);
        let position = place.center();

        let press = window.run(vec![
            Event::PointerMoved(position),
            button(position, Modifiers::NONE, true),
        ]);

        assert!(press.is_selection_changed && press.has_focus);
        assert_eq!(window.selected(), [2]);
        assert_eq!(
            press.painted.fill(place),
            Some(window.color(Role::AccentPressed))
        );
        assert_eq!(
            press.painted.rings(),
            [(place, window.color(Role::OnAccent))]
        );

        let release = window.run(vec![button(position, Modifiers::NONE, false)]);

        assert!(!release.is_selection_changed);
        assert_eq!(release.opened, None);
        assert_eq!(window.selected(), [2]);
        assert_eq!(
            release.painted.fill(place),
            Some(window.color(Role::AccentHover))
        );
    }

    #[test]
    fn given_cursor_when_above_a_row_then_only_that_row_has_the_hover_fill() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.run(vec![]);
        let position = window.place(1).center();

        let frame = window.run(vec![Event::PointerMoved(position)]);

        assert_eq!(
            frame.painted.fill(window.place(1)),
            Some(window.color(Role::Fill))
        );
        for key in [0, 2, 3] {
            assert_eq!(frame.painted.fill(window.place(key)), None);
        }
        assert_eq!(frame.painted.text("80 KB").1, window.color(Role::Text));
        assert_eq!(frame.painted.text("9 KB").1, window.color(Role::TextMuted));
        assert_eq!(frame.painted.text("Archive").1, window.color(Role::Text));
    }

    #[test]
    fn given_held_button_when_cursor_goes_to_a_different_row_then_no_row_is_pressed() {
        let mut window = Window::new();
        window.run(vec![]);
        let [first, second] = [0, 1].map(|key| window.place(key));
        window.run(vec![
            Event::PointerMoved(first.center()),
            button(first.center(), Modifiers::NONE, true),
        ]);

        let away = window.run(vec![Event::PointerMoved(second.center())]);
        let back = window.run(vec![Event::PointerMoved(first.center())]);

        assert_eq!(away.painted.fill(first), Some(window.color(Role::Accent)));
        assert_eq!(away.painted.fill(second), None);
        assert_eq!(
            back.painted.fill(first),
            Some(window.color(Role::AccentPressed))
        );
        assert_eq!(window.selected(), [0]);
    }

    #[test]
    fn given_press_near_an_edge_when_cursor_moves_in_the_same_frame_then_neighbor_not_selected() {
        let mut window = Window::new();
        window.run(vec![]);
        let row = window.place(1);
        for (position, moved, expected) in [
            (row.center_bottom() - vec2(0.0, 1.0), 4.0, 1),
            (row.center_bottom(), -4.0, 2),
            (row.center_top(), -4.0, 1),
        ] {
            window.run(vec![Event::PointerMoved(position)]);
            window.run(vec![
                button(position, Modifiers::NONE, true),
                Event::PointerMoved(position + vec2(0.0, moved)),
            ]);
            window.run(vec![button(position, Modifiers::NONE, false)]);

            assert_eq!(window.selected(), [expected], "press at {position}");
        }
    }

    #[test]
    fn given_each_scale_when_first_or_last_pixel_of_a_row_used_then_that_row_reacts() {
        let list_id = Id::unique("list");
        let rows = notes(60);
        let size_for_30_rows = vec2(400.0, 845.0);
        // The places of the rows have rounding errors that depend on the space above them.
        let spaces = (0u8..5).map(f32::from);
        for (&scale, space_above) in Scale::ALL
            .iter()
            .flat_map(|scale| spaces.clone().map(move |pixels| (scale, pixels)))
        {
            let factor = scale.factor();
            let mut appearance = appearance_with("");
            appearance.settings.scale = scale;
            let hover = appearance.color(Role::Fill, Focus::Focused);
            let ctx = context(appearance);
            let show = |list: &mut ListState<usize>, events| {
                let input = RawInput {
                    events,
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_for_30_rows * factor)),
                    ..window_input()
                };
                let mut output = ctx.run_ui(input, |ui| {
                    ui.spacing_mut().item_spacing = Vec2::ZERO;
                    ui.allocate_space(vec2(50.0, space_above / factor));
                    let view = ScrollView::vertical("rows").part_of(list_id);
                    view.show(ui, |ui| List::new(list_id, &rows, EMPTY).show(ui, list));
                });
                let shapes = mem::take(&mut output.shapes);
                output.drop_without_applying_deltas();
                shapes
            };
            let mut list = ListState::new();
            let [first, last, between] = [0, 59, 21];
            for selected_row in [first, last, between] {
                list.select(selected_row);
                show(&mut list, vec![]);
                show(&mut list, vec![]);
                let visible_rows = list.visible_rows().to_vec();
                assert!(visible_rows.len() >= 30, "{scale:?}, {space_above}");
                let first_row = visible_rows[0].0;
                for (row, place) in visible_rows {
                    let first_pixel = (place.top() * factor).round();
                    let last_pixel = (place.bottom() * factor).round() - 1.0;
                    for y in [first_pixel, last_pixel] {
                        if row == first_row && y == first_pixel {
                            // This pixel is at the edge of the view, and egui does not always
                            // give the mouse to the list there. Then no row reacts.
                            continue;
                        }
                        let case = format!("{scale:?}, {space_above}, row {row}, {y}");
                        let position = pos2(30.0, y);
                        list.clear_selection();
                        let shapes = show(&mut list, vec![Event::PointerMoved(position)]);
                        let hovered: Vec<_> = shapes
                            .iter()
                            .filter_map(|shape| match &shape.shape {
                                Shape::Rect(fill) if fill.fill == hover => {
                                    Some(fill.rect.intersect(shape.clip_rect))
                                }
                                _ => None,
                            })
                            .collect();
                        assert_eq!(hovered, [place], "{case}");

                        show(&mut list, vec![button(position, Modifiers::NONE, true)]);
                        let selected: Vec<_> = list.selected(&rows).copied().collect();
                        assert_eq!(selected, [row], "{case}");
                        show(&mut list, vec![button(position, Modifiers::NONE, false)]);
                    }
                }
            }
        }
    }

    #[test]
    fn given_rows_that_move_when_pressed_then_row_that_the_user_saw_selected() {
        let mut window = Window::new();
        window.run(vec![]);
        let position = window.place(1).center();
        window.run(vec![Event::PointerMoved(position)]);

        window.rows.insert(0, Row::new(9, "New"));
        window.run(vec![button(position, Modifiers::NONE, true)]);

        assert_eq!(window.selected(), [1]);
    }

    #[test]
    fn given_ctrl_when_rows_pressed_then_each_row_added_or_removed() {
        let mut window = Window::new();
        window.run(vec![]);
        window.click(3, Modifiers::NONE);
        window.click(0, CTRL);
        assert_eq!(window.selected(), [0, 3]);

        window.click(3, CTRL);
        assert_eq!(window.selected(), [0]);

        window.click(4, Modifiers::NONE);
        assert_eq!(window.selected(), [4]);
    }

    #[test]
    fn given_selected_rows_when_read_then_in_the_order_of_the_program() {
        let mut window = Window::new();
        window.rows.reverse();
        window.run(vec![]);

        for key in [0, 4, 1, 3] {
            window.click(key, CTRL);
        }

        assert_eq!(window.selected(), [4, 3, 1, 0]);
    }

    #[test]
    fn given_shift_when_row_pressed_then_all_rows_between_two_rows_selected() {
        let mut window = Window::new();
        window.disable(2);
        window.run(vec![]);
        window.click(1, Modifiers::NONE);

        window.click(3, Modifiers::SHIFT);
        assert_eq!(window.selected(), [1, 3]);
        window.click(0, Modifiers::SHIFT);
        assert_eq!(window.selected(), [0, 1]);

        window.click(4, CTRL);
        window.click(3, CTRL_SHIFT);
        assert_eq!(window.selected(), [0, 1, 3, 4]);
    }

    #[test]
    fn given_no_selection_when_row_pressed_with_shift_then_only_that_row_selected() {
        let mut window = Window::new();
        window.run(vec![]);

        window.click(3, Modifiers::SHIFT);
        assert_eq!(window.selected(), [3]);

        let mut window = Window::new();
        window.run(vec![]);
        window.key(Key::Tab);
        window.click(3, Modifiers::SHIFT);
        assert_eq!(window.selected(), [0, 1, 2, 3]);
    }

    #[test]
    fn given_disabled_list_when_used_then_no_change_and_same_rows_after_that() {
        let mut window = Window::new();
        window.run(vec![]);
        window.click(2, Modifiers::NONE);

        window.is_list_enabled = false;
        window.run(vec![]);
        let press = window.click(3, Modifiers::NONE);
        window.key(Key::ArrowDown);
        window.key(Key::Enter);

        assert!(!press.is_selection_changed && press.painted.rings().is_empty());
        assert_eq!(press.painted.fill(window.place(3)), None);
        assert_eq!(
            press.painted.text("Projects").1,
            window.color(Role::TextDisabled)
        );
        assert_eq!((window.current(), window.selected()), (Some(2), vec![2]));
        window.is_list_enabled = true;
        window.run(vec![]);
        window.click(3, CTRL);
        assert_eq!(window.selected(), [2, 3]);
    }

    #[test]
    fn given_single_selection_when_ctrl_or_shift_is_down_then_one_row_selected() {
        let mut window = Window::new();
        window.selection_mode = SelectionMode::Single;
        window.run(vec![]);
        window.click(0, Modifiers::NONE);

        for modifiers in [CTRL, Modifiers::SHIFT, CTRL_SHIFT] {
            for key in [2, 3] {
                window.click(key, modifiers);
                assert_eq!(window.selected(), [key], "{modifiers:?}");
            }
            window.key_with(Key::ArrowUp, modifiers);
            window.key_with(Key::Space, modifiers);
            assert_eq!(window.selected(), [3], "{modifiers:?}");
        }
        window.key(Key::ArrowUp);
        assert_eq!(window.selected(), [2]);
    }

    #[test]
    fn given_arrow_keys_when_pressed_then_selection_moves_past_disabled_rows() {
        let mut window = Window::new();
        window.disable(0);
        window.disable(2);
        window.run(vec![]);
        window.key(Key::Tab);
        assert_eq!((window.current(), window.selected()), (Some(1), vec![]));

        for (key, expected) in [
            (Key::ArrowDown, 3),
            (Key::ArrowDown, 4),
            (Key::ArrowDown, 4),
            (Key::ArrowUp, 3),
            (Key::ArrowUp, 1),
            (Key::ArrowUp, 1),
        ] {
            window.key(key);
            assert_eq!(window.selected(), [expected]);
            assert_eq!(window.current(), Some(expected));
        }
    }

    #[test]
    fn given_ctrl_and_shift_when_keys_pressed_then_selection_as_with_the_mouse() {
        let mut window = Window::new();
        window.run(vec![]);
        window.key(Key::Tab);
        window.key(Key::Space);
        assert_eq!(window.selected(), [0]);

        window.key_with(Key::ArrowDown, CTRL);
        window.key_with(Key::ArrowDown, CTRL);
        assert_eq!((window.current(), window.selected()), (Some(2), vec![0]));
        window.key_with(Key::Space, CTRL);
        assert_eq!(window.selected(), [0, 2]);

        window.key_with(Key::ArrowDown, CTRL_SHIFT);
        assert_eq!(window.selected(), [0, 2, 3]);
        window.key_with(Key::ArrowDown, Modifiers::SHIFT);
        assert_eq!(window.selected(), [2, 3, 4]);
        window.key_with(Key::ArrowUp, Modifiers::SHIFT);
        assert_eq!(window.selected(), [2, 3]);
        window.key(Key::ArrowUp);
        assert_eq!(window.selected(), [2]);
    }

    #[test]
    fn given_no_selection_when_shift_and_arrow_pressed_then_range_starts_at_the_focus() {
        let mut window = Window::new();
        window.run(vec![]);
        window.key(Key::Tab);

        window.key_with(Key::ArrowDown, Modifiers::SHIFT);

        assert_eq!(window.selected(), [0, 1]);
    }

    #[test]
    fn given_typed_letter_when_rows_start_with_it_then_first_enabled_one_selected() {
        let mut window = Window::new();
        window.run(vec![]);
        window.type_text("p");
        assert!(window.selected().is_empty());
        window.key(Key::Tab);

        for (typed, expected) in [("p", 1), ("p", 1), ("M", 2), ("x", 2), ("b", 4)] {
            window.type_text(typed);
            assert_eq!(window.selected(), [expected], "{typed}");
        }

        window.disable(1);
        window.type_text("P");
        assert_eq!(window.selected(), [3]);
    }

    #[test]
    fn given_two_presses_when_fast_and_on_one_row_then_row_opened() {
        let mut window = Window::new();
        window.run(vec![]);
        let press = |window: &mut Window, key: usize, modifiers, delay_secs: f64| {
            let position = window.place(key).center();
            let down = vec![
                Event::PointerMoved(position),
                button(position, modifiers, true),
            ];
            let frame = window.run_after(delay_secs, down);
            window.run_after(0.0, vec![button(position, modifiers, false)]);
            frame.opened
        };
        for (key, modifiers, delay_secs, opened) in [
            (1, Modifiers::NONE, 9.0, None),
            (1, Modifiers::NONE, 0.1, Some(1)),
            (1, Modifiers::NONE, 0.1, None),
            (2, Modifiers::NONE, 0.2, None),
            (2, Modifiers::NONE, 0.4, None),
            (2, CTRL, 0.2, None),
            (2, Modifiers::NONE, 0.2, None),
            (2, Modifiers::NONE, 0.2, Some(2)),
        ] {
            let result = press(&mut window, key, modifiers, delay_secs);
            assert_eq!(result, opened, "row {key} after {delay_secs} s");
        }
        assert_eq!(window.selected(), [2]);
    }

    #[test]
    fn given_key_between_two_presses_when_row_pressed_again_then_not_opened() {
        let mut window = Window::new();
        window.run(vec![]);
        let place = window.place(1);
        let position = place.center();

        window.run(vec![
            Event::PointerMoved(position),
            button(position, Modifiers::NONE, true),
        ]);
        let arrow = window.run_after(0.05, vec![key_event(Key::ArrowDown, Modifiers::NONE, true)]);
        assert_eq!(arrow.painted.fill(place), None);
        window.run_after(0.05, vec![button(position, Modifiers::NONE, false)]);
        let press = window.run_after(0.05, vec![button(position, Modifiers::NONE, true)]);

        assert_eq!(press.opened, None);
        assert_eq!(window.selected(), [1]);
    }

    #[test]
    fn given_enter_when_list_has_focus_then_current_row_opened_and_not_the_primary_button() {
        let mut window = Window::new();
        window.run(vec![]);
        let without_focus = window.key(Key::Enter);
        assert_eq!(without_focus.opened, None);
        assert!(without_focus.is_button_activated);

        window.key(Key::Tab);
        window.key(Key::ArrowDown);
        let press = window.run(vec![key_event(Key::Enter, Modifiers::NONE, true)]);
        let mut repeat = key_event(Key::Enter, Modifiers::NONE, true);
        if let Event::Key { repeat, .. } = &mut repeat {
            *repeat = true;
        }
        let held = window.run(vec![repeat]);
        let release = window.run(vec![key_event(Key::Enter, Modifiers::NONE, false)]);

        assert_eq!(
            [&press, &held, &release].map(|frame| (frame.opened, frame.is_button_activated)),
            [(Some(1), false), (None, false), (None, false)]
        );
        let place = window.place(1);
        assert_eq!(
            [press, held, release].map(|frame| frame.painted.fill(place)),
            [Role::AccentPressed, Role::AccentPressed, Role::Accent]
                .map(|role| Some(window.color(role)))
        );
    }

    #[test]
    fn given_disabled_row_when_used_with_the_mouse_then_no_state_and_a_tooltip_with_the_reason() {
        let mut window = Window::new();
        window.disable(1);
        window.run(vec![]);
        let place = window.place(1);

        let press = window.click(1, Modifiers::NONE);
        window.run(vec![]);
        let rest = window.run(vec![]);

        assert!(press.has_focus && !press.is_selection_changed);
        assert_eq!(press.opened, None);
        assert_eq!(press.painted.fill(place), None);
        assert_eq!(rest.painted.fill(place), None);
        assert!(window.selected().is_empty());
        assert_eq!(rest.painted.rings()[0].0, window.place(2));
        let (reason, _) = rest.painted.text(DISABLED_REASON);
        assert!(reason.top() > place.bottom(), "{reason}");
    }

    #[test]
    fn given_disabled_row_in_scrolled_list_when_pressed_then_ring_on_a_row_near_it() {
        let lines_until_row_21_visible = 13.0;
        let lines_until_row_20_is_last = 12.0;
        for (lines, nearest) in [
            (lines_until_row_21_visible, 21),
            (lines_until_row_20_is_last, 19),
        ] {
            let mut window = Window::new();
            window.scroll_area = Some(ListScrollArea::with_height(100.0));
            window.rows = notes(100);
            window.disable(20);
            window.run(vec![]);
            window.turn_wheel_down(lines);
            let visible_before = window.visible_keys();

            let press = window.click(20, Modifiers::NONE);
            let frame = window.settle();

            assert!(press.has_focus && !press.is_selection_changed);
            assert_eq!(window.current(), Some(nearest));
            assert_eq!(
                frame.painted.rings(),
                [(window.place(nearest), window.color(Role::AccentBorder))]
            );
            assert_eq!(window.visible_keys(), visible_before);
            assert!(window.selected().is_empty());

            window.key(Key::ArrowUp);
            let current = window.current();
            window.click(20, Modifiers::NONE);
            assert_eq!(window.current(), current);
        }
    }

    #[test]
    fn given_row_with_focus_when_removed_or_disabled_then_next_row_continues() {
        let mut window = Window::new();
        window.run(vec![]);
        window.click(2, Modifiers::NONE);

        window.rows.remove(2);
        let frame = window.run(vec![]);
        assert!(frame.has_focus);
        assert_eq!((window.current(), window.selected()), (Some(3), vec![]));
        assert!(!window.list.is_selected(&2));
        assert_eq!(
            frame.painted.rings(),
            [(window.place(3), window.color(Role::AccentBorder))]
        );

        window.disable(3);
        window.run(vec![]);
        assert_eq!(window.current(), Some(4));
        window.disable(4);
        window.run(vec![]);
        assert_eq!(window.current(), Some(1));

        window.click(0, Modifiers::NONE);
        window.disable(0);
        window.run(vec![]);
        assert_eq!((window.current(), window.selected()), (Some(1), vec![0]));
        window.enable(0);
        window.key(Key::ArrowUp);
        assert_eq!(window.current(), Some(0));
    }

    #[test]
    fn given_last_row_when_removed_then_empty_list_keeps_the_focus() {
        let mut window = Window::new();
        window.run(vec![]);
        window.click(4, Modifiers::NONE);

        let rows = mem::take(&mut window.rows);
        let empty = window.run(vec![]);
        window.key(Key::ArrowDown);
        window.key(Key::Enter);

        assert!(empty.has_focus);
        let (message, color) = empty.painted.text(EMPTY);
        assert_eq!(message.min, pos2(12.0, 4.0));
        assert_eq!(color, window.color(Role::TextMuted));
        let body = Rect::from_min_size(Pos2::ZERO, vec2(640.0, 28.0));
        assert_eq!(
            empty.painted.rings(),
            [(body, window.color(Role::AccentBorder))]
        );

        window.rows = rows;
        window.key(Key::ArrowUp);
        assert_eq!(window.selected(), [3]);
    }

    #[test]
    fn given_table_when_shown_then_header_row_and_columns_of_the_design() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.size.x = WIDE_WINDOW_WIDTH;

        let frame = window.run(vec![]);

        let line_below_titles = Rect::from_x_y_ranges(0.0..=WIDE_WINDOW_WIDTH, 28.0..=29.0);
        assert_eq!(
            frame.painted.fill(line_below_titles),
            Some(window.color(Role::Border))
        );
        assert_eq!(window.place(0).top(), 29.0);
        let muted = window.color(Role::TextMuted);
        for title in ["Name", "Kind", "Size"] {
            let (place, color) = frame.painted.text(title);
            assert_eq!((place.top(), place.height(), color), (6.0, 16.0, muted));
        }
        let kind_x = Rangef::new(732.0, 852.0);
        let size_x = Rangef::new(868.0, 948.0);
        assert_eq!(frame.painted.text("Name").0.left(), 12.0);
        assert_eq!(frame.painted.text("Kind").0.left(), kind_x.min);
        assert_eq!(frame.painted.text("Folder").0.left(), kind_x.min);
        assert_eq!(size_x.min - kind_x.max, 16.0);
        for number in ["Size", "9 KB", "700 KB"] {
            let right = frame.painted.text(number).0.right();
            assert!(
                (size_x.max - 1.0..=size_x.max + 0.6).contains(&right),
                "{number}: {right}"
            );
        }
    }

    #[test]
    fn given_selected_row_when_shown_then_its_cells_have_the_color_of_its_label() {
        for (focused, fill, text) in [
            (true, Role::Accent, Role::OnAccent),
            (false, Role::Fill, Role::Text),
        ] {
            let mut window = Window::table_with_sizes_in_different_order_than_names();
            window.run(vec![]);
            window.click(1, Modifiers::NONE);

            let frame = window.run_with(RawInput {
                time: Some(window.time_secs + SECS_LONGER_THAN_DOUBLE_PRESS),
                focused,
                events: vec![Event::PointerGone],
                ..window_input()
            });

            assert_eq!(
                frame.painted.fill(window.place(1)),
                Some(window.color(fill))
            );
            assert_eq!(frame.painted.text("80 KB").1, window.color(text));
            assert_eq!(frame.painted.text("9 KB").1, window.color(Role::TextMuted));
        }
    }

    #[test]
    fn given_numbers_in_cells_when_shown_then_each_digit_has_the_same_width() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        for (key, text) in [(0, "111"), (1, "000")] {
            window.rows[key] = Row::new(key, NAMES[key])
                .cell(Cell::text("Folder"))
                .cell(Cell::value(1.0, text));
        }

        let frame = window.run(vec![]);

        assert_eq!(
            frame.painted.text("111").0.width(),
            frame.painted.text("000").0.width()
        );
    }

    #[test]
    fn given_disabled_row_of_a_table_when_shown_then_dashed_line_below_each_text() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.size.x = WIDE_WINDOW_WIDTH;
        window.disable(1);
        window.run(vec![]);
        let row = window.place(1);

        let frame = window.run(vec![Event::PointerMoved(row.center())]);

        assert_eq!(frame.painted.fill(row), None);
        for text in ["Pictures", "80 KB"] {
            assert_eq!(frame.painted.text(text).1, window.color(Role::TextDisabled));
        }
        let mut lines = frame.painted.dashes();
        lines.sort_by(|a, b| a.left().total_cmp(&b.left()));
        let starts: Vec<_> = lines.iter().map(|line| line.left()).collect();
        assert_eq!(starts, [12.0, 732.0, frame.painted.text("80 KB").0.left()]);
        for line in lines {
            assert_eq!((line.height(), line.bottom()), (1.0, row.top() + 24.0));
        }
    }

    #[test]
    fn given_titles_when_used_then_fill_and_ring_of_a_row() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.run(vec![]);
        let position = pos2(600.0, 14.0);
        let middle_of_gap_before_column = 548.0 - 16.0 / 2.0;
        let right_edge_of_table = 640.0;
        let title = Rect::from_x_y_ranges(
            middle_of_gap_before_column..=right_edge_of_table,
            0.0..=28.0,
        );

        let hover = window.run(vec![Event::PointerMoved(position)]);
        let pressed = window.run(vec![button(position, Modifiers::NONE, true)]);
        window.run(vec![button(position, Modifiers::NONE, false)]);
        let gone = window.run(vec![Event::PointerGone]);
        let focus = window.key(Key::Tab);

        assert_eq!(hover.painted.fill(title), Some(window.color(Role::Fill)));
        assert_eq!(hover.painted.text("Size").1, window.color(Role::Text));
        assert_eq!(
            pressed.painted.fill(title),
            Some(window.color(Role::FillHover))
        );
        assert_eq!(gone.painted.fill(title), None);
        assert_eq!(gone.painted.text("Size").1, window.color(Role::TextMuted));
        assert_eq!(
            focus.painted.rings(),
            [(title, window.color(Role::AccentBorder))]
        );
    }

    #[test]
    fn given_long_titles_when_shown_then_cut_before_the_next_column() {
        const LONG: [Column; 2] = [
            Column::text("A title that is much longer than its column", 60.0),
            Column::number("A second title that is too long", 60.0),
        ];
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.columns = Some(&LONG);

        let frame = window.run(vec![]);

        let [first, second] = LONG.map(|column| frame.painted.text(column.title).0);
        assert!(second.left() - first.right() >= 16.0, "{first} {second}");
        assert!(second.right() <= 628.6, "{second}");
    }

    #[test]
    fn given_long_texts_when_shown_then_cut_before_the_next_column() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.size.x = WIDE_WINDOW_WIDTH;
        let long = "A name that is much longer than its column. ".repeat(6);
        window.rows[0] = Row::new(0, format!("{long}.pdf"))
            .file_name()
            .cell(Cell::text(long.clone()))
            .cell(Cell::value(1.0, "123 456 789 012 bytes"));

        let frame = window.run(vec![]);

        let mut texts: Vec<(Rect, String)> = frame
            .painted
            .0
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) => {
                    let place = Rect::from_min_size(text.pos, text.galley.size());
                    let drawn = text.galley.rows.iter().map(|row| row.text()).collect();
                    (place.center().y == 43.0).then_some((place, drawn))
                }
                _ => None,
            })
            .collect();
        texts.sort_by(|(a, _), (b, _)| a.left().total_cmp(&b.left()));
        let [(label, name), (kind, _), (size, _)] = &texts[..] else {
            panic!("{texts:?}");
        };
        assert!(name.contains('…') && name.ends_with(".pdf"), "{name}");
        assert!(kind.left() - label.right() >= 16.0);
        assert!(size.left() - kind.right() >= 16.0);
        assert!(size.right() <= 948.6);
    }

    #[test]
    fn given_window_width_when_less_than_960_then_least_important_column_hidden() {
        for (width, is_visible) in [(WIDE_WINDOW_WIDTH, true), (WIDE_WINDOW_WIDTH - 1.0, false)] {
            let mut window = Window::table_with_sizes_in_different_order_than_names();
            window.size.x = width;

            let frame = window.run(vec![]);

            assert_eq!(frame.painted.has_text("Kind"), is_visible);
            assert_eq!(frame.painted.has_text("Folder"), is_visible);
            assert!(frame.painted.has_text("Size") && frame.painted.has_text("Name"));
        }
    }

    #[test]
    fn given_title_when_pressed_then_rows_sorted_and_selection_stays() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.run(vec![]);
        assert_eq!(window.visible_keys(), [0, 1, 2, 3]);
        window.click(1, Modifiers::NONE);

        let size = pos2(600.0, 14.0);
        let press = window.run(vec![
            Event::PointerMoved(size),
            button(size, Modifiers::NONE, true),
        ]);
        assert_eq!(window.visible_keys(), [3, 0, 1, 2]);
        assert_eq!(press.painted.text("Size").1, window.color(Role::Text));
        assert_eq!((window.selected(), window.current()), (vec![1], Some(1)));
        assert!(
            press.has_focus,
            "a press on a title does not move the focus"
        );
        window.run(vec![button(size, Modifiers::NONE, false)]);
        window.click(3, Modifiers::SHIFT);
        assert_eq!(window.selected(), [0, 1, 3]);

        window.rows[0] = Row::new(0, "archive")
            .cell(Cell::text("Folder"))
            .cell(Cell::text("Unknown"));
        window.run(vec![]);
        assert_eq!(window.visible_keys(), [3, 1, 2, 0]);

        window.click_at(pos2(20.0, 14.0), Modifiers::NONE);
        assert_eq!(window.visible_keys(), [0, 2, 1, 3]);
    }

    #[test]
    fn given_sorted_table_when_letter_typed_then_first_row_on_the_screen_selected() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.rows[3] = Row::new(3, "Projects")
            .cell(Cell::text("Folder"))
            .cell(Cell::value(5.0, "5 KB"));
        window.run(vec![]);
        window.click(2, Modifiers::NONE);
        window.type_text("p");
        assert_eq!(window.selected(), [1]);

        window.click_at(pos2(600.0, 14.0), Modifiers::NONE);
        assert_eq!(window.visible_keys(), [3, 0, 1, 2]);
        window.type_text("p");

        assert_eq!(window.selected(), [3]);
    }

    #[test]
    fn given_rows_without_a_cell_when_sorted_then_at_the_end() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.rows[0] = Row::new(0, "Archive").cell(Cell::text("Folder"));
        window.rows[2] = Row::new(2, "Music").cell(Cell::text("Folder"));
        window.run(vec![]);

        window.click_at(pos2(600.0, 14.0), Modifiers::NONE);

        assert_eq!(window.visible_keys(), [3, 1, 0, 2]);
    }

    #[test]
    fn given_sorted_table_when_tab_pressed_then_focus_on_the_title_of_the_sorted_column() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.run(vec![]);
        window.click_at(pos2(600.0, 14.0), Modifiers::NONE);

        let frame = window.key(Key::Tab);

        let (ring, _) = frame.painted.rings()[0];
        assert_eq!((ring.right(), ring.top()), (640.0, 0.0));
        assert!(ring.left() > frame.painted.text("Name").0.right(), "{ring}");
    }

    #[test]
    fn given_contents_below_a_table_when_scrolled_to_them_then_header_row_out_of_view() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.scroll_area = Some(ListScrollArea {
            height: 150.0,
            space_below_list: 1000.0,
        });
        window.run(vec![]);

        let lines_past_table = 20.0;
        window.turn_wheel_down(lines_past_table);
        let frame = window.run(vec![]);

        assert!(window.list.visible_rows().is_empty());
        let (title, _) = frame.painted.text("Name");
        assert!(title.bottom() <= 0.0, "{title}");
    }

    #[test]
    fn given_table_when_only_keyboard_used_then_titles_and_rows_are_two_stops() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.run(vec![]);

        window.key(Key::Tab);
        let on_name = window.run(vec![]);
        assert!(!on_name.has_focus);
        assert_eq!(on_name.painted.rings()[0].0.min, Pos2::ZERO);
        window.key(Key::ArrowRight);
        assert_eq!(window.visible_keys(), [0, 1, 2, 3]);
        window.key(Key::Space);
        assert_eq!(window.visible_keys(), [3, 0, 1, 2]);

        assert!(window.key(Key::Tab).has_focus);
        assert_eq!(window.current(), Some(3));
        window.key(Key::ArrowDown);
        assert_eq!(window.selected(), [0]);
        assert!(!window.key(Key::Tab).has_focus);
    }

    #[test]
    fn given_long_list_in_scroll_area_when_keys_used_then_current_row_visible() {
        let mut window = Window::new();
        window.scroll_area = Some(ListScrollArea::with_height(100.0));
        window.rows = notes(1000);
        window.run(vec![]);
        assert_eq!(window.list.visible_rows().len(), 4);

        window.key(Key::Tab);
        for _ in 0..20 {
            window.key(Key::ArrowDown);
        }
        window.run(vec![]);
        assert_eq!(window.place(20).height(), 28.0);
        for _ in 0..10 {
            window.key(Key::ArrowUp);
        }
        window.run(vec![]);
        assert_eq!(window.place(10).height(), 28.0);
    }

    #[test]
    fn given_current_row_out_of_view_when_key_pressed_then_scrolled_to_it() {
        let mut window = Window::new();
        window.scroll_area = Some(ListScrollArea::with_height(100.0));
        window.rows = notes(1000);
        window.run(vec![]);
        window.list.select(500);
        window.settle();
        window.turn_wheel_up(30.0);
        assert!(!window.visible_keys().contains(&500));

        window.key(Key::Tab);
        window.settle();
        assert_eq!(window.place(500).height(), 28.0);
        assert_eq!(window.selected(), [500]);

        window.turn_wheel_up(30.0);
        assert!(!window.visible_keys().contains(&500));
        window.key(Key::ArrowDown);
        window.settle();
        assert_eq!(window.place(501).height(), 28.0);
    }

    #[test]
    fn given_list_with_its_own_view_in_a_page_when_arrow_key_pressed_then_current_row_visible() {
        let ctx = context(appearance_with(""));
        let list_id = Id::unique("list");
        let rows = notes(20);
        let mut list = ListState::new();
        list.select(5);
        let mut show_and_measure_selected_row = |events| {
            let input = RawInput {
                events,
                ..window_input()
            };
            ctx.run_ui(input, |ui| {
                let page = ScrollView::vertical("page").max_height(100.0);
                page.show(ui, |ui| {
                    ui.allocate_space(vec2(50.0, 40.0));
                    let view = ScrollView::vertical("rows")
                        .max_height(90.0)
                        .part_of(list_id);
                    view.show(ui, |ui| {
                        List::new(list_id, &rows, EMPTY).show(ui, &mut list)
                    });
                    ui.allocate_space(vec2(50.0, 300.0));
                });
            })
            .drop_without_applying_deltas();
            let selected = *list.selected(&rows).next().unwrap();
            let mut visible_rows = list.visible_rows().iter();
            let visible = visible_rows.find(|(key, _)| *key == selected);
            (selected, visible.map(|(_, place)| place.height()))
        };
        show_and_measure_selected_row(vec![]);
        let stops_until_list = ["page", "list"];
        for _ in stops_until_list {
            show_and_measure_selected_row(vec![key_event(Key::Tab, Modifiers::NONE, true)]);
        }
        assert!(keys::has_focus(&ctx, list_id));
        show_and_measure_selected_row(vec![Event::PointerMoved(PAGE_SCROLLBAR)]);
        show_and_measure_selected_row(vec![wheel_event(-1.0)]);
        for _ in 0..60 {
            show_and_measure_selected_row(vec![]);
        }

        let rows_up = (0..5).rev().map(|row| (Key::ArrowUp, row));
        let rows_down = (1..20).map(|row| (Key::ArrowDown, row));
        for (arrow, row) in rows_up.chain(rows_down) {
            let shown =
                show_and_measure_selected_row(vec![key_event(arrow, Modifiers::NONE, true)]);
            assert_eq!(shown, (row, Some(28.0)), "{arrow:?}");
        }
    }

    #[test]
    fn given_list_with_the_focus_when_window_gets_smaller_then_current_row_visible() {
        let resize = |window: &mut Window, height| {
            window.size.y = height;
            window.scroll_area = Some(ListScrollArea::with_height(height));
            window.settle();
        };
        for has_focus in [true, false] {
            let mut window = Window::new();
            window.rows = notes(10);
            window.list.select(5);
            resize(&mut window, 200.0);
            if has_focus {
                window.key(Key::Tab);
            }
            resize(&mut window, 60.0);
            if has_focus {
                assert_eq!(window.place(5).height(), 28.0);
                window.turn_wheel_up(30.0);
                resize(&mut window, 90.0);
            }
            assert_eq!(window.visible_keys()[0], 0);
            assert!(!window.visible_keys().contains(&5));
        }
    }

    #[test]
    fn given_list_in_a_lower_view_when_asked_to_keep_the_current_row_then_visible_with_the_focus() {
        for (has_focus, has_request) in [(true, true), (true, false), (false, true)] {
            let mut window = Window::new();
            window.rows = notes(10);
            window.scroll_area = Some(ListScrollArea::with_height(200.0));
            window.list.select(5);
            window.settle();
            if has_focus {
                window.key(Key::Tab);
            }
            if has_request {
                window.list.keep_current_visible();
            }
            window.scroll_area = Some(ListScrollArea::with_height(60.0));
            window.settle();
            let is_visible = window.visible_keys().contains(&5);
            assert_eq!(is_visible, has_focus && has_request);
            if is_visible {
                assert_eq!(window.place(5).height(), 28.0);
                window.turn_wheel_up(30.0);
                window.list.keep_current_visible();
                window.settle();
                assert_eq!(window.visible_keys()[0], 0);
            }
        }
    }

    #[test]
    fn given_hidden_current_row_when_program_gives_the_focus_then_visible_after_the_request() {
        let mut window = Window::new();
        window.rows = notes(10);
        window.scroll_area = Some(ListScrollArea::with_height(60.0));
        window.list.select(5);
        window.settle();
        window.turn_wheel_up(300.0);
        window
            .ctx
            .memory_mut(|memory| memory.request_focus(Id::unique("list")));
        window.settle();
        assert!(!window.visible_keys().contains(&5));
        window.list.show_current();
        window.settle();
        assert_eq!(window.place(5).height(), 28.0);
        window.turn_wheel_up(300.0);
        assert!(!window.visible_keys().contains(&5));
    }

    #[test]
    fn given_hidden_empty_list_when_asked_to_show_the_current_row_then_message_visible() {
        let mut window = Window::new();
        window.rows.clear();
        window.scroll_area = Some(ListScrollArea {
            height: 60.0,
            space_below_list: 1000.0,
        });
        window.turn_wheel_down(300.0);
        assert!(window.settle().painted.text(EMPTY).0.bottom() < 0.0);
        window.list.show_current();
        assert!(window.settle().painted.text(EMPTY).0.top() >= 0.0);
    }

    #[test]
    fn given_empty_list_with_the_focus_when_window_gets_a_new_size_then_message_visible() {
        for has_focus in [true, false] {
            let mut window = Window::new();
            window.rows.clear();
            window.scroll_area = Some(ListScrollArea {
                height: 60.0,
                space_below_list: 1000.0,
            });
            window.settle();
            if has_focus {
                window.key(Key::Tab);
            }
            window.turn_wheel_down(300.0);
            assert!(window.settle().painted.text(EMPTY).0.bottom() < 0.0);
            window.size.y -= 10.0;
            assert_eq!(
                window.settle().painted.text(EMPTY).0.top() >= 0.0,
                has_focus
            );
        }
    }

    #[derive(Clone, Copy)]
    struct PageSize {
        window_height: f32,
        space_below_list: f32,
    }

    struct PageFrame {
        list_bottom: f32,
        repaint_delay: Duration,
    }

    fn show_in_page(
        ctx: &Context,
        list: &mut ListState<usize>,
        size: PageSize,
        events: Vec<Event>,
    ) -> PageFrame {
        let id = Id::unique("list");
        let rows = notes(6);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(WINDOW.x, size.window_height),
            )),
            events,
            ..window_input()
        };
        let mut list_bottom = 0.0;
        let output = ctx.run_ui(input, |ui| {
            ScrollView::vertical("page").show(ui, |ui| {
                let view = ScrollView::vertical("rows").max_height(180.0).part_of(id);
                let output = view.show(ui, |ui| List::new(id, &rows, EMPTY).show(ui, list));
                list_bottom = output.inner.response.rect.bottom();
                ui.allocate_space(vec2(50.0, size.space_below_list));
            });
        });
        let repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
        PageFrame {
            list_bottom,
            repaint_delay,
        }
    }

    fn focus_list_in_page(ctx: &Context, list: &mut ListState<usize>, size: PageSize) {
        for _ in 0..3 {
            let is_focused = keys::has_focus(ctx, Id::unique("list"));
            if !is_focused {
                let tab = key_event(Key::Tab, Modifiers::NONE, true);
                show_in_page(ctx, list, size, vec![tab]);
            }
        }
        assert!(keys::has_focus(ctx, Id::unique("list")));
    }

    #[test]
    fn given_list_with_the_focus_when_wheel_moves_the_page_then_page_not_moved_back() {
        let ctx = context(appearance_with(""));
        let mut list = ListState::new();
        list.select(0);
        let size = PageSize {
            window_height: 200.0,
            space_below_list: 300.0,
        };
        focus_list_in_page(&ctx, &mut list, size);
        let moved = vec![Event::PointerMoved(PAGE_SCROLLBAR)];
        let start = show_in_page(&ctx, &mut list, size, moved).list_bottom;
        let mut events = vec![wheel_event(-2.0)];
        let mut last = start;
        for _ in 0..60 {
            let events = mem::take(&mut events);
            let bottom = show_in_page(&ctx, &mut list, size, events).list_bottom;
            assert!(
                bottom <= last,
                "the page moves back from {last} to {bottom}"
            );
            last = bottom;
        }
        assert!(last < start - 28.0, "{start} {last}");
    }

    #[test]
    fn given_list_with_the_focus_when_scrollbar_appears_then_one_scroll_and_no_more_frames() {
        let ctx = context(appearance_with(""));
        let mut list = ListState::new();
        list.select(5);
        let page_of_height = |window_height| PageSize {
            window_height,
            space_below_list: 0.0,
        };
        focus_list_in_page(&ctx, &mut list, page_of_height(200.0));
        let frames: Vec<_> = (0..60)
            .map(|_| show_in_page(&ctx, &mut list, page_of_height(100.0), vec![]))
            .collect();
        let last = &frames[59];
        assert_eq!(last.repaint_delay, Duration::MAX);
        let mut pairs = frames.windows(2);
        assert!(pairs.all(|pair| pair[1].list_bottom <= pair[0].list_bottom));
        let mut settled = frames[30..].iter();
        assert!(settled.all(|frame| frame.list_bottom == last.list_bottom));
        let visible = list.visible_rows().iter().find(|(key, _)| *key == 5);
        assert_eq!(visible.map(|(_, place)| place.height()), Some(28.0));
    }

    #[test]
    fn given_long_table_in_scroll_area_when_keys_used_then_row_visible_below_the_header_row() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.scroll_area = Some(ListScrollArea::with_height(150.0));
        window.rows = (0..1000)
            .map(|key| {
                Row::new(key, format!("Note {key}"))
                    .cell(Cell::text("Note"))
                    .cell(Cell::value(-(key as f64), "1 KB"))
            })
            .collect();
        window.run(vec![]);
        assert_eq!(window.visible_keys(), [0, 1, 2, 3, 4]);

        window.key(Key::Tab);
        window.key(Key::Tab);
        for _ in 0..20 {
            window.key(Key::ArrowDown);
        }
        let frame = window.run(vec![]);
        assert_eq!(window.place(20).height(), 28.0);
        assert_eq!(frame.painted.text("Name").0.top(), 6.0);
        for _ in 0..10 {
            window.key(Key::ArrowUp);
        }
        window.run(vec![]);
        let place = window.place(10);
        assert_eq!(place.height(), 28.0);
        assert!(place.top() >= 29.0, "{place}");

        window.click_at(pos2(580.0, 14.0), Modifiers::NONE);
        window.run(vec![]);
        assert_eq!(window.selected(), [10]);
        assert_eq!(window.place(10).height(), 28.0);
        assert!(
            window
                .visible_keys()
                .is_sorted_by(|above, below| above > below)
        );
    }

    #[test]
    fn given_each_scale_and_row_height_when_view_is_five_rows_high_then_five_visible_rows() {
        let list_id = Id::unique("list");
        let rows: Vec<_> = (0..28)
            .map(|key| Row::new(key, format!("Note {key}")))
            .map(|row| match row.key {
                4 => row.disabled(DISABLED_REASON),
                _ => row,
            })
            .collect();
        for &scale in Scale::ALL {
            for height in 24u8..=40 {
                for space_above in [0.0, 13.0] {
                    let case = format!("{scale:?}, {height}, {space_above}");
                    let factor = scale.factor();
                    let mut appearance = appearance_with(&format!("size.row: {height}"));
                    appearance.settings.scale = scale;
                    let view_height = 5.0 * appearance.length(Length::SizeRow);
                    let ctx = context(appearance);
                    let show = |list: &mut ListState<usize>, events| {
                        let input = RawInput {
                            events,
                            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, WINDOW * factor)),
                            ..window_input()
                        };
                        ctx.run_ui(input, |ui| {
                            ui.allocate_space(vec2(50.0, space_above));
                            let view = ScrollView::vertical("rows")
                                .max_height(view_height)
                                .part_of(list_id);
                            view.show(ui, |ui| List::new(list_id, &rows, EMPTY).show(ui, list));
                        })
                        .drop_without_applying_deltas();
                        let visible_rows = list.visible_rows().iter();
                        visible_rows.map(|(key, _)| *key).collect::<Vec<_>>()
                    };

                    let mut list = ListState::new();
                    show(&mut list, vec![]);
                    assert_eq!(show(&mut list, vec![]), [0, 1, 2, 3, 4], "{case}");
                    let position = list.visible_rows()[4].1.center() * factor;
                    let press = button(position, Modifiers::NONE, true);
                    show(&mut list, vec![Event::PointerMoved(position), press]);
                    let current = list.current.as_ref().map(|current| current.key);
                    let nearest_visible = 3;
                    assert_eq!(current, Some(nearest_visible), "{case}");

                    list.select(27);
                    show(&mut list, vec![]);
                    assert_eq!(show(&mut list, vec![]), [23, 24, 25, 26, 27], "{case}");
                }
            }
        }
    }

    #[test]
    fn given_row_selected_by_the_program_when_shown_then_scrolled_to_it_one_time() {
        let mut window = Window::new();
        window.scroll_area = Some(ListScrollArea::with_height(60.0));
        window.run(vec![]);

        window.list.select(4);
        window.settle();
        assert_eq!(window.place(4).height(), 28.0);
        assert_eq!((window.selected(), window.current()), (vec![4], Some(4)));

        window.turn_wheel_up(3.0);
        let rows = window.list.visible_rows();
        assert!(rows.iter().any(|(key, _)| *key == 0));
    }

    #[test]
    fn given_empty_message_when_wider_than_the_list_then_more_than_one_line() {
        let mut window = Window::new();
        window.size = vec2(200.0, 200.0);
        window.rows.clear();

        let frame = window.run(vec![]);

        let (message, _) = frame.painted.text(EMPTY);
        assert!(message.right() <= 188.0, "{message}");
        assert!(message.height() >= 40.0, "{message}");
    }

    #[test]
    fn given_row_narrower_than_its_padding_when_shown_then_no_text() {
        let mut window = Window::new();
        window.size = vec2(30.0, 40.0);
        window.rows[0] = Row::new(0, "Archive").icon(Icon::Folder);

        let frame = window.run(vec![]);

        assert_eq!(window.place(0).width(), 30.0);
        assert!(!frame.painted.has_text("Archive"));
    }

    #[test]
    fn given_window_lower_than_the_header_row_when_scrolled_then_no_row_visible() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.size = vec2(30.0, 20.0);
        window.scroll_area = Some(ListScrollArea::with_height(20.0));
        window.run(vec![]);

        window.list.select(3);
        let frame = window.settle();

        assert_eq!(frame.painted.text("Name").0.top(), 6.0);
        assert!(window.list.visible_rows().is_empty());
    }

    #[test]
    fn given_title_out_of_the_window_when_keys_used_then_not_reached() {
        let mut window = Window::table_with_sizes_in_different_order_than_names();
        window.size.x = 30.0;
        window.run(vec![]);

        window.key(Key::Tab);
        window.key(Key::ArrowRight);
        window.key(Key::Space);

        assert_eq!(window.list.sort_column, Some(SortColumn::Label));
    }

    #[test]
    fn given_window_that_is_too_small_when_shown_then_no_panic() {
        for size in [
            Vec2::ZERO,
            vec2(1.0, 1.0),
            vec2(30.0, 20.0),
            vec2(100.0, 60.0),
        ] {
            for is_empty in [false, true] {
                let mut window = Window::table_with_sizes_in_different_order_than_names();
                window.size = size;
                window.scroll_area = Some(ListScrollArea::with_height(size.y));
                window.rows[0] = window.rows[0].clone().icon(Icon::Folder).file_name();
                if is_empty {
                    window.rows.clear();
                }
                window.run(vec![]);
                window.key(Key::Tab);
                window.key(Key::Tab);
                window.key(Key::ArrowDown);
                window.columns = None;
                window.run(vec![]);
            }
        }
    }
}
