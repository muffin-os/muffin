use std::mem;
use std::sync::Arc;

use egui::{Context, Event, Galley, Id, Key, Modifiers, Painter, Pos2, Rect, Ui, Vec2, pos2, vec2};
use muffin_settings::MenuRowMode;
use muffin_theme::{Length, Role, TextStyle};

use super::list::{End, Line};
use super::open_menu::{Choice, Exit, Neighbor, OpenMenu, Outcome, Placement};
use super::{CommandId, Entry, Menu, lines, paint_part_of_round_element};
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::controls::pass_state;
use crate::controls::placement::left_center_rect;
use crate::icons::{self, Icon};
use crate::menu_structure::MAX_TITLES;
use crate::overlay::{OverlayHost, OverlayPlace};
use crate::states::{Control, Element, Interaction, State};
use crate::tooltip::{MenuTitleState, Tooltip};
use crate::{dashed, focus_ring, keys, probe, style, text};

const TITLE_PROBE_NAMES: [&str; MAX_TITLES] = [
    "menu-title-0",
    "menu-title-1",
    "menu-title-2",
    "menu-title-3",
    "menu-title-4",
    "menu-title-5",
    "menu-title-6",
];

const MORE_TOOLTIP: &str = "More";

/// The row with the titles of all menus of a window. A window has one menu row.
///
/// With the setting [`MenuRowMode::AfterAlt`], the window shows the row only
/// after `Alt`, until the focus leaves the row.
///
/// If the titles do not fit, the menu of a `more` icon has the last ones.
#[derive(Debug, Clone, Copy)]
#[must_use = "`show` adds the menu row to the window"]
pub struct MenuRow<'a> {
    menus: &'a [Menu],
    min_width_after_titles: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MenuRowOutput {
    pub selected_command: Option<CommandId>,
    /// The height is zero while the window does not show the row.
    pub rect: Rect,
    /// The caller can draw in this part of the row.
    pub rect_after_titles: Rect,
}

impl MenuRowOutput {
    #[must_use]
    pub fn is_visible(&self) -> bool {
        self.rect.height() > 0.0
    }
}

impl<'a> MenuRow<'a> {
    /// The first menu is the menu of the application.
    pub const fn new(menus: &'a [Menu]) -> Self {
        Self {
            menus,
            min_width_after_titles: 0.0,
        }
    }

    /// Titles go behind the `more` icon if [`MenuRowOutput::rect_after_titles`]
    /// is narrower than `points` with them.
    pub const fn min_width_after_titles(mut self, points: f32) -> Self {
        self.min_width_after_titles = points;
        self
    }

    /// Adds the row to `ui` with its full width. Call the function in each
    /// frame, because the row reads `Alt` also while the window does not show it.
    pub fn show(self, ui: &mut Ui) -> MenuRowOutput {
        let ctx = ui.ctx().clone();
        let id = ui.make_persistent_id("menu row");
        let mut state = pass_state::take_from_last_pass::<RowState>(&ctx, id).unwrap_or_default();
        let output = self.show_with_state(ui, id, &mut state);
        pass_state::keep(&ctx, id, state);
        output
    }

    fn show_with_state(self, ui: &mut Ui, id: Id, state: &mut RowState) -> MenuRowOutput {
        let ctx = &ui.ctx().clone();
        let had_open_menu = state.open.is_some();
        let had_open_menu_in_last_pass =
            mem::replace(&mut state.had_open_menu_in_last_pass, had_open_menu);
        let top_left = ui.cursor().min;
        let is_covered_by_overlay = ctx
            .layer_id_at(top_left + Vec2::splat(1.0))
            .is_some_and(|layer| layer != ui.layer_id());
        let has_keyboard = !had_open_menu && !is_covered_by_overlay;
        let is_alt_tapped = ui.input(|input| {
            let events = input.raw.events.iter();
            events.fold(false, |is_tapped, event| {
                state.alt_tap_detector.detect_tap(event) | is_tapped
            })
        });

        let width = ui.available_width();
        let is_visible = style::appearance(ctx).settings.menu_row == MenuRowMode::Always
            || had_open_menu
            || state.focus_after_alt.is_some()
            || is_alt_tapped && has_keyboard;
        if !is_visible {
            let rect = Rect::from_min_size(top_left, vec2(width, 0.0));
            return MenuRowOutput {
                selected_command: None,
                rect,
                rect_after_titles: rect.with_min_x(rect.right()),
            };
        }

        let height = style::appearance(ctx).length(Length::SizeRow);
        let (_, rect) = ui.allocate_space(vec2(width, height));
        let row = Row::new(ctx, id, rect, self);
        row.paint_background(ui);
        row.move_focus_to_visible_element(ctx);
        let controls = row.add_controls(ui);

        let arrow_press = row.arrow_press_on_title(ui).filter(|_| has_keyboard);
        if has_keyboard {
            match arrow_press {
                Some(press) => row.open_by_arrow(ctx, state, press),
                None => row.open_by_control(ui, state, &controls),
            }
            if is_alt_tapped {
                row.take_focus_after_alt(ctx, state);
            } else {
                row.update_focus_after_alt(ui, state);
            }
        } else {
            row.follow_cursor(ui, state);
        }
        let highlighted_title = state
            .open
            .as_ref()
            .and_then(|open| row.visible_element_of(open.title))
            .map(|element| element.title());
        // An open menu takes the cursor from the controls of the window. If the last pass
        // still showed a menu that closed, egui does this also in this pass. A disabled
        // title still shows its reason, and a reason that a key hid stays invisible.
        let disabled_title_at_cursor = ui
            .input(|input| input.pointer.hover_pos())
            .and_then(|cursor| match &state.open {
                Some(open) => row.other_element_at(ctx, open, cursor),
                None if had_open_menu_in_last_pass => row.element_at(cursor),
                None => None,
            })
            .map(|element| element.title())
            .filter(|title| !row.is_enabled(*title));
        let selected_command = row.show_menu(ui, state);

        for (element, control) in row.elements.iter().zip(&controls) {
            let title = element.title();
            let (kind, look) = if highlighted_title == Some(title) {
                (Element::Accent, State::Default)
            } else if row.is_enabled(title) {
                (Element::NoFill, control.state)
            } else {
                (Element::NoFill, State::Disabled)
            };
            element.paint(&ui.painter_at(rect), kind, look);
            if let Some(tooltip) = row.tooltip(title) {
                Tooltip::new(tooltip)
                    .for_menu_title(MenuTitleState {
                        is_hovered_below_menu: disabled_title_at_cursor == Some(title),
                        // `Down` and `Up` can give the focus to a neighbor for a moment,
                        // before the row gives it back to the title.
                        is_tooltip_hidden_on_arrival: arrow_press.is_some(),
                    })
                    .show(ui, &control.response);
            }
        }
        row.record(ctx);
        MenuRowOutput {
            selected_command,
            rect,
            rect_after_titles: row.rect_after_titles(ctx),
        }
    }
}

#[derive(Clone, Default)]
struct RowState {
    alt_tap_detector: AltTapDetector,
    open: Option<OpenTitle>,
    had_open_menu_in_last_pass: bool,
    focus_after_alt: Option<FocusAfterAlt>,
}

impl RowState {
    fn give_back_focus_from_before_alt(&mut self, ctx: &Context) {
        self.focus_after_alt = match self.focus_after_alt.take() {
            Some(FocusAfterAlt::InRow {
                previous_focus: Some(control),
            }) => {
                ctx.memory_mut(|memory| memory.request_focus(control));
                None
            }
            Some(
                FocusAfterAlt::InRow {
                    previous_focus: None,
                }
                | FocusAfterAlt::LeavesRow,
            ) => Some(FocusAfterAlt::LeavesRow),
            None => None,
        };
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Title {
    Menu(usize),
    More,
}

impl Title {
    pub fn control_id(self, row: Id) -> Id {
        row.with(self)
    }
}

#[derive(Clone)]
struct OpenTitle {
    title: Title,
    menu: OpenMenu,
    had_row_focus: bool,
}

#[derive(Clone)]
enum FocusAfterAlt {
    InRow { previous_focus: Option<Id> },
    // No control had the focus before `Alt`. When a menu closes, the overlay host gives the
    // focus back to its title, so the row must remove that focus in the next frame.
    LeavesRow,
}

#[derive(Clone, Copy)]
struct ArrowPress {
    title: Title,
    first_current_item: End,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum AltTapDetector {
    #[default]
    WaitsForAlt,
    OnlyAltDown,
    TapImpossible,
}

impl AltTapDetector {
    fn detect_tap(&mut self, event: &Event) -> bool {
        match *event {
            // egui has no key event for a modifier key.
            Event::ModifiersChanged(modifiers) => {
                let next = match (*self, modifiers) {
                    (_, Modifiers::NONE) => Self::WaitsForAlt,
                    (Self::WaitsForAlt, Modifiers::ALT) => Self::OnlyAltDown,
                    _ => Self::TapImpossible,
                };
                let before = mem::replace(self, next);
                before == Self::OnlyAltDown && next == Self::WaitsForAlt
            }
            Event::Key { pressed: true, .. }
            | Event::PointerButton { .. }
            | Event::MouseWheel { .. } => {
                if *self == Self::OnlyAltDown {
                    *self = Self::TapImpossible;
                }
                false
            }
            Event::WindowFocused(false) => {
                *self = Self::WaitsForAlt;
                false
            }
            _ => false,
        }
    }
}

struct Row<'a> {
    id: Id,
    rect: Rect,
    menus: &'a [Menu],
    elements: Vec<RowElement>,
}

struct RowElement {
    id: Id,
    rect: Rect,
    content: ElementContent,
}

enum ElementContent {
    Title {
        menu_index: usize,
        text: Arc<Galley>,
    },
    MoreIcon,
}

fn left_of_first_title(ctx: &Context, row: Rect) -> f32 {
    row.left() + style::appearance(ctx).length(Length::Space4)
}

impl<'a> Row<'a> {
    fn new(ctx: &Context, id: Id, rect: Rect, row: MenuRow<'a>) -> Self {
        let MenuRow {
            menus,
            min_width_after_titles,
        } = row;
        let appearance = style::appearance(ctx);
        let scale = appearance.scale();
        let padding = 2.0 * appearance.length(Length::Space8);
        let texts: Vec<Arc<Galley>> = menus
            .iter()
            .enumerate()
            .map(|(index, menu)| {
                let style = if index == 0 {
                    TextStyle::BodyStrong
                } else {
                    TextStyle::Body
                };
                text::cut_end(ctx, menu.title.as_str(), style, Role::Text, f32::INFINITY)
            })
            .collect();
        let title_width = |text: &Galley| scale.round_up(text.size().x) + padding;
        let more_width = appearance.length(Length::SizeIcon) + padding;

        let mut left = left_of_first_title(ctx, rect);
        let max_width = rect.right() - left - min_width_after_titles;
        let fits = |width: f32| scale.fits(width, max_width);
        let all_width: f32 = texts.iter().map(|text| title_width(text)).sum();
        let visible_count = if fits(all_width) {
            texts.len()
        } else {
            let widths_to_title = texts.iter().scan(0.0, |width, text| {
                *width += title_width(text);
                Some(*width)
            });
            widths_to_title
                .take_while(|width| fits(width + more_width))
                .count()
        };

        let more = (visible_count < texts.len()).then_some(ElementContent::MoreIcon);
        let elements = texts
            .into_iter()
            .take(visible_count)
            .enumerate()
            .map(|(menu_index, text)| ElementContent::Title { menu_index, text })
            .chain(more)
            .map(|content| {
                let width = match &content {
                    ElementContent::Title { text, .. } => title_width(text),
                    ElementContent::MoreIcon => more_width,
                };
                let place = Rect::from_min_size(pos2(left, rect.top()), vec2(width, rect.height()));
                left = place.right();
                RowElement {
                    id: content.title().control_id(id),
                    rect: place,
                    content,
                }
            })
            .collect();
        Self {
            id,
            rect,
            menus,
            elements,
        }
    }

    fn add_controls(&self, ui: &Ui) -> Vec<Interaction> {
        let first_enabled = self.first_enabled_title();
        self.elements
            .iter()
            .map(|element| {
                Control::new(element.id, element.rect)
                    // A disabled title is a member of the group, because the arrow
                    // keys stop on it. `Tab` does not go to a row in which all titles
                    // are disabled.
                    .enabled(first_enabled.is_some())
                    .in_group(
                        self.id.with("titles"),
                        Some(element.title()) == first_enabled,
                    )
                    .act_on_press(ui)
            })
            .collect()
    }

    fn rect_after_titles(&self, ctx: &Context) -> Rect {
        let left = self.elements.last().map_or_else(
            || left_of_first_title(ctx, self.rect),
            |last| last.rect.right(),
        );
        self.rect.with_min_x(left.min(self.rect.right()))
    }

    fn first_hidden_index(&self) -> usize {
        self.elements
            .iter()
            .filter(|element| element.title() != Title::More)
            .count()
    }

    fn hidden_menus(&self) -> &'a [Menu] {
        &self.menus[self.first_hidden_index()..]
    }

    fn entries(&self, menu_index: usize) -> &'a [Entry] {
        self.menus
            .get(menu_index)
            .map_or(&[], |menu| menu.entries.as_slice())
    }

    fn is_enabled(&self, title: Title) -> bool {
        match title {
            Title::Menu(index) => self.menus.get(index).is_some_and(Menu::is_enabled),
            Title::More => !self.hidden_menus().is_empty(),
        }
    }

    fn first_enabled_title(&self) -> Option<Title> {
        self.elements
            .iter()
            .map(RowElement::title)
            .find(|title| self.is_enabled(*title))
    }

    fn visible_element_of(&self, title: Title) -> Option<&RowElement> {
        let title = match title {
            Title::Menu(index) if index >= self.first_hidden_index() => Title::More,
            _ => title,
        };
        self.elements
            .iter()
            .find(|element| element.title() == title)
    }

    fn other_element_at(
        &self,
        ctx: &Context,
        open: &OpenTitle,
        position: Pos2,
    ) -> Option<&RowElement> {
        if open.menu.covers(ctx, position) {
            return None;
        }
        self.element_at(position)
            .filter(|element| element.title() != open.title)
    }

    fn element_at(&self, position: Pos2) -> Option<&RowElement> {
        self.elements
            .iter()
            // The edge between two titles is a part of the right title only.
            // `Rect::contains` is true for the two titles.
            .rfind(|element| element.rect.contains(position))
    }

    // The row can get a new width while one of its elements has the focus. If that element is
    // not visible with the new width, the last element gets the focus. This must occur before
    // the row adds its controls, or a control outside the row gets the next key.
    fn move_focus_to_visible_element(&self, ctx: &Context) {
        let Some(focus) = ctx.memory(|memory| memory.focused()) else {
            return;
        };
        let is_in_row = (0..self.menus.len())
            .map(Title::Menu)
            .chain([Title::More])
            .any(|title| title.control_id(self.id) == focus);
        let is_visible = self.elements.iter().any(|element| element.id == focus);
        if is_in_row
            && !is_visible
            && let Some(last) = self.elements.last()
        {
            ctx.memory_mut(|memory| memory.request_focus(last.id));
        }
    }

    fn focused_element(&self, ctx: &Context) -> Option<&RowElement> {
        self.elements
            .iter()
            .find(|element| keys::has_focus(ctx, element.id))
    }

    fn lines(&self, title: Title) -> Vec<Line<'a>> {
        match title {
            Title::Menu(index) => lines(self.entries(index)),
            Title::More => self
                .hidden_menus()
                .iter()
                .map(Menu::line_of_hidden_title)
                .collect(),
        }
    }

    fn arrow_press_on_title(&self, ui: &Ui) -> Option<ArrowPress> {
        let first_current_item = ui.input(|input| {
            input.raw.events.iter().find_map(|event| match *event {
                Event::Key {
                    key: Key::ArrowDown,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } => Some(End::First),
                Event::Key {
                    key: Key::ArrowUp,
                    pressed: true,
                    modifiers: Modifiers::NONE,
                    ..
                } => Some(End::Last),
                _ => None,
            })
        })?;
        // The titles are a group, so the key already moved the focus to a neighbor.
        let had_focus =
            |element: &&RowElement| ui.memory(|memory| memory.had_focus_last_frame(element.id));
        let element = self.elements.iter().find(had_focus)?;
        Some(ArrowPress {
            title: element.title(),
            first_current_item,
        })
    }

    fn open_by_arrow(&self, ctx: &Context, state: &mut RowState, press: ArrowPress) {
        let ArrowPress {
            title,
            first_current_item,
        } = press;
        ctx.memory_mut(|memory| memory.request_focus(title.control_id(self.id)));
        if self.is_enabled(title) {
            state.open = Some(OpenTitle {
                title,
                menu: OpenMenu::opened_by_key(&self.lines(title), first_current_item),
                had_row_focus: true,
            });
        }
    }

    fn open_by_control(&self, ui: &Ui, state: &mut RowState, controls: &[Interaction]) {
        let activated = self
            .elements
            .iter()
            .zip(controls)
            .map(|(element, control)| (element.title(), control))
            .find(|(_, control)| control.is_activated)
            .filter(|(title, _)| self.is_enabled(*title));
        if let Some((title, control)) = activated {
            state.open = Some(OpenTitle {
                title,
                menu: OpenMenu::opened_by_control(ui, control, &self.lines(title)),
                had_row_focus: self.focused_element(ui.ctx()).is_some(),
            });
        }
    }

    fn follow_cursor(&self, ui: &Ui, state: &mut RowState) {
        let ctx = ui.ctx();
        let last_position = ui.input(|input| {
            input.events.iter().rev().find_map(|event| match *event {
                Event::PointerMoved(position) => Some(position),
                _ => None,
            })
        });
        let Some(position) = last_position else {
            return;
        };
        let next = state.open.as_ref().and_then(|open| {
            let element = self.other_element_at(ctx, open, position)?;
            self.is_enabled(element.title()).then(|| {
                let menu = open.menu.opened_by_cursor(ctx, element.rect);
                self.open_in_place_of(ctx, open, element.title(), menu)
            })
        });
        if next.is_some() {
            state.open = next;
        }
    }

    // If this frame already showed `last`, the next frame shows the new menu, and the overlay
    // host does not close `last` before that. Thus a key that comes between the two frames is
    // for the new menu and not for the title.
    fn open_in_place_of(
        &self,
        ctx: &Context,
        last: &OpenTitle,
        title: Title,
        mut menu: OpenMenu,
    ) -> OpenTitle {
        menu.take_cursor_of(&last.menu);
        if last.had_row_focus
            && let Some(element) = self.visible_element_of(title)
        {
            // The title gets the focus when the menu closes.
            ctx.memory_mut(|memory| memory.request_focus(element.id));
        }
        OpenTitle {
            title,
            menu,
            had_row_focus: last.had_row_focus,
        }
    }

    fn show_menu(&self, ui: &Ui, state: &mut RowState) -> Option<CommandId> {
        let mut open = state.open.take()?;
        let title = open.title;
        // The program can remove or disable the menu while it is open.
        let element = self
            .visible_element_of(title)
            .filter(|_| self.is_enabled(title))?;
        let placement = Placement {
            id: self.id.with(("menu", title)),
            probe_name: "menu",
            place: OverlayPlace::Below {
                control: element.rect,
                gap: 0.0,
            },
        };
        let outcome = open.menu.show(ui, placement, &self.lines(title));
        let ctx = ui.ctx();
        if let Title::Menu(index) = title {
            for entry in self.entries(index) {
                entry.record(ctx);
            }
        }

        match (title, outcome) {
            (_, Outcome::Closed) => {}
            (_, Outcome::StaysOpen) => state.open = Some(open),
            (Title::Menu(index), Outcome::Leaves(Exit::Selected(choice))) => {
                OverlayHost::close(ctx, placement.id);
                state.give_back_focus_from_before_alt(ctx);
                return choice
                    .command_in(self.entries(index))
                    .map(|command| command.id.clone());
            }
            (Title::More, Outcome::Leaves(Exit::Selected(choice))) => {
                let title = Title::Menu(self.first_hidden_index() + choice.item.index_in_menu());
                let menu = self.menu_after_choice_in_more(title, choice);
                state.open = Some(self.open_in_place_of(ctx, &open, title, menu));
            }
            (_, Outcome::Leaves(Exit::MovesTo(neighbor))) => {
                state.open = Some(match self.neighbor(&open, neighbor) {
                    Some((title, menu)) => self.open_in_place_of(ctx, &open, title, menu),
                    None => open,
                });
            }
        }
        None
    }

    fn menu_after_choice_in_more(&self, title: Title, choice: Choice) -> OpenMenu {
        if choice.is_by_key {
            OpenMenu::opened_by_key(&self.lines(title), End::First)
        } else {
            OpenMenu::default()
        }
    }

    // A hidden menu is behind its item of the menu of the `more` icon, as a submenu is behind
    // its item. Thus `Left` goes back to that item, and `Right` has no next menu.
    fn neighbor(&self, open: &OpenTitle, neighbor: Neighbor) -> Option<(Title, OpenMenu)> {
        let first_hidden = self.first_hidden_index();
        let title = match (open.title, neighbor) {
            (Title::Menu(index), Neighbor::Previous) if index >= first_hidden => {
                let menu = OpenMenu::with_current(index - first_hidden);
                return Some((Title::More, menu));
            }
            (Title::Menu(index), Neighbor::Next) if index >= first_hidden => None,
            (Title::More, Neighbor::Next) => {
                let title = Title::Menu(first_hidden + open.menu.current_index()?);
                self.is_enabled(title).then_some(title)
            }
            (Title::Menu(_), _) | (Title::More, Neighbor::Previous) => {
                self.enabled_title_beside(open.title, neighbor)
            }
        }?;
        let menu = OpenMenu::opened_by_key(&self.lines(title), End::First);
        Some((title, menu))
    }

    fn enabled_title_beside(&self, title: Title, neighbor: Neighbor) -> Option<Title> {
        let titles = self.elements.iter().map(RowElement::title);
        let is_enabled = |title: &Title| self.is_enabled(*title);
        match neighbor {
            Neighbor::Next => titles
                .skip_while(|other| *other != title)
                .skip(1)
                .find(is_enabled),
            Neighbor::Previous => titles
                .take_while(|other| *other != title)
                .filter(is_enabled)
                .last(),
        }
    }

    fn take_focus_after_alt(&self, ctx: &Context, state: &mut RowState) {
        if self.focused_element(ctx).is_some() {
            return;
        }
        let first_enabled = self.first_enabled_title();
        let Some(target) = first_enabled.and_then(|title| self.visible_element_of(title)) else {
            return;
        };
        let previous_focus = ctx.memory(|memory| memory.focused());
        state.focus_after_alt = Some(FocusAfterAlt::InRow { previous_focus });
        ctx.memory_mut(|memory| memory.request_focus(target.id));
    }

    fn update_focus_after_alt(&self, ui: &Ui, state: &mut RowState) {
        let ctx = ui.ctx();
        let Some(focus_after_alt) = &state.focus_after_alt else {
            return;
        };
        let focused = self.focused_element(ctx);
        match (focus_after_alt, focused) {
            (FocusAfterAlt::LeavesRow, Some(element)) => {
                ctx.memory_mut(|memory| memory.surrender_focus(element.id));
                state.focus_after_alt = None;
            }
            // A menu that opens in this frame took the focus from its title.
            (FocusAfterAlt::InRow { .. }, _) if state.open.is_some() => {}
            (FocusAfterAlt::InRow { .. }, Some(_)) => {
                if take_escape(ui) {
                    state.give_back_focus_from_before_alt(ctx);
                    self.update_focus_after_alt(ui, state);
                }
            }
            (_, None) => state.focus_after_alt = None,
        }
        if state.focus_after_alt.is_none() {
            // The window can hide the row now.
            ctx.request_repaint();
        }
    }

    fn tooltip(&self, title: Title) -> Option<&'a str> {
        match title {
            Title::Menu(index) => self.menus.get(index)?.disabled_reason.as_deref(),
            Title::More => Some(MORE_TOOLTIP),
        }
    }

    fn paint_background(&self, ui: &Ui) {
        let ctx = ui.ctx();
        let line_width = style::appearance(ctx).length(Length::LineWidth);
        let painter = ui.painter();
        painter.rect_filled(self.rect, 0.0, style::color(ctx, Role::SurfaceRaised));
        let line = self.rect.with_min_y(self.rect.bottom() - line_width);
        painter.rect_filled(line, 0.0, style::color(ctx, Role::Border));
        probe::widget(ctx, "menu-row", self.rect);
    }

    fn record(&self, ctx: &Context) {
        audit::record(ctx, || {
            Record::Menus(self.menus.iter().map(Menu::outline).collect())
        });
        for menu in self.menus {
            menu.record_title(ctx);
        }
        if !self.hidden_menus().is_empty() {
            audit::record(ctx, || {
                Record::Control(ControlRecord {
                    name: ControlName::ActionIcon(Icon::More),
                    availability: Availability::Enabled,
                    shortcut: None,
                    tooltip: Some(MORE_TOOLTIP.to_owned()),
                })
            });
        }
    }
}

impl ElementContent {
    const fn title(&self) -> Title {
        match self {
            Self::Title { menu_index, .. } => Title::Menu(*menu_index),
            Self::MoreIcon => Title::More,
        }
    }

    fn size(&self, ctx: &Context) -> Vec2 {
        match self {
            Self::Title { text, .. } => text.size(),
            Self::MoreIcon => Vec2::splat(style::appearance(ctx).length(Length::SizeIcon)),
        }
    }

    fn probe_name(&self) -> Option<&'static str> {
        match self {
            Self::Title { menu_index, .. } => TITLE_PROBE_NAMES.get(*menu_index).copied(),
            Self::MoreIcon => Some("menu-more"),
        }
    }
}

impl RowElement {
    const fn title(&self) -> Title {
        self.content.title()
    }

    fn paint(&self, painter: &Painter, kind: Element, state: State) {
        let ctx = painter.ctx();
        let appearance = style::appearance(ctx);
        let rect = self.rect;
        if let Some(fill) = kind.fill(ctx, state) {
            painter.rect_filled(rect, appearance.corner_radius(), fill);
        }
        let color = style::color(ctx, kind.text_role(state));
        if kind == Element::Accent {
            let line = rect.with_min_y(rect.bottom() - appearance.length(Length::Space2));
            paint_part_of_round_element(painter, rect, line, color);
        }

        let left = rect.left() + appearance.length(Length::Space8);
        let size = self.content.size(ctx);
        let content = left_center_rect(painter, rect.with_min_x(left), size);
        match &self.content {
            ElementContent::Title { text, .. } => {
                painter.galley_with_override_text_color(content.min, Arc::clone(text), color);
            }
            ElementContent::MoreIcon => icons::paint(painter, content, Icon::More, color),
        }
        if state == State::Disabled {
            dashed::below_label(painter, content);
        }
        if keys::has_focus(ctx, self.id) {
            focus_ring::inside(painter, rect, kind);
        }
        if let Some(name) = self.content.probe_name() {
            probe::widget(ctx, name, rect);
        }
    }
}

fn take_escape(ui: &Ui) -> bool {
    let is_escape = |event: &Event| {
        matches!(
            event,
            Event::Key {
                key: Key::Escape,
                pressed: true,
                // A repeated press belongs to an `Esc` that closed something before.
                repeat: false,
                modifiers: Modifiers::NONE,
                ..
            }
        )
    };
    ui.input_mut(|input| {
        let count = input.events.len();
        input.events.retain(|event| !is_escape(event));
        input.events.len() < count
    })
}
