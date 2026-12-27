use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, fs, mem};

use egui::epaint::{ClippedShape, TextShape};
use egui::{
    Color32, Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, Shape, Vec2,
    ViewportId, pos2, vec2,
};
use egui_muffin::{
    FocusedWindow, LayerRole, NOTIFICATION_COUNT_KEY, NOTIFICATION_LIST_ACTION, ShellState,
    ShellWindow, Snapshot, WindowId, Workspace,
};
use muffin_settings::{
    DateFormat, KeyboardLayout, MenuBarItem, MenuBarItems, Scale, Settings, TimeFormat,
    WorkspaceNumber,
};
use muffin_theme::{Base, Focus, Length, Role, TextStyle, Theme};
use muffin_ui::icons::{self, Icon};
use muffin_ui::style::{self, Appearance};
use muffin_ui::{runtime, text};

use crate::status_item::{Clock, time_to_next_minute};
use crate::zones::Zone;
use crate::{ApplicationNames, Bar, Request, bar, store_keyboard_layout};

const WIDTH: f32 = 1280.0;
// On the host, the menus and the tooltips are inside the window, so the window is higher than the
// bar.
const HEIGHT: f32 = 400.0;
const BELOW_THE_BAR: Pos2 = pos2(600.0, 300.0);

// The sizes of `docs/design/components/menu-bar.md`.
const ROW_HEIGHT: f32 = 28.0;
const CELL_PADDING: f32 = 8.0;
const ICON_SIZE: f32 = 16.0;
const ICON_TOP: f32 = 6.0;
const GAP_AFTER_NUMBER: f32 = 8.0;
const GAP_AFTER_ICON: f32 = 4.0;
const GAP_BETWEEN_TEXTS: f32 = 12.0;
const BODY_TEXT_TOP: f32 = 4.0;
const CAPTION_TEXT_TOP: f32 = 6.0;

fn december_23_2026_at_14_32() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_798_036_320)
}

fn empty_directory(name: &str) -> PathBuf {
    let base = env::var_os("TEST_TMPDIR").map_or_else(env::temp_dir, PathBuf::from);
    let directory = base.join(format!("bar-{name}"));
    let _ = fs::remove_dir_all(&directory);
    fs::create_dir_all(&directory).unwrap();
    directory
}

fn shared_directory_with_two_applications() -> &'static Path {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
    DIRECTORY.get_or_init(|| {
        let directory = empty_directory("applications");
        fs::write(directory.join("notes.yaml"), "name: Notes\nexec: /bin/n\n").unwrap();
        fs::write(directory.join("files.yaml"), "name: Files\n").unwrap();
        directory
    })
}

fn number(number: u8) -> WorkspaceNumber {
    WorkspaceNumber::new(number).unwrap()
}

fn window(id: u64, title: &str, app_id: &str) -> ShellWindow {
    let icon = match app_id {
        "notes" => "note",
        "files" => "folder",
        _ => "",
    };
    ShellWindow {
        id: WindowId(id),
        title: title.to_owned(),
        app_id: app_id.to_owned(),
        icon: icon.to_owned(),
    }
}

fn workspace(workspace_number: u8, windows: Vec<ShellWindow>) -> Workspace {
    Workspace {
        number: number(workspace_number),
        windows,
        needs_attention: false,
    }
}

fn state() -> ShellState {
    ShellState {
        snapshot: Snapshot {
            workspaces: vec![
                workspace(
                    1,
                    vec![
                        window(1, "Shopping list", "notes"),
                        window(2, "Pictures", "files"),
                    ],
                ),
                workspace(2, vec![window(3, "Music", "files")]),
            ],
            active_workspace: number(1),
            focused_window: Some(FocusedWindow {
                id: WindowId(1),
                commands: Vec::new(),
                fills_workspace: false,
            }),
        },
        statuses: BTreeMap::new(),
    }
}

struct Screen {
    ctx: Context,
    bar: Bar,
    state: ShellState,
    width: f32,
    has_keyboard: bool,
    frame_time_secs: f64,
    clock_time: SystemTime,
    shapes: Vec<ClippedShape>,
    repaint_delay: Duration,
    visited_workspaces: Vec<u8>,
    requests: Vec<Request>,
}

impl Screen {
    fn new(settings: Settings, state: ShellState) -> Self {
        Self::with(settings, Base::Light, state, WIDTH)
    }

    fn with(settings: Settings, base: Base, state: ShellState, width: f32) -> Self {
        let ctx = Context::default();
        let theme = Theme::built_in(base);
        style::apply(&ctx, Appearance { settings, theme });
        runtime::prepare_input(&ctx);
        let names = ApplicationNames::new(shared_directory_with_two_applications());
        let bar = Bar::new(&ctx, names);
        let mut screen = Self {
            ctx,
            bar,
            state,
            width,
            has_keyboard: false,
            frame_time_secs: 1.0,
            clock_time: december_23_2026_at_14_32(),
            shapes: Vec::new(),
            repaint_delay: Duration::ZERO,
            visited_workspaces: Vec::new(),
            requests: Vec::new(),
        };
        screen.settle();
        screen
    }

    fn appearance(&self) -> Arc<Appearance> {
        style::appearance(&self.ctx)
    }

    fn change_settings(&mut self, change: impl FnOnce(&mut Settings)) {
        let mut appearance = (*self.appearance()).clone();
        change(&mut appearance.settings);
        style::apply(&self.ctx, appearance);
        self.settle();
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.run_frame(events, false);
    }

    fn frame_with_call(&mut self, events: Vec<Event>) {
        self.run_frame(events, true);
    }

    fn run_frame(&mut self, events: Vec<Event>, was_called_since_last_frame: bool) {
        self.frame_time_secs += 1.0 / 60.0;
        let factor = self.appearance().scale().factor();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(self.width, HEIGHT) * factor,
            )),
            focused: self.has_keyboard,
            time: Some(self.frame_time_secs),
            events,
            ..RawInput::default()
        };
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| {
            self.bar
                .show(ui, &self.state, self.clock_time, &mut |number| {
                    self.visited_workspaces.push(number.get());
                });
        });
        self.shapes = mem::take(&mut output.shapes);
        self.repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
        self.requests
            .extend(self.bar.finish_frame(&ctx, was_called_since_last_frame));
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
    }

    fn call_bar(&mut self) {
        let events = if mem::replace(&mut self.has_keyboard, true) {
            Vec::new()
        } else {
            vec![Event::WindowFocused(true)]
        };
        self.frame_with_call(events);
        self.settle();
    }

    fn lose_keyboard(&mut self) {
        self.has_keyboard = false;
        self.frame(vec![Event::WindowFocused(false)]);
        self.settle();
    }

    fn key(&mut self, key: Key) {
        for pressed in [true, false] {
            self.frame(vec![key_event(key, pressed)]);
        }
        self.settle();
    }

    fn move_to(&mut self, position: Pos2) {
        let factor = self.appearance().scale().factor();
        self.frame(vec![Event::PointerMoved(position * factor)]);
        self.settle();
    }

    fn press(&mut self, position: Pos2) {
        self.change_button(position, true);
    }

    fn release(&mut self, position: Pos2) {
        self.change_button(position, false);
    }

    fn change_button(&mut self, position: Pos2, pressed: bool) {
        let factor = self.appearance().scale().factor();
        let event = Event::PointerButton {
            pos: position * factor,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.frame(vec![event]);
        self.settle();
    }

    fn click(&mut self, position: Pos2) {
        self.move_to(position);
        self.press(position);
        self.release(position);
    }

    fn wait_for_tooltip(&mut self) {
        self.frame_time_secs += self.appearance().times().tooltip_delay.as_secs_f64();
        self.settle();
    }

    fn color(&self, role: Role) -> Color32 {
        self.appearance().color(role, Focus::Focused)
    }

    // `Context::read_response` prefers the frame before the last one, so a test after a move of the
    // cells would get the old places.
    fn rect_in_last_frame(&self, id: Id) -> Option<Rect> {
        self.ctx.viewport(|viewport| {
            let widget = viewport.prev_pass.widgets.get(id)?;
            Some(widget.rect)
        })
    }

    #[track_caller]
    fn rect(&self, id: Id) -> Rect {
        self.rect_in_last_frame(id)
            .unwrap_or_else(|| panic!("no element {id:?}"))
    }

    #[track_caller]
    fn cell(&self, workspace: u8) -> Rect {
        self.rect(workspace_id(workspace))
    }

    #[track_caller]
    fn item(&self, item: MenuBarItem) -> Rect {
        self.rect(item_id(item))
    }

    fn texts(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    fn has_text(&self, words: &str) -> bool {
        self.texts().any(|text| text.galley.text() == words)
    }

    #[track_caller]
    fn text_in(&self, area: Rect, words: &str) -> &TextShape {
        self.texts()
            .find(|text| area.contains(text.pos) && text.galley.text() == words)
            .unwrap_or_else(|| panic!("no text {words:?} in {area:?}: {:?}", self.words()))
    }

    fn words(&self) -> Vec<&str> {
        self.texts().map(|text| text.galley.text()).collect()
    }

    #[track_caller]
    fn bar_text(&self, words: &str) -> &TextShape {
        let height = self.appearance().length(Length::SizeRow);
        self.text_in(
            Rect::from_min_size(Pos2::ZERO, vec2(self.width, height)),
            words,
        )
    }

    fn colors_of_shapes_inside(&self, area: Rect) -> Vec<Color32> {
        let mut colors = Vec::new();
        for shape in &self.shapes {
            if area
                .expand(0.1)
                .contains_rect(shape.shape.visual_bounding_rect())
            {
                add_colors(&shape.shape, &mut colors);
            }
        }
        colors
    }

    fn icon_in(&self, square: Rect, role: Role) -> Option<Icon> {
        let color = self.color(role);
        // A frame in the context of the screen would remove the elements of the bar.
        let ctx = Context::default();
        style::apply(&ctx, (*self.appearance()).clone());
        let drawings = Icon::ALL.into_iter().map(|icon| {
            let mut drawing = Vec::new();
            let output = ctx.run_ui(RawInput::default(), |ui| {
                icons::paint(ui.painter(), square, icon, color);
            });
            drawing.extend(output.shapes.iter().map(|shape| shape.shape.clone()));
            output.drop_without_applying_deltas();
            (icon, drawing)
        });
        let is_drawn = |shape: &Shape| self.shapes.iter().any(|drawn| drawn.shape == *shape);
        drawings
            .filter(|(_, drawing)| drawing.iter().all(is_drawn))
            // One icon can contain all parts of a different icon.
            .max_by_key(|(_, drawing)| drawing.len())
            .map(|(icon, _)| icon)
    }

    fn top_fill_of(&self, area: Rect) -> Option<Color32> {
        self.shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(rect) if rect.rect == area && rect.fill != Color32::TRANSPARENT => {
                    Some(rect.fill)
                }
                _ => None,
            })
    }

    fn focus_ring_color(&self, area: Rect) -> Option<Color32> {
        let width = self.appearance().length(Length::LineFocus);
        self.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.rect == area && rect.stroke.width == width => {
                Some(rect.stroke.color)
            }
            _ => None,
        })
    }

    fn widths_and_colors_of_bottom_lines(&self, area: Rect) -> Vec<(f32, Color32)> {
        let lines = self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::LineSegment { points, stroke }
                if points[0].x == area.left()
                    && points[1].x == area.right()
                    && points[0].y + stroke.width / 2.0 == area.bottom() =>
            {
                Some((stroke.width, stroke.color))
            }
            _ => None,
        });
        lines.collect()
    }

    fn cell_with_focus_ring(&self) -> Option<Rect> {
        let focus = self.ctx.memory(|memory| memory.focused())?;
        let rect = self.rect_in_last_frame(focus)?;
        self.focus_ring_color(rect).map(|_| rect)
    }

    #[track_caller]
    fn move_focus_to(&mut self, cell: Rect) {
        const MAX_CELL_COUNT: usize = 20;
        for _ in 0..MAX_CELL_COUNT {
            if self.cell_with_focus_ring() == Some(cell) {
                return;
            }
            self.key(Key::ArrowRight);
        }
        panic!("the arrow keys do not reach {cell:?}");
    }

    #[track_caller]
    fn assert_text_look(&self, shape: &TextShape, style: TextStyle, role: Role) {
        let words = shape.galley.text();
        let format = &shape.galley.job.sections[0].format;
        let expected = text::format(&self.ctx, style, role);
        assert_eq!(format.font_id, expected.font_id, "{words}");
        assert_eq!(format.line_height, expected.line_height, "{words}");
        assert_eq!(shape.override_text_color, Some(self.color(role)), "{words}");
    }
}

fn add_colors(shape: &Shape, colors: &mut Vec<Color32>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| add_colors(shape, colors)),
        Shape::Rect(rect) => colors.extend([rect.fill, rect.stroke.color]),
        Shape::Circle(circle) => colors.extend([circle.fill, circle.stroke.color]),
        Shape::LineSegment { stroke, .. } => colors.push(stroke.color),
        Shape::Path(path) => {
            colors.push(path.fill);
            if let egui::epaint::ColorMode::Solid(color) = path.stroke.color {
                colors.push(color);
            }
        }
        Shape::Mesh(mesh) => colors.extend(mesh.vertices.iter().map(|vertex| vertex.color)),
        _ => {}
    }
}

fn key_event(key: Key, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn workspace_id(workspace: u8) -> Id {
    bar::workspace_id(Zone::Start, number(workspace))
}

fn icon_square(left: f32) -> Rect {
    Rect::from_min_size(pos2(left, ICON_TOP), Vec2::splat(ICON_SIZE))
}

fn menu_with_two_rows_below(item: Rect) -> Rect {
    let list_padding = 4.0;
    let size = vec2(200.0, 2.0 * (list_padding + ROW_HEIGHT));
    Rect::from_min_size(item.left_bottom(), size)
}

fn item_id(item: MenuBarItem) -> Id {
    let zone = match item {
        MenuBarItem::Launcher => Zone::Start,
        _ => Zone::End,
    };
    bar::item_id(zone, item)
}

fn items(items: &[MenuBarItem]) -> MenuBarItems {
    MenuBarItems::new(items.to_vec()).unwrap()
}

fn pixel_width(text: &TextShape) -> f32 {
    text.galley.size().x.ceil()
}

#[test]
fn given_default_settings_when_shown_then_bar_has_its_line_and_fill() {
    let screen = Screen::new(Settings::default(), state());
    let bar = Rect::from_min_size(Pos2::ZERO, vec2(WIDTH, ROW_HEIGHT));

    let border = screen.appearance().length(Length::LineWidth);
    assert_eq!(
        screen.widths_and_colors_of_bottom_lines(bar),
        [(border, screen.color(Role::Border))]
    );
    assert_eq!(
        screen.top_fill_of(bar),
        Some(screen.color(Role::SurfaceRaised))
    );
}

#[test]
fn given_default_settings_when_shown_then_start_zone_has_launcher_and_workspaces() {
    let screen = Screen::new(Settings::default(), state());

    let launcher = screen.item(MenuBarItem::Launcher);
    assert_eq!(
        launcher,
        Rect::from_min_size(Pos2::ZERO, Vec2::splat(ROW_HEIGHT))
    );
    let icon = Rect::from_center_size(launcher.center(), Vec2::splat(ICON_SIZE));
    let icon_colors = screen.colors_of_shapes_inside(icon);
    assert!(icon_colors.contains(&screen.color(Role::Text)));

    let first = screen.cell(1);
    assert_eq!(
        (first.left(), first.height()),
        (launcher.right(), ROW_HEIGHT)
    );
    assert_eq!(screen.cell(2).left(), first.right());
    let last_icon_left = first.right() - CELL_PADDING - ICON_SIZE;
    let first_icon_left = last_icon_left - GAP_AFTER_ICON - ICON_SIZE;
    let number_width = first_icon_left - GAP_AFTER_NUMBER - (first.left() + CELL_PADDING);
    assert!((6.0..=9.0).contains(&number_width), "{number_width}");
    for left in [first_icon_left, last_icon_left] {
        let colors = screen.colors_of_shapes_inside(icon_square(left));
        assert!(colors.contains(&screen.color(Role::OnAccent)), "{left}");
    }
}

#[test]
fn given_default_settings_when_shown_then_end_zone_has_status_items_and_clock() {
    let screen = Screen::new(Settings::default(), state());

    let mut left = screen.item(MenuBarItem::KeyboardLayout).left();
    for (item, content_width) in [
        (
            MenuBarItem::KeyboardLayout,
            pixel_width(screen.bar_text("US")),
        ),
        (MenuBarItem::Network, ICON_SIZE),
        (MenuBarItem::Sound, ICON_SIZE),
        (MenuBarItem::Battery, ICON_SIZE),
        (MenuBarItem::Notifications, ICON_SIZE),
    ] {
        let rect = screen.item(item);
        let width = CELL_PADDING + content_width + CELL_PADDING;
        assert_eq!(rect.left(), left, "{item:?}");
        assert_eq!(rect.size(), vec2(width, ROW_HEIGHT), "{item:?}");
        left = rect.right();
    }
    let date = screen.bar_text("Wed 23 Dec");
    let time = screen.bar_text("14:32");
    assert_eq!(date.pos.x, left + CELL_PADDING);
    assert_eq!(
        time.pos.x,
        date.pos.x + pixel_width(date) + GAP_BETWEEN_TEXTS
    );
    assert_eq!(time.pos.x + pixel_width(time) + CELL_PADDING, WIDTH);
    for text in [date, time, screen.bar_text("US")] {
        screen.assert_text_look(text, TextStyle::Body, Role::Text);
        assert_eq!(text.pos.y, BODY_TEXT_TOP);
    }
}

#[test]
fn given_default_settings_when_shown_then_title_in_the_center_of_the_bar() {
    let screen = Screen::new(Settings::default(), state());

    let title = screen.bar_text("Shopping list");
    let application = screen.bar_text(" — Notes");
    for text in [title, application] {
        screen.assert_text_look(text, TextStyle::Body, Role::Text);
    }
    assert_eq!(application.pos.x, title.pos.x + pixel_width(title));
    let right = application.pos.x + pixel_width(application);
    assert!(((title.pos.x + right) / 2.0 - WIDTH / 2.0).abs() <= 1.0);
}

#[test]
fn given_mouse_and_focus_when_cell_shown_then_look_of_the_design() {
    for base in [Base::Light, Base::Dark] {
        let mut screen = Screen::with(Settings::default(), base, state(), WIDTH);
        let (active, other) = (screen.cell(1), screen.cell(2));
        assert_eq!(screen.top_fill_of(active), Some(screen.color(Role::Accent)));
        assert_eq!(screen.top_fill_of(other), None);
        let line = (2.0, screen.color(Role::OnAccent));
        assert_eq!(screen.widths_and_colors_of_bottom_lines(active), [line]);
        assert_eq!(screen.widths_and_colors_of_bottom_lines(other), []);

        let weights = [(active, "1", Role::OnAccent), (other, "2", Role::Text)];
        for (cell, words, role) in weights {
            let shape = screen.text_in(cell, words);
            let format = &shape.galley.job.sections[0].format;
            let caption = text::format(&screen.ctx, TextStyle::Caption, role);
            let strong = text::format(&screen.ctx, TextStyle::BodyStrong, role);
            assert_eq!(format.font_id.size, caption.font_id.size);
            assert_eq!(format.line_height, caption.line_height);
            let weight = if words == "1" { strong } else { caption };
            assert_eq!(format.font_id.family, weight.font_id.family);
            assert_eq!(shape.override_text_color, Some(screen.color(role)));
            assert_eq!(
                shape.pos,
                pos2(cell.left() + CELL_PADDING, CAPTION_TEXT_TOP)
            );
        }

        for (cell, hover, pressed) in [
            (active, Role::AccentHover, Role::AccentPressed),
            (other, Role::Fill, Role::FillHover),
            (
                screen.item(MenuBarItem::Launcher),
                Role::Fill,
                Role::FillHover,
            ),
            (
                screen.item(MenuBarItem::Notifications),
                Role::Fill,
                Role::FillHover,
            ),
        ] {
            screen.move_to(cell.center());
            assert_eq!(screen.top_fill_of(cell), Some(screen.color(hover)));
            screen.press(cell.center());
            assert_eq!(screen.top_fill_of(cell), Some(screen.color(pressed)));
            screen.release(cell.center());
        }
        screen.move_to(BELOW_THE_BAR);

        screen.call_bar();
        screen.key(Key::ArrowRight);
        assert_eq!(
            screen.focus_ring_color(active),
            Some(screen.color(Role::OnAccent))
        );
        assert_eq!(screen.top_fill_of(active), Some(screen.color(Role::Accent)));
        screen.key(Key::ArrowRight);
        assert_eq!(screen.focus_ring_color(active), None);
        assert_eq!(
            screen.focus_ring_color(other),
            Some(screen.color(Role::AccentBorder))
        );
    }
}

#[test]
fn given_many_windows_when_shown_then_four_icons_and_a_count() {
    let mut state = state();
    let windows = (10..16).map(|id| window(id, "Pictures", "files")).collect();
    state.snapshot.workspaces[1].windows = windows;

    let screen = Screen::new(Settings::default(), state);

    let cell = screen.cell(2);
    let count = screen.text_in(cell, "+2");
    screen.assert_text_look(count, TextStyle::Caption, Role::Text);
    let count_left = cell.right() - CELL_PADDING - pixel_width(count);
    assert_eq!(count.pos, pos2(count_left, CAPTION_TEXT_TOP));
    let first_icon_left = count_left - 4.0 * (ICON_SIZE + GAP_AFTER_ICON);
    let number_width = first_icon_left - GAP_AFTER_NUMBER - (cell.left() + CELL_PADDING);
    assert!((6.0..=9.0).contains(&number_width), "{number_width}");
}

#[test]
fn given_workspace_that_needs_attention_when_shown_then_dot_after_its_number() {
    let normal = Screen::new(Settings::default(), state());
    let mut state = state();
    for workspace in &mut state.snapshot.workspaces {
        workspace.needs_attention = true;
    }

    for base in [Base::Light, Base::Dark] {
        let mut screen = Screen::with(Settings::default(), base, state.clone(), WIDTH);
        for (workspace, window_count, role) in [(1, 2.0, Role::OnAccent), (2, 1.0, Role::InfoText)]
        {
            let cell = screen.cell(workspace);
            let icon_with_gap = ICON_SIZE + GAP_AFTER_ICON;
            assert_eq!(cell.width(), normal.cell(workspace).width() + icon_with_gap);
            let last_icon_left = cell.right() - CELL_PADDING - ICON_SIZE;
            let dot = icon_square(last_icon_left - window_count * icon_with_gap);
            let colors = screen.colors_of_shapes_inside(dot);
            assert!(colors.contains(&screen.color(role)), "{colors:?}");
            screen.move_to(dot.center());
            screen.wait_for_tooltip();
            assert!(screen.has_text("Needs attention"));
        }
    }
}

#[test]
fn given_cursor_on_a_cell_when_it_rests_then_name_of_each_icon_and_shortcut() {
    let mut screen = Screen::new(Settings::default(), state());
    let cell = screen.cell(1);
    let last_icon = icon_square(cell.right() - CELL_PADDING - ICON_SIZE).center();
    let distance_between_icons = vec2(ICON_SIZE + GAP_AFTER_ICON, 0.0);

    screen.move_to(last_icon);
    assert!(!screen.has_text("Files"));
    screen.wait_for_tooltip();
    assert!(screen.has_text("Files"));

    screen.move_to(last_icon - distance_between_icons);
    screen.wait_for_tooltip();
    assert!(screen.has_text("Notes"));

    screen.move_to(cell.left_center() + vec2(10.0, 0.0));
    screen.wait_for_tooltip();
    assert!(screen.has_text("Workspace 1: Notes, Files  Super+1"));
}

#[test]
fn given_press_on_a_cell_when_button_goes_down_then_workspace() {
    let mut screen = Screen::new(Settings::default(), state());
    let cell = screen.cell(2);

    screen.move_to(cell.center());
    screen.press(cell.center());
    assert_eq!(screen.visited_workspaces, [2]);
    screen.release(cell.center());
    assert_eq!(screen.visited_workspaces, [2]);
    assert_eq!(screen.requests, []);
}

#[test]
fn given_launcher_and_notifications_when_pressed_then_role_with_place() {
    let mut state = state();
    state
        .statuses
        .insert(NOTIFICATION_COUNT_KEY.to_owned(), "2".to_owned());
    let mut screen = Screen::new(Settings::default(), state);
    let launcher = screen.item(MenuBarItem::Launcher);
    let item = screen.item(MenuBarItem::Notifications);

    let count = screen.text_in(item, "2");
    screen.assert_text_look(count, TextStyle::Body, Role::Text);
    let count_left = item.left() + CELL_PADDING + ICON_SIZE + GAP_AFTER_ICON;
    assert_eq!(count.pos, pos2(count_left, BODY_TEXT_TOP));

    screen.move_to(launcher.center());
    screen.press(launcher.center());
    let call_launcher = Request::ActivateRole {
        role: LayerRole::Launcher,
        action: None,
        pressed_item: launcher,
    };
    assert_eq!(screen.requests, [call_launcher]);
    screen.release(launcher.center());
    screen.requests.clear();

    screen.move_to(item.center());
    screen.wait_for_tooltip();
    assert!(screen.has_text("Notifications  Super+N"));
    screen.press(item.center());
    let show_list = Request::ActivateRole {
        role: LayerRole::Notification,
        action: Some(NOTIFICATION_LIST_ACTION),
        pressed_item: item,
    };
    assert_eq!(screen.requests, [show_list]);
}

#[test]
fn given_cell_that_calls_a_surface_when_pressed_then_tooltip_only_after_cursor_leaves() {
    for (item, tooltip) in [
        (MenuBarItem::Launcher, "Launcher  Super+Space"),
        (MenuBarItem::Notifications, "Notifications  Super+N"),
    ] {
        let mut screen = Screen::new(Settings::default(), state());
        let cell = screen.item(item);
        for is_tooltip_visible_at_press in [false, true] {
            screen.move_to(cell.center());
            if is_tooltip_visible_at_press {
                screen.wait_for_tooltip();
            }
            assert_eq!(screen.has_text(tooltip), is_tooltip_visible_at_press);
            screen.press(cell.center());
            assert!(!screen.has_text(tooltip), "{tooltip}");
            screen.release(cell.center());
            screen.wait_for_tooltip();
            assert!(!screen.has_text(tooltip), "{tooltip}");
            let other_position_in_cell = cell.center() + vec2(2.0, 0.0);
            screen.move_to(other_position_in_cell);
            screen.wait_for_tooltip();
            assert!(!screen.has_text(tooltip), "{tooltip}");
            screen.move_to(BELOW_THE_BAR);
        }
        screen.move_to(cell.center());
        screen.wait_for_tooltip();
        assert!(screen.has_text(tooltip), "{tooltip}");
    }
}

#[test]
fn given_cursor_on_the_pressed_bell_when_key_gives_it_the_focus_then_tooltip() {
    let tooltip = "Notifications  Super+N";
    let mut screen = Screen::new(Settings::default(), state());
    screen.click(screen.item(MenuBarItem::Notifications).center());
    screen.call_bar();
    screen.move_focus_to(screen.item(MenuBarItem::Battery));
    assert!(!screen.has_text(tooltip));

    screen.key(Key::ArrowRight);
    assert!(screen.has_text(tooltip));

    screen.key(Key::Space);
    screen.wait_for_tooltip();
    assert!(!screen.has_text(tooltip));
}

#[test]
fn given_called_bar_when_keys_pressed_then_focus_moves_and_cell_acts() {
    let mut screen = Screen::new(Settings::default(), state());
    let launcher = screen.item(MenuBarItem::Launcher);
    assert_eq!(screen.cell_with_focus_ring(), None);

    screen.call_bar();
    assert_eq!(screen.cell_with_focus_ring(), Some(launcher));
    assert!(screen.has_text("Launcher  Super+Space"));

    screen.key(Key::ArrowLeft);
    assert_eq!(screen.cell_with_focus_ring(), Some(launcher));
    screen.key(Key::ArrowRight);
    screen.key(Key::ArrowRight);
    assert_eq!(screen.cell_with_focus_ring(), Some(screen.cell(2)));
    assert!(screen.has_text("Workspace 2: Files  Super+2"));
    screen.frame(vec![key_event(Key::Space, true)]);
    assert_eq!(screen.visited_workspaces, [2]);
    screen.frame(vec![key_event(Key::Space, false)]);
    assert_eq!(screen.visited_workspaces, [2]);

    screen.key(Key::Escape);
    assert_eq!(screen.requests, [Request::ReleaseKeyboard]);
}

#[test]
fn given_bar_with_the_keyboard_when_called_again_then_focus_stays() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();
    screen.key(Key::ArrowRight);
    screen.key(Key::ArrowRight);

    screen.call_bar();

    assert_eq!(screen.cell_with_focus_ring(), Some(screen.cell(2)));
}

#[test]
fn given_bar_that_lost_the_keyboard_when_called_again_then_first_cell_has_the_focus() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();
    screen.key(Key::ArrowRight);
    screen.lose_keyboard();
    assert_eq!(screen.cell_with_focus_ring(), None);

    screen.call_bar();

    let launcher = screen.item(MenuBarItem::Launcher);
    assert_eq!(screen.cell_with_focus_ring(), Some(launcher));
}

#[test]
fn given_overlay_that_takes_the_keyboard_when_it_hides_then_same_cell_has_the_focus() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();
    screen.key(Key::ArrowRight);
    let cell = screen.cell_with_focus_ring();
    screen.lose_keyboard();
    assert_eq!(screen.cell_with_focus_ring(), None);

    screen.has_keyboard = true;
    screen.frame(vec![Event::WindowFocused(true)]);
    screen.settle();

    assert_eq!(screen.cell_with_focus_ring(), cell);
}

#[test]
fn given_arrow_keys_when_at_the_end_then_each_item_and_reason_reached() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();
    let mut tooltips = Vec::new();
    for _ in 0..12 {
        screen.key(Key::ArrowRight);
        let texts = screen.texts().filter(|text| text.pos.y > ROW_HEIGHT);
        tooltips.extend(texts.map(|text| text.galley.text().to_owned()));
    }

    assert_eq!(
        tooltips,
        [
            "Workspace 1: Notes, Files  Super+1",
            "Workspace 2: Files  Super+2",
            "Network  This version of muffin cannot use a network.",
            "Sound  This version of muffin cannot play sound.",
            "Battery  This version of muffin cannot read the battery level.",
            "Notifications  Super+N",
        ]
    );
    assert_eq!(
        screen.cell_with_focus_ring(),
        Some(screen.item(MenuBarItem::Notifications))
    );
}

#[test]
fn given_focused_cell_when_its_workspace_ends_then_cell_at_its_place_has_the_focus() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();
    screen.key(Key::ArrowRight);
    screen.key(Key::ArrowRight);

    screen.state.snapshot.workspaces.pop();
    screen.settle();

    assert_eq!(
        screen.cell_with_focus_ring(),
        Some(screen.item(MenuBarItem::KeyboardLayout))
    );
}

#[test]
fn given_bar_with_the_keyboard_when_all_cells_removed_then_keyboard_released() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.call_bar();

    screen.change_settings(|settings| {
        settings.menu_bar_start = items(&[]);
        settings.menu_bar_end = items(&[MenuBarItem::Clock]);
    });

    assert_eq!(screen.requests.first(), Some(&Request::ReleaseKeyboard));
}

#[test]
fn given_disabled_item_when_used_then_disabled_look_and_no_hover() {
    for base in [Base::Light, Base::Dark] {
        let mut screen = Screen::with(Settings::default(), base, state(), WIDTH);
        for (item, tooltip) in [
            (
                MenuBarItem::Network,
                "Network  This version of muffin cannot use a network.",
            ),
            (
                MenuBarItem::Sound,
                "Sound  This version of muffin cannot play sound.",
            ),
            (
                MenuBarItem::Battery,
                "Battery  This version of muffin cannot read the battery level.",
            ),
        ] {
            let item = screen.item(item);
            screen.move_to(item.center());
            screen.wait_for_tooltip();
            assert!(screen.has_text(tooltip), "{:?}", screen.words());
            assert_eq!(screen.top_fill_of(item), None);
            let icon = icon_square(item.left() + CELL_PADDING);
            let colors = screen.colors_of_shapes_inside(icon);
            assert!(colors.contains(&screen.color(Role::TextDisabled)));
            assert!(!colors.contains(&screen.color(Role::Text)));
            let dashed_line =
                Rect::from_min_size(icon.left_bottom() + vec2(0.0, 2.0), vec2(ICON_SIZE, 1.0));
            let line_colors = screen.colors_of_shapes_inside(dashed_line);
            assert!(
                line_colors.contains(&screen.color(Role::BorderStrong)),
                "{line_colors:?}"
            );
        }
    }
}

#[test]
fn given_layout_item_when_layout_selected_then_request_and_check_mark() {
    let mut screen = Screen::new(Settings::default(), state());
    let item = screen.item(MenuBarItem::KeyboardLayout);
    screen.click(item.center());
    let pressed_fill = screen.color(Role::FillHover);
    assert_eq!(screen.top_fill_of(item), Some(pressed_fill));
    let menu = menu_with_two_rows_below(item);
    assert_eq!(
        screen.top_fill_of(menu),
        Some(screen.color(Role::SurfaceRaised))
    );
    screen.text_in(menu, "US");
    screen.text_in(menu, "Dvorak");
    let us_row_top = menu.top() + 4.0;
    let dvorak_row_top = us_row_top + ROW_HEIGHT;
    let has_check_mark = |row_top: f32| {
        let check_mark_area =
            Rect::from_min_size(pos2(menu.left() + 1.0, row_top), vec2(35.0, ROW_HEIGHT));
        !screen.colors_of_shapes_inside(check_mark_area).is_empty()
    };
    assert!(has_check_mark(us_row_top));
    assert!(!has_check_mark(dvorak_row_top));

    screen.click(pos2(menu.center().x, dvorak_row_top + ROW_HEIGHT / 2.0));
    assert_eq!(
        screen.requests,
        [Request::SetKeyboardLayout(KeyboardLayout::Dvorak)]
    );
    assert_eq!(screen.top_fill_of(menu), None);

    screen.change_settings(|settings| settings.keyboard_layout = KeyboardLayout::Dvorak);
    screen.bar_text("Dvorak");
}

#[test]
fn given_open_menu_when_escape_pressed_then_item_and_then_window_get_the_focus() {
    for menu_item in [MenuBarItem::KeyboardLayout, MenuBarItem::Sound] {
        let mut screen = Screen::new(Settings::default(), state());
        let item = screen.item(menu_item);
        screen.call_bar();
        screen.move_focus_to(item);
        screen.key(Key::Space);
        assert_eq!(screen.cell_with_focus_ring(), None, "{menu_item:?}");
        screen.key(Key::Escape);
        assert_eq!(screen.requests, [], "{menu_item:?}");
        assert_eq!(screen.cell_with_focus_ring(), Some(item), "{menu_item:?}");
        screen.key(Key::Escape);
        assert_eq!(screen.requests, [Request::ReleaseKeyboard], "{menu_item:?}");
    }
}

#[test]
fn given_layout_item_with_focus_when_only_keys_used_then_layout_selected() {
    let mut screen = Screen::new(Settings::default(), state());
    let item = screen.item(MenuBarItem::KeyboardLayout);
    screen.call_bar();
    screen.move_focus_to(item);
    screen.key(Key::Space);
    screen.key(Key::ArrowDown);
    screen.key(Key::Enter);
    assert_eq!(
        screen.requests,
        [Request::SetKeyboardLayout(KeyboardLayout::Dvorak)]
    );
    assert_eq!(screen.cell_with_focus_ring(), Some(item));
}

#[test]
fn given_sound_item_when_pressed_then_disabled_slider_directly_below_it() {
    let mut screen = Screen::new(Settings::default(), state());
    let item = screen.item(MenuBarItem::Sound);
    screen.click(item.center());

    let menu = menu_with_two_rows_below(item);
    assert_eq!(
        screen.top_fill_of(menu),
        Some(screen.color(Role::SurfaceRaised))
    );
    let label = screen.text_in(menu, "Volume");
    assert_eq!(label.pos, menu.min + vec2(12.0, 8.0));
    let value = screen.text_in(menu, "0 %");
    let format = &value.galley.job.sections[0].format;
    assert_eq!(format.color, screen.color(Role::TextDisabled));
    assert_eq!(value.pos.y, label.pos.y + ROW_HEIGHT);
    let slider = Rect::from_min_max(menu.min + vec2(12.0, 32.0), value.pos + vec2(-8.0, 24.0));
    assert!(
        screen
            .colors_of_shapes_inside(slider)
            .contains(&screen.color(Role::BorderStrong))
    );

    screen.click(BELOW_THE_BAR);
    assert_eq!(screen.top_fill_of(menu), None);
}

#[test]
fn given_open_sound_menu_when_item_removed_and_added_again_then_menu_stays_closed() {
    let mut screen = Screen::new(Settings::default(), state());
    let item = screen.item(MenuBarItem::Sound);
    let menu = menu_with_two_rows_below(item);
    screen.click(item.center());
    assert!(screen.top_fill_of(menu).is_some());

    let old_items = screen.appearance().settings.menu_bar_end.clone();
    screen.change_settings(|settings| settings.menu_bar_end = items(&[MenuBarItem::Clock]));
    screen.change_settings(|settings| settings.menu_bar_end = old_items);
    assert_eq!(screen.top_fill_of(menu), None);
}

#[test]
fn given_network_or_battery_item_when_pressed_then_nothing_opens() {
    for device_item in [MenuBarItem::Network, MenuBarItem::Battery] {
        let mut screen = Screen::new(Settings::default(), state());
        let item = screen.item(device_item);
        let before: Vec<String> = screen.words().into_iter().map(ToOwned::to_owned).collect();

        screen.click(item.center());
        assert_eq!(screen.words(), before, "{device_item:?}");
        assert_eq!(screen.top_fill_of(item), None, "{device_item:?}");

        screen.call_bar();
        screen.move_focus_to(item);
        screen.key(Key::Space);
        assert_eq!(screen.words(), before, "{device_item:?}");
        assert_eq!(screen.cell_with_focus_ring(), Some(item), "{device_item:?}");
        assert_eq!(screen.requests, [], "{device_item:?}");
    }
}

#[test]
fn given_settings_of_the_zones_when_changed_then_items_and_order_change() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.change_settings(|settings| {
        settings.menu_bar_start = items(&[MenuBarItem::Clock, MenuBarItem::WindowTitle]);
        settings.menu_bar_center = items(&[]);
        settings.menu_bar_end = items(&[
            MenuBarItem::Workspaces,
            MenuBarItem::Launcher,
            MenuBarItem::Clock,
        ]);
    });

    let launcher = screen.rect(bar::item_id(Zone::End, MenuBarItem::Launcher));
    let cell = |workspace| screen.rect(bar::workspace_id(Zone::End, number(workspace)));
    assert_eq!(cell(1).right(), cell(2).left());
    assert_eq!(cell(2).right(), launcher.left());
    assert_eq!(launcher.size(), Vec2::splat(ROW_HEIGHT));
    assert!(!screen.has_text("US"));
    let clocks = screen
        .texts()
        .filter(|text| text.galley.text() == "14:32")
        .map(|text| text.pos.x);
    let [start_clock, end_clock] = clocks.collect::<Vec<_>>()[..] else {
        panic!("{:?}", screen.words());
    };
    assert!(start_clock < screen.bar_text("Shopping list").pos.x);
    assert!(end_clock > launcher.right());
}

#[test]
fn given_window_that_fills_the_workspace_when_shown_then_position_after_the_title() {
    let mut state = state();
    state
        .snapshot
        .focused_window
        .as_mut()
        .unwrap()
        .fills_workspace = true;
    let screen = Screen::new(Settings::default(), state);

    let application = screen.bar_text(" — Notes");
    let position = screen.bar_text("1 of 2");
    screen.assert_text_look(position, TextStyle::Body, Role::Text);
    let right = application.pos.x + pixel_width(application);
    assert_eq!(position.pos.x, right + GAP_BETWEEN_TEXTS);
}

#[test]
fn given_long_title_when_shown_then_its_end_is_cut_and_the_rest_stays() {
    let mut state = state();
    let title = "A very long title of a document ".repeat(20);
    let window = &mut state.snapshot.workspaces[0].windows[0];
    window.title.clone_from(&title);
    state
        .snapshot
        .focused_window
        .as_mut()
        .unwrap()
        .fills_workspace = true;

    let screen = Screen::new(Settings::default(), state);

    let galley = &screen.bar_text(title.trim()).galley;
    assert!(galley.elided);
    let last = galley.rows.last().unwrap().glyphs.last().unwrap();
    assert_eq!(last.chr, '…');
    screen.bar_text(" — Notes");
    let position = screen.bar_text("1 of 2");
    let max_right = screen.item(MenuBarItem::KeyboardLayout).left() - CELL_PADDING;
    let right = position.pos.x + position.galley.size().x;
    // The cut is between two letters, so a part of the space for one letter stays free.
    assert!(
        (max_right - 16.0..=max_right + 0.1).contains(&right),
        "{right} {max_right}"
    );
    let start = screen.bar_text(title.trim()).pos.x;
    assert_eq!(start, screen.cell(2).right() + CELL_PADDING);
}

#[test]
fn given_window_without_name_or_title_when_shown_then_known_words_only() {
    let title_of = |title: &str, app_id: &str| {
        let mut state = state();
        state.snapshot.workspaces[0].windows[0] = window(1, title, app_id);
        let screen = Screen::new(Settings::default(), state);
        let left = screen.cell(2).right();
        let right = screen.item(MenuBarItem::KeyboardLayout).left();
        let texts = screen.texts();
        let title = texts.filter(|text| (left..right).contains(&text.pos.x));
        title
            .map(|text| text.galley.text().to_owned())
            .collect::<String>()
    };
    assert_eq!(title_of("Build", "unknown"), "Build — unknown");
    assert_eq!(title_of("", "notes"), "Notes");
    assert_eq!(title_of("Notes", "notes"), "Notes");
    assert_eq!(title_of("Build", ""), "Build");
    assert_eq!(
        title_of("Build", "../bar-applications/notes"),
        "Build — ../bar-applications/notes"
    );
    assert_eq!(title_of("", ""), "");

    let mut state = state();
    state.snapshot.focused_window = None;
    let screen = Screen::new(Settings::default(), state);
    assert!(!screen.has_text("Shopping list"));
}

#[test]
fn given_narrow_bar_when_shown_then_fewer_icons_and_all_cells() {
    let mut state = state();
    state.snapshot.workspaces = (1..=10)
        .map(|workspace_number| {
            let windows = (0..5).map(|index| window(index, "Pictures", "files"));
            workspace(workspace_number, windows.collect())
        })
        .collect();
    let width_at_200_percent = WIDTH / 2.0;
    let narrow = Screen::with(
        Settings::default(),
        Base::Light,
        state.clone(),
        width_at_200_percent,
    );
    for number in 1..10 {
        assert_eq!(narrow.cell(number).right(), narrow.cell(number + 1).left());
    }
    assert!(narrow.cell(10).right() <= narrow.item(MenuBarItem::KeyboardLayout).left());

    let wide = Screen::with(Settings::default(), Base::Light, state, WIDTH);
    let end = wide.item(MenuBarItem::KeyboardLayout).left();
    assert!(wide.cell(10).right() <= end);
    assert!(wide.has_text("+3"), "{:?}", wide.words());
}

#[test]
fn given_scale_when_shown_then_each_size_is_a_full_number_of_display_pixels() {
    for scale in [
        Scale::Percent125,
        Scale::Percent150,
        Scale::Percent175,
        Scale::Percent200,
    ] {
        let settings = Settings {
            scale,
            ..Settings::default()
        };
        let screen = Screen::new(settings, state());
        let factor = scale.factor();
        let is_full = |length: f32| ((length * factor).round() - length * factor).abs() < 0.01;
        for rect in [
            screen.item(MenuBarItem::Launcher),
            screen.cell(1),
            screen.cell(2),
            screen.item(MenuBarItem::KeyboardLayout),
            screen.item(MenuBarItem::Notifications),
        ] {
            let edges = [rect.left(), rect.right(), rect.top(), rect.bottom()];
            assert!(edges.into_iter().all(is_full), "{scale:?} {rect:?}");
            assert_eq!(
                (rect.height() * factor).round(),
                (ROW_HEIGHT * factor).round()
            );
        }
        let line = screen.widths_and_colors_of_bottom_lines(screen.cell(1));
        assert_eq!(line.len(), 1, "{scale:?}");
        assert_eq!((line[0].0 * factor).round(), (2.0 * factor).round());
        for words in ["US", "Shopping list"] {
            let position = screen.bar_text(words).pos;
            assert!(
                is_full(position.x) && is_full(position.y),
                "{words} {position:?}"
            );
        }
    }
}

#[test]
fn given_formats_when_changed_then_clock_changes() {
    let mut screen = Screen::new(Settings::default(), state());

    screen.change_settings(|settings| {
        settings.time_format = TimeFormat::Hours12;
        settings.date_format = DateFormat::YearMonthDay;
    });

    assert!(screen.has_text("2:32 PM"), "{:?}", screen.words());
    assert!(screen.has_text("2026-12-23"), "{:?}", screen.words());
}

#[test]
fn given_time_when_next_minute_calculated_then_rest_of_this_minute() {
    let rest = |millis| time_to_next_minute(UNIX_EPOCH + Duration::from_millis(millis));

    assert_eq!(rest(0), Duration::from_mins(1));
    assert_eq!(rest(60_000 + 59_750), Duration::from_millis(250));
}

#[test]
fn given_other_settings_in_the_file_when_layout_stored_then_they_stay() {
    let file = empty_directory("layout").join("settings.yaml");
    fs::write(&file, "format.time: 12-hours\n").unwrap();

    store_keyboard_layout(&file, KeyboardLayout::Dvorak, &Settings::default()).unwrap();

    let expected = Settings {
        time_format: TimeFormat::Hours12,
        keyboard_layout: KeyboardLayout::Dvorak,
        ..Settings::default()
    };
    assert_eq!(Settings::load(&file).unwrap().settings, expected);
}

#[test]
fn given_file_that_is_not_valid_when_layout_stored_then_fallback_settings() {
    let file = empty_directory("invalid-layout").join("settings.yaml");
    let fallback = Settings {
        time_format: TimeFormat::Hours12,
        ..Settings::default()
    };
    fs::write(&file, "format.time: [\n").unwrap();

    store_keyboard_layout(&file, KeyboardLayout::Dvorak, &fallback).unwrap();

    let expected = Settings {
        keyboard_layout: KeyboardLayout::Dvorak,
        ..fallback
    };
    assert_eq!(Settings::load(&file).unwrap().settings, expected);
}

#[test]
fn given_long_title_before_other_items_when_shown_then_they_start_at_a_full_pixel() {
    for scale in [Scale::Percent100, Scale::Percent125, Scale::Percent175] {
        let mut state = state();
        state.snapshot.workspaces[0].windows[0].title =
            "A very long title of a document ".repeat(20);
        let settings = Settings {
            scale,
            menu_bar_start: items(&[MenuBarItem::WindowTitle, MenuBarItem::Launcher]),
            menu_bar_center: items(&[MenuBarItem::WindowTitle]),
            ..Settings::default()
        };

        let screen = Screen::new(settings, state);

        let left = screen.item(MenuBarItem::Launcher).left() * scale.factor();
        assert!(left > 100.0, "{left}");
        assert!((left - left.round()).abs() < 0.01, "{scale:?} {left}");
    }
}

#[test]
fn given_title_with_a_line_break_when_shown_then_one_line() {
    let mut state = state();
    state.snapshot.workspaces[0].windows[0].title = "First\nsecond".to_owned();

    let screen = Screen::new(Settings::default(), state);

    assert_eq!(screen.bar_text("First\nsecond").galley.rows.len(), 1);
}

#[test]
fn given_narrow_and_wide_digits_when_clock_shown_then_same_width() {
    let screen = Screen::new(Settings::default(), state());
    let width = |hour: u64, minute: u64| {
        let now = UNIX_EPOCH + Duration::from_mins(hour * 60 + minute);
        Clock::new(&screen.ctx, now).width()
    };

    assert_eq!(width(11, 11), width(20, 48));
}

#[test]
fn given_bar_without_an_event_when_shown_then_next_frame_before_the_clock_changes() {
    let mut screen = Screen::new(Settings::default(), state());
    screen.clock_time += Duration::from_millis(59_750);

    screen.frame(Vec::new());

    assert!(screen.has_text("14:32"));
    let delay = screen.repaint_delay;
    assert!(delay <= Duration::from_millis(250), "{delay:?}");
}

#[test]
fn given_items_and_windows_when_shown_then_icon_of_each_one() {
    let mut state = state();
    let second = &mut state.snapshot.workspaces[1];
    second.needs_attention = true;
    let window_without_known_icon = window(4, "Build", "unknown");
    second.windows.push(window_without_known_icon);
    let screen = Screen::new(Settings::default(), state);
    let icon_at = |left: f32, role| screen.icon_in(icon_square(left), role);

    let launcher = screen.item(MenuBarItem::Launcher);
    assert_eq!(
        icon_at(launcher.left() + 6.0, Role::Text),
        Some(Icon::Search)
    );
    for (item, role, icon) in [
        (MenuBarItem::Network, Role::TextDisabled, Icon::Network),
        (MenuBarItem::Sound, Role::TextDisabled, Icon::Volume),
        (MenuBarItem::Battery, Role::TextDisabled, Icon::Battery),
        (MenuBarItem::Notifications, Role::Text, Icon::Bell),
    ] {
        let left = screen.item(item).left() + CELL_PADDING;
        assert_eq!(icon_at(left, role), Some(icon), "{item:?}");
    }
    let icon_left_from_end = |workspace, index_from_end: f32| {
        let last_icon_left = screen.cell(workspace).right() - CELL_PADDING - ICON_SIZE;
        last_icon_left - index_from_end * (ICON_SIZE + GAP_AFTER_ICON)
    };
    for (workspace, index_from_end, role, icon) in [
        (1, 1.0, Role::OnAccent, Icon::Note),
        (1, 0.0, Role::OnAccent, Icon::Folder),
        (2, 2.0, Role::InfoText, Icon::Dot),
        (2, 1.0, Role::Text, Icon::Folder),
        (2, 0.0, Role::Text, Icon::Window),
    ] {
        let left = icon_left_from_end(workspace, index_from_end);
        assert_eq!(icon_at(left, role), Some(icon), "{icon:?}");
    }
}
