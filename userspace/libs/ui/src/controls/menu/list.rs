use std::mem;
use std::sync::Arc;

use egui::{
    Context, Event, Galley, Id, Key, LayerId, Modifiers, Painter, PointerButton, Pos2, Rect, Sense,
    Stroke, StrokeKind, Ui, Vec2, ViewportId, vec2,
};
use muffin_settings::Shortcut;
use muffin_theme::{Length, Role, TextStyle};

use super::{
    SubmenuEntry, cursor_on_screen, paint_part_of_round_element, position_on_screen, rect_on_screen,
};
use crate::controls::placement::left_center_rect;
use crate::icons::{self, Icon};
use crate::style::Appearance;
use crate::tooltip::Tooltip;
use crate::{dashed, format, probe, style, text};

pub const MIN_MENU_WIDTH: f32 = 200.0;
pub(crate) const MAX_MENU_WIDTH: f32 = 360.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Line<'a> {
    Item(Item<'a>),
    Separator,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item<'a> {
    pub probe_name: Option<&'a str>,
    pub label: &'a str,
    pub disabled_reason: Option<&'a str>,
    pub kind: ItemKind<'a>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemKind<'a> {
    Selectable {
        /// This is `None` for an item that cannot be on or off.
        is_on: Option<bool>,
        shortcut: Option<Shortcut>,
    },
    Submenu(&'a [SubmenuEntry]),
}

impl<'a> Line<'a> {
    const fn item(&self) -> Option<&Item<'a>> {
        match self {
            Self::Item(item) => Some(item),
            Self::Separator => None,
        }
    }
}

impl<'a> Item<'a> {
    const fn is_enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }

    const fn can_be_selected(&self) -> bool {
        self.is_enabled() && matches!(self.kind, ItemKind::Selectable { .. })
    }

    pub(super) const fn submenu_that_can_open(&self) -> Option<&'a [SubmenuEntry]> {
        match self.kind {
            ItemKind::Submenu(entries) if self.is_enabled() => Some(entries),
            ItemKind::Submenu(_) | ItemKind::Selectable { .. } => None,
        }
    }

    const fn is_on(&self) -> Option<bool> {
        match self.kind {
            ItemKind::Selectable { is_on, .. } => is_on,
            ItemKind::Submenu(_) => None,
        }
    }
}

pub(super) fn item_of<'a, 'b>(lines: &'b [Line<'a>], index: usize) -> Option<&'b Item<'a>> {
    lines.get(index)?.item()
}

pub fn paint_surface(painter: &Painter, menu: Rect) {
    let ctx = painter.ctx();
    let appearance = style::appearance(ctx);
    painter.rect(
        menu,
        appearance.corner_radius(),
        style::color(ctx, Role::SurfaceRaised),
        Stroke::new(
            appearance.length(Length::LineWidth),
            style::color(ctx, Role::BorderStrong),
        ),
        StrokeKind::Inside,
    );
}

/// The owner of a list opens the overlay with [`Self::size`], and paints
/// [`paint_surface`] in it before it calls [`Self::show`].
pub struct List<'a> {
    lines: &'a [Line<'a>],
    rows: Vec<Row<'a>>,
    size: Vec2,
    appearance: Arc<Appearance>,
    check_column_width: f32,
}

struct Row<'a> {
    distance_from_menu_top: f32,
    height: f32,
    content: RowContent<'a>,
}

enum RowContent<'a> {
    Item(ItemContent<'a>),
    Separator,
}

struct ItemContent<'a> {
    item: &'a Item<'a>,
    label: Arc<Galley>,
    end: ItemEnd,
}

enum ItemEnd {
    Empty,
    Shortcut(Arc<Galley>),
    SubmenuArrow,
}

impl<'a> List<'a> {
    pub(crate) const VERTICAL_PADDING: Length = Length::Space4;

    /// The width of the list has the two limits of a menu, but `min_width` has
    /// priority over them.
    #[must_use]
    pub fn new(ctx: &Context, lines: &'a [Line<'a>], min_width: f32) -> Self {
        let appearance = style::appearance(ctx);
        let length = |length| appearance.length(length);
        let has_check_column = lines
            .iter()
            .filter_map(Line::item)
            .any(|item| item.is_on().is_some());
        let check_column_width = if has_check_column {
            length(Length::Space24)
        } else {
            0.0
        };

        let max_width = appearance.scale().round(MAX_MENU_WIDTH).max(min_width);
        let mut width = appearance.scale().round(MIN_MENU_WIDTH).max(min_width);
        let mut bottom = length(Self::VERTICAL_PADDING);
        let mut rows = Vec::with_capacity(lines.len());
        for line in lines {
            let (height, content) = match line {
                Line::Separator => (
                    2.0 * length(Length::Space4) + length(Length::LineWidth),
                    RowContent::Separator,
                ),
                Line::Item(item) => {
                    let end = ItemEnd::lay_out(ctx, &item.kind, max_width);
                    let width_beside_label = 2.0 * length(Length::LineWidth)
                        + length(Length::Space12)
                        + check_column_width
                        + end.width(&appearance);
                    let max_label_width = (max_width - width_beside_label).max(0.0);
                    let label = text::cut_end(
                        ctx,
                        item.label,
                        TextStyle::Body,
                        Role::Text,
                        max_label_width,
                    );
                    width = if label.elided {
                        max_width
                    } else {
                        let label_width = appearance.scale().round_up(label.size().x);
                        width.max(width_beside_label + label_width)
                    };
                    let content = ItemContent { item, label, end };
                    (length(Length::SizeRow), RowContent::Item(content))
                }
            };
            rows.push(Row {
                distance_from_menu_top: bottom,
                height,
                content,
            });
            bottom += height;
        }
        Self {
            lines,
            rows,
            size: vec2(
                width.min(max_width),
                bottom + length(Self::VERTICAL_PADDING),
            ),
            check_column_width,
            appearance,
        }
    }

    /// The size includes the outline.
    #[must_use]
    pub const fn size(&self) -> Vec2 {
        self.size
    }

    pub(super) const fn lines(&self) -> &'a [Line<'a>] {
        self.lines
    }

    /// `origin` is the top left corner of the menu. A line does not cover the
    /// outline of the menu.
    pub fn line_rects(&self, origin: Pos2) -> impl Iterator<Item = Rect> {
        let outline = self.appearance.length(Length::LineWidth);
        let width = self.size.x - 2.0 * outline;
        self.rows.iter().map(move |row| {
            Rect::from_min_size(
                origin + vec2(outline, row.distance_from_menu_top),
                vec2(width, row.height),
            )
        })
    }

    /// Shows the list with its top left corner at `origin`. Returns the index of
    /// the item that the user selects in this frame. The owner then closes the
    /// list. `id` is unique in the window.
    ///
    /// The list takes the key presses and the text from the input of this frame. An
    /// owner that uses a key itself reads it before this call.
    pub fn show(&self, ui: &Ui, id: Id, origin: Pos2, state: &mut ListState) -> Option<usize> {
        let ListState {
            level,
            press,
            cursor_since_opening,
        } = state;
        let mut selected = None;
        for input in take_keys(ui) {
            if let Some(KeyAction::Select(index)) = level.apply_key(input, self.lines) {
                selected = Some(index);
            }
        }
        let action = level.apply_pointer(ui, self, origin, press, cursor_since_opening);
        if let Some(PointerAction::Select(index)) = action {
            selected = Some(index);
        }
        self.show_lines(ui, id, origin, level, press);
        press.finish_frame(ui.ctx());
        selected
    }

    pub(super) fn show_lines(
        &self,
        ui: &Ui,
        id: Id,
        origin: Pos2,
        level: &mut Level,
        press: &ButtonPress,
    ) {
        let index_reached_by_key = level.take_index_reached_by_key();
        for (index, (row, rect)) in self.rows.iter().zip(self.line_rects(origin)).enumerate() {
            let content = match &row.content {
                RowContent::Item(content) => content,
                RowContent::Separator => {
                    self.paint_separator(ui, rect);
                    continue;
                }
            };
            let item = content.item;
            let look = Look::of(
                item,
                level.current_index() == Some(index),
                level.is_current_pressed(press),
            );
            self.paint_item(ui, rect, content, look);
            if let Some(name) = item.probe_name {
                probe::widget(ui.ctx(), name, rect);
            }
            if let Some(reason) = item.disabled_reason {
                let response = ui.interact(rect, id.with(index), Sense::hover());
                Tooltip::new(reason)
                    .for_menu_item(index_reached_by_key == Some(index))
                    .show(ui, &response);
            }
        }
    }

    fn paint_separator(&self, ui: &Ui, rect: Rect) {
        let line = Rect::from_min_size(
            rect.min + vec2(0.0, self.appearance.length(Length::Space4)),
            vec2(rect.width(), self.appearance.length(Length::LineWidth)),
        );
        ui.painter()
            .rect_filled(line, 0.0, style::color(ui.ctx(), Role::Border));
    }

    fn paint_item(&self, ui: &Ui, rect: Rect, content: &ItemContent, look: Look) {
        let ctx = ui.ctx();
        let painter = ui.painter();
        let length = |length| self.appearance.length(length);
        if let Some(Highlight { fill, bar }) = look.highlight {
            painter.rect_filled(
                rect,
                self.appearance.corner_radius(),
                style::color(ctx, fill),
            );
            let bar_rect = rect.with_max_x(rect.left() + length(Length::Space2));
            paint_part_of_round_element(painter, rect, bar_rect, style::color(ctx, bar));
        }

        let color = style::color(ctx, look.text);
        let left = rect.left() + length(Length::Space12);
        let icon_size = Vec2::splat(length(Length::SizeIcon));
        if content.item.is_on() == Some(true) {
            let place = left_center_rect(painter, rect.with_min_x(left), icon_size);
            icons::paint(painter, place, Icon::Check, color);
        }
        let label_left = left + self.check_column_width;
        let label = left_center_rect(painter, rect.with_min_x(label_left), content.label.size());
        painter.galley_with_override_text_color(label.min, Arc::clone(&content.label), color);
        if !content.item.is_enabled() {
            dashed::below_label(painter, label);
        }
        match &content.end {
            ItemEnd::Empty => {}
            ItemEnd::Shortcut(shortcut) => {
                let right = rect.right() - length(Length::Space12);
                let left = self.appearance.scale().round(right - shortcut.size().x);
                painter.galley_with_override_text_color(
                    left_center_rect(painter, rect.with_min_x(left), shortcut.size()).min,
                    Arc::clone(shortcut),
                    style::color(ctx, look.shortcut),
                );
            }
            ItemEnd::SubmenuArrow => {
                let left = rect.right() - length(Length::Space8) - icon_size.x;
                let place = left_center_rect(painter, rect.with_min_x(left), icon_size);
                icons::paint(painter, place, Icon::ChevronRight, color);
            }
        }
    }
}

impl ItemEnd {
    fn lay_out(ctx: &Context, kind: &ItemKind, max_width: f32) -> Self {
        match kind {
            ItemKind::Submenu(_) => Self::SubmenuArrow,
            ItemKind::Selectable { shortcut: None, .. } => Self::Empty,
            ItemKind::Selectable {
                shortcut: Some(shortcut),
                ..
            } => Self::Shortcut(text::cut_end(
                ctx,
                format::shortcut(*shortcut),
                TextStyle::Body,
                Role::TextMuted,
                max_width,
            )),
        }
    }

    fn width(&self, appearance: &Appearance) -> f32 {
        let length = |length| appearance.length(length);
        match self {
            Self::Empty => length(Length::Space12),
            Self::Shortcut(shortcut) => {
                length(Length::Space24)
                    + appearance.scale().round_up(shortcut.size().x)
                    + length(Length::Space12)
            }
            Self::SubmenuArrow => 2.0 * length(Length::Space8) + length(Length::SizeIcon),
        }
    }
}

#[derive(Clone, Copy)]
struct Look {
    highlight: Option<Highlight>,
    text: Role,
    shortcut: Role,
}

#[derive(Clone, Copy)]
struct Highlight {
    fill: Role,
    bar: Role,
}

impl Look {
    const fn of(item: &Item, is_current: bool, is_current_pressed: bool) -> Self {
        match (item.is_enabled(), is_current) {
            (false, false) => Self::DISABLED,
            (false, true) => Self::CURRENT_DISABLED,
            (true, false) => Self::DEFAULT,
            (true, true) if is_current_pressed => Self::PRESSED,
            (true, true) => Self::CURRENT,
        }
    }

    const DEFAULT: Self = Self {
        highlight: None,
        text: Role::Text,
        shortcut: Role::TextMuted,
    };
    const CURRENT: Self = Self {
        highlight: Some(Highlight {
            fill: Role::Accent,
            bar: Role::OnAccent,
        }),
        text: Role::OnAccent,
        shortcut: Role::OnAccent,
    };
    const PRESSED: Self = Self {
        highlight: Some(Highlight {
            fill: Role::AccentPressed,
            bar: Role::OnAccent,
        }),
        ..Self::CURRENT
    };
    const DISABLED: Self = Self {
        highlight: None,
        text: Role::TextDisabled,
        shortcut: Role::TextDisabled,
    };
    const CURRENT_DISABLED: Self = Self {
        highlight: Some(Highlight {
            fill: Role::Fill,
            bar: Role::BorderStrong,
        }),
        ..Self::DISABLED
    };
}

/// Make a new state each time the list opens.
#[derive(Debug, Clone, Default)]
pub struct ListState {
    level: Level,
    press: ButtonPress,
    cursor_since_opening: CursorSinceOpening,
}

impl ListState {
    /// The state of a list that opens in this frame. `opener` is the control that
    /// opens it. If a mouse button opens the list, the release of that button on
    /// `opener` selects no item, also when the list covers `opener`.
    #[must_use]
    pub fn new(ui: &Ui, opener: Rect, current: Option<usize>) -> Self {
        Self {
            level: current.map_or_else(Level::default, Level::with_current),
            press: ButtonPress::that_opens(ui, PointerButton::Primary, opener),
            cursor_since_opening: CursorSinceOpening::resting_at(cursor_on_screen(ui.ctx())),
        }
    }

    #[must_use]
    pub fn current_index(&self) -> Option<usize> {
        self.level.current_index()
    }

    /// Use this function when a key that the owner reads itself changes the current
    /// item. The tooltip of a disabled item then shows immediately.
    pub fn move_to_by_key(&mut self, index: usize) {
        self.level.move_to_by_key(index);
    }

    /// Use this function when a different cause changes the current item, for example
    /// because the mouse wheel moved the item to the cursor. The tooltip of a disabled
    /// item then waits until the cursor rests on it.
    pub fn move_to_without_key(&mut self, index: usize) {
        self.level.move_to_without_key(index);
    }
}

// The user can drag from a menu to its submenu and back, so the two share one press.
#[derive(Debug, Clone, Default)]
pub(super) struct ButtonPress(Option<TrackedButton>);

#[derive(Debug, Clone)]
struct TrackedButton {
    button: PointerButton,
    phase: Phase,
    target: PressTarget,
    viewport_with_press: ViewportId,
}

#[derive(Debug, Clone, Copy)]
enum PressTarget {
    Opener { rect_on_screen: Rect },
    List(LayerId),
}

impl PressTarget {
    fn opener(ctx: &Context, opener: Rect) -> Self {
        Self::Opener {
            rect_on_screen: rect_on_screen(ctx, opener),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    // The input of the menu can still have the press that opens it.
    OpensMenu,
    Down,
    ReleasedInThisFrame,
    // If a menu and its submenu are popups, the menu gets the release of a press in the
    // submenu one frame later.
    ReleasedInLastFrame,
}

impl ButtonPress {
    pub fn that_opens(ui: &Ui, button: PointerButton, opener: Rect) -> Self {
        let is_pressed = ui.input(|input| input.pointer.button_pressed(button));
        Self(is_pressed.then(|| TrackedButton {
            button,
            phase: Phase::OpensMenu,
            target: PressTarget::opener(ui.ctx(), opener),
            viewport_with_press: ui.ctx().viewport_id(),
        }))
    }

    fn in_list(ui: &Ui, button: PointerButton) -> Self {
        Self(Some(TrackedButton {
            button,
            phase: Phase::Down,
            target: PressTarget::List(ui.layer_id()),
            viewport_with_press: ui.ctx().viewport_id(),
        }))
    }

    pub fn move_opener(&mut self, ctx: &Context, opener: Rect) {
        if let Some(tracked) = &mut self.0 {
            tracked.target = PressTarget::opener(ctx, opener);
        }
    }

    fn is_down(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|tracked| matches!(tracked.phase, Phase::OpensMenu | Phase::Down))
    }

    pub fn is_down_since_press_in(&self, list: LayerId) -> bool {
        let target = self.0.as_ref().map(|tracked| tracked.target);
        self.is_down() && matches!(target, Some(PressTarget::List(layer)) if layer == list)
    }

    fn opens_menu(&self) -> bool {
        self.0
            .as_ref()
            .is_some_and(|tracked| tracked.phase == Phase::OpensMenu)
    }

    fn try_release(&mut self, button: PointerButton) -> bool {
        let Some(tracked) = self.0.as_mut().filter(|tracked| tracked.button == button) else {
            return false;
        };
        tracked.phase = Phase::ReleasedInThisFrame;
        true
    }

    fn has_opener_at(&self, position_on_screen: Pos2) -> bool {
        self.0.as_ref().is_some_and(|tracked| match tracked.target {
            PressTarget::Opener { rect_on_screen } => rect_on_screen.contains(position_on_screen),
            PressTarget::List(_) => false,
        })
    }

    pub fn finish_frame(&mut self, ctx: &Context) {
        self.0
            .take_if(|tracked| tracked.phase == Phase::ReleasedInLastFrame);
        if let Some(tracked) = &mut self.0 {
            // A menu in a popup does not get a release on the window.
            let is_down = ctx.input_for(tracked.viewport_with_press, |input| {
                input.pointer.button_down(tracked.button)
            });
            tracked.phase = if is_down {
                Phase::Down
            } else {
                Phase::ReleasedInLastFrame
            };
        }
    }
}

// A list can open below a cursor that rests. If the mouse then changed the current item, the
// list would lose the item that the owner or a key selected, and the second click of a user
// who clicks the opener two times would start a command. Thus the mouse does not change the
// current item until the user moves the cursor.
#[derive(Debug, Clone, Copy, Default)]
pub(super) enum CursorSinceOpening {
    // The cursor can be on a different window, and then our window does not know its place.
    // A popup that opens below the cursor gets that place without a move of the user. Thus
    // the first place that the list gets is the place of rest.
    #[default]
    RestsAtUnknownPlace,
    RestsAt {
        position_on_screen: Pos2,
    },
    Moved,
}

impl CursorSinceOpening {
    pub const fn resting_at(position_on_screen: Option<Pos2>) -> Self {
        match position_on_screen {
            Some(position_on_screen) => Self::RestsAt { position_on_screen },
            None => Self::RestsAtUnknownPlace,
        }
    }

    fn observe_event_at(&mut self, ctx: &Context, position: Pos2) {
        // The compositor tells a popup that opens below the cursor the place of the
        // cursor, so an event does not always mean a move. The places on two surfaces
        // can differ by a rounding error, but a move is one display pixel or more.
        let is_apart = |a: Pos2, b| a.distance(b) * ctx.pixels_per_point() > 0.5;
        let position = position_on_screen(ctx, position);
        match *self {
            Self::RestsAtUnknownPlace => *self = Self::resting_at(Some(position)),
            // The input of the frame in which the list opens can still have moves from
            // before. The last one of them ends at the place of rest.
            Self::RestsAt {
                position_on_screen: rest,
            } if is_apart(position, rest)
                && cursor_on_screen(ctx).is_some_and(|last| is_apart(last, rest)) =>
            {
                *self = Self::Moved;
            }
            Self::RestsAt { .. } | Self::Moved => {}
        }
    }

    const fn is_resting(self) -> bool {
        !matches!(self, Self::Moved)
    }
}

#[derive(Debug, Clone, Default)]
pub(super) struct Level {
    current: Option<CurrentItem>,
    index_below_cursor: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
struct CurrentItem {
    index: usize,
    held_key: Option<Key>,
    is_reached_by_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyAction {
    Select(usize),
    EnterSubmenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PointerAction {
    MoveOnItem,
    PressItem,
    Select(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum End {
    First,
    Last,
}

impl Level {
    pub fn with_current(index: usize) -> Self {
        let mut level = Self::default();
        level.move_to_without_key(index);
        level
    }

    pub fn opened_by_key(lines: &[Line], end: End) -> Self {
        let mut items = (0..lines.len()).filter(|&index| item_of(lines, index).is_some());
        let index = match end {
            End::First => items.next(),
            End::Last => items.next_back(),
        };
        let mut level = Self::default();
        if let Some(index) = index {
            level.move_to_by_key(index);
        }
        level
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current.map(|current| current.index)
    }

    // The program can remove lines while the list is open, so the index of the current
    // item is not always the index of an item.
    pub fn current_item<'a, 'b>(&self, lines: &'b [Line<'a>]) -> Option<&'b Item<'a>> {
        item_of(lines, self.current_index()?)
    }

    pub fn move_to_without_key(&mut self, index: usize) {
        if self.current_index() != Some(index) {
            self.current = Some(CurrentItem {
                index,
                held_key: None,
                is_reached_by_key: false,
            });
        }
    }

    fn move_to_by_key(&mut self, index: usize) {
        self.move_to_without_key(index);
        if let Some(current) = &mut self.current {
            current.is_reached_by_key = true;
        }
    }

    fn take_index_reached_by_key(&mut self) -> Option<usize> {
        let current = self.current.as_mut()?;
        mem::take(&mut current.is_reached_by_key).then_some(current.index)
    }

    fn is_current_pressed(&self, press: &ButtonPress) -> bool {
        self.current.is_some_and(|current| {
            current.held_key.is_some()
                || press.is_down() && self.index_below_cursor == Some(current.index)
        })
    }

    pub fn apply_key(&mut self, input: KeyInput, lines: &[Line]) -> Option<KeyAction> {
        match input {
            KeyInput::Press {
                key: Key::ArrowDown,
                ..
            } => self.step_towards(End::Last, lines),
            KeyInput::Press {
                key: Key::ArrowUp, ..
            } => self.step_towards(End::First, lines),
            KeyInput::Press {
                key: key @ (Key::Enter | Key::Space),
                is_repeat: false,
            } => {
                let item = self.current_item(lines)?;
                if item.submenu_that_can_open().is_some() {
                    return Some(KeyAction::EnterSubmenu);
                }
                if item.can_be_selected() {
                    self.current.as_mut()?.held_key = Some(key);
                }
            }
            KeyInput::Release(key) => {
                let current = self.current.as_mut()?;
                current.held_key.take_if(|held| *held == key)?;
                // The program can disable the command while the key is down.
                self.current_item(lines)
                    .filter(|item| item.can_be_selected())?;
                return self.current_index().map(KeyAction::Select);
            }
            KeyInput::Press { .. } => {}
        }
        None
    }

    fn step_towards(&mut self, end: End, lines: &[Line]) {
        let is_item = |index: &usize| item_of(lines, *index).is_some();
        let current = self.current_index().filter(is_item);
        let target = match end {
            End::First => (0..current.unwrap_or(lines.len())).rfind(is_item),
            End::Last => (current.map_or(0, |index| index + 1)..lines.len()).find(is_item),
        };
        if let Some(target) = target {
            self.move_to_by_key(target);
        }
    }

    pub fn apply_pointer(
        &mut self,
        ui: &Ui,
        list: &List,
        origin: Pos2,
        press: &mut ButtonPress,
        cursor_since_opening: &mut CursorSinceOpening,
    ) -> Option<PointerAction> {
        let ctx = ui.ctx();
        // The list can be larger than its popup or its scroll area. A submenu or a
        // different overlay can cover a part of the list.
        let is_visible = |position| {
            ui.clip_rect().contains(position) && ctx.layer_id_at(position) == Some(ui.layer_id())
        };
        let item_at = |position| {
            is_visible(position)
                .then(|| list.item_at(origin, position))
                .flatten()
        };
        let menu = Rect::from_min_size(origin, list.size);
        let is_on_menu = |position| menu.contains(position) && is_visible(position);

        let mut action = None;
        let events = pointer_events(ui);
        for (event_index, event) in events.iter().enumerate() {
            if let Some(position) = event.position() {
                cursor_since_opening.observe_event_at(ctx, position);
            }
            match *event {
                PointerInput::Move(_) if cursor_since_opening.is_resting() => {}
                PointerInput::Move(position) => {
                    // The cursor only passes the places before the last one.
                    let next = events.get(event_index + 1);
                    let is_last = !matches!(next, Some(PointerInput::Move(_)));
                    if is_last {
                        let index = list.item_index_at(position);
                        self.follow_cursor_to(index);
                        action = index.map(|_| PointerAction::MoveOnItem).or(action);
                    }
                }
                PointerInput::Leave => self.index_below_cursor = None,
                PointerInput::Press(PointerButton::Primary, position) if !press.opens_menu() => {
                    let index = list.item_index_at(position);
                    if cursor_since_opening.is_resting() && index != self.current_index() {
                        // A key or a move can make this item the current item while the
                        // button is still down. The item then shows the press.
                        self.index_below_cursor = index;
                    } else {
                        self.follow_cursor_to(index);
                        action = index.map(|_| PointerAction::PressItem).or(action);
                    }
                    if list.contains(position) {
                        *press = ButtonPress::in_list(ui, PointerButton::Primary);
                    }
                }
                PointerInput::Press(..) => {}
                PointerInput::Release(button, position) => {
                    if press.try_release(button)
                        && !press.has_opener_at(position_on_screen(ctx, position))
                        && let Some(index) = list.item_index_at(position)
                        && self.current_index() == Some(index)
                        && list.can_select(index)
                    {
                        // A popup can get a move after the release in the same frame. That
                        // move must not replace the selection.
                        return Some(PointerAction::Select(index));
                    }
                }
            }
        }
        action
    }

    fn follow_cursor_to(&mut self, index_below_cursor: Option<usize>) {
        self.index_below_cursor = index_below_cursor;
        if let Some(index) = index_below_cursor {
            self.move_to_without_key(index);
        }
    }
}

struct PlacedList<'a> {
    ui: &'a Ui,
    list: &'a List<'a>,
    origin: Pos2,
}

impl PlacedList<'_> {
    fn pixel_center(&self, position: Pos2) -> Pos2 {
        self.list.appearance.scale().pixel_center(position)
    }

    // The list can be larger than its popup or its scroll area. A submenu or a different
    // overlay can cover a part of the list.
    fn is_visible_at(&self, position: Pos2) -> bool {
        self.ui.clip_rect().contains(self.pixel_center(position))
            && self.ui.ctx().layer_id_at(position) == Some(self.ui.layer_id())
    }

    fn contains(&self, position: Pos2) -> bool {
        let menu = Rect::from_min_size(self.origin, self.list.size);
        menu.contains(self.pixel_center(position)) && self.is_visible_at(position)
    }

    fn item_index_at(&self, position: Pos2) -> Option<usize> {
        if !self.is_visible_at(position) {
            return None;
        }
        let center = self.pixel_center(position);
        let index = self
            .list
            .line_rects(self.origin)
            .position(|rect| rect.contains(center))?;
        item_of(self.list.lines, index).map(|_| index)
    }

    fn can_select(&self, index: usize) -> bool {
        item_of(self.list.lines, index).is_some_and(Item::can_be_selected)
    }
}

enum PointerInput {
    Move(Pos2),
    Leave,
    Press(PointerButton, Pos2),
    Release(PointerButton, Pos2),
}

impl PointerInput {
    const fn position(&self) -> Option<Pos2> {
        match *self {
            Self::Move(position) | Self::Press(_, position) | Self::Release(_, position) => {
                Some(position)
            }
            Self::Leave => None,
        }
    }
}

fn pointer_events(ui: &Ui) -> Vec<PointerInput> {
    ui.input(|input| {
        input
            .events
            .iter()
            .filter_map(|event| match *event {
                Event::PointerMoved(position) => Some(PointerInput::Move(position)),
                Event::PointerGone => Some(PointerInput::Leave),
                Event::PointerButton {
                    pos,
                    button,
                    pressed: true,
                    ..
                } => Some(PointerInput::Press(button, pos)),
                Event::PointerButton { pos, button, .. } => {
                    Some(PointerInput::Release(button, pos))
                }
                _ => None,
            })
            .collect()
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum KeyInput {
    Press { key: Key, is_repeat: bool },
    Release(Key),
}

pub(super) fn take_keys(ui: &Ui) -> Vec<KeyInput> {
    let mut keys = Vec::new();
    ui.input_mut(|input| {
        // An open menu has the keyboard, so nothing behind it gets a press or a text. A
        // release starts nothing without its press, so it can stay in the input.
        input.events.retain(|event| match *event {
            Event::Key {
                key,
                pressed: true,
                repeat: is_repeat,
                modifiers,
                ..
            } => {
                if modifiers == Modifiers::NONE {
                    keys.push(KeyInput::Press { key, is_repeat });
                }
                false
            }
            Event::Key { key, .. } => {
                keys.push(KeyInput::Release(key));
                true
            }
            Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_) => false,
            _ => true,
        });
    });
    keys
}
