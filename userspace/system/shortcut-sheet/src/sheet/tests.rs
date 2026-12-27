use std::mem;
use std::time::Duration;

use egui::epaint::{ClippedShape, RectShape, TextShape};
use egui::{Color32, Shape, Vec2, ViewportId};
use muffin_settings::{Action, Direction, Scale, Settings, Shortcut, WorkspaceNumber};
use muffin_theme::{Base, Focus, Theme};
use muffin_ui::runtime;
use muffin_ui::writing::violations;

use super::*;
use crate::rows::{Group, GroupKind, Query, Row, action_groups, command_group};

const BAR_HEIGHT: f32 = 28.0;
const TWO_COLUMNS_SIZE: Vec2 = vec2(1280.0, 800.0 - BAR_HEIGHT);
const ONE_COLUMN_THAT_SCROLLS_SIZE: Vec2 = vec2(640.0, 480.0);

fn key_event(key: Key, modifiers: Modifiers, pressed: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers,
    }
}

fn settings_with(changes: &[(Action, &str)]) -> Settings {
    let mut settings = Settings::default();
    for (action, shortcut) in changes {
        let shortcut: Shortcut = shortcut.parse().unwrap();
        settings.shortcuts.set(*action, shortcut).unwrap();
    }
    settings
}

fn command(id: &str, label: &str, shortcut: Option<&str>) -> WindowCommand {
    WindowCommand {
        id: id.to_owned(),
        label: label.to_owned(),
        other_names: Vec::new(),
        shortcut: shortcut.map(str::to_owned),
        disabled_reason: None,
    }
}

fn commands_with_some_of_app_frame() -> Vec<WindowCommand> {
    let mut quit = command("quit", "Quit", Some("Ctrl+Q"));
    quit.other_names = vec!["Exit".to_owned()];
    vec![
        command("keyboard-shortcuts", "Keyboard shortcuts", Some("Super+/")),
        command("about", "About Notes", None),
        quit,
        command("new", "New", Some("Ctrl+N")),
        command("print", "Print…", Some("Ctrl+Shift+P")),
    ]
}

#[derive(Debug, PartialEq)]
struct OutlineAndCaretColors {
    border: Option<Color32>,
    focus_ring: Option<Color32>,
    caret: Option<Color32>,
}

impl OutlineAndCaretColors {
    const fn all(color: Color32) -> Self {
        Self {
            border: Some(color),
            focus_ring: Some(color),
            caret: Some(color),
        }
    }
}

struct Window {
    ctx: Context,
    sheet: Sheet,
    has_keyboard: bool,
    commands: Vec<WindowCommand>,
    size: Vec2,
    shapes: Vec<ClippedShape>,
    repaint_delay: Duration,
    time_secs: f64,
}

struct Program {
    window: Window,
    surface: Surface,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Surface {
    Hidden,
    VisibleAfterNextFrame,
    Visible,
}

impl Program {
    fn with_hidden_sheet() -> Self {
        let theme = Theme::built_in(Base::Light);
        Self {
            window: Window::hidden_and_ready(
                ONE_COLUMN_THAT_SCROLLS_SIZE,
                Settings::default(),
                theme,
            ),
            surface: Surface::Hidden,
        }
    }

    fn with_visible_sheet() -> Self {
        let mut program = Self::with_hidden_sheet();
        program.frame_with_call(Vec::new());
        program.wait_until_visible_with_keyboard();
        program
    }

    fn frame(&mut self, events: Vec<Event>) -> Option<SurfaceChange> {
        self.run_frame(events, false)
    }

    fn frame_with_call(&mut self, events: Vec<Event>) -> Option<SurfaceChange> {
        self.run_frame(events, true)
    }

    fn run_frame(
        &mut self,
        events: Vec<Event>,
        was_called_since_last_frame: bool,
    ) -> Option<SurfaceChange> {
        if self.surface == Surface::VisibleAfterNextFrame {
            self.surface = Surface::Visible;
        }
        self.window.frame(events);
        let surface = SurfaceState {
            is_visible: self.surface == Surface::Visible,
            was_called_since_last_frame,
        };
        let change = self.window.sheet.finish_frame(&self.window.ctx, surface);
        match change {
            Some(SurfaceChange::Show) => self.surface = Surface::VisibleAfterNextFrame,
            Some(SurfaceChange::Hide) => self.surface = Surface::Hidden,
            None => {}
        }
        change
    }

    fn wait_until_visible_with_keyboard(&mut self) {
        for _ in 0..4 {
            self.frame(Vec::new());
        }
        assert_eq!(self.surface, Surface::Visible);
        self.window.has_keyboard = true;
        self.frame(vec![Event::WindowFocused(true)]);
    }

    #[track_caller]
    fn assert_next_use_is_new(&mut self) {
        self.window.has_keyboard = false;
        self.frame(vec![Event::WindowFocused(false)]);
        self.frame_with_call(Vec::new());
        self.wait_until_visible_with_keyboard();
        assert_eq!(self.window.sheet.query, "");
        assert!(self.window.has_text(SEARCH));
        assert!(!self.window.is_scrolled());
    }
}

impl Window {
    fn new(size: Vec2, settings: Settings) -> Self {
        Self::with_theme(size, settings, Theme::built_in(Base::Light))
    }

    fn at_each_scale() -> impl Iterator<Item = Self> {
        let scales = [
            Scale::Percent100,
            Scale::Percent125,
            Scale::Percent150,
            Scale::Percent200,
        ];
        scales.into_iter().map(|scale| {
            let settings = Settings {
                scale,
                ..Settings::default()
            };
            Self::new(TWO_COLUMNS_SIZE * scale.factor(), settings)
        })
    }

    fn with_theme(size: Vec2, settings: Settings, theme: Theme) -> Self {
        let mut window = Self::hidden_and_ready(size, settings, theme);
        window.draw_first_visible_frame();
        window.get_keyboard();
        window
    }

    fn hidden_and_ready(size: Vec2, settings: Settings, theme: Theme) -> Self {
        let ctx = Context::default();
        let sheet = Sheet::new(&ctx, Appearance { settings, theme });
        runtime::prepare_input(&ctx);
        let mut window = Self {
            ctx,
            sheet,
            has_keyboard: false,
            commands: commands_with_some_of_app_frame(),
            size,
            shapes: Vec::new(),
            repaint_delay: Duration::ZERO,
            time_secs: 1.0,
        };
        window.run_frames_until_ready();
        window
    }

    fn run_frames_until_ready(&mut self) -> usize {
        const MAX_FRAME_COUNT: usize = 9;
        for frame_count in 1..=MAX_FRAME_COUNT {
            self.frame(Vec::new());
            if self.sheet.visibility.preparation() == Preparation::Ready {
                return frame_count;
            }
        }
        panic!("the sheet does not become ready");
    }

    fn draw_first_visible_frame(&mut self) {
        Keyboard::set_expected(&self.ctx, true);
        self.frame(Vec::new());
    }

    fn get_keyboard(&mut self) {
        self.has_keyboard = true;
        self.frame(vec![Event::WindowFocused(true)]);
    }

    fn lose_keyboard(&mut self) {
        self.has_keyboard = false;
        self.frame(vec![Event::WindowFocused(false)]);
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / 60.0;
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            focused: self.has_keyboard,
            time: Some(self.time_secs),
            events,
            ..RawInput::default()
        };
        let mut output = self
            .ctx
            .run_ui(input, |ui| self.sheet.show(ui, &self.commands));
        self.shapes = mem::take(&mut output.shapes);
        self.repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
    }

    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![key_event(key, modifiers, pressed)]);
        }
        self.frame(Vec::new());
    }

    fn key_closes_sheet(&mut self, key: Key, modifiers: Modifiers) -> bool {
        self.key(key, modifiers);
        mem::take(&mut self.sheet.is_escape_pressed)
    }

    fn type_text(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
        self.frame(Vec::new());
    }

    fn texts(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    fn find(&self, text: &str) -> Option<&TextShape> {
        self.texts().find(|shape| shape.galley.text() == text)
    }

    fn has_text(&self, text: &str) -> bool {
        self.find(text).is_some()
    }

    #[track_caller]
    fn pixels_of_text(&self, text: &str) -> Rect {
        let shape = self
            .find(text)
            .unwrap_or_else(|| panic!("no text {text:?}"));
        Rect::from_min_size(shape.pos, shape.galley.size()) * self.factor()
    }

    fn rects(&self) -> impl Iterator<Item = &RectShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) => Some(rect),
            _ => None,
        })
    }

    fn pixels_of_rects(&self) -> impl Iterator<Item = Rect> {
        let factor = self.factor();
        self.rects().map(move |shape| shape.rect * factor)
    }

    fn factor(&self) -> f32 {
        style::appearance(&self.ctx).scale().factor()
    }

    fn full_pixels(&self, points: f32) -> f32 {
        (points * self.factor()).round()
    }

    #[track_caller]
    fn assert_full_pixels(&self, pixels: f32, points: f32) {
        let expected = self.full_pixels(points);
        assert!(
            is_near(pixels, expected),
            "{pixels} and not {expected} at the scale {}",
            self.factor()
        );
    }

    fn color(&self, role: Role) -> Color32 {
        style::appearance(&self.ctx).color(role, Focus::Focused)
    }

    #[track_caller]
    fn assert_text_look(&self, words: &str, style: TextStyle, role: Role) {
        let shape = self
            .find(words)
            .unwrap_or_else(|| panic!("no text {words:?}"));
        let expected = text::format(&self.ctx, style, role);
        let format = &shape.galley.job.sections[0].format;
        assert_eq!(format.font_id, expected.font_id, "{words}");
        assert_eq!(format.line_height, expected.line_height, "{words}");
        let color = shape.override_text_color.unwrap_or(format.color);
        let color = if color == Color32::PLACEHOLDER {
            shape.fallback_color
        } else {
            color
        };
        assert_eq!(color, self.color(role), "{words}");
    }

    fn outline_and_caret_colors(&self) -> OutlineAndCaretColors {
        const OUTLINE_WIDTH: f32 = 2.0;
        const CARET_SIZE: Vec2 = vec2(2.0, 18.0);
        let mut outlines = self
            .rects()
            .filter(|shape| shape.stroke.width == OUTLINE_WIDTH);
        let caret = self.rects().find(|shape| shape.rect.size() == CARET_SIZE);
        OutlineAndCaretColors {
            border: outlines.next().map(|border| border.stroke.color),
            focus_ring: outlines.next().map(|ring| ring.stroke.color),
            caret: caret.map(|caret| caret.fill),
        }
    }

    fn is_scrolled(&self) -> bool {
        let first_group_title = GroupKind::Windows.title();
        !self.has_text(first_group_title)
    }
}

fn labels(group: &Group) -> Vec<&str> {
    group.rows.iter().map(|row| row.label.as_ref()).collect()
}

fn texts_of_keys(row: &Row) -> String {
    row.keys.join(" + ")
}

fn labels_and_keys<'a>(group: &'a Group) -> Vec<(&'a str, String)> {
    let label_and_keys = |row: &'a Row| (row.label.as_ref(), texts_of_keys(row));
    group.rows.iter().map(label_and_keys).collect()
}

fn found_probe_ids(settings: &Settings, query: &str) -> Vec<String> {
    let query = Query::new(query);
    let shortcuts = &settings.shortcuts;
    action_groups(shortcuts)
        .into_iter()
        .map(|group| group.with_rows_that_match(&query))
        .chain([command_group(
            &commands_with_some_of_app_frame(),
            shortcuts,
            &query,
        )])
        .flat_map(|group| group.rows)
        .map(|row| row.probe_id)
        .collect()
}

fn arrow_actions(action: fn(Direction) -> Action, modifiers: &str) -> Vec<(Action, String)> {
    [
        (Direction::Left, "Left"),
        (Direction::Right, "Right"),
        (Direction::Up, "Up"),
        (Direction::Down, "Down"),
    ]
    .map(|(direction, key)| (action(direction), format!("{modifiers}+{key}")))
    .to_vec()
}

#[test]
fn given_default_settings_when_grouped_then_rows_of_the_design() {
    let groups = action_groups(&Settings::default().shortcuts);

    let expected: [(GroupKind, &[(&str, &str)]); 4] = [
        (
            GroupKind::Windows,
            &[
                ("Move the focus", "Super + Arrow"),
                ("Move the window", "Super + Shift + Arrow"),
                ("Close the window", "Super + Q"),
                ("Fill the workspace", "Super + F"),
                ("Change the size of the window", "Super + R"),
            ],
        ),
        (
            GroupKind::Workspaces,
            &[
                ("Go to a workspace", "Super + 1 … 9, 0"),
                ("Move the window to a workspace", "Super + Shift + 1 … 9, 0"),
                ("Go to the previous workspace", "Super + Tab"),
            ],
        ),
        (
            GroupKind::System,
            &[
                ("Open the launcher", "Super + Space"),
                ("Show the shortcut sheet", "Super + /"),
                ("Go to the menu bar", "Super + B"),
                ("Go to the newest notification", "Super + N"),
            ],
        ),
        (
            GroupKind::EachApplication,
            &[
                ("Search the commands", "Ctrl + /"),
                ("Open the settings of the application", "Ctrl + ,"),
                ("Quit the application", "Ctrl + Q"),
                ("Go to the menu row", "Alt"),
                ("Go to the next control", "Tab"),
                ("Go to the previous control", "Shift + Tab"),
                ("Activate the control with the focus", "Space"),
                ("Activate the primary button", "Enter"),
                ("Cancel", "Esc"),
            ],
        ),
    ];
    for (group, (kind, rows)) in groups.iter().zip(expected) {
        let rows: Vec<_> = rows
            .iter()
            .map(|&(label, keys)| (label, keys.to_owned()))
            .collect();
        assert_eq!(group.kind, kind);
        assert_eq!(labels_and_keys(group), rows);
    }
}

#[test]
fn given_changed_shortcut_when_grouped_then_new_keys() {
    let settings = settings_with(&[
        (Action::CloseWindow, "Super+Ctrl+W"),
        (Action::QuitApplication, "Ctrl+PageDown"),
    ]);

    let [windows, _, _, application] = action_groups(&settings.shortcuts);

    let keys_of = |group: &Group, id: &str| {
        let row = group.rows.iter().find(|row| row.probe_id == id);
        row.map(texts_of_keys)
    };
    assert_eq!(
        keys_of(&windows, "close-window").as_deref(),
        Some("Super + Ctrl + W")
    );
    assert_eq!(
        keys_of(&application, "quit-application").as_deref(),
        Some("Ctrl + Page Down")
    );
}

#[test]
fn given_one_changed_arrow_key_when_grouped_then_one_row_for_each_direction() {
    let settings = settings_with(&[(Action::FocusWindow(Direction::Left), "Super+H")]);

    let [windows, ..] = action_groups(&settings.shortcuts);

    assert_eq!(
        labels_and_keys(&windows)[..5],
        [
            ("Move the focus to the left", "Super + H".to_owned()),
            ("Move the focus to the right", "Super + Right".to_owned()),
            ("Move the focus up", "Super + Up".to_owned()),
            ("Move the focus down", "Super + Down".to_owned()),
            ("Move the window", "Super + Shift + Arrow".to_owned()),
        ]
    );
}

#[test]
fn given_one_changed_digit_when_grouped_then_one_row_for_each_workspace() {
    let third = WorkspaceNumber::new(3).unwrap();
    let settings = settings_with(&[(Action::GoToWorkspace(third), "Super+G")]);

    let [_, workspaces, ..] = action_groups(&settings.shortcuts);

    let rows = labels_and_keys(&workspaces);
    assert_eq!(rows.len(), 12);
    assert_eq!(rows[1], ("Go to workspace 2", "Super + 2".to_owned()));
    assert_eq!(rows[2], ("Go to workspace 3", "Super + G".to_owned()));
    assert_eq!(rows[9], ("Go to workspace 10", "Super + 0".to_owned()));
    assert_eq!(rows[10].0, "Move the window to a workspace");
}

#[test]
fn given_new_modifier_for_each_arrow_key_when_grouped_then_one_row() {
    let changes = arrow_actions(Action::MoveWindow, "Super+Alt");
    let changes: Vec<_> = changes
        .iter()
        .map(|(action, shortcut)| (*action, shortcut.as_str()))
        .collect();
    let settings = settings_with(&changes);

    let [windows, ..] = action_groups(&settings.shortcuts);

    assert_eq!(
        labels_and_keys(&windows)[1],
        ("Move the window", "Super + Alt + Arrow".to_owned())
    );
}

#[track_caller]
fn assert_searches_find(expected: &[(&str, &[&str])]) {
    for (query, probe_ids) in expected {
        let found = found_probe_ids(&Settings::default(), query);
        assert_eq!(found, *probe_ids, "{query:?}");
    }
}

#[test]
fn given_query_when_searched_then_rows_with_each_word() {
    assert_searches_find(&[
        ("close", &["close-window"]),
        ("CLOSE", &["close-window"]),
        ("  window close ", &["close-window"]),
        ("close menu", &[]),
        ("menu row", &["menu-row"]),
    ]);
}

#[test]
fn given_name_of_one_direction_or_workspace_when_searched_then_shared_row() {
    assert_searches_find(&[
        ("focus to the left", &["focus-window"]),
        ("go to workspace 7", &["go-to-workspace"]),
    ]);
}

#[test]
fn given_keys_when_searched_then_rows_with_these_keys() {
    assert_searches_find(&[
        ("super+shift+down", &["move-window"]),
        ("alt", &["menu-row"]),
        ("super+b", &["focus-menu-bar"]),
        ("super+arrow", &["focus-window"]),
        ("ctrl+,", &["open-application-settings"]),
    ]);
}

#[test]
fn given_query_when_searched_then_commands_of_the_focused_application() {
    assert_searches_find(&[("print", &["command-print"]), ("ctrl+n", &["command-new"])]);
}

#[test]
fn given_command_without_shortcut_when_searched_then_no_row() {
    assert_searches_find(&[("about", &[])]);
}

#[test]
fn given_command_of_app_frame_when_searched_then_one_row_for_command_and_action() {
    assert_searches_find(&[
        ("quit", &["quit-application"]),
        ("shortcut", &["show-shortcut-sheet"]),
    ]);
}

#[test]
fn given_words_that_only_a_command_has_when_searched_then_row_of_the_command() {
    assert_searches_find(&[
        ("exit", &["command-quit"]),
        ("keyboard", &["command-keyboard-shortcuts"]),
    ]);
}

#[test]
fn given_command_with_the_key_of_a_control_when_searched_then_the_two_rows() {
    let settings = Settings::default();
    let query = Query::new("space");

    let play = [command("play", "Play", Some("Space"))];
    let group = command_group(&play, &settings.shortcuts, &query);

    assert_eq!(labels(&group), ["Play"]);
}

#[test]
fn given_changed_quit_shortcut_when_searched_then_quit_is_there_one_time() {
    let settings = settings_with(&[(Action::QuitApplication, "Ctrl+W")]);
    let query = Query::new("quit");

    let quit_of_app_frame = [command("quit", "Quit", Some("Ctrl+W"))];
    let group = command_group(&quit_of_app_frame, &settings.shortcuts, &query);

    assert_eq!(labels(&group), [""; 0]);
}

#[test]
fn given_texts_of_the_sheet_when_examined_then_no_violation() {
    let third = WorkspaceNumber::new(3).unwrap();
    let settings = settings_with(&[
        (Action::FocusWindow(Direction::Left), "Super+H"),
        (Action::MoveWindow(Direction::Left), "Super+J"),
        (Action::GoToWorkspace(third), "Super+G"),
        (Action::MoveWindowToWorkspace(third), "Super+M"),
    ]);
    for settings in [Settings::default(), settings] {
        for group in action_groups(&settings.shortcuts) {
            for label in labels(&group) {
                assert_eq!(violations(TextKind::MenuCommand, label, &[]), []);
            }
        }
    }
    let kinds = [
        GroupKind::Windows,
        GroupKind::Workspaces,
        GroupKind::System,
        GroupKind::EachApplication,
        GroupKind::FocusedApplication,
    ];
    let titles = kinds.map(GroupKind::title);
    for title in titles.into_iter().chain([TITLE]) {
        assert_eq!(violations(TextKind::MenuView, title, &[]), []);
    }
}

const SHEET_PADDING: f32 = 32.0;
const COLUMN_GAP: f32 = 32.0;
const ROW_HEIGHT: f32 = 28.0;

fn is_near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

#[test]
fn given_each_scale_when_shown_then_padding_and_border_in_full_pixels() {
    for window in Window::at_each_scale() {
        let title = window.pixels_of_text(TITLE);
        window.assert_full_pixels(title.left(), SHEET_PADDING);
        window.assert_full_pixels(title.top(), SHEET_PADDING);
        let sheet = window.rects().next().expect("the sheet has a border");
        window.assert_full_pixels(sheet.stroke.width * window.factor(), 2.0);
    }
}

#[test]
fn given_each_scale_when_shown_then_rows_in_full_pixels() {
    for window in Window::at_each_scale() {
        let first = window.pixels_of_text("Move the focus");
        let second = window.pixels_of_text("Move the window");
        let keys_width = first.left() - window.full_pixels(SHEET_PADDING);
        window.assert_full_pixels(keys_width, 216.0);
        window.assert_full_pixels(second.top() - first.top(), ROW_HEIGHT);
    }
}

#[test]
fn given_each_scale_when_shown_then_columns_in_full_pixels() {
    for window in Window::at_each_scale() {
        let sheet_width = window.size.x;
        let padding = window.full_pixels(SHEET_PADDING);
        let gap = window.full_pixels(COLUMN_GAP);
        let column_width = ((sheet_width - 2.0 * padding - gap) / 2.0).round();

        let workspaces = window.pixels_of_text("Workspaces");

        let left = workspaces.left();
        let expected_left = padding + column_width + gap;
        let factor = window.factor();
        assert!((left - expected_left).abs() < 1.01, "{factor}: {left}");
        assert!(is_near(left, left.round()), "{factor}: {left}");
        let windows = window.pixels_of_text("Windows");
        assert!(is_near(workspaces.top(), windows.top()), "{factor}");
    }
}

#[test]
fn given_each_scale_when_shown_then_key_caps_in_full_pixels() {
    for window in Window::at_each_scale() {
        let key_cap_height = window.full_pixels(20.0);
        let key_caps: Vec<Rect> = window
            .pixels_of_rects()
            .filter(|rect| is_near(rect.height(), key_cap_height))
            .collect();

        let factor = window.factor();
        assert_eq!(key_caps.len(), 39, "{factor}");
        window.assert_full_pixels(key_caps[0].left(), SHEET_PADDING);
        window.assert_full_pixels(key_caps[1].left() - key_caps[0].right(), 4.0);
        let label = window.pixels_of_text("Move the focus");
        let distance = (key_caps[0].center().y - label.center().y).abs();
        assert!(distance < 1.01, "{factor}: {distance}");
    }
}

#[test]
fn given_each_scale_when_shown_then_search_field_in_full_pixels() {
    for window in Window::at_each_scale() {
        let size = vec2(window.full_pixels(240.0), window.full_pixels(ROW_HEIGHT));
        let search = window
            .pixels_of_rects()
            .find(|rect| is_near(rect.width(), size.x) && is_near(rect.height(), size.y))
            .unwrap_or_else(|| panic!("no search field at the scale {}", window.factor()));

        window.assert_full_pixels(search.top(), SHEET_PADDING);
        let right_padding = window.size.x - search.right();
        window.assert_full_pixels(right_padding, SHEET_PADDING);
    }
}

#[test]
fn given_two_themes_when_shown_then_text_styles_and_colors() {
    for base in [Base::Light, Base::Dark] {
        let theme = Theme::built_in(base);
        let mut window = Window::with_theme(TWO_COLUMNS_SIZE, Settings::default(), theme);

        window.assert_text_look(TITLE, TextStyle::Heading, Role::Text);
        window.assert_text_look("Windows", TextStyle::Title, Role::Text);
        window.assert_text_look("In each application", TextStyle::Title, Role::Text);
        window.assert_text_look("Move the focus", TextStyle::Body, Role::Text);
        window.assert_text_look("Super", TextStyle::Caption, Role::Text);
        window.assert_text_look(SEARCH, TextStyle::Body, Role::TextMuted);

        let sheet = window.rects().next().expect("the sheet has a border");
        assert_eq!(sheet.rect.size(), TWO_COLUMNS_SIZE);
        assert_eq!(sheet.fill, window.color(Role::Surface));
        assert_eq!(sheet.stroke.width, 2.0);
        assert_eq!(sheet.stroke.color, window.color(Role::AccentBorder));
        assert_eq!(sheet.stroke_kind, StrokeKind::Inside);

        let is_line = |shape: &ClippedShape| {
            matches!(&shape.shape, Shape::LineSegment { points, stroke }
                if points[0].x == SHEET_PADDING
                    && stroke.width == 1.0
                    && stroke.color == window.color(Role::Border))
        };
        let lines_below_titles = window.shapes.iter().filter(|&shape| is_line(shape));
        assert_eq!(lines_below_titles.count(), 2);

        window.type_text("no such name");
        let message = "No shortcut has this name. Type a different word.";
        window.assert_text_look(message, TextStyle::Body, Role::TextMuted);
        assert!(!window.has_text("Windows"));
    }
}

#[test]
fn given_search_when_the_user_types_then_groups_stay_in_their_columns() {
    let mut window = Window::new(TWO_COLUMNS_SIZE, Settings::default());
    let workspaces = window.pixels_of_text("Workspaces");
    assert!(!window.has_text("In the focused application"));

    window.type_text("workspace");
    assert_eq!(window.pixels_of_text("Workspaces"), workspaces);
    assert!(!window.has_text("System"));

    window.frame(vec![key_event(Key::A, Modifiers::COMMAND, true)]);
    window.type_text("print");
    let title = window.pixels_of_text("In the focused application");
    assert_eq!(title.left(), SHEET_PADDING);
    assert_eq!(title.top(), workspaces.top());
    assert!(window.has_text("Print…"));
    assert!(window.has_text("P"));
}

#[test]
fn given_changed_commands_when_shown_again_then_new_commands() {
    let mut window = Window::new(TWO_COLUMNS_SIZE, Settings::default());
    window.type_text("ctrl+s");
    assert!(!window.has_text("Save"));

    window.commands = vec![command("save", "Save", Some("Ctrl+S"))];
    window.frame(Vec::new());

    assert!(window.has_text("Save"));
}

#[test]
fn given_changed_settings_when_shown_again_then_new_shortcut() {
    let mut window = Window::new(TWO_COLUMNS_SIZE, Settings::default());
    assert!(!window.has_text("Backspace"));

    let settings = settings_with(&[(Action::CloseWindow, "Super+Backspace")]);
    let theme = Theme::built_in(Base::Light);
    style::apply(&window.ctx, Appearance { settings, theme });
    window.frame(Vec::new());

    assert!(window.has_text("Backspace"));
}

#[test]
fn given_narrow_sheet_when_shown_then_one_column_with_the_full_labels() {
    let window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());

    let windows = window.pixels_of_text("Windows");
    let workspaces = window.pixels_of_text("Workspaces");
    assert_eq!(workspaces.left(), windows.left());
    assert!(workspaces.top() > windows.bottom());
}

#[test]
fn given_long_label_of_an_application_when_found_then_end_is_cut() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    let label = "Export each note of this folder with all of its pictures and its older versions";
    window.commands = vec![command("export", label, Some("Ctrl+E"))];

    window.type_text("export");

    let shape = window.find(label).expect("the text of the galley is full");
    assert!(shape.galley.elided);
    assert!(shape.visual_bounding_rect().right() <= ONE_COLUMN_THAT_SCROLLS_SIZE.x - SHEET_PADDING);
}

#[test]
fn given_long_list_when_scrolled_with_the_keyboard_then_each_row_is_reachable() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    assert!(!window.has_text("Cancel"));

    window.key(Key::Tab, Modifiers::NONE);
    window.key(Key::ArrowDown, Modifiers::NONE);
    assert!(!window.has_text("Cancel"));
    window.key(Key::End, Modifiers::NONE);

    assert!(window.has_text("Cancel"));
    assert!(window.is_scrolled());
    assert!(window.has_text(TITLE));
}

#[test]
fn given_scrolled_list_when_the_user_searches_then_start_of_the_results() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    window.key(Key::Tab, Modifiers::NONE);
    window.key(Key::End, Modifiers::NONE);
    window.key(Key::Tab, Modifiers::SHIFT);
    assert!(window.is_scrolled());

    let letter_in_many_rows = "o";
    window.type_text(letter_in_many_rows);

    assert!(!window.is_scrolled());
}

#[test]
fn given_focus_in_the_list_when_all_rows_fit_then_the_search_gets_the_focus() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    window.key(Key::Tab, Modifiers::NONE);
    window.type_text("close");
    assert!(window.has_text("Windows"), "the list does not take text");

    window.size = TWO_COLUMNS_SIZE;
    window.frame(Vec::new());
    window.frame(Vec::new());
    window.type_text("close");

    assert!(!window.has_text("System"));
}

#[test]
fn given_esc_when_pressed_then_sheet_closes() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    assert!(!window.key_closes_sheet(Key::Enter, Modifiers::NONE));
    assert!(!window.key_closes_sheet(Key::Escape, Modifiers::SHIFT));
    assert!(window.key_closes_sheet(Key::Escape, Modifiers::NONE));

    window.type_text("close");
    assert!(window.key_closes_sheet(Key::Escape, Modifiers::NONE));

    window.key(Key::Tab, Modifiers::NONE);
    assert!(window.key_closes_sheet(Key::Escape, Modifiers::NONE));
}

#[test]
fn given_used_sheet_when_reset_then_first_frame_is_new() {
    let mut window = Window::new(ONE_COLUMN_THAT_SCROLLS_SIZE, Settings::default());
    let first: Vec<String> = window
        .texts()
        .map(|shape| shape.galley.text().to_owned())
        .collect();
    window.type_text("o");
    window.key(Key::Tab, Modifiers::NONE);
    window.key(Key::End, Modifiers::NONE);

    window.sheet.reset(&window.ctx);
    assert!(window.sheet.visibility.preparation() != Preparation::Ready);
    window.lose_keyboard();
    let frame_count = 1 + window.run_frames_until_ready();

    assert!(frame_count <= 3, "{frame_count} frames");
    let shown: Vec<_> = window
        .texts()
        .map(|shape| shape.galley.text().to_owned())
        .collect();
    assert_eq!(shown, first);

    window.draw_first_visible_frame();
    window.get_keyboard();
    window.key(Key::Z, Modifiers::COMMAND);
    assert!(window.has_text(SEARCH), "the old text is there again");
    window.type_text("close");
    assert!(!window.has_text("System"));
}

#[test]
fn given_hidden_sheet_when_it_appears_then_accent_before_it_gets_the_keyboard() {
    let theme = Theme::built_in(Base::Light);
    let mut window = Window::hidden_and_ready(TWO_COLUMNS_SIZE, Settings::default(), theme);
    let accent = OutlineAndCaretColors::all(window.color(Role::AccentBorder));

    window.draw_first_visible_frame();
    assert_eq!(window.outline_and_caret_colors(), accent);
    window.frame(Vec::new());
    assert_eq!(window.outline_and_caret_colors(), accent);
    window.get_keyboard();
    assert_eq!(window.outline_and_caret_colors(), accent);
}

#[test]
fn given_visible_sheet_when_a_menu_has_the_keyboard_then_gray() {
    let mut window = Window::new(TWO_COLUMNS_SIZE, Settings::default());
    let accent = OutlineAndCaretColors::all(window.color(Role::AccentBorder));
    let gray = OutlineAndCaretColors::all(window.color(Role::BorderStrong));
    assert_eq!(window.outline_and_caret_colors(), accent);

    window.lose_keyboard();
    assert_eq!(window.outline_and_caret_colors(), gray);
    window.frame(Vec::new());
    assert_eq!(window.outline_and_caret_colors(), gray);

    window.get_keyboard();
    assert_eq!(window.outline_and_caret_colors(), accent);
}

#[test]
fn given_blinking_caret_when_hidden_then_no_frame_without_an_event() {
    let theme = "name: x\nbase: light\ntokens:\n  time.caret-blink: 1000\n";
    let theme = Theme::from_yaml(theme).unwrap();
    let mut window = Window::hidden_and_ready(TWO_COLUMNS_SIZE, Settings::default(), theme);
    window.frame(Vec::new());
    assert_eq!(window.repaint_delay, Duration::MAX);

    window.draw_first_visible_frame();
    window.frame(Vec::new());
    assert!(window.repaint_delay < Duration::MAX, "the caret blinks");
    window.sheet.reset(&window.ctx);
    window.run_frames_until_ready();
    window.frame(Vec::new());
    assert_eq!(window.repaint_delay, Duration::MAX);
}

#[test]
fn given_second_call_in_the_first_visible_frame_when_letter_follows_then_empty_search() {
    let mut program = Program::with_hidden_sheet();
    assert_eq!(
        program.frame_with_call(Vec::new()),
        Some(SurfaceChange::Show)
    );
    assert_eq!(
        program.frame_with_call(Vec::new()),
        Some(SurfaceChange::Hide)
    );

    program.window.has_keyboard = true;
    let letter = Event::Text("x".to_owned());
    program.frame(vec![Event::WindowFocused(true), letter]);

    program.assert_next_use_is_new();
}

#[test]
fn given_letters_that_arrive_late_when_sheet_hides_then_only_new_letters_in_the_search() {
    let press = |key: Key| {
        let letter = Event::Text(key.name().to_lowercase());
        vec![key_event(key, Modifiers::NONE, true), letter]
    };
    let mut program = Program::with_visible_sheet();
    program.frame(press(Key::C));
    assert_eq!(program.window.sheet.query, "c");

    // The letters arrive in the frames of the two calls and after them, because the program is
    // slow.
    assert_eq!(
        program.frame_with_call(press(Key::T)),
        Some(SurfaceChange::Hide)
    );
    program.frame_with_call(press(Key::R));
    for _ in 0..6 {
        program.frame(press(Key::L));
    }
    assert_eq!(program.surface, Surface::Visible);
    assert_eq!(program.window.sheet.query, "");
    let late_escape = vec![escape()];
    assert_eq!(program.frame(late_escape), None);

    let mut late_letter_before_keyboard = press(Key::N);
    late_letter_before_keyboard.extend([false, true].map(Event::WindowFocused));
    program.frame(late_letter_before_keyboard);
    program.frame(press(Key::P));
    assert_eq!(program.window.sheet.query, "p");
}

#[test]
fn given_called_sheet_when_it_appears_then_accent_before_it_gets_the_keyboard() {
    let mut program = Program::with_hidden_sheet();
    let accent = OutlineAndCaretColors::all(program.window.color(Role::AccentBorder));

    program.frame_with_call(Vec::new());
    program.frame(Vec::new());

    assert_eq!(program.surface, Surface::Visible);
    assert_eq!(program.window.outline_and_caret_colors(), accent);
}

fn letter() -> Vec<Event> {
    vec![Event::Text("o".to_owned())]
}

fn escape() -> Event {
    key_event(Key::Escape, Modifiers::NONE, true)
}

#[test]
fn given_sheet_that_escape_closes_when_called_again_then_next_use_is_new() {
    let mut program = Program::with_visible_sheet();
    program.frame(letter());

    let change = program.frame(vec![escape()]);

    assert_eq!(change, Some(SurfaceChange::Hide));
    program.assert_next_use_is_new();
}

#[test]
fn given_sheet_that_a_call_hides_when_called_again_then_next_use_is_new() {
    let mut program = Program::with_visible_sheet();
    program.frame(letter());

    let change = program.frame_with_call(Vec::new());

    assert_eq!(change, Some(SurfaceChange::Hide));
    program.assert_next_use_is_new();
}

#[test]
fn given_sheet_that_the_compositor_hides_when_called_again_then_next_use_is_new() {
    let mut program = Program::with_visible_sheet();
    program.frame(letter());

    program.surface = Surface::Hidden;
    assert_eq!(program.frame(Vec::new()), None);

    program.assert_next_use_is_new();
}

#[test]
fn given_escape_and_call_in_one_frame_when_sheet_hides_then_it_appears_again_and_is_new() {
    let mut program = Program::with_visible_sheet();
    program.frame(letter());

    let change = program.frame_with_call(vec![escape()]);

    assert_eq!(change, Some(SurfaceChange::Hide));
    program.wait_until_visible_with_keyboard();
    assert_eq!(program.window.sheet.query, "");
}
