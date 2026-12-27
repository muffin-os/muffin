use std::mem;
use std::time::Duration;

use egui::epaint::ClippedShape;
use egui::{
    Color32, Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Ui,
    UiBuilder, Vec2, ViewportId, pos2, vec2,
};
use egui_muffin::PopupKind;
use muffin_settings::{Choice, MenuRowMode, Scale};
use muffin_theme::{Focus, Role, TextStyle};

use super::list::{List, ListState, paint_surface};
use super::row::Title;
use super::*;
use crate::controls::dialog::{Dialog, ShownDialog};
use crate::overlay::popup_tests::TestCompositor;
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::{Control, Interaction};
use crate::style::Appearance;
use crate::style::tests::{WINDOW, appearance_with, context, frame, window_input};
use crate::{keys, menu_structure, runtime, text};

const REASON: &str = "This note has no older version.";
const LONG_LABEL: &str =
    "A very long label that is much longer than each menu of the design can show";
const EDITOR: Rect = Rect::from_min_max(pos2(520.0, 340.0), pos2(620.0, 368.0));
const OUTSIDE: Pos2 = pos2(600.0, 200.0);
const OPENER: Rect = Rect::from_min_max(pos2(60.0, 100.0), pos2(160.0, 128.0));
const ELEMENT_WITH_CONTEXT_MENU: Rect = Rect::from_min_max(pos2(60.0, 100.0), pos2(640.0, 400.0));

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

fn menus() -> Vec<Menu> {
    let plain = |title: &str, labels: &[&'static str]| {
        Menu::new(
            title,
            labels
                .iter()
                .map(|label| Command::new(*label, *label).into()),
        )
    };
    vec![
        plain("Notes", &["Settings", "Quit"]),
        note_menu(),
        plain("Selection", &["Cut", "Copy"]),
        plain("Window", &["Sidebar"]),
    ]
}

const MENU_PADDING: f32 = 4.0;
const ITEM_HEIGHT: f32 = 28.0;
const SEPARATOR_HEIGHT: f32 = 9.0;
const CHECK_COLUMN_WIDTH: f32 = 24.0;
const MORE_WIDTH: f32 = 32.0;

const NEW_CENTER_Y: f32 = MENU_PADDING + ITEM_HEIGHT / 2.0;
const OPEN_CENTER_Y: f32 = NEW_CENTER_Y + ITEM_HEIGHT;
const FIRST_SEPARATOR_CENTER_Y: f32 = OPEN_CENTER_Y + (ITEM_HEIGHT + SEPARATOR_HEIGHT) / 2.0;
const RENAME_CENTER_Y: f32 = OPEN_CENTER_Y + ITEM_HEIGHT + SEPARATOR_HEIGHT;
const MOVE_TO_CENTER_Y: f32 = RENAME_CENTER_Y + ITEM_HEIGHT;
const PIN_CENTER_Y: f32 = MOVE_TO_CENTER_Y + ITEM_HEIGHT + SEPARATOR_HEIGHT;
const RESTORE_CENTER_Y: f32 = PIN_CENTER_Y + ITEM_HEIGHT;
const NOTE_MENU_HEIGHT: f32 = 2.0 * MENU_PADDING + 6.0 * ITEM_HEIGHT + 2.0 * SEPARATOR_HEIGHT;

#[derive(Debug, Clone)]
enum Opener {
    MenuTitle,
    ContextMenu,
    MenuBelow,
    Select { open_list: Option<ListState> },
}

#[derive(Debug, Clone, Copy)]
enum MenuHost {
    Window,
    Popups,
}

impl MenuHost {
    const ALL: [Self; 2] = [Self::Window, Self::Popups];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focused {
    Nothing,
    Editor,
    Title(usize),
    MoreIcon,
}

struct Window {
    ctx: Context,
    appearance: Appearance,
    menus: Vec<Menu>,
    row_top: f32,
    row_width: f32,
    min_width_after_titles: f32,
    has_dialog: bool,
    dialog_of_commands: Option<DialogOfCommands>,
    is_editor_gone: bool,
    is_row_hidden: bool,
    pixels_per_point: f32,
    elements_with_context_menu: Vec<Rect>,
    opener: Opener,
    commands: Vec<String>,
    editor_activation_count: usize,
    row: Option<MenuRowOutput>,
    row_id: Id,
    popup_router: Option<InputRouter>,
    shapes: Vec<Shape>,
    repaint_delay: Duration,
    time_secs: f64,
}

struct DialogOfCommands {
    dialog: Dialog<'static>,
    shown: Option<ShownDialog<()>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DialogFocus {
    Action,
    Cancel,
    Neither,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    Window,
    Popup(Id),
}

struct InputRouter {
    compositor: TestCompositor,
    cursor_in_window_px: Option<Pos2>,
    mouse_surface: Surface,
    is_button_down: bool,
    /// The popup that has the keyboard. With `None`, the window has it.
    keyboard_popup: Option<Id>,
    /// The keys that went down on the surface with the keyboard.
    held_keys: Vec<Key>,
    /// The keys of popups that closed. The window gets them in the next frame.
    late_keys: Vec<Event>,
}

impl InputRouter {
    const WINDOW_ORIGIN_PX: Pos2 = pos2(100.0, 50.0);

    fn new(compositor: TestCompositor) -> Self {
        Self {
            compositor,
            cursor_in_window_px: None,
            mouse_surface: Surface::Window,
            is_button_down: false,
            keyboard_surface: Surface::Window,
            keys_down_on_keyboard_surface: Vec::new(),
            arrow_held_across_popups: None,
            keys_of_closed_popups: Vec::new(),
        }
    }

    fn send_to_popups(&mut self, events: Vec<Event>) -> Vec<Event> {
        let mut window_events = mem::take(&mut self.keys_of_closed_popups);
        if !self.is_open(self.mouse_surface) {
            // The compositor forgets the button of a popup that closes.
            self.mouse_surface = Surface::Window;
            self.is_button_down = false;
        }
        self.update_mouse_surface(&mut window_events);
        self.update_keyboard_surface(&mut window_events);
        for event in events {
            match event {
                Event::PointerMoved(position) => {
                    self.cursor_in_window_px = Some(position);
                    self.update_mouse_surface(&mut window_events);
                    self.send_to(self.mouse_surface, event, &mut window_events);
                }
                Event::PointerButton { pressed, .. } => {
                    if pressed || self.is_button_down {
                        self.send_to(self.mouse_surface, event, &mut window_events);
                    }
                    self.is_button_down = pressed;
                    self.update_mouse_surface(&mut window_events);
                }
                Event::Key {
                    key,
                    pressed,
                    repeat,
                    ..
                } => {
                    let is_held = self.held_keys.contains(&key);
                    self.held_keys.retain(|held| *held != key);
                    if pressed && (is_held || !is_repeat) {
                        self.held_keys.push(key);
                    }
                    // A surface gets a repeat and a release only after the press.
                    if is_held || pressed && !is_repeat {
                        self.send_to(self.keyboard_popup, event, &mut window_events);
                    }
                    self.update_arrow_held_across_popups(key, change);
                }
                Event::Text(_) => self.send_to(self.keyboard_surface, event, &mut window_events),
                _ => window_events.push(event),
            }
        }
        self.compositor.begin_frame();
        window_events
    }

    fn is_open(&self, surface: Surface) -> bool {
        match surface {
            Surface::Window => true,
            Surface::Popup(id) => self.compositor.popups().iter().any(|popup| popup.id == id),
        }
    }

    fn accepts_key(&self, key: Key, change: KeyChange) -> bool {
        let is_down_here = self.keys_down_on_keyboard_surface.contains(&key);
        match change {
            KeyChange::Press => true,
            KeyChange::Repeat => is_down_here || self.arrow_held_across_popups == Some(key),
            KeyChange::Release => is_down_here,
        }
    }

    fn update_keys_down(&mut self, key: Key, change: KeyChange) {
        self.keys_down_on_keyboard_surface
            .retain(|down| *down != key);
        if change != KeyChange::Release {
            self.keys_down_on_keyboard_surface.push(key);
        }
    }

    fn update_arrow_held_across_popups(&mut self, key: Key, change: KeyChange) {
        match change {
            KeyChange::Press => {
                let is_arrow = matches!(key, Key::ArrowUp | Key::ArrowDown);
                let is_on_popup = self.keyboard_surface != Surface::Window;
                self.arrow_held_across_popups = (is_arrow && is_on_popup).then_some(key);
            }
            KeyChange::Repeat => {}
            KeyChange::Release => {
                self.arrow_held_across_popups.take_if(|held| *held == key);
            }
        }
    }

    fn update_mouse_surface(&mut self, window_events: &mut Vec<Event>) {
        // While a button is down, the mouse stays with its surface.
        let Some(cursor) = self.cursor_in_window_px.filter(|_| !self.is_button_down) else {
            return;
        };
        let surface = {
            let popups = self.compositor.popups();
            let popup = popups.iter().rfind(|popup| {
                let place = popup
                    .screen_rect_pixels
                    .translate(-Self::WINDOW_ORIGIN_PX.to_vec2());
                popup.kind == PopupKind::Menu && place.contains(cursor)
            });
            popup.map_or(Surface::Window, |popup| Surface::Popup(popup.id))
        };
        if surface != self.mouse_surface {
            self.send_to(self.mouse_surface, Event::PointerGone, window_events);
            self.mouse_surface = surface;
            self.send_to(surface, Event::PointerMoved(cursor), window_events);
        }
    }

    fn update_keyboard_surface(&mut self, window_events: &mut Vec<Event>) {
        let surface = {
            let popups = self.compositor.popups();
            let top_menu = popups.iter().rfind(|popup| popup.kind == PopupKind::Menu);
            top_menu.map_or(Surface::Window, |popup| Surface::Popup(popup.id))
        };
        if surface != self.keyboard_surface {
            for key in mem::take(&mut self.keys_down_on_keyboard_surface) {
                self.send_to(self.keyboard_surface, key_release(key), window_events);
            }
            self.keyboard_popup = menu;
        }
    }

    fn send_to(&self, surface: Surface, mut event: Event, window_events: &mut Vec<Event>) {
        let Surface::Popup(id) = surface else {
            window_events.push(event);
            return;
        };
        let mut popups = self.compositor.popups();
        let Some(popup) = popups.iter_mut().find(|popup| popup.id == id) else {
            return;
        };
        if let Some(position) = position_mut(&mut event) {
            *position += Self::WINDOW_ORIGIN_PX - popup.screen_rect_pixels.min;
        }
        popup.events_in_pixels.push(event);
    }

    fn close_popups_without_frame(&mut self) {
        for closed in self.compositor.close_popups_not_shown() {
            for event in closed.events_in_pixels {
                if let Event::Key {
                    key, pressed: true, ..
                } = event
                {
                    // The window gets the release immediately, because it did not get
                    // the press from the compositor.
                    self.keys_of_closed_popups.extend([event, key_release(key)]);
                }
            }
        }
    }

    fn popup_shapes_in_window(&self, pixels_per_point: f32) -> Vec<ClippedShape> {
        let popups = self.compositor.popups();
        let mut shapes = Vec::new();
        for popup in &*popups {
            let distance =
                (popup.screen_rect_pixels.min - Self::WINDOW_ORIGIN_PX) / pixels_per_point;
            shapes.extend(popup.shapes_in_points.iter().cloned().map(|mut shape| {
                shape.shape.translate(distance);
                shape.clip_rect = shape.clip_rect.translate(distance);
                shape
            }));
        }
        shapes
    }
}

impl Window {
    fn new() -> Self {
        Self::with_menus(menus())
    }

    fn with_menus(menus: Vec<Menu>) -> Self {
        Self::with(appearance_with(""), menus, WINDOW.x)
    }

    fn with(appearance: Appearance, menus: Vec<Menu>, row_width: f32) -> Self {
        let ctx = context(appearance.clone());
        runtime::prepare_input(&ctx);
        let mut window = Self {
            ctx,
            appearance,
            menus,
            row_top: 0.0,
            row_width,
            min_width_after_titles: 0.0,
            has_dialog: false,
            dialog_of_commands: None,
            is_editor_gone: false,
            is_row_hidden: false,
            pixels_per_point: 1.0,
            elements_with_context_menu: Vec::new(),
            opener: Opener::MenuTitle,
            commands: Vec::new(),
            editor_activation_count: 0,
            row: None,
            row_id: Id::NULL,
            popup_router: None,
            shapes: Vec::new(),
            repaint_delay: Duration::ZERO,
            time_secs: 1.0,
        };
        window.settle();
        window
    }

    fn with_popups(appearance: Appearance, menus: Vec<Menu>, row_width: f32) -> Self {
        let mut window = Self::with(appearance, menus, row_width);
        let compositor = TestCompositor::install(&window.ctx);
        compositor.use_for_overlays(&window.ctx);
        window.screen = Some(Screen {
            compositor,
            cursor: None,
            mouse_popup: None,
            is_button_down: false,
            keyboard_popup: None,
            held_keys: Vec::new(),
            late_keys: Vec::new(),
        });
        window.settle();
        window
    }

    fn with_menus_in(host: MenuHost, menus: Vec<Menu>) -> Self {
        match host {
            MenuHost::Window => Self::with_menus(menus),
            MenuHost::Popups => Self::with_popups(appearance_with(""), menus, WINDOW.x),
        }
    }

    fn run(&mut self, mut events: Vec<Event>) {
        for event in &mut events {
            if let Some(position) = position_mut(event) {
                *position *= self.pixels_per_point;
            }
        }
        self.time_secs += 1.0 / 60.0;
        let mut input = RawInput {
            time: Some(self.time_secs),
            ..window_input()
        };
        if let Some(router) = &mut self.popup_router {
            events = router.send_to_popups(events);
            let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
            viewport.inner_rect = Some(Rect::from_min_size(InputRouter::WINDOW_ORIGIN_PX, WINDOW));
        }
        input.events = events;
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| self.show(ui));
        self.repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        let popup_shapes = self.popup_router.as_mut().map(|router| {
            router.close_popups_without_frame();
            router.popup_shapes_in_window(self.pixels_per_point)
        });
        self.shapes = mem::take(&mut output.shapes)
            .into_iter()
            .chain(popup_shapes.into_iter().flatten())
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

    fn show(&mut self, ui: &mut Ui) {
        let mut started = None;
        if self.has_row {
            let area = Rect::from_min_size(pos2(0.0, self.row_top), vec2(self.row_width, WINDOW.y));
            let mut row_ui = ui.new_child(UiBuilder::new().max_rect(area));
            self.row_id = row_ui.make_persistent_id("menu row");
            let row = MenuRow::new(&self.menus)
                .min_width_after_titles(self.min_width_after_titles)
                .show(&mut row_ui);
            started = row.selected_command.clone();
            self.row = Some(row);
        }
        if self.has_editor {
            let editor = Control::new(editor(), EDITOR).act_on_release(ui);
            self.editor_activation_count += usize::from(editor.is_activated);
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
        if let Some(dialog) = &mut self.dialog_of_commands
            && (started.is_some() || dialog.shown.is_some())
        {
            let area = Rect::from_min_max(pos2(0.0, ITEM_HEIGHT), WINDOW.to_pos2());
            let output = dialog.dialog.show(ui, area, |_| ());
            dialog.shown = output
                .into_shown()
                .filter(|shown| !shown.buttons.cancel.is_activated);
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
        let started = started.or_else(|| self.opener.show(ui));
        self.commands
            .extend(started.map(|command| command.as_str().to_owned()));
    }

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

    fn click_without_move(&mut self, position: Pos2) {
        self.press_button_without_move(position, PointerButton::Primary);
        self.release(position);
    }

    fn secondary_click_without_move(&mut self, position: Pos2) {
        self.press_button_without_move(position, PointerButton::Secondary);
        self.release_button(position, PointerButton::Secondary);
    }

    fn secondary_click(&mut self, position: Pos2) {
        self.move_to(position);
        self.secondary_click_without_move(position);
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

    fn focused(&self) -> Focused {
        let has_focus = |id| keys::has_focus(&self.ctx, id);
        if has_focus(editor()) {
            return Focused::Editor;
        }
        if has_focus(self.more_id()) {
            return Focused::MoreIcon;
        }
        (0..self.menus.len())
            .find(|index| has_focus(self.title_id(*index)))
            .map_or(Focused::Nothing, Focused::Title)
    }

    fn set_dialog_of_commands(&mut self, dialog: Dialog<'static>) {
        self.dialog_of_commands = Some(DialogOfCommands {
            dialog,
            shown: None,
        });
    }

    fn dialog_focus(&self) -> Option<DialogFocus> {
        let shown = self.dialog_of_commands.as_ref()?.shown.as_ref()?;
        let buttons = &shown.buttons;
        Some(match (buttons.action.has_focus, buttons.cancel.has_focus) {
            (true, false) => DialogFocus::Action,
            (false, true) => DialogFocus::Cancel,
            (false, false) => DialogFocus::Neither,
            (true, true) => panic!("only one button of the dialog has the focus"),
        })
    }

    fn more_id(&self) -> Id {
        Title::More.control_id(self.row_id)
    }

    fn title_id(&self, index: usize) -> Id {
        Title::Menu(index).control_id(self.row_id)
    }

    fn more(&self) -> Rect {
        self.element_rect(self.more_id())
    }

    fn title(&self, index: usize) -> Rect {
        self.element_rect(self.title_id(index))
    }

    fn element_rect(&self, id: Id) -> Rect {
        self.ctx
            .read_response(id)
            .expect("the title is visible")
            .rect
    }

    fn has_focus_ring_inside(&self, element: Rect) -> bool {
        let ring = self.color(Role::AccentBorder);
        self.shapes.iter().any(|shape| {
            matches!(shape, Shape::Rect(rect) if rect.rect == element && rect.stroke.color == ring)
        })
    }

    fn open_with_mouse(&mut self, index: usize) {
        self.click(self.title(index).center());
        assert_eq!(self.menus_on_screen().len(), 1);
    }

    fn open_note_with_keys(&mut self) {
        self.focus_editor();
        self.tap_alt();
        self.key(Key::ArrowRight);
        self.key(Key::ArrowDown);
        assert_eq!(self.current_labels(), ["New"]);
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

    fn in_first_menu(&self, y: f32) -> Pos2 {
        position_beside_labels(self.menus_on_screen()[0], y)
    }

    fn current_labels(&self) -> Vec<String> {
        let bars = [Role::OnAccent, Role::BorderStrong].map(|role| self.color(role));
        self.shapes
            .iter()
            .filter_map(|shape| match shape {
                Shape::Rect(bar)
                    if bars.contains(&bar.fill) && bar.rect.size() == vec2(2.0, ITEM_HEIGHT) =>
                {
                    self.label_in(Rect::from_min_size(bar.rect.min, vec2(100.0, ITEM_HEIGHT)))
                }
                _ => None,
            })
            .collect()
    }

    fn label_in(&self, rect: Rect) -> Option<String> {
        self.texts()
            .find(|(place, _)| rect.contains(place.center()) || rect.contains(place.min))
            .map(|(_, text)| text.to_owned())
    }

    fn texts(&self) -> impl DoubleEndedIterator<Item = (Rect, &str)> {
        self.shapes.iter().filter_map(|shape| match shape {
            Shape::Text(text) => Some((
                Rect::from_min_size(text.pos, text.galley.size()),
                text.galley.text(),
            )),
            _ => None,
        })
    }

    fn top_text_rect(&self, content: &str) -> Rect {
        self.texts()
            .rfind(|(_, text)| *text == content)
            .unwrap_or_else(|| panic!("the window has no text {content:?}"))
            .0
    }

    fn top_text_color(&self, content: &str) -> Color32 {
        self.shapes
            .iter()
            .rev()
            .find_map(|shape| match shape {
                Shape::Text(text) if text.galley.text() == content => text.override_text_color,
                _ => None,
            })
            .unwrap_or_else(|| panic!("the window has no text {content:?}"))
    }

    fn top_fill_at(&self, position: Pos2) -> Option<Color32> {
        self.shapes.iter().rev().find_map(|shape| match shape {
            Shape::Rect(rect)
                if rect.rect.contains(position) && rect.fill != Color32::TRANSPARENT =>
            {
                Some(rect.fill)
            }
            _ => None,
        })
    }

    fn color(&self, role: Role) -> Color32 {
        self.appearance.color(role, Focus::Focused)
    }

    fn has_text(&self, content: &str) -> bool {
        self.texts().any(|(_, text)| text == content)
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

fn opener_id() -> Id {
    Id::unique("opener")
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

fn key_press(key: Key) -> Event {
    key_event(key, KeyChange::Press)
}

fn key_repeat(key: Key) -> Event {
    key_event(key, KeyChange::Repeat)
}

fn key_release(key: Key) -> Event {
    key_event(key, KeyChange::Release)
}

fn row_width_for_two_titles_and_more() -> f32 {
    Window::new().title(1).right() + MORE_WIDTH
}

#[test]
fn given_row_when_drawn_then_sizes_of_the_design() {
    let window = Window::new();

    let row = window.row.clone().unwrap();
    assert_eq!(
        row.rect,
        Rect::from_min_size(Pos2::ZERO, vec2(WINDOW.x, 28.0))
    );
    let border = Some(window.color(Role::Border));
    assert_eq!(window.top_fill_at(pos2(500.0, 27.5)), border);
    let surface = Some(window.color(Role::SurfaceRaised));
    assert_eq!(window.top_fill_at(pos2(500.0, 26.5)), surface);
    assert_eq!(window.title(0).left(), 4.0);
    for (index, title) in ["Notes", "Note", "Selection", "Window"].iter().enumerate() {
        let rect = window.title(index);
        let text = window.top_text_rect(title);
        assert_eq!(rect.height(), 28.0);
        assert_eq!(text.left(), rect.left() + 8.0);
        assert!((0.0..1.0).contains(&(rect.right() - 8.0 - text.right())));
    }
    assert_eq!(row.rect_after_titles.left(), window.title(3).right());
}

#[test]
fn given_row_when_drawn_then_only_the_first_title_is_strong() {
    let window = Window::new();
    let font_of = |title: &str| {
        let format = window.shapes.iter().find_map(|shape| match shape {
            Shape::Text(shape) if shape.galley.text() == title => {
                Some(&shape.galley.job.sections[0].format)
            }
            _ => None,
        });
        format.expect("the title is visible").font_id.clone()
    };

    for (title, style) in [
        ("Notes", TextStyle::BodyStrong),
        ("Note", TextStyle::Body),
        ("Selection", TextStyle::Body),
        ("Window", TextStyle::Body),
    ] {
        let expected = text::format(&window.ctx, style, Role::Text).font_id;
        assert_eq!(font_of(title), expected, "{title}");
    }
}

#[test]
fn given_title_when_pressed_then_menu_directly_below_it() {
    let mut window = Window::new();
    let title = window.title(1);

    window.press(title.center());

    assert_eq!(window.current_labels(), [""; 0]);
    let menus = window.menus_on_screen();
    assert_eq!(menus.len(), 1);
    assert_eq!(menus[0].min, title.left_bottom());
    assert_eq!(menus[0].size(), vec2(200.0, NOTE_MENU_HEIGHT));
    let accent = Some(window.color(Role::Accent));
    let line = Some(window.color(Role::OnAccent));
    assert_eq!(
        window.top_fill_at(title.left_top() + vec2(1.0, 25.5)),
        accent
    );
    assert_eq!(window.top_fill_at(title.left_top() + vec2(1.0, 26.5)), line);

    window.release(title.center());
    assert_eq!(window.menus_on_screen().len(), 1);
    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_open_menu_when_drawn_then_parts_at_the_places_of_the_design() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    let menu = window.menus_on_screen()[0];
    let inside = Rect::from_min_max(menu.min + Vec2::splat(1.0), menu.max - Vec2::splat(1.0));

    assert_eq!(
        window.top_text_rect("New").left(),
        inside.left() + 12.0 + CHECK_COLUMN_WIDTH
    );
    assert_eq!(
        window.top_text_rect("New").center().y,
        menu.top() + NEW_CENTER_Y
    );
    let shortcut = window.top_text_rect("Ctrl+N");
    assert!((shortcut.right() - (inside.right() - 12.0)).abs() <= 0.5);
    let border = Some(window.color(Role::Border));
    for x in [inside.left() + 0.5, inside.right() - 0.5] {
        assert_eq!(
            window.top_fill_at(pos2(x, menu.top() + FIRST_SEPARATOR_CENTER_Y)),
            border
        );
    }
    assert_eq!(window.top_text_color("New"), window.color(Role::Text));
    assert_eq!(
        window.top_text_color("Ctrl+N"),
        window.color(Role::TextMuted)
    );
    assert_eq!(
        window.top_text_color("Restore"),
        window.color(Role::TextDisabled)
    );

    window.click(OUTSIDE);
    window.open_with_mouse(0);
    let menu = window.menus_on_screen()[0];
    assert_eq!(
        window.top_text_rect("Settings").left(),
        menu.left() + 1.0 + 12.0
    );
}

#[test]
fn given_long_label_when_menu_opens_then_width_between_the_two_limits() {
    let label = LONG_LABEL;
    let menu = |label: &str| {
        let long = Command::new("long", label).shortcut("Ctrl+N".parse().unwrap());
        vec![Menu::new("Note", [long.into()])]
    };
    let mut window = Window::with_menus(menu(label));
    window.open_with_mouse(0);
    let width = window.menus_on_screen()[0].width();
    assert_eq!(width, 360.0);
    let shown = window.texts().any(|(_, text)| text == label);
    assert!(shown);
    let text = window.top_text_rect(label);
    assert!(text.right() <= window.top_text_rect("Ctrl+N").left() - 24.0 + 0.5);

    let mut window = Window::with_menus(menu("A label with a normal length"));
    window.open_with_mouse(0);
    let width = window.menus_on_screen()[0].width();
    assert!((201.0..359.0).contains(&width), "{width}");
}

#[test]
fn given_item_when_clicked_then_command_on_the_release() {
    let mut window = Window::new();
    window.focus_editor();
    window.open_with_mouse(1);
    let rename = window.in_top_menu(RENAME_CENTER_Y);

    window.move_to(rename);
    assert_eq!(window.current_labels(), ["Rename"]);
    assert_eq!(window.top_fill_at(rename), Some(window.color(Role::Accent)));
    assert_eq!(
        window.top_text_color("Rename"),
        window.color(Role::OnAccent)
    );
    assert_eq!(window.top_text_color("F2"), window.color(Role::OnAccent));
    window.press(rename);
    assert_eq!(
        window.top_fill_at(rename),
        Some(window.color(Role::AccentPressed))
    );
    assert_eq!(window.commands, [""; 0]);
    window.release(rename);

    assert_eq!(window.commands, ["Rename"]);
    assert_eq!(window.menus_on_screen(), []);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_press_on_item_when_released_elsewhere_then_no_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    let rename = window.in_top_menu(RENAME_CENTER_Y);
    window.press(rename);

    window.move_to(OUTSIDE);
    assert_eq!(window.top_fill_at(rename), Some(window.color(Role::Accent)));
    window.release(OUTSIDE);
    assert_eq!(window.commands, [""; 0]);
    assert_eq!(window.current_labels(), ["Rename"]);
}

#[test]
fn given_primary_button_down_on_item_when_secondary_button_clicked_then_no_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    let rename = window.in_top_menu(RENAME_CENTER_Y);
    window.press(rename);

    window.secondary_click_without_move(rename);

    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_no_press_in_menu_when_button_released_on_item_then_no_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    let rename = window.in_top_menu(RENAME_CENTER_Y);
    window.move_to(rename);

    window.release(rename);
    window.secondary_click_without_move(rename);

    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_press_on_title_when_dragged_to_an_item_then_release_starts_the_command() {
    let mut window = Window::new();
    window.press(window.title(0).center());
    window.move_to(window.title(1).center());
    let open = window.in_top_menu(OPEN_CENTER_Y);
    window.move_to(open);
    assert_eq!(
        window.top_fill_at(open),
        Some(window.color(Role::AccentPressed))
    );

    window.release(open);

    assert_eq!(window.commands, ["Open"]);
}

#[test]
fn given_open_menu_when_cursor_moves_to_a_title_then_its_menu_opens() {
    let mut window = Window::new();
    window.open_with_mouse(1);

    window.move_to(window.title(2).center());
    let menus = window.menus_on_screen();
    assert_eq!(menus.len(), 1);
    assert_eq!(menus[0].min, window.title(2).left_bottom());
    let accent = window.color(Role::Accent);
    let at_edge = |index: usize| window.top_fill_at(window.title(index).min + Vec2::splat(1.0));
    assert_eq!(at_edge(2), Some(accent));
    assert_ne!(at_edge(1), Some(accent));
}

#[test]
fn given_menu_that_followed_the_cursor_when_its_title_clicked_then_closed() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.title(2).center());

    window.click(window.title(2).center());
    assert_eq!(window.menus_on_screen(), []);
}

// The menu fits neither below nor above a row at this height, so it covers the row.
const ROW_TOP_WITHOUT_SPACE_FOR_A_MENU: f32 = 185.0;

#[test]
fn given_menu_that_covers_a_title_when_cursor_on_it_then_the_item_gets_the_cursor() {
    let mut window = Window::new();
    window.row_top = ROW_TOP_WITHOUT_SPACE_FOR_A_MENU;
    window.settle();
    window.open_with_mouse(1);
    let menu = window.menus_on_screen()[0];
    let covered = window.title(2).intersect(menu);
    assert!(covered.is_positive());

    window.move_to(covered.right_bottom() - Vec2::splat(1.0));

    assert_eq!(window.menus_on_screen(), [menu]);
    assert_eq!(window.current_labels(), ["New"]);
}

#[test]
fn given_menu_that_covers_its_title_when_clicked_then_no_command() {
    let mut window = Window::new();
    window.row_top = ROW_TOP_WITHOUT_SPACE_FOR_A_MENU;
    window.settle();
    let title = window.title(1);
    let position = title.center_bottom() - vec2(0.0, 1.0);

    window.click(position);

    let menu = window.menus_on_screen()[0];
    assert!(menu.contains(position));
    assert_eq!(window.commands, [""; 0]);
    window.click(position);
    assert_eq!(window.commands, [""; 0]);
    window.click(position + vec2(1.0, 0.0));
    assert_eq!(window.commands, ["New"]);
}

#[test]
fn given_open_menu_when_closed_by_a_press_outside_then_nothing_else() {
    let mut window = Window::new();
    window.focus_editor();
    window.open_with_mouse(1);

    window.press(EDITOR.center());

    assert_eq!(window.menus_on_screen(), []);
    assert_eq!(window.commands, [""; 0]);
    assert_eq!(window.focused(), Focused::Editor);
    window.release(EDITOR.center());
    window.move_to(window.title(0).center());
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_window_that_loses_the_focus_when_menu_is_open_then_it_closes() {
    let mut window = Window::new();
    window.open_with_mouse(1);

    window.run(vec![Event::WindowFocused(false)]);
    window.settle();

    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_alt_when_used_with_a_different_key_or_button_then_focus_stays() {
    let mut window = Window::new();
    window.focus_editor();
    let alt = |modifiers| Event::ModifiersChanged(modifiers);
    let press = Event::PointerButton {
        pos: OUTSIDE,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::ALT,
    };
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta: vec2(0.0, 1.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: Modifiers::ALT,
    };
    for event in [
        key_press(Key::F),
        press,
        wheel,
        alt(Modifiers::ALT | Modifiers::CTRL),
        Event::WindowFocused(false),
    ] {
        window.run(vec![alt(Modifiers::ALT)]);
        window.run(vec![event.clone()]);
        window.run(vec![alt(Modifiers::NONE)]);
        window.settle();
        assert_eq!(window.focused(), Focused::Editor, "{event:?}");
    }
    window.run(vec![alt(Modifiers::CTRL)]);
    window.run(vec![alt(Modifiers::CTRL | Modifiers::ALT)]);
    window.run(vec![alt(Modifiers::ALT)]);
    window.run(vec![alt(Modifiers::NONE)]);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_alt_when_tapped_alone_then_focus_on_the_first_title_until_escape() {
    let mut window = Window::new();
    window.focus_editor();

    window.run(vec![Event::ModifiersChanged(Modifiers::ALT)]);
    assert_eq!(window.focused(), Focused::Editor);
    window.run(vec![Event::ModifiersChanged(Modifiers::NONE)]);
    assert_eq!(window.focused(), Focused::Title(0));
    assert!(window.has_focus_ring_inside(window.title(0)));

    window.key(Key::Escape);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_no_focus_before_alt_when_escape_pressed_then_no_focus() {
    let mut window = Window::new();
    window.tap_alt();
    assert_eq!(window.focused(), Focused::Title(0));
    window.key(Key::Escape);
    assert_eq!(window.focused(), Focused::Nothing);
}

#[test]
fn given_no_focus_before_alt_when_command_started_then_no_focus() {
    let mut window = Window::new();

    window.tap_alt();
    window.key(Key::ArrowDown);
    window.key(Key::Enter);
    assert_eq!(window.commands, ["Settings"]);
    assert_eq!(window.focused(), Focused::Nothing);
}

#[test]
fn given_control_with_focus_that_is_gone_when_escape_pressed_then_no_focus() {
    let mut window = Window::new();
    window.focus_editor();
    window.tap_alt();
    window.has_editor = false;
    window.settle();

    window.key(Key::Escape);

    assert_eq!(window.focused(), Focused::Nothing);
}

#[test]
fn given_open_dialog_when_alt_tapped_then_focus_does_not_go_to_the_row() {
    let mut window = Window::new();
    window.focus_editor();
    window.has_dialog = true;
    window.settle();

    window.tap_alt();
    assert_eq!(window.focused(), Focused::Nothing);
    window.key(Key::Escape);

    assert!(!window.has_dialog);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_menu_row_after_alt_when_command_opens_a_dialog_then_dialog_has_the_focus() {
    let primary = Dialog::primary("Export the note", "Export");
    let danger = Dialog::danger("Delete the note?", "Delete");
    let no_name = Some("Give the note a name.");
    for (dialog, focus) in [
        (primary, DialogFocus::Action),
        (primary.action_disabled_reason(no_name), DialogFocus::Cancel),
        (danger, DialogFocus::Cancel),
    ] {
        for host in MenuHost::ALL {
            let mut window = Window::with_menus_in(host, menus());
            window.set_dialog_of_commands(dialog);
            window.focus_editor();
            window.tap_alt();
            window.key(Key::ArrowDown);
            window.key(Key::Enter);

            assert_eq!(window.dialog_focus(), Some(focus), "{dialog:?}, {host:?}");

            window.key(Key::Escape);
            assert_eq!(window.dialog_focus(), None);
            assert_eq!(window.focused(), Focused::Editor, "{dialog:?}, {host:?}");
            window.key(Key::Space);
            assert_eq!(window.editor_activation_count, 1);
        }
    }
}

#[test]
fn given_control_from_before_alt_is_gone_when_command_opens_a_dialog_then_dialog_has_the_focus() {
    let primary = Dialog::primary("Export the note", "Export");
    let danger = Dialog::danger("Delete the note?", "Delete");
    for (dialog, focus) in [
        (primary, DialogFocus::Action),
        (danger, DialogFocus::Cancel),
    ] {
        for host in MenuHost::ALL {
            let mut window = Window::with_menus_in(host, menus());
            window.set_dialog_of_commands(dialog);
            window.focus_editor();
            window.tap_alt();
            window.key(Key::ArrowDown);
            window.has_editor = false;
            window.settle();
            window.key(Key::Enter);
            window.settle();

            assert_eq!(window.dialog_focus(), Some(focus), "{dialog:?}, {host:?}");
        }
    }
}

#[test]
fn given_focus_that_left_the_row_when_escape_pressed_then_it_stays() {
    let mut window = Window::new();
    window.focus_editor();
    window.tap_alt();
    window.key(Key::Tab);
    assert_eq!(window.focused(), Focused::Editor);
    window.key(Key::Tab);
    // `Alt` did not give this focus to the row, so `Esc` has no control to go back to.
    assert_eq!(window.focused(), Focused::Title(0));

    window.key(Key::Escape);

    assert_eq!(window.focused(), Focused::Title(0));
}

#[test]
fn given_title_with_focus_when_key_pressed_then_menu_opens_with_a_current_item() {
    for (key, item) in [
        (Key::ArrowDown, "New"),
        (Key::Space, "New"),
        (Key::ArrowUp, "Restore"),
    ] {
        let mut window = Window::new();
        window.focus_editor();
        window.tap_alt();
        window.key(Key::ArrowLeft);
        assert_eq!(window.focused(), Focused::Title(0));
        window.key(Key::ArrowRight);
        assert_eq!(window.focused(), Focused::Title(1));

        window.key_down(key);
        assert_eq!(window.current_labels(), [item], "{key:?}");
        // A repeat of `Down` or `Up` moves the current item, but a repeat of `Space` must
        // do nothing.
        if key == Key::Space {
            window.run(vec![key_repeat(key)]);
        }
        window.key_up(key);
        assert_eq!(window.current_labels(), [item], "{key:?}");
        assert_eq!(window.commands, [""; 0]);
        assert_eq!(
            window.menus_on_screen()[0].min,
            window.title(1).left_bottom()
        );

        window.key(Key::Escape);
        assert_eq!(window.menus_on_screen(), []);
        assert_eq!(window.focused(), Focused::Title(1));
        window.key(Key::Escape);
        assert_eq!(window.focused(), Focused::Editor);
    }
}

#[test]
fn given_title_with_focus_when_space_and_mouse_elsewhere_in_one_frame_then_first_item_is_current() {
    for is_press in [true, false] {
        let mut window = Window::new();
        window.tap_alt();

        window.run(vec![
            key_press(Key::Space),
            button_event(OUTSIDE, PointerButton::Primary, is_press),
        ]);
        window.settle();

        assert_eq!(window.current_labels(), ["Settings"], "press: {is_press}");
    }
}

#[test]
fn given_escape_and_down_in_two_frames_when_menu_closes_then_it_opens_again() {
    let mut window = Window::new();
    window.open_note_with_keys();

    window.run(vec![key_press(Key::Escape)]);
    window.run(vec![key_press(Key::ArrowDown)]);
    window.settle();

    assert_eq!(window.current_labels(), ["New"]);
}

#[test]
fn given_open_menu_when_arrow_pressed_then_next_item_until_the_end() {
    let mut window = Window::new();
    window.move_to(OUTSIDE);
    window.open_note_with_keys();

    for item in ["Open", "Rename", "Move to", "Pin", "Restore", "Restore"] {
        window.key(Key::ArrowDown);
        assert_eq!(window.current_labels(), [item]);
    }
    for item in ["Pin", "Move to", "Rename", "Open", "New", "New"] {
        window.key(Key::ArrowUp);
        assert_eq!(window.current_labels(), [item]);
    }
}

#[test]
fn given_open_menu_when_arrow_key_repeats_then_each_repeat_moves_the_current_item() {
    let mut window = Window::new();
    window.move_to(OUTSIDE);
    window.open_note_with_keys();

    window.run(vec![key_repeat(Key::ArrowDown)]);
    window.run(vec![key_repeat(Key::ArrowDown)]);

    assert_eq!(window.current_labels(), ["Rename"]);
}

#[test]
fn given_open_menu_when_cursor_and_arrow_keys_used_then_they_move_the_same_current_item() {
    let mut window = Window::new();
    window.move_to(OUTSIDE);
    window.open_note_with_keys_at(NoteItem::Rename);

    window.move_to(window.in_top_menu(OPEN_CENTER_Y));
    assert_eq!(window.current_labels(), ["Open"]);
    window.key(Key::ArrowDown);
    assert_eq!(window.current_labels(), ["Rename"]);
}

#[test]
fn given_current_item_when_enter_or_space_goes_up_then_command() {
    for key in [Key::Enter, Key::Space] {
        let mut window = Window::new();
        window.open_note_with_keys();
        window.key(Key::ArrowDown);

        window.key_down(key);
        assert_eq!(window.commands, [""; 0]);
        let open = window.in_top_menu(OPEN_CENTER_Y);
        assert_eq!(
            window.top_fill_at(open),
            Some(window.color(Role::AccentPressed))
        );
        window.key_up(key);

        assert_eq!(window.commands, ["Open"]);
        assert_eq!(window.menus_on_screen(), []);
        assert_eq!(window.focused(), Focused::Editor);
    }
}

#[test]
fn given_key_down_on_item_when_current_item_moves_then_no_command() {
    let mut window = Window::new();
    window.move_to(OUTSIDE);
    window.open_note_with_keys();
    window.key_down(Key::Enter);
    window.key(Key::ArrowDown);
    window.key_up(Key::Enter);
    assert_eq!(window.commands, [""; 0]);
    window.key_down(Key::Enter);
    window.move_to(window.in_top_menu(RENAME_CENTER_Y));
    window.key_up(Key::Enter);
    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_key_down_on_item_when_program_disables_it_then_no_command() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::Rename);

    window.key_down(Key::Enter);
    let Entry::Command(rename) = &mut window.menus[1].entries[3] else {
        panic!("the entry is a command");
    };
    rename.disabled_reason = Some(REASON.to_owned());
    window.key_up(Key::Enter);
    assert_eq!(window.commands, [""; 0]);
    assert_eq!(window.menus_on_screen().len(), 1);
}

#[test]
fn given_open_menu_when_keys_typed_then_window_gets_nothing() {
    let mut window = Window::new();
    window.open_note_with_keys();
    let ctx = window.ctx.clone();

    let events = [
        key_press(Key::X),
        Event::Text("x".to_owned()),
        Event::Copy,
        Event::Paste("text".to_owned()),
        key_press(Key::Tab),
        key_repeat(Key::Enter),
        Event::Key {
            key: Key::Q,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::CTRL,
        },
    ];
    for event in events {
        let input = RawInput {
            events: vec![event],
            ..window_input()
        };
        let events_of_window = frame(&ctx, input, |ui| {
            window.show(ui);
            ui.input(|input| input.events.clone())
        });
        assert_eq!(events_of_window, []);
    }
    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_open_menu_when_left_or_right_pressed_then_menu_of_the_next_title() {
    let mut window = Window::new();
    window.menus[2].disabled_reason = Some(REASON.to_owned());
    window.open_note_with_keys();

    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels(), ["Sidebar"]);
    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels(), ["Sidebar"]);
    window.key(Key::ArrowLeft);
    window.key(Key::ArrowLeft);
    assert_eq!(window.current_labels(), ["Settings"]);
    window.key(Key::ArrowLeft);
    assert_eq!(window.current_labels(), ["Settings"]);
}

#[test]
fn given_menu_opened_with_keys_when_left_and_escape_pressed_then_focus_on_the_last_title() {
    let mut window = Window::new();
    window.open_note_with_keys();

    window.key(Key::ArrowLeft);
    window.key(Key::Escape);

    assert_eq!(window.focused(), Focused::Title(0));
}

#[test]
fn given_menu_opened_with_mouse_when_left_and_escape_pressed_then_focus_as_before() {
    let mut window = Window::new();
    window.focus_editor();
    window.open_with_mouse(1);
    window.key(Key::ArrowLeft);
    window.key(Key::Escape);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_disabled_item_when_current_then_gray_look_reason_and_no_command() {
    let mut window = Window::new();
    window.open_note_with_keys();
    assert!(!window.has_text(REASON));

    window.keys(NoteItem::Restore.keys_from_first_item());
    assert_eq!(window.current_labels(), ["Restore"]);
    let restore = window.in_top_menu(RESTORE_CENTER_Y);
    assert_eq!(window.top_fill_at(restore), Some(window.color(Role::Fill)));
    let menu = window.menus_on_screen()[0];
    let bar = pos2(menu.left() + 1.5, restore.y);
    assert_eq!(
        window.top_fill_at(bar),
        Some(window.color(Role::BorderStrong))
    );
    assert_eq!(
        window.top_text_color("Restore"),
        window.color(Role::TextDisabled)
    );
    let reason = window.top_text_rect(REASON);
    assert!(reason.left() > menu.right() && reason.y_range().contains(restore.y));
    window.key(Key::Enter);
    window.click(restore);
    assert_eq!(window.commands, [""; 0]);
    assert_eq!(window.menus_on_screen().len(), 1);
}

#[test]
fn given_disabled_item_when_cursor_rests_on_it_then_reason() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    let restore = window.in_top_menu(RESTORE_CENTER_Y);

    window.move_to(window.in_top_menu(OPEN_CENTER_Y));
    assert!(!window.has_text(REASON));
    window.move_to(restore);
    assert_eq!(window.current_labels(), ["Restore"]);
    assert!(!window.has_text(REASON));
    window.let_cursor_rest();
    assert!(window.has_text(REASON));
}

#[test]
fn given_key_and_move_to_disabled_item_in_one_frame_when_shown_then_reason_waits_for_rest() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(OPEN_CENTER_Y));
    let restore = window.in_top_menu(RESTORE_CENTER_Y);

    window.run(vec![
        key_press(Key::ArrowDown),
        Event::PointerMoved(restore),
    ]);
    assert_eq!(window.current_labels(), ["Restore"]);
    assert!(!window.has_text(REASON));

    window.let_cursor_rest();
    assert!(window.has_text(REASON));
}

#[test]
fn given_item_with_submenu_when_current_then_submenu_beside_it() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));

    assert_eq!(window.current_labels(), ["Move to"]);
    let menus = window.menus_on_screen();
    assert_eq!(menus.len(), 2);
    assert_eq!(menus[1].left(), menus[0].right());
    assert_eq!(
        menus[1].top() + NEW_CENTER_Y,
        menus[0].top() + MOVE_TO_CENTER_Y
    );
}

#[test]
fn given_submenu_when_cursor_moves_between_it_and_its_menu_then_current_item_in_each_one() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));

    window.move_to(window.in_top_menu(NEW_CENTER_Y));
    assert_eq!(window.current_labels(), ["Move to", "Garden"]);
    window.move_to(window.in_first_menu(MOVE_TO_CENTER_Y));
    assert_eq!(window.current_labels(), ["Move to"]);
    window.move_to(window.in_first_menu(RENAME_CENTER_Y));
    assert_eq!(window.menus_on_screen().len(), 1);
}

#[test]
fn given_item_with_submenu_when_clicked_then_submenu_and_no_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);

    window.click(window.in_first_menu(MOVE_TO_CENTER_Y));

    assert_eq!(window.menus_on_screen().len(), 2);
    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_press_on_item_with_submenu_when_released_in_the_submenu_then_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);

    window.press(window.in_first_menu(MOVE_TO_CENTER_Y));
    let garden = window.in_top_menu(NEW_CENTER_Y);
    window.move_to(garden);
    window.release(garden);
    assert_eq!(window.commands, ["Garden"]);
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_press_in_submenu_when_dragged_out_then_submenu_open_until_the_release() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    let garden = window.in_top_menu(NEW_CENTER_Y);
    let restore = window.in_first_menu(RESTORE_CENTER_Y);

    window.press(garden);
    window.move_to(restore);
    assert_eq!(window.current_labels(), ["Restore"]);
    assert_eq!(window.menus_on_screen().len(), 2);
    window.move_to(garden);
    assert_eq!(window.current_labels(), ["Move to", "Garden"]);
    window.move_to(restore);
    window.run(vec![button_event(restore, PointerButton::Primary, false)]);
    assert_eq!(window.repaint_delay, Duration::ZERO);
    window.run(vec![]);
    assert_eq!(window.menus_on_screen().len(), 1);
    assert_eq!(window.current_labels(), ["Restore"]);
    assert_eq!(window.commands, [""; 0]);
}

#[test]
fn given_press_in_submenu_when_released_on_an_item_of_a_menu_then_its_command() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    let garden = window.in_top_menu(NEW_CENTER_Y);
    let rename = window.in_first_menu(RENAME_CENTER_Y);

    window.press(garden);
    window.move_to(rename);
    window.release(rename);
    assert_eq!(window.commands, ["Rename"]);
    assert_eq!(window.menus_on_screen(), []);
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    window.press(garden);
    window.move_to(rename);
    window.move_to(garden);
    window.release(garden);
    assert_eq!(window.commands, ["Rename", "Garden"]);
}

fn window_with_submenu_below_the_cursor() -> (Window, Pos2) {
    let folders = Submenu::new("Move to", [Command::new("Garden", "Garden").into()]);
    let mut menus = menus();
    menus[2] = Menu::new(
        "Selection",
        [Command::new("long", LONG_LABEL).into(), folders.into()],
    );
    let mut window = Window::with_menus(menus);
    window.open_with_mouse(2);
    let menu = window.menus_on_screen()[0];
    let position = pos2(menu.right() - 5.0, menu.top() + OPEN_CENTER_Y);

    window.move_to(position);
    let submenu = window.menus_on_screen()[1];
    assert!(submenu.contains(position));
    assert_eq!(window.current_labels().len(), 1);
    (window, position)
}

#[test]
fn given_submenu_that_covers_its_item_when_clicked_then_no_command_until_a_move() {
    let (mut window, position) = window_with_submenu_below_the_cursor();

    for _ in 0..2 {
        window.click_without_move(position);
        assert_eq!(window.commands, [""; 0]);
        assert_eq!(window.menus_on_screen().len(), 2);
    }
    window.click(position + vec2(1.0, 0.0));
    assert_eq!(window.commands, ["Garden"]);
}

#[test]
fn given_submenu_that_covers_its_item_when_right_enters_it_then_click_starts_the_command() {
    let (mut window, position) = window_with_submenu_below_the_cursor();

    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels().len(), 2);
    window.click_without_move(position);

    assert_eq!(window.commands, ["Garden"]);
}

#[test]
fn given_submenu_when_keys_pressed_then_right_enters_and_left_leaves() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::MoveTo);
    assert_eq!(window.menus_on_screen().len(), 2);

    window.key(Key::ArrowRight);
    window.key(Key::ArrowDown);
    assert_eq!(window.current_labels(), ["Move to", "Kitchen"]);
    window.key(Key::ArrowLeft);
    assert_eq!(window.current_labels(), ["Move to"]);
}

#[test]
fn given_item_with_submenu_when_enter_pressed_two_times_then_submenu_and_then_its_command() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::MoveTo);

    window.key(Key::Enter);
    assert_eq!(window.current_labels(), ["Move to", "Garden"]);
    assert_eq!(window.commands, [""; 0]);
    window.key(Key::Enter);

    assert_eq!(window.commands, ["Garden"]);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_submenu_with_current_item_when_escape_pressed_then_only_the_submenu_closes() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::Garden);

    window.key(Key::Escape);
    assert_eq!(window.menus_on_screen().len(), 1);
    assert_eq!(window.current_labels(), ["Move to"]);
    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels(), ["Move to", "Garden"]);
}

#[test]
fn given_submenu_closed_with_escape_when_cursor_moves_on_its_item_then_only_a_press_opens_it() {
    let mut window = Window::new();
    window.move_to(OUTSIDE);
    window.open_note_with_keys_at(NoteItem::MoveTo);
    window.key(Key::Escape);
    assert_eq!(window.menus_on_screen().len(), 1);

    let move_to = window.in_top_menu(MOVE_TO_CENTER_Y);
    window.move_to(move_to);
    assert_eq!(window.menus_on_screen().len(), 1);
    window.click(move_to);
    assert_eq!(window.menus_on_screen().len(), 2);
}

#[test]
fn given_submenu_with_current_item_when_right_pressed_then_menu_of_the_next_title() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::Garden);

    window.key(Key::ArrowRight);

    assert_eq!(window.current_labels(), ["Cut"]);
}

#[test]
fn given_open_menu_when_nothing_occurs_then_no_more_frames() {
    let mut window = Window::new();
    window.open_note_with_keys();
    assert_eq!(window.repaint_delay, Duration::MAX);
    window.keys(NoteItem::MoveTo.keys_from_first_item());
    assert_eq!(window.menus_on_screen().len(), 2);
    assert_eq!(window.repaint_delay, Duration::MAX);
}

#[test]
fn given_open_menu_when_key_closes_it_then_frame_without_the_menu_and_no_more_frames() {
    let mut window = Window::new();
    window.open_note_with_keys_at(NoteItem::Garden);
    window.run(vec![key_press(Key::Enter)]);
    window.run(vec![key_release(Key::Enter)]);
    assert_eq!(window.repaint_delay, Duration::ZERO);
    window.settle();
    assert_eq!(window.menus_on_screen(), []);
    assert_eq!(window.repaint_delay, Duration::MAX);
}

#[test]
fn given_disabled_submenu_when_current_then_it_stays_closed() {
    let mut window = Window::new();
    let Entry::Submenu(folders) = &mut window.menus[1].entries[4] else {
        panic!("the entry is a submenu");
    };
    folders.disabled_reason = Some("The notes have no folders.".to_owned());
    window.open_note_with_keys_at(NoteItem::MoveTo);

    assert!(window.has_text("The notes have no folders."));
    for key in [Key::Enter, Key::Escape] {
        assert_eq!(window.menus_on_screen().len(), 1);
        window.key(key);
    }
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_disabled_title_when_used_then_reason_and_no_menu() {
    let mut window = Window::new();
    window.menus[1].disabled_reason = Some(REASON.to_owned());
    window.settle();
    let title = window.title(1);

    window.click(title.center());
    assert_eq!(window.menus_on_screen(), []);
    assert_eq!(
        window.top_text_color("Note"),
        window.color(Role::TextDisabled)
    );
    let surface = Some(window.color(Role::SurfaceRaised));
    assert_eq!(window.top_fill_at(title.min + Vec2::splat(1.0)), surface);

    window.tap_alt();
    window.key(Key::ArrowRight);
    assert_eq!(window.focused(), Focused::Title(1));
    let reason = window.top_text_rect(REASON);
    assert!(reason.top() > title.bottom());
    window.key(Key::ArrowDown);
    assert_eq!(window.menus_on_screen(), []);
    assert_eq!(window.focused(), Focused::Title(1));
    window.key(Key::ArrowRight);
    assert_eq!(window.focused(), Focused::Title(2));
}

#[test]
fn given_disabled_title_pressed_when_space_activates_the_next_title_then_no_menu() {
    let mut window = Window::new();
    window.menus[0].disabled_reason = Some(REASON.to_owned());
    let disabled_title = window.title(0).center();
    window.move_to(disabled_title);
    window.tap_alt();
    assert_eq!(window.focused(), Focused::Title(1));

    window.run(vec![
        key_press(Key::Space),
        button_event(disabled_title, PointerButton::Primary, true),
    ]);
    window.settle();

    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_title_beside_a_disabled_title_when_down_pressed_then_reason_in_no_frame() {
    let mut window = Window::new();
    window.menus[1].disabled_reason = Some(REASON.to_owned());
    window.tap_alt();
    assert_eq!(window.focused(), Focused::Title(0));

    window.run(vec![key_press(Key::ArrowDown)]);
    assert!(!window.has_text(REASON));
    window.settle();

    assert!(!window.has_text(REASON));
    assert_eq!(window.current_labels(), ["Settings"]);
}

#[test]
fn given_open_menu_when_cursor_moves_to_a_disabled_title_then_menu_stays() {
    let mut window = Window::new();
    window.menus[1].disabled_reason = Some(REASON.to_owned());
    window.open_with_mouse(0);

    window.move_to(window.title(1).center());
    let menus = window.menus_on_screen();
    assert_eq!(menus.len(), 1);
    assert_eq!(menus[0].min, window.title(0).left_bottom());
}

#[test]
fn given_open_menu_when_cursor_rests_on_a_disabled_title_then_reason_until_a_key_goes_down() {
    for host in MenuHost::ALL {
        let mut menus = menus();
        menus[1].disabled_reason = Some(REASON.to_owned());
        let mut window = Window::with_menus_in(host, menus);
        window.open_with_mouse(0);
        let title = window.title(1);
        let rest_on = |window: &mut Window, position| {
            window.move_to(position);
            assert!(!window.has_text(REASON), "{host:?}");
            window.let_cursor_rest();
        };
        rest_on(&mut window, title.center());
        assert!(window.top_text_rect(REASON).top() > title.bottom());
        assert_eq!(window.menus_on_screen().len(), 1);

        window.key_down(Key::ArrowDown);
        assert!(!window.has_text(REASON), "{host:?}");
        assert_eq!(window.menus_on_screen().len(), 1);
        window.key_up(Key::ArrowDown);

        rest_on(&mut window, title.center() + vec2(0.0, 200.0));
        rest_on(&mut window, title.center());
        assert!(window.has_text(REASON), "{host:?}");
        window.move_to(window.title(2).center());
        assert!(!window.has_text(REASON), "{host:?}");
        assert_eq!(
            window.menus_on_screen()[0].min,
            window.title(2).left_bottom()
        );
    }
}

#[test]
fn given_reason_that_a_key_hid_when_menu_used_with_keys_then_hidden_until_the_cursor_comes_back() {
    let keys = [Key::ArrowDown, Key::ArrowUp, Key::Space]
        .into_iter()
        .flat_map(|open| [Key::Escape, Key::Enter].map(|close| (open, close)));
    let cases = keys.flat_map(|(open, close)| MenuHost::ALL.map(|host| (open, close, host)));
    for (open, close, host) in cases {
        let case = format!("{open:?}, {close:?}, {host:?}");
        let mut menus = menus();
        menus[1].disabled_reason = Some(REASON.to_owned());
        let mut window = Window::with_menus_in(host, menus);
        let title = window.title(1);
        window.move_to(title.center());
        window.let_cursor_rest();
        assert!(window.has_text(REASON), "{case}");

        window.tap_alt();
        window.key(open);
        assert_eq!(window.menus_on_screen().len(), 1, "{case}");
        window.let_cursor_rest();
        assert!(!window.has_text(REASON), "{case}");
        window.key(close);
        assert_eq!(window.menus_on_screen(), [], "{case}");
        window.let_cursor_rest();
        assert!(!window.has_text(REASON), "{case}");

        window.move_to(title.center() + vec2(0.0, 200.0));
        window.move_to(title.center());
        window.let_cursor_rest();
        assert!(window.has_text(REASON), "{case}");
    }
}

#[test]
fn given_hidden_menu_opened_with_keys_when_cursor_rests_on_more_then_no_tooltip() {
    let appearance = appearance_with("");
    let width = row_width_for_two_titles_and_more();
    for mut window in [
        Window::with(appearance.clone(), menus(), width),
        Window::with_popups(appearance, menus(), width),
    ] {
        window.click(window.more().center());
        window.key(Key::ArrowDown);
        window.key(Key::Enter);
        assert!(window.has_text("Cut"));

        window.let_cursor_rest();
        assert!(window.has_text("Cut") && !window.has_text("More"));
    }
}

#[test]
fn given_row_as_wide_as_its_titles_when_drawn_then_no_title_is_hidden() {
    let titles = ["Notes", "Edit", "Selection", "View", "Window"];
    for &scale in Scale::ALL {
        let mut appearance = appearance_with("");
        appearance.settings.scale = scale;
        let factor = appearance.scale().factor();
        for start in 0..titles.len() {
            for count in 2..=4 {
                let titles = titles.iter().cycle().skip(start).take(count);
                let menus: Vec<Menu> = titles
                    .map(|title| Menu::new(*title, [Command::new("a", "Open").into()]))
                    .collect();
                let row = |width| Window::with(appearance.clone(), menus.clone(), width);
                let pixels = (row(WINDOW.x).title(count - 1).right() * factor).round();
                let case = format!("{count} titles in {pixels} px at {scale:?}");
                let has_more = |pixels: f32| {
                    let window = row(pixels / factor);
                    window.ctx.read_response(window.more_id()).is_some()
                };
                assert!(!has_more(pixels), "{case}");
                assert!(has_more(pixels - 1.0), "{case} without the last pixel");
            }
        }
    }
}

#[test]
fn given_edge_between_two_parts_when_cursor_on_it_then_the_part_after_the_edge() {
    let mut window = Window::new();
    window.open_with_mouse(0);
    window.move_to(window.title(1).left_center());
    assert_eq!(
        window.menus_on_screen()[0].min,
        window.title(1).left_bottom()
    );

    let edge = OPEN_CENTER_Y - ITEM_HEIGHT / 2.0;
    window.move_to(window.in_top_menu(edge));
    assert_eq!(window.current_labels(), ["Open"]);
    window.move_to(window.in_top_menu(edge - 1.0));
    assert_eq!(window.current_labels(), ["New"]);
}

#[test]
fn given_row_with_disabled_titles_only_when_tab_pressed_then_no_stop() {
    let mut window = Window::new();
    for menu in &mut window.menus {
        menu.disabled_reason = Some(REASON.to_owned());
    }
    window.settle();

    window.key(Key::Tab);
    assert_eq!(window.focused(), Focused::Editor);
    window.key(Key::Tab);
    assert_eq!(window.focused(), Focused::Editor);
    window.tap_alt();
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_scale_when_menu_drawn_then_each_edge_on_a_full_pixel() {
    let mut appearance = appearance_with("");
    appearance.settings.scale = Scale::Percent125;
    let mut window = Window::with(appearance, menus(), 500.0);
    window.pixels_per_point = 1.25;
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    assert_eq!(window.menus_on_screen().len(), 2);

    assert_eq!(window.title(1).height() * 1.25, 35.0);
    let menu_width_px = window.menus_on_screen()[0].width() * 1.25;
    assert!((menu_width_px - 250.0).abs() < 0.01, "{menu_width_px}");
    for shape in &window.shapes {
        if let Shape::Rect(rect) = shape {
            for edge in [rect.rect.min, rect.rect.max] {
                let pixel = edge * 1.25;
                assert!((pixel - pixel.round()).length() < 0.01, "{rect:?}");
            }
        }
    }
}

#[test]
fn given_title_when_cursor_on_it_then_hover_fill() {
    let mut window = Window::new();
    let title = window.title(2);

    window.move_to(title.center());

    let fill = Some(window.color(Role::Fill));
    assert_eq!(window.top_fill_at(title.min + Vec2::splat(1.0)), fill);
    assert_eq!(window.top_fill_at(title.max - Vec2::splat(1.0)), fill);
}

fn window_with_two_titles_and_more() -> Window {
    let width = row_width_for_two_titles_and_more();
    Window::with(appearance_with(""), menus(), width)
}

#[test]
fn given_row_that_ends_at_the_last_title_when_drawn_then_all_titles() {
    let last_title_right = Window::new().title(3).right();

    let window = Window::with(appearance_with(""), menus(), last_title_right);

    assert_eq!(window.title(3).right(), last_title_right);
}

#[test]
fn given_narrow_row_when_drawn_then_more_after_the_titles_that_fit() {
    let window = window_with_two_titles_and_more();
    let more = window.more();
    assert_eq!(more.min.x, window.title(1).right());
    assert_eq!(more.size(), vec2(MORE_WIDTH, ITEM_HEIGHT));
    assert!(!window.has_text("Selection") && !window.has_text("Window"));

    let one_pixel_narrower = row_width_for_two_titles_and_more() - 1.0;
    let window = Window::with(appearance_with(""), menus(), one_pixel_narrower);
    assert!(window.has_text("Notes") && !window.has_text("Note"));
}

#[test]
fn given_more_when_used_with_the_mouse_then_hidden_menu_opens_in_the_place_of_the_list() {
    let mut window = window_with_two_titles_and_more();
    let more = window.more();

    window.click(more.center());
    let list = window.menus_on_screen();
    assert_eq!(list[0].min, more.left_bottom());
    assert!(window.has_text("Selection") && window.has_text("Window"));
    window.click(window.in_top_menu(OPEN_CENTER_Y));
    let menus_on_screen = window.menus_on_screen();
    assert_eq!(menus_on_screen.len(), 1);
    assert_eq!(menus_on_screen[0].min, more.left_bottom());
    window.click(window.in_top_menu(NEW_CENTER_Y));
    assert_eq!(window.commands, ["Sidebar"]);
}

#[test]
fn given_more_when_used_with_keys_then_hidden_menu_behaves_like_a_submenu() {
    let mut window = window_with_two_titles_and_more();
    window.focus_editor();
    window.tap_alt();
    window.key(Key::ArrowRight);
    window.key(Key::ArrowRight);
    assert_eq!(window.focused(), Focused::MoreIcon);
    assert!(window.has_text("More"));
    window.key(Key::ArrowDown);
    assert_eq!(window.current_labels(), ["Selection"]);
    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels(), ["Cut"]);
    window.key(Key::ArrowLeft);
    assert_eq!(window.current_labels(), ["Selection"]);
    window.key(Key::ArrowDown);
    window.key(Key::Enter);
    assert_eq!(window.current_labels(), ["Sidebar"]);
    window.key(Key::Enter);
    assert_eq!(window.commands, ["Sidebar"]);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_space_for_the_caller_when_titles_need_it_then_it_stays_free() {
    let mut window = Window::new();
    let all = window.title(3).right();
    window.row_width = all + 100.0;
    window.min_width_after_titles = 101.0;
    window.settle();

    let row = window.row.clone().unwrap();
    assert!(!window.has_text("Window"));
    assert!(row.rect_after_titles.width() >= 101.0);
    assert_eq!(row.rect_after_titles.right(), row.rect.right());
}

#[test]
fn given_row_only_after_alt_when_focus_leaves_it_then_it_is_gone() {
    let mut appearance = appearance_with("");
    appearance.settings.menu_row = MenuRowMode::AfterAlt;
    let mut window = Window::with(appearance, menus(), WINDOW.x);
    let is_row_visible = |window: &Window| window.row.as_ref().unwrap().is_visible();
    window.focus_editor();
    assert!(!is_row_visible(&window));
    assert!(!window.has_text("Notes"));

    for end in [Key::Escape, Key::Tab] {
        window.tap_alt();
        assert!(is_row_visible(&window));
        assert_eq!(window.focused(), Focused::Title(0));
        window.key(end);
        assert!(!is_row_visible(&window), "{end:?}");
        assert_eq!(window.focused(), Focused::Editor);
    }
    window.tap_alt();
    window.key(Key::ArrowDown);
    window.key(Key::Enter);
    assert_eq!(window.commands, ["Settings"]);
    assert!(!is_row_visible(&window));
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_menu_that_the_program_disables_or_removes_when_open_then_it_closes() {
    for change in [
        (|menus| menus[1].disabled_reason = Some(REASON.to_owned())) as fn(&mut Vec<Menu>),
        |menus| menus.truncate(1),
    ] {
        let mut window = Window::new();
        window.open_with_mouse(1);
        change(&mut window.menus);
        window.settle();
        assert_eq!(window.menus_on_screen(), []);
    }
}

#[test]
fn given_row_that_the_program_hides_when_it_comes_back_then_no_open_menu() {
    let mut window = Window::new();
    window.open_with_mouse(1);
    window.has_row = false;
    window.settle();
    window.has_row = true;
    window.settle();

    assert_eq!(window.menus_on_screen(), []);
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

fn popup_window() -> Window {
    Window::with_popups(appearance_with(""), menus(), WINDOW.x)
}

#[test]
fn given_menu_in_popup_when_mouse_used_then_same_as_in_the_window() {
    let mut appearance = appearance_with("");
    appearance.settings.scale = Scale::Percent125;
    let mut window = Window::with_popups(appearance, menus(), 500.0);
    window.pixels_per_point = 1.25;

    window.open_with_mouse(1);
    assert_eq!(
        window.menus_on_screen()[0].min,
        window.title(1).left_bottom()
    );
    let new = window.in_top_menu(NEW_CENTER_Y);
    window.move_to(new);
    assert_eq!(window.top_fill_at(new), Some(window.color(Role::Accent)));
    window.press(new);
    assert_eq!(
        window.top_fill_at(new),
        Some(window.color(Role::AccentPressed))
    );
    window.release(new);
    assert_eq!(window.commands, ["New"]);
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_menu_in_popup_when_press_moves_over_two_titles_then_release_starts_the_command() {
    let mut window = popup_window();

    window.press(window.title(1).center());
    window.move_to(window.title(2).center());
    let copy = window.in_top_menu(OPEN_CENTER_Y);
    window.move_to(copy);
    assert_eq!(
        window.top_fill_at(copy),
        Some(window.color(Role::AccentPressed))
    );
    window.release(copy);
    assert_eq!(window.commands, ["Copy"]);
}

#[test]
fn given_menu_in_popup_when_press_dragged_out_of_its_submenu_then_item_gets_the_release() {
    let mut window = popup_window();
    window.open_with_mouse(1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    assert_eq!(window.menus_on_screen().len(), 2);
    let garden = window.in_top_menu(NEW_CENTER_Y);
    let rename = window.in_first_menu(RENAME_CENTER_Y);

    window.press(garden);
    window.move_to(rename);
    assert_eq!(window.current_labels(), ["Rename"]);
    window.move_to(garden);
    assert_eq!(window.current_labels(), ["Move to", "Garden"]);
    window.move_to(rename);
    window.release(rename);

    assert_eq!(window.commands, ["Rename"]);
    assert_eq!(window.menus_on_screen(), []);
}

#[test]
fn given_menu_in_popup_when_keys_pressed_then_each_level_gets_its_keys() {
    let mut window = popup_window();
    window.open_note_with_keys();
    for item in ["Open", "Rename", "Move to", "Pin", "Restore"] {
        window.key(Key::ArrowDown);
        assert_eq!(window.current_labels(), [item]);
    }
    for item in ["Pin", "Move to"] {
        window.key(Key::ArrowUp);
        assert_eq!(window.current_labels(), [item]);
    }
    window.key(Key::ArrowRight);
    window.key(Key::ArrowDown);
    assert_eq!(window.current_labels(), ["Move to", "Kitchen"]);
    window.key(Key::ArrowLeft);
    assert_eq!(window.current_labels(), ["Move to"]);
    window.key(Key::Enter);
    window.key(Key::Escape);
    assert_eq!(window.menus_on_screen().len(), 1);
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y));
    window.move_to(window.in_top_menu(MOVE_TO_CENTER_Y + 1.0));
    assert_eq!(window.menus_on_screen().len(), 1);
    window.key(Key::ArrowRight);
    window.key(Key::Enter);
    assert_eq!(window.commands, ["Garden"]);
    assert_eq!(window.focused(), Focused::Editor);
}

#[test]
fn given_arrow_key_when_held_then_it_goes_past_the_item_with_the_submenu() {
    for mut window in [Window::new(), popup_window()] {
        window.open_note_with_keys();
        for (key, end) in [(Key::ArrowDown, "Restore"), (Key::ArrowUp, "New")] {
            window.key_down(key);
            let mut items = vec![window.current()];
            for _ in 0..8 {
                window.run(vec![key_event(key, true, true)]);
                window.settle();
                items.push(window.current());
            }
            assert!(items.contains(&vec!["Move to".to_owned()]), "{items:?}");
            assert_eq!(items[8], [end], "{items:?}");
            window.key_up(key);
            assert_eq!(window.current(), [end]);
        }
        assert_eq!(window.commands, [""; 0]);
    }
}

#[test]
fn given_right_when_next_key_comes_in_the_next_frame_then_the_next_menu_gets_it() {
    for mut window in [Window::new(), popup_window()] {
        window.open_note_with_keys();
        window.run(vec![key_press(Key::ArrowRight)]);
        window.run(vec![key_press(Key::ArrowDown)]);
        window.settle();
        assert_eq!(window.current_labels(), ["Copy"]);
    }
}

#[test]
fn given_command_when_next_key_comes_in_the_next_frame_then_the_control_with_the_focus_gets_it() {
    for host in MenuHost::ALL {
        let mut window = Window::with_menus_in(host, menus());
        window.focus_editor();
        window.open_with_mouse(1);
        let new = window.in_top_menu(NEW_CENTER_Y);
        window.press(new);
        window.run(vec![button_event(new, PointerButton::Primary, false)]);
        assert_eq!(window.commands, ["New"]);
        window.run(vec![key_press(Key::Space)]);
        window.settle();
        window.key_up(Key::Space);
        assert_eq!(window.editor_activation_count, 1, "{host:?}");
    }
}

#[test]
fn given_menu_that_opens_below_the_cursor_when_cursor_rests_then_current_item_stays() {
    for mut window in [Window::new(), popup_window()] {
        window.open_with_mouse(1);
        let open = window.in_top_menu(OPEN_CENTER_Y);
        window.key(Key::Escape);
        window.move_to(open);

        window.open_note_with_keys_at(NoteItem::MoveTo);
        window.move_to(open + vec2(1.0, 0.0));
        assert_eq!(window.current_labels(), ["Open"]);
        window.click(open);
        assert_eq!(window.commands, ["Open"]);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoteItem {
    New,
    Open,
    Rename,
    MoveTo,
    Restore,
    Garden,
    Kitchen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    On(NoteItem),
    Separator,
    Outside,
}

impl NoteItem {
    fn position(self, menu_corner: Pos2) -> Pos2 {
        let item = |y| menu_corner + vec2(150.0, y);
        let submenu_item = |y| menu_corner + vec2(350.0, y);
        match self {
            Self::New => item(NEW_CENTER_Y),
            Self::Open => item(OPEN_CENTER_Y),
            Self::Rename => item(RENAME_CENTER_Y),
            Self::MoveTo => item(MOVE_TO_CENTER_Y),
            Self::Restore => item(RESTORE_CENTER_Y),
            Self::Garden => submenu_item(MOVE_TO_CENTER_Y),
            Self::Kitchen => submenu_item(MOVE_TO_CENTER_Y + ITEM_HEIGHT + SEPARATOR_HEIGHT),
        }
    }

    fn is_in_submenu(self) -> bool {
        matches!(self, Self::Garden | Self::Kitchen)
    }

    fn keys_from_first_item(self) -> &'static [Key] {
        use Key::{ArrowDown as Down, ArrowRight as Right};
        match self {
            Self::New => &[],
            Self::Open => &[Down],
            Self::Rename => &[Down; 2],
            Self::MoveTo => &[Down; 3],
            Self::Restore => &[Down; 5],
            Self::Garden => &[Down, Down, Down, Right],
            Self::Kitchen => &[Down, Down, Down, Right, Down],
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::New => "New",
            Self::Open => "Open",
            Self::Rename => "Rename",
            Self::MoveTo => "Move to",
            Self::Restore => "Restore",
            Self::Garden => "Garden",
            Self::Kitchen => "Kitchen",
        }
    }

    fn current_labels(self) -> Vec<&'static str> {
        if self.is_in_submenu() {
            vec![Self::MoveTo.label(), self.label()]
        } else {
            vec![self.label()]
        }
    }
}

impl Place {
    fn position(self, menu_corner: Pos2) -> Pos2 {
        match self {
            Self::On(item) => item.position(menu_corner),
            Self::Separator => menu_corner + vec2(150.0, FIRST_SEPARATOR_CENTER_Y),
            Self::Outside => pos2(20.0, 390.0),
        }
    }
}

#[derive(Debug, Clone, Copy)]
enum Drag {
    None,
    OnePixel,
    ToItem(NoteItem),
    ToOutside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FrameSplit {
    EachEventAlone,
    ReleaseLater,
    AllTogether,
}

#[derive(Debug, Clone, Copy)]
enum After {
    Starts(NoteItem),
    StaysAt(NoteItem),
    ClosesWithoutCommand,
}

struct PressCase {
    current: NoteItem,
    press: Place,
    drag: Drag,
    after_press_at_rest: After,
    after_press_after_move: After,
}

const fn press_case(
    current: NoteItem,
    press: Place,
    drag: Drag,
    after_press_at_rest: After,
    after_press_after_move: After,
) -> PressCase {
    PressCase {
        current,
        press,
        drag,
        after_press_at_rest,
        after_press_after_move,
    }
}

impl PressCase {
    // The menu and its submenu can have their own surfaces. The events of two surfaces have
    // no known sequence in one frame.
    fn frame_splits(&self) -> &'static [FrameSplit] {
        let press_is_in_submenu = matches!(self.press, Place::On(item) if item.is_in_submenu());
        match self.drag {
            Drag::ToItem(item) if item.is_in_submenu() != press_is_in_submenu => {
                &[FrameSplit::EachEventAlone]
            }
            Drag::ToOutside if press_is_in_submenu => &[FrameSplit::EachEventAlone],
            Drag::None | Drag::OnePixel | Drag::ToItem(_) | Drag::ToOutside => &[
                FrameSplit::EachEventAlone,
                FrameSplit::ReleaseLater,
                FrameSplit::AllTogether,
            ],
        }
    }
}

// `docs/design/components/menu.md`: the cursor changes the current item, and a release on the
// current item starts the command.
#[rustfmt::skip]
const MENU_PRESSES: [PressCase; 25] = {
    use After::{ClosesWithoutCommand, Starts, StaysAt};
    use Drag::{None, OnePixel, ToItem, ToOutside};
    use NoteItem::{MoveTo, New, Open, Rename, Restore};
    use Place::{On, Outside, Separator};
    [
        press_case(Open, On(Open), None, Starts(Open), Starts(Open)),
        press_case(Open, On(Open), OnePixel, Starts(Open), Starts(Open)),
        press_case(Open, On(Open), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(Open, On(Open), ToItem(Restore), StaysAt(Restore), StaysAt(Restore)),
        press_case(Open, On(Open), ToItem(MoveTo), StaysAt(MoveTo), StaysAt(MoveTo)),
        press_case(Open, On(Open), ToOutside, StaysAt(Open), StaysAt(Open)),
        press_case(New, On(Open), None, StaysAt(New), Starts(Open)),
        press_case(New, On(Open), OnePixel, Starts(Open), Starts(Open)),
        press_case(New, On(Open), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(New, On(Open), ToItem(Restore), StaysAt(Restore), StaysAt(Restore)),
        press_case(New, On(Open), ToItem(MoveTo), StaysAt(MoveTo), StaysAt(MoveTo)),
        press_case(New, On(Open), ToOutside, StaysAt(New), StaysAt(Open)),
        press_case(Restore, On(Restore), None, StaysAt(Restore), StaysAt(Restore)),
        press_case(Restore, On(Restore), OnePixel, StaysAt(Restore), StaysAt(Restore)),
        press_case(Restore, On(Restore), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(New, On(Restore), None, StaysAt(New), StaysAt(Restore)),
        press_case(New, On(Restore), OnePixel, StaysAt(Restore), StaysAt(Restore)),
        press_case(MoveTo, On(MoveTo), None, StaysAt(MoveTo), StaysAt(MoveTo)),
        press_case(New, On(MoveTo), None, StaysAt(New), StaysAt(MoveTo)),
        press_case(New, On(MoveTo), OnePixel, StaysAt(MoveTo), StaysAt(MoveTo)),
        press_case(New, On(MoveTo), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(New, Separator, None, StaysAt(New), StaysAt(New)),
        press_case(New, Separator, ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(New, Outside, None, ClosesWithoutCommand, ClosesWithoutCommand),
        press_case(New, Outside, ToItem(Rename), ClosesWithoutCommand, ClosesWithoutCommand),
    ]
};

#[rustfmt::skip]
const SUBMENU_PRESSES: [PressCase; 11] = {
    use After::{Starts, StaysAt};
    use Drag::{None, OnePixel, ToItem, ToOutside};
    use NoteItem::{Garden, Kitchen, MoveTo, Rename};
    use Place::On;
    [
        press_case(Garden, On(Garden), None, Starts(Garden), Starts(Garden)),
        press_case(Garden, On(Garden), OnePixel, Starts(Garden), Starts(Garden)),
        press_case(Garden, On(Garden), ToItem(Kitchen), Starts(Kitchen), Starts(Kitchen)),
        press_case(Garden, On(Garden), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(Garden, On(Garden), ToOutside, StaysAt(Garden), StaysAt(Garden)),
        press_case(MoveTo, On(Garden), None, StaysAt(MoveTo), Starts(Garden)),
        press_case(MoveTo, On(Garden), OnePixel, Starts(Garden), Starts(Garden)),
        press_case(MoveTo, On(Garden), ToItem(Kitchen), Starts(Kitchen), Starts(Kitchen)),
        press_case(MoveTo, On(Garden), ToItem(Rename), Starts(Rename), Starts(Rename)),
        press_case(MoveTo, On(Garden), ToOutside, StaysAt(MoveTo), StaysAt(Garden)),
        press_case(MoveTo, On(MoveTo), ToItem(Garden), Starts(Garden), Starts(Garden)),
    ]
};

impl Window {
    fn open_note_menu(&mut self, cursor: Place, current: NoteItem) -> Pos2 {
        let menu_corner = match self.opener {
            Opener::MenuTitle => self.title(1).left_bottom(),
            Opener::MenuBelow | Opener::Select { .. } => OPENER.left_bottom(),
            Opener::ContextMenu if self.popup_router.is_some() => ELEMENT_WITH_CONTEXT_MENU.min,
            Opener::ContextMenu => WINDOW.to_pos2() - vec2(200.0, NOTE_MENU_HEIGHT),
        };
        match self.opener {
            Opener::MenuTitle => {
                self.move_to(cursor.position(menu_corner));
                self.open_note_with_keys();
            }
            Opener::MenuBelow | Opener::Select { .. } => {
                self.move_to(cursor.position(menu_corner));
                self.ctx
                    .memory_mut(|memory| memory.request_focus(opener_id()));
                self.settle();
                self.key(Key::Space);
            }
            Opener::ContextMenu => {
                let position = if self.can_open_below(cursor) {
                    cursor.position(menu_corner)
                } else {
                    menu_corner
                };
                self.secondary_click(position);
                self.key(Key::ArrowDown);
            }
        }
        self.keys(current.keys_from_first_item());
        assert_eq!(self.menus_on_screen()[0].min, menu_corner);
        assert_eq!(self.current_labels(), current.current_labels());
        menu_corner
    }

    // A context menu covers the cursor only when the edge of the window moves it. A popup of
    // the test compositor never moves.
    fn can_open_below(&self, cursor: Place) -> bool {
        !matches!(self.opener, Opener::ContextMenu)
            || self.popup_router.is_none() && cursor != Place::Outside
    }

    fn check_press(&mut self, case: &PressCase, is_at_rest: bool, split: FrameSplit) {
        let PressCase {
            current,
            press,
            drag,
            after_press_at_rest,
            after_press_after_move,
        } = *case;
        let text = format!(
            "{:?}, popups: {}, at rest: {is_at_rest}, {split:?}, \
             current: {current:?}, press: {press:?}, drag: {drag:?}",
            self.opener,
            self.popup_router.is_some(),
        );
        let menu_corner = self.open_note_menu(press, current);
        let mut start = press.position(menu_corner);
        let after = if is_at_rest {
            after_press_at_rest
        } else {
            start.x += 1.0;
            self.move_to(start);
            after_press_after_move
        };
        let end = match drag {
            Drag::None => start,
            Drag::OnePixel => start + vec2(1.0, 0.0),
            Drag::ToItem(item) => item.position(menu_corner),
            Drag::ToOutside => Place::Outside.position(menu_corner),
        };
        let mut events = vec![button_event(start, PointerButton::Primary, true)];
        if !matches!(drag, Drag::None) {
            events.push(Event::PointerMoved(end));
        }
        match split {
            FrameSplit::EachEventAlone => {
                for event in events {
                    self.run(vec![event]);
                    self.settle();
                }
            }
            FrameSplit::ReleaseLater => {
                self.run(events);
                self.settle();
            }
            FrameSplit::AllTogether => {
                events.push(button_event(end, PointerButton::Primary, false));
                self.run(events);
                self.settle();
            }
        }
        if split != FrameSplit::AllTogether {
            assert_eq!(self.commands, [""; 0], "{text}");
            if matches!(after, After::Starts(_)) {
                let pressed = Some(self.color(Role::AccentPressed));
                assert_eq!(self.top_fill_at(end), pressed, "{text}");
            }
            self.release(end);
        }

        let (commands, labels) = match after {
            After::Starts(item) => (vec![item.label()], vec![]),
            After::StaysAt(item) => (vec![], item.current_labels()),
            After::ClosesWithoutCommand => (vec![], vec![]),
        };
        assert_eq!(self.commands, commands, "{text}");
        assert_eq!(self.current_labels(), labels, "{text}");
        let is_closed = self.menus_on_screen().is_empty();
        assert_eq!(is_closed, labels.is_empty(), "{text}");
        self.commands.clear();
        self.keys(&[Key::Escape; 3]);
        assert_eq!(self.menus_on_screen(), [], "{text}");
    }
}

fn check_presses(opener: &Opener, cases: &[PressCase]) {
    for mut window in [Window::new(), popup_window()] {
        window.opener = opener.clone();
        for case in cases {
            for split in case.frame_splits() {
                if window.can_open_below(case.press) {
                    window.check_press(case, true, *split);
                }
                window.check_press(case, false, *split);
            }
        }
    }
}

#[test]
fn given_menu_when_button_pressed_and_released_then_result_of_the_design() {
    check_presses(&Opener::MenuTitle, &MENU_PRESSES);
}

#[test]
fn given_submenu_when_button_pressed_and_released_then_result_of_the_design() {
    check_presses(&Opener::MenuTitle, &SUBMENU_PRESSES);
    check_presses(&Opener::MenuBelow, &SUBMENU_PRESSES);
}

#[test]
fn given_context_menu_when_button_pressed_and_released_then_result_of_the_design() {
    check_presses(&Opener::ContextMenu, &MENU_PRESSES);
}

#[test]
fn given_menu_below_a_control_when_button_pressed_and_released_then_result_of_the_design() {
    check_presses(&Opener::MenuBelow, &MENU_PRESSES);
}

#[test]
fn given_select_list_when_button_pressed_and_released_then_result_of_the_design() {
    check_presses(&Opener::Select { open_list: None }, &MENU_PRESSES);
}

#[test]
fn given_button_down_at_rest_when_key_makes_its_item_current_then_release_starts_it() {
    for mut window in [Window::new(), popup_window()] {
        let menu = window.open_note_menu(Place::On(NoteItem::Open), NoteItem::New);
        let open = NoteItem::Open.position(menu);
        window.press_button_without_move(open, PointerButton::Primary);
        assert_eq!(window.current_labels(), ["New"]);

        window.key(Key::ArrowDown);
        assert_eq!(window.current_labels(), ["Open"]);
        let pressed = Some(window.color(Role::AccentPressed));
        assert_eq!(window.top_fill_at(open), pressed);
        window.release(open);
        assert_eq!(window.commands, ["Open"]);
    }
}

#[test]
fn given_scale_of_200_percent_when_cursor_moves_one_display_pixel_then_rest_ends() {
    let mut appearance = appearance_with("");
    appearance.settings.scale = Scale::Percent200;
    let mut window = Window::with_popups(appearance, menus(), 500.0);
    window.pixels_per_point = 2.0;
    let menu = window.open_note_menu(Place::On(NoteItem::Open), NoteItem::New);

    window.move_to(NoteItem::Open.position(menu) + vec2(0.5, 0.0));

    assert_eq!(window.current_labels(), ["Open"]);
}

#[test]
fn given_cursor_in_a_menu_when_right_opens_the_next_one_then_first_move_counts() {
    let mut window = popup_window();
    window.open_with_mouse(1);
    let below_the_next_menu = window.in_top_menu(RENAME_CENTER_Y);
    window.move_to(below_the_next_menu);
    window.key(Key::ArrowRight);
    assert_eq!(window.current_labels(), ["Cut"]);
    assert!(!window.menus_on_screen()[0].contains(below_the_next_menu));

    window.move_to(window.in_top_menu(OPEN_CENTER_Y));

    assert_eq!(window.current_labels(), ["Copy"]);
}

#[test]
fn given_cursor_on_a_different_window_when_popup_opens_below_it_then_current_item_stays() {
    let rename = {
        let mut window = Window::new();
        window.open_with_mouse(1);
        window.in_top_menu(RENAME_CENTER_Y)
    };
    let mut window = popup_window();
    // The compositor knows this place, but the window gets no event.
    window.popup_router.as_mut().unwrap().cursor_in_window_px = Some(rename);

    window.open_note_with_keys();
    window.key(Key::ArrowDown);
    assert_eq!(window.current_labels(), ["Open"]);
    window.move_to(rename + vec2(1.0, 0.0));
    assert_eq!(window.current_labels(), ["Rename"]);
}

#[test]
fn given_title_with_focus_when_row_gets_narrow_and_wide_then_visible_element_has_the_focus() {
    for host in MenuHost::ALL {
        let mut window = Window::with_menus_in(host, menus());
        let narrow = row_width_for_two_titles_and_more();
        window.focus_editor();
        window.tap_alt();
        window.key(Key::ArrowRight);
        window.key(Key::ArrowRight);
        assert_eq!(window.focused(), Focused::Title(2), "{host:?}");

        window.row_width = narrow;
        window.run(vec![]);
        assert_eq!(window.focused(), Focused::MoreIcon, "{host:?}");
        assert!(window.has_focus_ring_inside(window.more()), "{host:?}");
        window.row_width = WINDOW.x;
        window.run(vec![]);
        assert_eq!(window.focused(), Focused::Title(3), "{host:?}");
    }
}

#[test]
fn given_open_menu_when_row_gets_narrow_then_more_has_the_focus_after_escape() {
    for host in MenuHost::ALL {
        let mut window = Window::with_menus_in(host, menus());
        window.focus_editor();
        window.tap_alt();
        window.keys(&[Key::ArrowRight; 3]);
        assert_eq!(window.focused(), Focused::Title(3), "{host:?}");

        window.key(Key::ArrowDown);
        window.row_width = row_width_for_two_titles_and_more();
        window.settle();
        window.key(Key::Escape);
        assert_eq!(window.menus_on_screen(), [], "{host:?}");
        assert_eq!(window.focused(), Focused::MoreIcon, "{host:?}");
        window.key(Key::Escape);
        assert_eq!(window.focused(), Focused::Editor, "{host:?}");
    }
}

#[test]
fn given_narrow_row_with_popups_when_title_behind_more_clicked_twice_then_no_command() {
    let width = row_width_for_two_titles_and_more();
    let mut window = Window::with_popups(appearance_with(""), menus(), width);
    window.click(window.more().center());
    let selection = window.in_top_menu(NEW_CENTER_Y);

    window.click(selection);
    assert!(window.has_text("Cut"));
    assert_eq!(window.current_labels(), [""; 0]);
    window.click(selection);
    assert_eq!(window.commands, [""; 0]);

    window.click(selection + vec2(1.0, 0.0));
    assert_eq!(window.commands, ["Cut"]);
}

#[test]
fn given_command_of_context_menu_when_next_key_comes_in_the_next_frame_then_not_lost() {
    for mut window in [Window::new(), popup_window()] {
        window.elements_with_context_menu = vec![LIST];
        window.focus_editor();
        let position = LIST.center();

        window.secondary_click(position);
        assert_eq!(window.menus_on_screen()[0].min, position);
        assert_eq!(window.commands, [""; 0]);
        let delete = window.in_top_menu(OPEN_CENTER_Y);
        window.press(delete);
        window.run(vec![button_event(delete, PointerButton::Primary, false)]);
        assert_eq!(window.commands, ["delete-0"]);

        window.key(Key::Space);
        assert_eq!(window.editor_activation_count, 1);
    }
}

#[test]
fn given_open_menu_when_recorded_then_kind_tells_if_the_command_is_in_a_submenu() {
    let ctx = Context::default();
    audit::tests::install_on_test_disk(&ctx);
    let sort_by = Submenu::new(
        "Sort by",
        [
            Command::new("name", "Name").into(),
            Command::new("groups", "Groups").switch(true).into(),
        ],
    );

    let entries: [Entry; 2] = [Command::new("rename", "Rename").into(), sort_by.into()];
    for entry in &entries {
        entry.record(&ctx);
    }

    let labels: Vec<_> = audit::take_records(&ctx)
        .into_iter()
        .filter_map(|record| match record {
            Record::Label { kind, text } => Some((text, kind)),
            _ => None,
        })
        .collect();
    let expected = [
        ("Rename", TextKind::MenuCommand),
        ("Sort by", TextKind::MenuCommand),
        ("Name", TextKind::SubmenuCommand),
        ("Groups", TextKind::MenuSwitch),
    ]
    .map(|(text, kind)| (text.to_owned(), kind));
    assert_eq!(labels, expected);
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
    assert_eq!(
        outline[0].entries[3],
        MenuEntry::Submenu(MenuOutline {
            title: "Move to".to_owned(),
            entries: vec![
                item("Garden", TextKind::SubmenuCommand),
                item("Kitchen", TextKind::SubmenuCommand),
            ],
        })
    );
    assert_eq!(outline[0].entries[4], item("Pin", TextKind::MenuSwitch));
    assert_eq!(outline[1].entries[1], item("Settings", TextKind::MenuView));
    let repeated = menu_structure::Violation::RepeatedCommand {
        label: "Garden",
        first_menu: "Move to",
        second_menu: "Selection",
    };
    assert_eq!(menu_structure::violations(&outline), [repeated]);
}
