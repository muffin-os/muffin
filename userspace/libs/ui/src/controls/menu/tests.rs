use std::mem;
use std::time::Duration;

use egui::{
    Color32, Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Ui,
    Vec2, pos2, vec2,
};
use muffin_theme::{Focus, Role};

use super::list::{List, ListState};
use super::*;
use crate::controls::dialog::{Dialog, ShownDialog};
use crate::overlay::popup_tests::TestCompositor;
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::{Control, Interaction};
use crate::style::Appearance;
use crate::style::tests::{appearance_with, context, window_input};
use crate::{menu_structure, runtime};

const REASON: &str = "This note has no older version.";
const OUTSIDE: Pos2 = pos2(600.0, 200.0);

fn note_menu() -> Menu {
    let command = |label: &'static str| Command::new(label, label);
    let folders = Submenu::new(
        "Move to",
        [
            command("Garden").into(),
            SubmenuEntry::Separator,
            command("Kitchen").into(),
        ],
    );
    Menu::new(
        "Note",
        [
            command("New").shortcut("Ctrl+N".parse().unwrap()).into(),
            command("Open").into(),
            Entry::Separator,
            command("Rename").shortcut("F2".parse().unwrap()).into(),
            folders.into(),
            Entry::Separator,
            command("Pin").switch(true).into(),
            command("Restore").disabled(REASON).into(),
        ],
    )
}

// The distance from the top edge of a menu to the center of the first
// two items, as `components/menu.md` gives the sizes.
const NEW: f32 = 4.0 + 14.0;
const OPEN: f32 = NEW + 28.0;

/// A window with elements that have a context menu.
struct Window {
    ctx: Context,
    appearance: Appearance,
    /// A list with a context menu.
    list: Option<Rect>,
    /// The rows of `list`. Each row has its own context menu.
    list_rows: Vec<Rect>,
    commands: Vec<String>,
    shapes: Vec<Shape>,
    time_secs: f64,
}

impl Window {
    fn new() -> Self {
        let appearance = appearance_with("");
        let ctx = context(appearance.clone());
        runtime::prepare_input(&ctx);
        let mut window = Self {
            ctx,
            appearance,
            list: None,
            list_rows: Vec::new(),
            commands: Vec::new(),
            shapes: Vec::new(),
            time_secs: 1.0,
        };
        window.settle();
        window
    }

    /// Runs one frame.
    fn run(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = RawInput {
            events,
            time: Some(self.time_secs),
            ..window_input()
        };
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| self.show(ui));
        self.shapes = std::mem::take(&mut output.shapes)
            .into_iter()
            .map(|shape| match shape.shape {
                // We paint a part of an element as the full element in a smaller clip
                // rectangle, for example the bar at the left edge of the current item.
                Shape::Rect(mut rect) => {
                    rect.rect = rect.rect.intersect(shape.clip_rect);
                    Shape::Rect(rect)
                }
                other => other,
            })
            .collect();
        output.drop_without_applying_deltas();
    }

    fn show(&mut self, ui: &Ui) {
        let mut started = None;
        if !self.is_row_hidden {
            let area = Rect::from_min_size(pos2(0.0, self.row_top), vec2(self.row_width, WINDOW.y));
            let mut row_ui = ui.new_child(UiBuilder::new().max_rect(area));
            self.row_id = row_ui.make_persistent_id("menu row");
            let row = MenuRow::new(&self.menus)
                .end_width(self.end_width)
                .show(&mut row_ui);
            started = row.command.clone();
            self.row = Some(row);
        }
        if !self.is_editor_gone {
            let editor = Control::new(editor(), EDITOR).act_on_release(ui);
            self.editor_activations += usize::from(editor.is_activated);
        }
        if self.has_dialog {
            let dialog = Overlay {
                id: Id::unique("dialog"),
                name: "dialog",
                kind: OverlayKind::Dialog,
                place: OverlayPlace::TopLeftAt(pos2(100.0, 100.0)),
                size: vec2(100.0, 100.0),
            };
            self.has_dialog = OverlayHost::show(ui, dialog, |_| ()).is_some();
        }
        if let Some(dialog) = self.dialog_of_commands
            && (started.is_some() || self.open_dialog.is_some())
        {
            let area = Rect::from_min_max(pos2(0.0, 28.0), WINDOW.to_pos2());
            self.open_dialog = dialog.show(ui, area, |_| ()).shown;
            if let Some(shown) = &self.open_dialog
                && shown.cancel.is_activated
            {
                self.open_dialog = None;
            }
        }
        for (index, rect) in self.elements_with_context_menu.iter().enumerate() {
            let response = ui.interact(*rect, element(index), egui::Sense::hover());
            started = started.or(context_menu(ui, &response, || {
                vec![
                    Command::new(format!("copy-{index}"), "Copy").into(),
                    Command::new(format!("delete-{index}"), "Delete").into(),
                ]
            }));
        }
        self.commands
            .extend(started.map(|command| command.as_str().to_owned()));
    }

    /// Runs the frames that the toolkit asks for after an event.
    fn settle(&mut self) {
        for _ in 0..3 {
            self.run(vec![]);
        }
    }

    fn let_cursor_rest(&mut self) {
        self.time_secs += 1.0;
        self.settle();
    }

    fn move_to(&mut self, position: Pos2) {
        self.run(vec![Event::PointerMoved(position)]);
        self.settle();
    }

    fn press_button_without_move(&mut self, position: Pos2, button: PointerButton) {
        self.run(vec![button_event(position, button, true)]);
        self.settle();
    }

    fn release_button(&mut self, position: Pos2, button: PointerButton) {
        self.run(vec![button_event(position, button, false)]);
        self.settle();
    }

    fn press(&mut self, position: Pos2) {
        self.move_to(position);
        self.press_button_without_move(position, PointerButton::Primary);
    }

    fn release(&mut self, position: Pos2) {
        self.release_button(position, PointerButton::Primary);
    }

    fn click(&mut self, position: Pos2) {
        self.press(position);
        self.release(position);
    }

    fn key(&mut self, key: Key) {
        self.key_down(key);
        self.key_up(key);
    }

    fn keys(&mut self, keys: &[Key]) {
        for key in keys {
            self.key(*key);
        }
    }

    fn key_down(&mut self, key: Key) {
        self.run(vec![key_press(key)]);
        self.settle();
    }

    fn key_up(&mut self, key: Key) {
        self.run(vec![key_release(key)]);
        self.settle();
    }

    fn tap_alt(&mut self) {
        self.run(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        self.run(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.settle();
    }

    fn focus_editor(&mut self) {
        self.ctx.memory_mut(|memory| memory.request_focus(editor()));
        self.settle();
    }

    /// The part of the window with the focus.
    fn focus(&self) -> &'static str {
        const TITLES: [&str; 4] = ["title 0", "title 1", "title 2", "title 3"];
        let has_focus = |id| keys::has_focus(&self.ctx, id);
        if has_focus(editor()) {
            return "editor";
        }
        if has_focus(self.more_id()) {
            return "more";
        }
        let title = (0..TITLES.len()).find(|index| has_focus(self.row_id.with(*index)));
        title.map_or("none", |index| TITLES[index])
    }

    fn more_id(&self) -> Id {
        self.row_id.with(usize::MAX)
    }

    fn title(&self, index: usize) -> Rect {
        self.element_rect(self.row_id.with(index))
    }

    fn element_rect(&self, id: Id) -> Rect {
        self.ctx
            .read_response(id)
            .expect("the title is visible")
            .rect
    }

    /// Opens the menu of a title with the mouse.
    fn open(&mut self, index: usize) {
        self.click(self.title(index).center());
        assert_eq!(self.menus_on_screen().len(), 1);
    }

    /// Opens the menu of `note_menu` with the keyboard. The first item is the
    /// current item.
    fn open_note_with_keys(&mut self) {
        self.focus_editor();
        self.tap_alt();
        self.key(Key::ArrowRight);
        self.key(Key::ArrowDown);
        assert_eq!(self.current(), ["New"]);
    }

    fn open_note_with_keys_at(&mut self, item: NoteItem) {
        self.open_note_with_keys();
        self.keys(item.keys_from_first_item());
        assert_eq!(self.current_labels(), item.current_labels());
    }

    fn menus_on_screen(&self) -> Vec<Rect> {
        let fill = self.color(Role::SurfaceRaised);
        let outline = self.color(Role::BorderStrong);
        self.shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect(rect) if rect.fill == fill && rect.stroke.color == outline => {
                    Some(rect.rect)
                }
                _ => None,
            })
            .collect()
    }

    fn in_top_menu(&self, y: f32) -> Pos2 {
        let menu = self.menus_on_screen().pop().expect("a menu is open");
        position_beside_labels(menu, y)
    }

    fn color(&self, role: Role) -> Color32 {
        self.appearance.color(role, Focus::Focused)
    }
}

impl Opener {
    fn show(&mut self, ui: &Ui) -> Option<CommandId> {
        let entries = note_menu().entries;
        let control = || Control::new(opener_id(), OPENER).act_on_press(ui);
        match self {
            Self::MenuTitle => None,
            Self::ContextMenu => {
                let sense = egui::Sense::hover();
                let element = ui.interact(ELEMENT_WITH_CONTEXT_MENU, opener_id(), sense);
                context_menu(ui, &element, || entries)
            }
            Self::MenuBelow => menu_below(ui, &control(), "below", || entries)
                .selected_command()
                .cloned(),
            Self::Select { open_list } => {
                if control().is_activated {
                    *open_list = Some(ListState::new(ui, OPENER, Some(0)));
                }
                let state = open_list.as_mut()?;
                let lines = lines(&entries);
                let list = List::new(ui.ctx(), &lines, 0.0);
                let id = Id::unique("select list");
                let overlay = Overlay {
                    id,
                    name: "select",
                    kind: OverlayKind::Menu,
                    place: OverlayPlace::Below {
                        control: OPENER,
                        gap: 0.0,
                    },
                    size: list.size(),
                };
                let shown = OverlayHost::show(ui, overlay, |ui| {
                    paint_surface(ui.painter(), ui.max_rect());
                    list.show(ui, id, ui.max_rect().min, state)
                });
                let Some(selected) = shown else {
                    *open_list = None;
                    return None;
                };
                let selected = selected?;
                OverlayHost::close(ui.ctx(), id);
                *open_list = None;
                match &entries[selected] {
                    Entry::Command(command) => Some(command.id.clone()),
                    entry => panic!("the list must not select {entry:?}"),
                }
            }
        }
    }
}

fn editor() -> Id {
    Id::unique("editor")
}

fn element(index: usize) -> Id {
    Id::unique(("element", index))
}

fn position_beside_labels(menu: Rect, y: f32) -> Pos2 {
    menu.left_top() + vec2(150.0, y)
}

fn position_mut(event: &mut Event) -> Option<&mut Pos2> {
    match event {
        Event::PointerMoved(position) | Event::PointerButton { pos: position, .. } => {
            Some(position)
        }
        _ => None,
    }
}

fn button_event(position: Pos2, button: PointerButton, is_press: bool) -> Event {
    Event::PointerButton {
        pos: position,
        button,
        pressed: is_press,
        modifiers: Modifiers::NONE,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyChange {
    Press,
    Repeat,
    Release,
}

impl KeyChange {
    fn of_event(pressed: bool, repeat: bool) -> Self {
        match (pressed, repeat) {
            (true, false) => Self::Press,
            (true, true) => Self::Repeat,
            (false, _) => Self::Release,
        }
    }
}

fn key_event(key: Key, change: KeyChange) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: change != KeyChange::Release,
        repeat: change == KeyChange::Repeat,
        modifiers: Modifiers::NONE,
    }
}

const LIST: Rect = Rect::from_min_max(pos2(20.0, 60.0), pos2(220.0, 390.0));

const FIRST_LIST_ROW: Rect = Rect::from_min_max(LIST.min, pos2(LIST.max.x, 88.0));
const LAST_LIST_ROW: Rect = Rect::from_min_max(pos2(LIST.min.x, 362.0), LIST.max);

fn window_with_list() -> Window {
    let mut window = Window::new();
    window.elements_with_context_menu = vec![LIST, FIRST_LIST_ROW, LAST_LIST_ROW];
    window.settle();
    window
}

#[test]
fn given_element_when_secondary_button_pressed_then_context_menu_at_the_cursor() {
    let mut window = window_with_list();
    let position = pos2(100.0, 200.0);
    window.click(position);
    assert_eq!(window.menus_on_screen(), []);

    window.move_to(position);
    window.run(vec![button_event(position, PointerButton::Secondary, true)]);
    let menus = window.menus_on_screen();
    assert_eq!(menus.len(), 1);
    assert_eq!(menus[0].min, position);
    window.release_button(position, PointerButton::Secondary);
    assert_eq!(window.menus_on_screen().len(), 1);

    window.click(window.in_top_menu(OPEN_CENTER_Y));
    assert_eq!(window.commands, ["delete-0"]);
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_context_menu_when_used_with_keys_then_command() {
    let mut window = window_with_list();
    window.secondary_click(LIST.center());

    window.key(Key::ArrowDown);
    window.key(Key::Enter);

    assert_eq!(window.commands, ["copy-0"]);
}

#[test]
fn given_context_menu_when_secondary_button_pressed_outside_then_it_only_closes() {
    let mut window = window_with_list();
    window.secondary_click(LIST.center());
    window.secondary_click(LIST.left_top() + vec2(4.0, 100.0));
    assert_eq!(window.menus_on_screen(), []);
    window.secondary_click(OUTSIDE);
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_row_in_list_when_secondary_button_pressed_then_menu_of_the_row_only() {
    let mut window = window_with_list();

    window.secondary_click(FIRST_LIST_ROW.center());
    assert_eq!(window.menus_on_screen().len(), 1);
    window.click(window.in_top_menu(NEW_CENTER_Y));

    assert_eq!(window.commands, ["copy-1"]);
}

#[test]
fn given_context_menu_that_covers_the_cursor_when_released_after_a_small_move_then_no_command() {
    let mut window = window_with_list();
    let position = LAST_LIST_ROW.center();
    window.move_to(position);
    window.press_button_without_move(position, PointerButton::Secondary);
    assert!(window.menus_on_screen()[0].contains(position + Vec2::splat(4.0)));

    let after_small_move = position + Vec2::splat(3.0);
    window.move_to(after_small_move);
    window.release_button(after_small_move, PointerButton::Secondary);

    assert_eq!(window.commands, [""; 0]);
    assert_eq!(window.menus_on_screen().len(), 1);
}

#[test]
fn given_context_menu_when_secondary_button_dragged_to_an_item_then_command() {
    let mut window = window_with_list();
    let position = LAST_LIST_ROW.center();
    window.move_to(position);
    window.press_button_without_move(position, PointerButton::Secondary);

    let copy = window.in_top_menu(NEW_CENTER_Y);
    window.move_to(copy);
    window.release_button(copy, PointerButton::Secondary);

    assert_eq!(window.commands, ["copy-2"]);
}

#[test]
fn given_open_context_menu_when_its_element_disappears_then_menu_does_not_come_back() {
    let mut window = window_with_list();
    window.secondary_click(FIRST_LIST_ROW.center());
    let elements = mem::replace(&mut window.elements_with_context_menu, vec![LIST]);
    window.settle();
    assert_eq!(window.menus_on_screen(), []);

    window.elements_with_context_menu = elements;
    window.settle();

    assert_eq!(window.menus_on_screen(), []);
}

fn run_menu_below(
    ctx: &Context,
    add_opener: fn(Control, &Ui) -> Interaction,
    event: Event,
) -> MenuOutput {
    let input = RawInput {
        events: vec![event],
        ..window_input()
    };
    frame(ctx, input, |ui| {
        let opener = add_opener(Control::new(opener_id(), OPENER), ui);
        menu_below(ui, &opener, "hidden-tabs", || {
            vec![Command::new("shared", "Shared").view().into()]
        })
    })
}

#[test]
fn given_control_when_activated_then_menu_below_it() {
    let ctx = context(appearance_with(""));
    let selected = MenuOutput::Selected(CommandId::new("shared"));
    let item = OPENER.left_bottom() + vec2(100.0, NEW_CENTER_Y);
    let run = |event| run_menu_below(&ctx, Control::act_on_press, event);
    let button = |position, is_press| button_event(position, PointerButton::Primary, is_press);

    let cursor_on_opener = || Event::PointerMoved(OPENER.center());
    assert_eq!(run(cursor_on_opener()), MenuOutput::Closed);
    run(cursor_on_opener());
    assert_eq!(run(button(OPENER.center(), true)), MenuOutput::Open);
    assert_eq!(run(button(OPENER.center(), false)), MenuOutput::Open);
    assert_eq!(run(Event::PointerMoved(item)), MenuOutput::Open);
    assert_eq!(run(button(item, true)), MenuOutput::Open);
    assert_eq!(run(button(item, false)), selected);
    assert_eq!(run(cursor_on_opener()), MenuOutput::Closed);

    ctx.memory_mut(|memory| memory.request_focus(opener_id()));
    run(cursor_on_opener());
    assert_eq!(run(key_press(Key::Space)), MenuOutput::Open);
    assert_eq!(run(key_release(Key::Space)), MenuOutput::Open);
    assert_eq!(run(key_press(Key::Enter)), MenuOutput::Open);
    assert_eq!(run(key_release(Key::Enter)), selected);
}

#[test]
fn given_control_that_acts_on_release_when_clicked_then_menu_has_no_current_item() {
    let ctx = context(appearance_with(""));
    let run = |event| run_menu_below(&ctx, Control::act_on_release, event);
    let button = |is_press| button_event(OPENER.center(), PointerButton::Primary, is_press);
    run(Event::PointerMoved(OPENER.center()));
    run(Event::PointerMoved(OPENER.center()));

    assert_eq!(run(button(true)), MenuOutput::Closed);
    assert_eq!(run(button(false)), MenuOutput::Open);

    run(key_press(Key::Enter));
    assert_eq!(run(key_release(Key::Enter)), MenuOutput::Open);
}

#[test]
fn given_control_when_space_and_mouse_elsewhere_in_one_frame_then_first_item_is_current() {
    for (button, is_press) in [
        (PointerButton::Primary, true),
        (PointerButton::Primary, false),
        (PointerButton::Secondary, false),
    ] {
        let mut window = Window::new();
        window.opener = Opener::MenuBelow;
        window.settle();
        window
            .ctx
            .memory_mut(|memory| memory.request_focus(opener_id()));
        window.settle();

        window.run(vec![
            key_press(Key::Space),
            button_event(OUTSIDE, button, is_press),
        ]);
        window.settle();

        let labels = window.current_labels();
        assert_eq!(labels, ["New"], "{button:?}, press: {is_press}");
    }
}

struct SelectCoveredByItsList {
    ctx: Context,
    list: Option<ListState>,
}

#[derive(Debug, PartialEq, Eq)]
struct SelectFrame {
    selected: Option<usize>,
    current: Option<usize>,
}

const fn current(index: usize) -> SelectFrame {
    SelectFrame {
        selected: None,
        current: Some(index),
    }
}

const fn selected(index: usize) -> SelectFrame {
    SelectFrame {
        selected: Some(index),
        current: Some(index),
    }
}

impl SelectCoveredByItsList {
    const RECT: Rect = Rect::from_min_max(pos2(20.0, 20.0), pos2(420.0, 48.0));

    fn new() -> Self {
        Self {
            ctx: context(appearance_with("")),
            list: None,
        }
    }

    fn opened_below_cursor_at(y: f32) -> Self {
        let mut select = Self::new();
        select.move_to(y);
        select.list = None;
        assert_eq!(select.run(vec![]), current(0));
        select
    }

    fn run(&mut self, events: Vec<Event>) -> SelectFrame {
        let lines = ["Always", "After the Alt key"].map(|label| {
            Line::Item(Item {
                probe_name: None,
                label,
                disabled_reason: None,
                kind: ItemKind::Selectable {
                    is_on: Some(label == "Always"),
                    shortcut: None,
                },
            })
        });
        let input = RawInput {
            events,
            ..window_input()
        };
        let state = &mut self.list;
        let selected = frame(&self.ctx, input, |ui| {
            let state = state.get_or_insert_with(|| ListState::new(ui, Self::RECT, Some(0)));
            let list = List::new(ui.ctx(), &lines, Self::RECT.width());
            assert_eq!(list.size(), vec2(400.0, 64.0));
            list.show(ui, Id::unique("list"), Self::RECT.min, state)
        });
        SelectFrame {
            selected,
            current: self.list.as_ref().and_then(ListState::current_index),
        }
    }

    fn position(y: f32) -> Pos2 {
        Self::RECT.min + vec2(200.0, y)
    }

    fn move_to(&mut self, y: f32) -> SelectFrame {
        self.run(vec![Event::PointerMoved(Self::position(y))])
    }

    fn press(&mut self, y: f32) -> SelectFrame {
        let position = Self::position(y);
        self.run(vec![button_event(position, PointerButton::Primary, true)])
    }

    fn release(&mut self, y: f32) -> SelectFrame {
        let position = Self::position(y);
        self.run(vec![button_event(position, PointerButton::Primary, false)])
    }
}

#[test]
fn given_select_when_press_opens_the_list_then_only_the_next_click_selects() {
    let mut select = SelectCoveredByItsList::new();

    assert_eq!(select.press(NEW_CENTER_Y), current(0));
    assert_eq!(select.release(NEW_CENTER_Y), current(0));

    assert_eq!(select.move_to(OPEN_CENTER_Y), current(1));
    assert_eq!(select.press(OPEN_CENTER_Y), current(1));
    assert_eq!(select.release(OPEN_CENTER_Y), selected(1));
}

#[test]
fn given_select_list_when_owner_moves_the_current_item_then_enter_selects_it() {
    let mut select = SelectCoveredByItsList::new();
    select.run(vec![]);

    select.list.as_mut().unwrap().move_to_by_key(1);
    assert_eq!(select.run(vec![key_press(Key::Enter)]), current(1));

    assert_eq!(select.run(vec![key_release(Key::Enter)]), selected(1));
}

#[test]
fn given_select_list_below_resting_cursor_when_clicked_then_selected_only_after_a_key() {
    let mut select = SelectCoveredByItsList::opened_below_cursor_at(OPEN_CENTER_Y);

    assert_eq!(select.press(OPEN_CENTER_Y), current(0));
    assert_eq!(select.release(OPEN_CENTER_Y), current(0));

    assert_eq!(select.run(vec![key_press(Key::ArrowDown)]), current(1));
    assert_eq!(select.press(OPEN_CENTER_Y), current(1));
    assert_eq!(select.release(OPEN_CENTER_Y), selected(1));
}

#[test]
fn given_select_list_below_resting_cursor_when_cursor_moves_during_a_press_then_selected() {
    let mut select = SelectCoveredByItsList::opened_below_cursor_at(OPEN_CENTER_Y);

    assert_eq!(select.press(OPEN_CENTER_Y), current(0));
    assert_eq!(select.move_to(OPEN_CENTER_Y + 1.0), current(1));

    assert_eq!(select.release(OPEN_CENTER_Y + 1.0), selected(1));
}

#[test]
fn given_menus_when_outline_made_then_structure_rules_apply_to_it() {
    let menus = [
        note_menu(),
        Menu::new(
            "Selection",
            [
                Command::new("Garden", "Garden").into(),
                Command::new("Settings", "Settings").view().into(),
            ],
        ),
    ];
    let outline: Vec<MenuOutline> = menus.iter().map(Menu::outline).collect();

    let item = |label: &str, kind| MenuEntry::Item {
        command_id: label.to_owned(),
        kind,
        label: label.to_owned(),
    };
    assert_eq!(outline[0].entries[0], item("New", TextKind::MenuCommand));
    assert_eq!(outline[0].entries[4], item("Pin", TextKind::MenuSwitch));
    assert_eq!(outline[1].entries[1], item("Settings", TextKind::MenuView));
    let repeated = menu_structure::Violation::RepeatedCommand {
        label: "Garden",
        first_menu: "Move to",
        second_menu: "Selection",
    };
    assert_eq!(menu_structure::violations(&outline), [repeated]);
}
