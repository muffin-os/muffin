use egui::{Context, Id, Key, PointerButton, Pos2, Rect, Ui};

use super::cursor_on_screen;
use super::list::{
    ButtonPress, CursorSinceOpening, End, Item, KeyAction, KeyInput, Level, Line, List,
    PointerAction, item_of, paint_surface, take_keys,
};
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::Interaction;
use crate::style;

#[derive(Debug, Clone, Default)]
pub(super) struct OpenMenu {
    menu: Level,
    submenu: SubmenuState,
    press: ButtonPress,
    /// The last place of the cursor on the screen that the menu knows.
    cursor: Option<Pos2>,
    /// This is `None` before the first frame of the menu.
    resting_cursor: Option<RestingCursor>,
}

#[derive(Debug, Clone, Copy)]
struct ShownSubmenu {
    parent_index: usize,
    rect_on_screen: Rect,
    cursor_since_opening: CursorSinceOpening,
    has_press_down: bool,
}

impl ShownMenu {
    fn covers(&self, position_on_screen: Pos2) -> bool {
        self.rect_on_screen.contains(position_on_screen)
            || self
                .submenu
                .is_some_and(|submenu| submenu.rect_on_screen.contains(position_on_screen))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Choice {
    pub item: ChosenItem,
    pub is_by_key: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ChosenItem {
    InMenu(usize),
    InSubmenu { parent_index: usize, index: usize },
}

impl Choice {
    pub fn command_in(self, entries: &[Entry]) -> Option<&Command> {
        match (self.item, entries.get(self.item.index_in_menu())?) {
            (ChosenItem::InMenu(_), Entry::Command(command)) => Some(command),
            (ChosenItem::InSubmenu { index, .. }, Entry::Submenu(submenu)) => {
                submenu.entries.get(index)?.command()
            }
            _ => None,
        }
    }
}

impl ChosenItem {
    pub const fn index_in_menu(self) -> usize {
        match self {
            Self::InMenu(index)
            | Self::InSubmenu {
                parent_index: index,
                ..
            } => index,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Outcome {
    StaysOpen,
    Closed,
    Leaves(Exit),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Exit {
    Selected(Choice),
    MovesTo(Neighbor),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Neighbor {
    Previous,
    Next,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Placement {
    pub id: Id,
    pub probe_name: &'static str,
    pub place: OverlayPlace,
}

impl OpenMenu {
    pub fn opened_by_button(ui: &Ui, button: PointerButton, opener: Rect) -> Self {
        Self {
            press: ButtonPress::that_opens(ui, button, opener),
            ..Self::default()
        }
    }

    pub fn opened_by_key(lines: &[Line], end: End) -> Self {
        Self {
            menu: Level::opened_by_key(lines, end),
            ..Self::default()
        }
    }

    /// The menu that a key opens in the place of this one, with `item` as its
    /// current item.
    pub fn with_current(item: usize) -> Self {
        Self {
            menu: Level::at(item),
            ..Self::default()
        }
    }

    // The user can drag from the title of this menu to `title` with the button down, and then
    // release the button on an item of the new menu.
    pub fn opened_by_cursor(&self, ctx: &Context, title: Rect) -> Self {
        let mut press = self.press.clone();
        press.move_opener(ctx, opener);
        Self {
            press,
            ..Self::default()
        }
    }

    /// Tells this menu the place of the cursor. The menu opens in the place of
    /// `last`, and the cursor can be on `last`.
    pub const fn take_cursor_of(&mut self, last: &Self) {
        self.cursor = last.cursor;
    }

    pub const fn current(&self) -> Option<usize> {
        self.menu.current
    }

    /// Tells if the menu or its submenu covers `position` of the surface that
    /// `ctx` draws.
    pub fn covers(&self, ctx: &Context, position: Pos2) -> bool {
        let position = position + surface_origin(ctx);
        self.places
            .iter()
            .flatten()
            .any(|place| place.contains(position))
    }

    pub fn show(&mut self, ui: &Ui, placement: Placement, lines: &[Line]) -> Outcome {
        let ctx = ui.ctx();
        let list = List::new(ctx, lines, 0.0);
        self.note_cursor(ctx);
        self.resting_cursor
            .get_or_insert(RestingCursor::at(self.cursor));
        let mut outcome = Outcome::StaysOpen;
        let overlay = Overlay {
            id: placement.id,
            name: placement.probe_name,
            kind: OverlayKind::Menu,
            place: placement.place,
            size: list.size(),
        };
        let shown = OverlayHost::show(ui, overlay, |ui| {
            let rect = ui.max_rect();
            self.note_cursor(ui.ctx());
            self.apply_keys(ui, lines, &submenu_lines, &mut outcome);
            self.apply_pointer(ui, &list, rect.min, &mut outcome);
            paint_surface(ui.painter(), rect);
            list.paint(ui, placement.id, rect.min, &mut self.menu, &self.press);

            let last_submenu = self.last_submenu.take();
            let Some(item) = self.item_with_shown_submenu(lines, last_submenu) else {
                return;
            };
            // The first item of the submenu is at the height of its parent item.
            let mut anchor = list.line_rect(rect.min, item).with_max_x(rect.right());
            anchor.min.x = rect.left();
            anchor.min.y -= style::appearance(ui.ctx()).length(Length::Space4);
            let submenu_id = placement.id.with(("submenu", item));
            let submenu = submenu_lines(item);
            let submenu_list = List::new(ui.ctx(), &submenu, 0.0);
            let menu_outcome = outcome;
            let overlay = Overlay {
                id: submenu_id,
                name: "submenu",
                kind: OverlayKind::Menu,
                place: OverlayPlace::Beside {
                    item: anchor,
                    gap: 0.0,
                },
                size: submenu_list.size(),
            };
            let shown = OverlayHost::show(ui, overlay, |ui| {
                let rect = ui.max_rect();
                // If the submenu has its own surface, the keys arrive here, and
                // they can change the menu, which is already drawn.
                if self.apply_keys(ui, lines, &submenu_lines, &mut outcome) {
                    ui.ctx().request_repaint();
                }
                let last = last_submenu.filter(|last| last.item == item);
                let selected = self.apply_submenu_pointer(ui, &submenu_list, rect.min, item, last);
                if let Some(index) = selected {
                    outcome = Outcome::Selected(Choice {
                        item,
                        submenu_item: Some(index),
                    });
                }
                paint_surface(ui.painter(), rect);
                submenu_list.paint(ui, submenu_id, rect.min, &mut self.submenu, &self.press);
            });
            if shown.is_none() {
                // The host can call the contents of a popup that closes. We then
                // ignore the outcome of the submenu in this frame.
                outcome = menu_outcome;
                self.is_submenu_closed = true;
                self.submenu = Level::default();
                self.last_submenu = None;
            }
        });
        self.press.finish_frame(ctx);
        let Some(mut outcome) = shown else {
            return Outcome::Closed;
        };
        // The window gets a key that the user presses before the popup of the menu
        // opens, or while it replaces the popup of a different menu.
        if outcome == Outcome::StaysOpen {
            let keys = take_keys(ui);
            if let Some(exit) = self.apply_keys(&keys, lines) {
                outcome = Outcome::Leaves(exit);
            }
            if !keys.is_empty() {
                ctx.request_repaint();
            }
        }
        if outcome != Outcome::StaysOpen {
            // The owner closes the menu, but this frame shows it.
            ctx.request_repaint();
        }
        outcome
    }

    fn show_contents(&mut self, ui: &Ui, id: Id, list: &List) -> Outcome {
        let ctx = ui.ctx();
        let menu = ui.max_rect();
        let last = self.shown.take();
        let mut cursor_since_opening =
            self.cursor_since_opening(last.as_ref().map(|last| last.cursor_since_opening));
        self.note_cursor(ctx);

        let key_exit = self.apply_keys(&take_keys(ui), list.lines());
        let pointer_exit = self.apply_pointer(ui, list, &mut cursor_since_opening);
        paint_surface(ui.painter(), menu);
        list.show_lines(ui, id, menu.min, &mut self.menu, &self.press);

        let last_submenu = last.and_then(|last| last.submenu);
        let (submenu, submenu_exit) = self.show_submenu(ui, id, list, last_submenu).unzip();
        self.shown = Some(ShownMenu {
            rect_on_screen: rect_on_screen(ctx, menu),
            cursor_since_opening,
            submenu,
        });
        submenu_exit
            .flatten()
            .or(pointer_exit)
            .or(key_exit)
            .map_or(Outcome::StaysOpen, Outcome::Leaves)
    }

    fn show_submenu(
        &mut self,
        ui: &Ui,
        menu_id: Id,
        list: &List,
        last: Option<ShownSubmenu>,
    ) -> Option<(ShownSubmenu, Option<Exit>)> {
        let (parent_index, entries) = self.visible_submenu(list.lines(), last)?;
        let lines = submenu_lines(entries);
        let submenu_list = List::new(ui.ctx(), &lines, 0.0);
        let menu = ui.max_rect();
        let parent = list.line_rects(menu.min).nth(parent_index)?;
        let padding_above_first_item = style::appearance(ui.ctx()).length(List::VERTICAL_PADDING);
        let top_with_first_item_beside_parent = parent.top() - padding_above_first_item;
        let id = menu_id.with(("submenu", parent_index));
        let overlay = Overlay {
            id,
            name: "submenu",
            kind: OverlayKind::Menu,
            place: OverlayPlace::Beside {
                item: Rect::from_x_y_ranges(menu.x_range(), parent.y_range())
                    .with_min_y(top_with_first_item_beside_parent),
                gap: 0.0,
            },
            size: submenu_list.size(),
        };
        let last = last.filter(|last| last.parent_index == parent_index);
        let shown = OverlayHost::show(ui, overlay, |ui| {
            self.show_submenu_contents(ui, id, list, &submenu_list, parent_index, last)
        });
        let shown = shown.flatten();
        if shown.is_none() {
            self.submenu = SubmenuState::ClosedByUser;
        }
        shown
    }

    fn show_submenu_contents(
        &mut self,
        ui: &Ui,
        id: Id,
        menu_list: &List,
        submenu_list: &List,
        parent_index: usize,
        last: Option<ShownSubmenu>,
    ) -> Option<(ShownSubmenu, Option<Exit>)> {
        let ctx = ui.ctx();
        let keys = take_keys(ui);
        let key_exit = self.apply_keys(&keys, menu_list.lines());
        if !keys.is_empty() {
            // If the submenu has its own surface, the keys arrive here, and they can change
            // the menu, which is already drawn.
            ctx.request_repaint();
        }

        self.note_cursor(ctx);
        // The submenu can cover its parent item. A click without a move then starts an item
        // of the submenu only if a key made it the current item.
        let mut cursor_since_opening =
            self.cursor_since_opening(last.map(|last| last.cursor_since_opening));
        let SubmenuState::FollowsCurrentItem(level) = &mut self.submenu else {
            return None;
        };
        let submenu = ui.max_rect();
        let action = level.apply_pointer(
            ui,
            submenu_list,
            submenu.min,
            &mut self.press,
            &mut cursor_since_opening,
        );
        let pointer_exit = match action {
            Some(PointerAction::Select(index)) => Some(Exit::Selected(Choice {
                item: ChosenItem::InSubmenu {
                    parent_index,
                    index,
                },
                is_by_key: false,
            })),
            Some(PointerAction::MoveOnItem | PointerAction::PressItem) => {
                // After a drag out of the submenu and back, a different item is the current
                // item of the menu, which is already drawn.
                if self.menu.current_index() != Some(parent_index) {
                    self.menu.move_to_without_key(parent_index);
                    ctx.request_repaint();
                }
                KeyInput::Press {
                    key: Key::ArrowRight,
                    ..
                } => Some(Outcome::Next),
                _ => match self.submenu.apply_key(input, &submenu_lines(item))? {
                    LevelAction::Select(index) => Some(Outcome::Selected(Choice {
                        item,
                        submenu_item: Some(index),
                    })),
                    LevelAction::EnterSubmenu => None,
                },
            };
        }

        let action = match input {
            KeyInput::Press {
                key: Key::ArrowLeft,
                ..
            } => return Some(Exit::MovesTo(Neighbor::Previous)),
            KeyInput::Press {
                key: Key::ArrowRight,
                ..
            } if submenu_entries.is_none() => return Some(Exit::MovesTo(Neighbor::Next)),
            KeyInput::Press {
                key: Key::ArrowRight,
                ..
            } => Some(KeyAction::EnterSubmenu),
            _ => self.menu.apply_key(input, lines),
        };
        self.reset_submenu_after_change_from(index_before);
        match action? {
            KeyAction::Select(index) => Some(Exit::Selected(Choice {
                item: ChosenItem::InMenu(index),
                is_by_key: true,
            })),
            KeyAction::EnterSubmenu => {
                let lines = submenu_lines(submenu_entries?);
                self.submenu =
                    SubmenuState::FollowsCurrentItem(Level::opened_by_key(&lines, End::First));
                None
            }
        }
    }

    fn apply_pointer(
        &mut self,
        ui: &Ui,
        list: &List,
        resting_cursor: &mut RestingCursor,
    ) -> Option<Exit> {
        let index_before = self.menu.current_index();
        let origin = ui.max_rect().min;
        let action =
            self.menu
                .apply_pointer(ui, list, origin, &mut self.press, cursor_since_opening);
        self.reset_submenu_after_change_from(index_before);
        match action? {
            PointerAction::MoveOnItem => {
                // The cursor can come back from the submenu.
                if let SubmenuState::Open(submenu) = &mut self.submenu {
                    *submenu = Level::default();
                }
                None
            }
            PointerAction::PressItem => {
                self.submenu = SubmenuState::default();
                None
            }
            PointerAction::Select(index) => Some(Exit::Selected(Choice {
                item: ChosenItem::InMenu(index),
                is_by_key: false,
            })),
        }
    }

    fn reset_submenu_after_change_from(&mut self, index_before: Option<usize>) {
        if self.menu.current_index() != index_before {
            self.submenu = SubmenuState::default();
        }
    }

    fn cursor_since_opening(&self, last_frame: Option<CursorSinceOpening>) -> CursorSinceOpening {
        last_frame.unwrap_or_else(|| CursorSinceOpening::resting_at(self.last_cursor_on_screen))
    }

    fn note_cursor(&mut self, ctx: &Context) {
        self.last_cursor_on_screen = cursor_on_screen(ctx).or(self.last_cursor_on_screen);
    }
}

fn apply_key_in_submenu(
    submenu: &mut Level,
    input: KeyInput,
    parent_index: usize,
    entries: &[SubmenuEntry],
) -> Option<Exit> {
    match input {
        KeyInput::Press {
            key: Key::ArrowLeft,
            ..
        } => {
            *submenu = Level::default();
            None
        }
        KeyInput::Press {
            key: Key::ArrowRight,
            ..
        } => Some(Exit::MovesTo(Neighbor::Next)),
        _ => match submenu.apply_key(input, &submenu_lines(entries))? {
            KeyAction::Select(index) => Some(Exit::Selected(Choice {
                item: ChosenItem::InSubmenu {
                    parent_index,
                    index,
                },
                is_by_key: true,
            })),
            KeyAction::EnterSubmenu => None,
        },
    }
}
