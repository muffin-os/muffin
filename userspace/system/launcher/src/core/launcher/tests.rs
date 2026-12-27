use std::mem;
use std::sync::Arc;
use std::sync::mpsc::Sender;

use egui::epaint::{ClippedShape, RectShape, TextShape};
use egui::{
    Color32, FontFamily, FullOutput, Modifiers, OutputCommand, Pos2, RawInput, Shape, TextFormat,
    Vec2, ViewportId, ViewportInfo, pos2,
};
use egui_muffin::WindowCommand;
use muffin_settings::{MaxLauncherResults, Scale, SettingKey, Settings};
use muffin_theme::{Base, Focus, Role, Theme};

use super::*;
use crate::search::SearchResult;
use crate::search::tests::{
    application, command, empty_snapshot, snapshot_with_first_window_focused, window,
};

const SCREEN_SIZE_PX: (u32, u32) = (1280, 800);

struct Screen {
    ctx: Context,
    appearance: Appearance,
    launcher: Launcher,
    time_secs: f64,
    has_focus: bool,
    shapes: Vec<ClippedShape>,
    copied: Vec<String>,
    file_sender: Option<Sender<Vec<String>>>,
}

struct PaintedText {
    text: String,
    rect: Rect,
    non_empty_parts: Vec<(String, TextFormat)>,
}

impl Screen {
    fn new() -> Self {
        Self::with(SCREEN_SIZE_PX, Base::Light, Settings::default())
    }

    fn with(size_px: (u32, u32), base: Base, settings: Settings) -> Self {
        let appearance = Appearance {
            settings,
            theme: Theme::built_in(base),
        };
        let ctx = Context::default();
        style::apply(&ctx, appearance.clone());
        muffin_ui::runtime::prepare_input(&ctx);
        let snapshot = snapshot_with_first_window_focused(
            vec![window(1, "notes", "Shopping list")],
            vec![
                WindowCommand {
                    shortcut: Some("Ctrl+M".to_owned()),
                    ..command("Move the note")
                },
                WindowCommand {
                    disabled_reason: Some("The note has no change.".to_owned()),
                    ..command("Merge the notes")
                },
            ],
        );
        let mut launcher = Launcher::new(size_px, "/absent", snapshot, RecentItems::default());
        launcher.set_applications(vec![
            application("notes", "Notes"),
            application(SETTINGS_APP_ID, "Settings"),
        ]);
        Self {
            ctx,
            appearance,
            launcher,
            time_secs: 0.0,
            has_focus: true,
            shapes: Vec::new(),
            copied: Vec::new(),
            file_sender: None,
        }
    }

    fn open(&mut self) {
        self.frame(Vec::new());
        let (file_sender, file_search) = FileSearch::with_sender();
        self.launcher.open_with(file_search, &self.ctx);
        self.file_sender = Some(file_sender);
        self.frame(Vec::new());
        self.frame(Vec::new());
    }

    fn opened() -> Self {
        let mut screen = Self::new();
        screen.open();
        screen
    }

    fn find_files(&mut self, paths: &[&str]) {
        let paths = paths.iter().map(ToString::to_string).collect();
        self.file_sender.as_ref().unwrap().send(paths).unwrap();
        self.frame(Vec::new());
    }

    fn end_file_search(&mut self) {
        self.file_sender = None;
        self.frame(Vec::new());
    }

    fn set_scale(&mut self, scale: Scale) {
        self.appearance.settings.scale = scale;
        style::apply(&self.ctx, self.appearance.clone());
        self.frame(Vec::new());
    }

    fn factor(&self) -> f32 {
        self.appearance.scale().factor()
    }

    fn surface_size_px(&self) -> Vec2 {
        let place = self.launcher.placement(&self.appearance);
        let (Anchor::Center { length: width }, Anchor::Start { length: height, .. }) =
            (place.horizontal, place.vertical)
        else {
            panic!("the launcher has a different place: {place:?}");
        };
        Vec2::new(width as f32, height as f32)
    }

    fn origin_px(&self) -> Pos2 {
        let place = self.launcher.placement(&self.appearance);
        let Anchor::Start { margin, .. } = place.vertical else {
            panic!("the launcher has a different place: {place:?}");
        };
        let (width, height) = self.launcher.screen_size_px;
        let space = Vec2::new(width as f32, height as f32) - self.surface_size_px();
        // The compositor moves a surface up when it does not fit below its margin.
        pos2(space.x / 2.0, space.y.min(margin as f32))
    }

    fn send_cursor_position(&mut self, on_screen_px: Pos2) {
        self.move_to(on_screen_px - self.origin_px().to_vec2());
    }

    fn frame(&mut self, events: Vec<Event>) -> Option<Action> {
        self.frame_after(0.01, events)
    }

    fn frame_after(&mut self, seconds: f64, events: Vec<Event>) -> Option<Action> {
        self.frame_at(self.origin_px(), seconds, events)
    }

    // This is a copy of the passes in `LayerApp::next_frame_with_placement` and in the main loop,
    // which run only on Muffin OS.
    fn frame_at(&mut self, origin_px: Pos2, seconds: f64, events: Vec<Event>) -> Option<Action> {
        self.time_secs += seconds;
        self.launcher.receive_files();
        let place = self.launcher.placement(&self.appearance);
        let mut output = self.pass(origin_px, events);
        if self.launcher.placement(&self.appearance) != place {
            output.append(self.pass(self.origin_px(), Vec::new()));
        }
        self.shapes = mem::take(&mut output.shapes);
        for command in mem::take(&mut output.platform_output.commands) {
            if let OutputCommand::CopyText(text) = command {
                self.copied.push(text);
            }
        }
        output.drop_without_applying_deltas();
        self.launcher.close_if_action_chosen(&self.appearance)
    }

    fn pass(&mut self, origin_px: Pos2, events: Vec<Event>) -> FullOutput {
        let place = Rect::from_min_size(origin_px, self.surface_size_px());
        let viewport = ViewportInfo {
            inner_rect: Some(place),
            ..ViewportInfo::default()
        };
        let input = RawInput {
            viewports: [(ViewportId::ROOT, viewport)].into_iter().collect(),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.surface_size_px())),
            focused: self.has_focus,
            time: Some(self.time_secs),
            events,
            ..RawInput::default()
        };
        self.ctx.run_ui(input, |ui| self.launcher.ui(ui))
    }

    fn type_text(&mut self, text: &str) {
        // `egui_muffin` gives each letter its own frame.
        for letter in text.chars() {
            assert_eq!(self.frame(vec![Event::Text(letter.to_string())]), None);
        }
    }

    fn row_center_after_typing(&mut self, text: &str, row_index: usize) -> Pos2 {
        self.type_text(text);
        self.row_center_px(row_index)
    }

    fn clear_text(&mut self) {
        while !self.input().is_empty() {
            self.press_and_release(Key::Backspace);
        }
    }

    fn press_and_release(&mut self, key: Key) -> Option<Action> {
        let action = self.frame(vec![key_press(key)]);
        self.frame(vec![key_release(key)]).or(action)
    }

    fn layout(&self) -> Layout {
        let size = self.surface_size_px() / self.factor();
        Layout::new(&self.appearance, Rect::from_min_size(Pos2::ZERO, size))
    }

    fn row_center_px(&self, row_index: usize) -> Pos2 {
        self.layout().row(row_index).center() * self.factor()
    }

    fn row_index_at(&self, on_screen_px: Pos2) -> usize {
        let position = (on_screen_px - self.origin_px().to_vec2()) / self.factor();
        self.layout().row_index_at(position).unwrap()
    }

    fn move_to(&mut self, on_surface_px: Pos2) {
        assert_eq!(self.frame(vec![Event::PointerMoved(on_surface_px)]), None);
    }

    fn press_button(&mut self, on_surface_px: Pos2) -> Option<Action> {
        let button = PointerButton::Primary;
        self.frame(vec![button_event(on_surface_px, button, true)])
    }

    fn release_button(&mut self, on_surface_px: Pos2) -> Option<Action> {
        let button = PointerButton::Primary;
        self.frame(vec![button_event(on_surface_px, button, false)])
    }

    fn names(&self) -> Vec<&str> {
        let results = self.launcher.results.iter();
        results.map(SearchResult::name).collect()
    }

    fn current_name(&self) -> &str {
        self.launcher.results.current().unwrap().name()
    }

    fn current_index(&self) -> usize {
        self.launcher.results.current_index().unwrap()
    }

    fn session(&self) -> &Session {
        self.launcher.session.as_ref().unwrap()
    }

    fn input(&self) -> &str {
        &self.session().input
    }

    fn color(&self, role: Role) -> Color32 {
        self.appearance.color(role, Focus::Focused)
    }

    fn texts(&self) -> Vec<PaintedText> {
        fn add_texts_of(shape: &Shape, texts: &mut Vec<PaintedText>) {
            match shape {
                Shape::Vec(shapes) => shapes.iter().for_each(|shape| add_texts_of(shape, texts)),
                Shape::Text(TextShape { pos, galley, .. }) => {
                    let galley = Arc::clone(galley);
                    let part = |section: &egui::text::LayoutSection| {
                        let text =
                            &galley.job.text[section.byte_range.start.0..section.byte_range.end.0];
                        (!text.is_empty()).then(|| (text.to_owned(), section.format.clone()))
                    };
                    texts.push(PaintedText {
                        text: galley.job.text.clone(),
                        rect: Rect::from_min_size(*pos, galley.size()),
                        non_empty_parts: galley.job.sections.iter().filter_map(part).collect(),
                    });
                }
                _ => {}
            }
        }
        let mut texts = Vec::new();
        self.shapes()
            .for_each(|shape| add_texts_of(shape, &mut texts));
        texts
    }

    fn text(&self, text: &str) -> PaintedText {
        let mut texts = self.texts().into_iter();
        texts
            .find(|painted| painted.text == text)
            .unwrap_or_else(|| panic!("the launcher does not show {text:?}"))
    }

    fn fills_px(&self, role: Role) -> Vec<Rect> {
        let color = self.color(role);
        let factor = self.factor();
        let rects = self
            .shapes
            .iter()
            .filter_map(|clipped| match &clipped.shape {
                Shape::Rect(shape) if shape.fill == color => {
                    Some(shape.rect.intersect(clipped.clip_rect) * factor)
                }
                _ => None,
            });
        rects.collect()
    }

    fn shapes(&self) -> impl Iterator<Item = &Shape> {
        self.shapes.iter().map(|clipped| &clipped.shape)
    }

    fn horizontal_lines_px(&self, role: Role) -> Vec<Rect> {
        let color = self.color(role);
        let lines = self.shapes().filter_map(|shape| match shape {
            Shape::LineSegment { points, stroke } if stroke.color == color => {
                let line = Rect::from_two_pos(points[0], points[1]);
                Some(line.expand2(Vec2::new(0.0, stroke.width / 2.0)) * self.factor())
            }
            _ => None,
        });
        lines.collect()
    }

    fn progress_track_px(&self) -> Option<Rect> {
        let mut fills = self.fills_px(Role::FillHover).into_iter();
        fills.find(|fill| fill.height() == 4.0)
    }

    fn labels_of_open_menu(&self) -> Vec<String> {
        let actions = self.launcher.actions(self.session().query());
        let labels: Vec<_> = actions.into_iter().map(|action| action.label).collect();
        let texts = self.texts();
        let is_shown = |label: &String| texts.iter().any(|painted| painted.text == *label);
        if labels.iter().any(is_shown) {
            assert!(labels.iter().all(is_shown), "{labels:?}");
            labels
        } else {
            Vec::new()
        }
    }
}

fn key_press(key: Key) -> Event {
    key_event(key, true, false)
}

fn key_repeat(key: Key) -> Event {
    key_event(key, true, true)
}

fn key_release(key: Key) -> Event {
    key_event(key, false, false)
}

fn key_event(key: Key, pressed: bool, repeat: bool) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat,
        modifiers: Modifiers::NONE,
    }
}

fn button_event(on_surface_px: Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos: on_surface_px,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn start_program(program: &str, arguments: &[&str]) -> Action {
    Action::StartProgram {
        program: program.to_owned(),
        arguments: arguments.iter().map(ToString::to_string).collect(),
    }
}

#[test]
fn given_each_scale_when_shown_then_sizes_of_the_design_in_full_pixels() {
    for (scale, factor) in [
        (Scale::Percent100, 1.0_f32),
        (Scale::Percent125, 1.25),
        (Scale::Percent200, 2.0),
    ] {
        let settings = Settings {
            scale,
            ..Settings::default()
        };
        let mut screen = Screen::with((2560, 1600), Base::Light, settings);
        screen.open();
        screen.type_text("note");
        let pixels = |length: f32| (length * factor).round();

        let border = pixels(2.0);
        let rows_top = border + pixels(44.0) + pixels(4.0);
        let rows = screen.names().len() as f32;
        assert!(rows >= 4.0);
        let height = rows_top + rows * pixels(36.0) + pixels(4.0) + pixels(28.0) + border;
        let width = pixels(560.0);
        assert_eq!(
            screen.surface_size_px(),
            Vec2::new(width, height),
            "{scale:?}"
        );

        let near =
            |a: Rect, b: Rect| (a.min - b.min).length() < 0.01 && (a.max - b.max).length() < 0.01;
        let row = Rect::from_min_max(
            pos2(border, rows_top),
            pos2(width - border, rows_top + pixels(36.0)),
        );
        assert!(near(screen.fills_px(Role::Accent)[0], row), "{scale:?}");
        let bar = row.with_max_x(border + pixels(2.0));
        assert!(near(screen.fills_px(Role::OnAccent)[0], bar), "{scale:?}");
        let line = pixels(1.0);
        let line_at =
            |top: f32| Rect::from_min_max(pos2(border, top), pos2(width - border, top + line));
        let lines = screen.horizontal_lines_px(Role::Border);
        assert!(near(lines[0], line_at(border + pixels(44.0) - line)));
        let hints_top = height - border - pixels(28.0);
        assert!(
            near(lines[1], line_at(hints_top)),
            "{scale:?}: {lines:?} {hints_top}"
        );

        let name = screen.text("Notes");
        assert!(
            (name.rect.left() * factor - pixels(16.0) - pixels(16.0) - pixels(8.0)).abs() < 0.01
        );
        let kind = screen.text("Application");
        assert!((kind.rect.right() * factor - (width - pixels(16.0))).abs() < 1.0);
        for (text, size, line_height) in [
            ("note", 18.0, 24.0),
            ("Notes", 14.0, 20.0),
            ("Application", 12.0, 16.0),
            ("More actions", 12.0, 16.0),
        ] {
            for (part, format) in screen.text(text).non_empty_parts {
                assert_eq!(format.font_id.size, size, "{part}");
                let line_height_pixels = format.line_height.unwrap() * factor;
                assert!(
                    (line_height_pixels - pixels(line_height)).abs() < 0.01,
                    "{part}"
                );
            }
        }
        let caps = screen.shapes().filter(|shape| {
            matches!(shape, Shape::Rect(shape)
                if (shape.rect.height() * factor - pixels(20.0)).abs() < 0.01
                    && shape.fill == screen.color(Role::SurfaceSunken))
        });
        assert_eq!(caps.count(), 3, "{scale:?}");
    }
}

#[test]
fn given_screen_when_opened_then_place_of_the_design() {
    for (size_px, scale, width, top) in [
        ((1280, 800), Scale::Percent100, 560, 160),
        ((592, 400), Scale::Percent100, 560, 80),
        ((591, 400), Scale::Percent100, 559, 80),
        ((1280, 800), Scale::Percent200, 1120, 160),
        ((1000, 800), Scale::Percent200, 936, 160),
    ] {
        let settings = Settings {
            scale,
            ..Settings::default()
        };
        let mut screen = Screen::with(size_px, Base::Light, settings);
        screen.open();
        let place = screen.launcher.placement(&screen.appearance);
        assert_eq!(place.horizontal, Anchor::Center { length: width });
        assert!(
            matches!(place.vertical, Anchor::Start { margin, .. } if margin == top),
            "{place:?}"
        );
        let height_without_rows = (2.0 * 2.0 + 44.0 + 28.0) * screen.factor();
        assert_eq!(screen.surface_size_px().y, height_without_rows);
    }
}

#[test]
fn given_each_theme_when_shown_then_roles_and_weights_of_the_design() {
    for base in [Base::Light, Base::Dark] {
        let mut screen = Screen::with(SCREEN_SIZE_PX, base, Settings::default());
        screen.open();
        screen.type_text("m");
        assert_eq!(screen.current_name(), "Move the note");

        assert_eq!(screen.fills_px(Role::SurfaceRaised).len(), 1);
        let border = screen.color(Role::AccentBorder);
        assert!(
            screen
                .shapes()
                .any(|shape| matches!(shape, Shape::Rect(shape)
            if shape.stroke.color == border
                && shape.stroke.width == 2.0
                && shape.rect.size() == screen.surface_size_px()))
        );

        let colors = |text: &str| -> Vec<Color32> {
            let parts = screen.text(text).non_empty_parts;
            parts.into_iter().map(|(_, format)| format.color).collect()
        };
        let on_accent = screen.color(Role::OnAccent);
        assert_eq!(colors("Move the note"), [on_accent; 2]);
        assert_eq!(colors("Ctrl+M"), [on_accent]);
        assert_eq!(colors("Command"), [on_accent]);
        let disabled = screen.color(Role::TextDisabled);
        assert_eq!(colors("Merge the notes"), [disabled; 2]);
        let muted = screen.color(Role::TextMuted);
        assert_eq!(colors("The note has no change."), [muted]);
        assert_eq!(colors("Menu row of a window")[0], screen.color(Role::Text));
        assert_eq!(colors("Setting"), [muted]);
        assert_eq!(colors("Open"), [muted]);

        let parts = screen.text("Move the note").non_empty_parts;
        let families: Vec<_> = parts
            .into_iter()
            .map(|(text, format)| (text, format.font_id.family))
            .collect();
        let semi_bold = FontFamily::Name("ui-semibold".into());
        assert_eq!(
            families,
            [
                ("M".to_owned(), semi_bold),
                ("ove the note".to_owned(), FontFamily::Proportional)
            ]
        );
    }
}

#[derive(Debug, PartialEq, Eq)]
struct AccentParts {
    has_border: bool,
    has_current_result: bool,
    has_caret: bool,
}

impl AccentParts {
    const NONE: Self = Self {
        has_border: false,
        has_current_result: false,
        has_caret: false,
    };
    const ALL: Self = Self {
        has_border: true,
        has_current_result: true,
        has_caret: true,
    };

    fn in_color_of(focus: Focus, screen: &Screen) -> Self {
        let color = |role| screen.appearance.color(role, focus);
        let has_rect = |is_match: &dyn Fn(&RectShape) -> bool| {
            screen
                .shapes()
                .any(|shape| matches!(shape, Shape::Rect(shape) if is_match(shape)))
        };
        let accent_border = color(Role::AccentBorder);
        let accent = color(Role::Accent);
        Self {
            has_border: has_rect(&|shape| shape.stroke.color == accent_border),
            has_current_result: has_rect(&|shape| {
                shape.fill == accent && shape.rect.height() == 36.0
            }),
            has_caret: has_rect(&|shape| shape.fill == accent_border && shape.rect.width() == 2.0),
        }
    }
}

#[test]
fn given_launcher_when_focus_comes_and_goes_then_accent_until_it_goes() {
    let mut screen = Screen::new();
    let setting = RecentItem::Setting(SettingKey::Scale);
    screen.launcher.sources.recent_items.add_newest(setting);
    screen.has_focus = false;
    screen.open();
    let before_first_focus = AccentParts::in_color_of(Focus::Focused, &screen);
    assert!(before_first_focus.has_border && before_first_focus.has_current_result);
    screen.has_focus = true;
    screen.frame(Vec::new());
    assert_eq!(
        AccentParts::in_color_of(Focus::Focused, &screen),
        AccentParts::ALL
    );

    screen.has_focus = false;
    screen.frame(Vec::new());
    assert_eq!(
        AccentParts::in_color_of(Focus::Focused, &screen),
        AccentParts::NONE
    );
    assert_eq!(
        AccentParts::in_color_of(Focus::Unfocused, &screen),
        AccentParts::ALL
    );

    screen.launcher.close(&screen.appearance);
    screen.open();
    let after_next_opening = AccentParts::in_color_of(Focus::Focused, &screen);
    assert!(after_next_opening.has_border && after_next_opening.has_current_result);
}

#[test]
fn given_disabled_result_when_current_then_look_of_a_disabled_item_and_no_action() {
    let mut screen = Screen::opened();
    screen.type_text(">m");
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.current_name(), "Merge the notes");

    assert!(screen.fills_px(Role::Accent).is_empty());
    let row = screen.fills_px(Role::Fill)[0];
    assert_eq!(row.height(), 36.0);
    let bar = screen.fills_px(Role::BorderStrong)[0];
    assert_eq!((bar.min, bar.width()), (row.min, 2.0));
    let dash_color = screen.color(Role::BorderStrong);
    let name = screen.text("Merge the notes").rect;
    assert!(
        screen
            .shapes()
            .any(|shape| matches!(shape, Shape::Mesh(mesh)
        if mesh.vertices.iter().all(|vertex| vertex.color == dash_color
            && name.expand(0.5).contains(vertex.pos))))
    );

    assert_eq!(screen.press_and_release(Key::Enter), None);
    let center = screen.row_center_px(1);
    screen.move_to(center);
    assert_eq!(screen.press_button(center), None);
    assert_eq!(screen.release_button(center), None);
    screen.press_and_release(Key::Tab);
    assert_eq!(screen.labels_of_open_menu(), ["Run the command"]);
    assert_eq!(screen.press_and_release(Key::Enter), None);
    screen.frame(Vec::new());
    assert_eq!(screen.labels_of_open_menu(), ["Run the command"]);
}

#[test]
fn given_results_when_arrow_keys_then_current_result_stops_at_the_ends() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    let names: Vec<_> = screen.names().iter().map(ToString::to_string).collect();
    assert_eq!(screen.current_name(), names[0]);
    screen.press_and_release(Key::ArrowUp);
    assert_eq!(screen.current_name(), names[0]);
    for name in names.iter().skip(1).chain(names.last()) {
        screen.press_and_release(Key::ArrowDown);
        assert_eq!(screen.current_name(), name);
    }
    screen.frame(vec![key_repeat(Key::ArrowUp)]);
    assert_eq!(screen.current_name(), names[names.len() - 2]);

    screen.type_text("s");
    assert_eq!(screen.input(), "notes");
    assert_eq!(screen.current_name(), "Notes");
}

#[test]
fn given_each_kind_when_enter_pressed_then_its_action() {
    let run = |text: &str| {
        let mut screen = Screen::opened();
        screen.type_text(text);
        let action = screen.press_and_release(Key::Enter);
        assert_eq!(screen.launcher.is_open(), action.is_none(), "{text}");
        let recent_items = screen.launcher.take_unsaved_recent_items();
        (action, screen.copied, recent_items)
    };
    let no_copy = Vec::<String>::new();
    assert_eq!(
        run("notes"),
        (
            Some(start_program("/bin/notes", &[])),
            no_copy.clone(),
            Some("application\tnotes\n".to_owned())
        )
    );
    assert_eq!(
        run("shopping"),
        (
            Some(Action::FocusWindow(WindowId(1))),
            no_copy.clone(),
            Some(String::new())
        )
    );
    assert_eq!(
        run(">move"),
        (
            Some(Action::RunCommand {
                window: WindowId(1),
                command_id: "move-the-note".to_owned()
            }),
            no_copy.clone(),
            Some("command\tnotes\tmove-the-note\n".to_owned())
        )
    );
    assert_eq!(
        run("global scale"),
        (
            Some(start_program("/bin/settings", &["--setting", "scale"])),
            no_copy.clone(),
            Some("setting\tscale\n".to_owned())
        )
    );
    assert_eq!(
        run("=2*21"),
        (Some(Action::Close), vec!["42".to_owned()], None)
    );
    assert_eq!(run("no such name"), (None, no_copy, None));
}

#[test]
fn given_enter_down_when_released_then_opens_only_the_same_result() {
    let mut screen = Screen::opened();
    screen.type_text("s");
    assert_eq!(screen.current_name(), "Settings");
    assert_eq!(screen.frame(vec![key_press(Key::Enter)]), None);
    assert_eq!(screen.frame(vec![key_repeat(Key::Enter)]), None);
    assert_eq!(screen.fills_px(Role::AccentPressed).len(), 1);
    screen.type_text("h");
    assert_eq!(screen.input(), "sh");
    assert_eq!(screen.current_name(), "Shopping list");
    assert_eq!(screen.frame(vec![key_release(Key::Enter)]), None);

    screen.press_and_release(Key::Backspace);
    screen.frame(vec![key_press(Key::Enter)]);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.frame(vec![key_release(Key::Enter)]), None);

    // `egui_muffin` sends these events when `Super` cancels the key that is down.
    screen.frame(vec![key_press(Key::Enter)]);
    screen.frame(vec![
        Event::WindowFocused(false),
        Event::WindowFocused(true),
    ]);
    assert_eq!(screen.frame(vec![key_release(Key::Enter)]), None);
}

#[test]
fn given_enter_and_move_in_one_frame_when_run_then_opens_the_earlier_result() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    let first = screen.row_center_px(0);
    screen.move_to(first);
    assert_eq!(screen.current_name(), "Notes");
    screen.frame(vec![key_press(Key::Enter)]);
    let action = screen.frame(vec![key_release(Key::Enter), Event::PointerMoved(second)]);
    assert_eq!(action, Some(start_program("/bin/notes", &[])));
    let fills = screen.fills_px(Role::Accent);
    assert!(fills.len() == 1 && fills[0].contains(first), "{fills:?}");
}

#[test]
fn given_tab_and_move_in_one_frame_when_run_then_actions_of_the_earlier_result() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    screen.move_to(screen.row_center_px(0));
    screen.frame(vec![key_press(Key::Tab), Event::PointerMoved(second)]);
    assert_eq!(screen.current_name(), "Notes");
    assert_eq!(screen.labels_of_open_menu()[0], "Open the application");
    screen.press_and_release(Key::Escape);
    screen.move_to(second);
    assert_eq!(screen.current_name(), "Notes");
}

#[test]
fn given_arrow_key_and_move_in_one_frame_when_run_then_move_selects() {
    let mut screen = Screen::opened();
    let third = screen.row_center_after_typing("note", 2);
    screen.move_to(screen.row_center_px(0));
    screen.frame(vec![key_press(Key::ArrowDown), Event::PointerMoved(third)]);
    assert_eq!(screen.current_index(), 2);
}

#[test]
fn given_enter_on_a_disabled_result_and_move_in_one_frame_when_run_then_move_selects() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing(">m", 0);
    screen.move_to(first + Vec2::new(1.0, 0.0));
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.current_name(), "Merge the notes");
    screen.frame(vec![key_press(Key::Enter)]);
    let action = screen.frame(vec![key_release(Key::Enter), Event::PointerMoved(first)]);
    assert_eq!(action, None);
    assert_eq!(screen.current_name(), "Move the note");
}

#[test]
fn given_esc_when_pressed_then_closes_and_next_time_is_empty() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.press_and_release(Key::Escape), Some(Action::Close));
    assert!(!screen.launcher.is_open());

    screen.open();
    assert_eq!(screen.input(), "");
    assert!(screen.names().is_empty());
}

#[test]
fn given_cursor_when_moved_then_result_below_it_is_current() {
    let mut screen = Screen::opened();
    let third = screen.row_center_after_typing("note", 2);
    screen.move_to(third);
    assert_eq!(screen.current_index(), 0);
    screen.move_to(third);
    assert_eq!(screen.current_index(), 0);
    screen.move_to(third + Vec2::new(1.0, 0.0));
    assert_eq!(screen.current_index(), 2);
    screen.move_to(pos2(100.0, 20.0));
    assert_eq!(screen.current_index(), 2);
    screen.move_to(third);
    screen.type_text("s");
    assert_eq!(screen.current_index(), 0);
}

#[test]
fn given_cursor_on_the_actions_when_they_close_then_current_result_stays() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    let second = screen.row_center_px(1);
    screen.move_to(first);
    screen.move_to(first + Vec2::new(1.0, 0.0));
    screen.press_and_release(Key::Tab);
    // The cursor moves onto the menu, which covers the second result. The launcher gets no event
    // for this move.
    screen.press_and_release(Key::Escape);
    screen.move_to(second);
    assert_eq!(screen.current_index(), 0);
    screen.move_to(second + Vec2::new(1.0, 0.0));
    assert_eq!(screen.current_index(), 1);
}

#[test]
fn given_open_actions_when_different_result_pressed_then_current_result_stays() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    let last = screen.row_center_px(3);
    screen.move_to(first);
    screen.press_and_release(Key::Tab);
    assert_eq!(screen.press_button(last), None);
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    assert_eq!(screen.release_button(last), None);
    screen.move_to(last);
    assert_eq!(screen.current_index(), 0);
}

#[test]
fn given_cursor_below_the_launcher_when_it_gets_larger_then_current_result_stays() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("/not", 0);
    assert!(screen.names().is_empty());
    screen.move_to(first);
    screen.move_to(first + Vec2::new(0.0, 1.0));
    let below = screen.origin_px() + Vec2::new(200.0, screen.surface_size_px().y + 10.0);
    screen.frame(vec![Event::PointerGone]);
    screen.find_files(&["/notes.txt", "/nothing.txt", "/a/not.txt"]);
    screen.send_cursor_position(below);
    let row_index = screen.row_index_at(below);
    assert!(row_index > 0, "the cursor is on a different result");
    assert_eq!(screen.current_index(), 0);
    screen.send_cursor_position(below + Vec2::new(1.0, 0.0));
    assert_eq!(screen.current_index(), row_index);
}

#[test]
fn given_cursor_outside_when_one_move_brings_it_back_then_result_below_it_is_current() {
    for scale in [Scale::Percent100, Scale::Percent150] {
        let settings = Settings {
            scale,
            ..Settings::default()
        };
        let mut screen = Screen::with(SCREEN_SIZE_PX, Base::Light, settings);
        screen.open();
        let first = screen.row_center_after_typing("note", 0);
        let third = screen.row_center_px(2);
        screen.move_to(first);
        screen.frame(vec![Event::PointerGone]);
        screen.move_to(third);
        assert_eq!(screen.current_index(), 2, "{scale:?}");
        screen.frame(vec![Event::PointerGone, Event::PointerMoved(first)]);
        assert_eq!(screen.current_index(), 0, "{scale:?}");
        screen.frame(vec![Event::PointerMoved(third), Event::PointerGone]);
        assert_eq!(screen.current_index(), 0, "{scale:?}");
        screen.move_to(first);
        screen.press_and_release(Key::ArrowDown);
        // The compositor sends these events when a surface above the launcher appears and goes away
        // while the cursor rests.
        screen.frame(vec![Event::PointerGone]);
        screen.move_to(first);
        assert_eq!(screen.current_index(), 1, "{scale:?}");
    }
}

#[test]
fn given_cursor_outside_when_launcher_gets_its_old_size_again_then_current_result_stays() {
    for scale in [Scale::Percent100, Scale::Percent150] {
        for cursor_leaves_first in [true, false] {
            let case = format!("{scale:?}, the cursor leaves first: {cursor_leaves_first}");
            let settings = Settings {
                scale,
                ..Settings::default()
            };
            let mut screen = Screen::with(SCREEN_SIZE_PX, Base::Light, settings);
            screen.open();
            let third = screen.row_center_after_typing("note", 2);
            let large = screen.surface_size_px();
            if cursor_leaves_first {
                screen.move_to(pos2(third.x, large.y - 2.0));
                screen.frame(vec![Event::PointerGone]);
                screen.type_text("x");
            } else {
                screen.move_to(third - Vec2::new(9.0, 0.0));
                screen.type_text("x");
                screen.frame(vec![Event::PointerGone]);
            }
            // The user moves the mouse outside the small launcher, which gets no event for it.
            let resting = screen.origin_px() + third.to_vec2();
            assert!(third.y > screen.surface_size_px().y, "{case}");
            screen.press_and_release(Key::Backspace);
            assert_eq!(screen.surface_size_px(), large, "{case}");
            screen.send_cursor_position(resting);
            assert_eq!(screen.current_index(), 0, "{case}");
            screen.send_cursor_position(resting + Vec2::new(1.0, 0.0));
            assert_eq!(screen.current_index(), 2, "{case}");
        }
    }
}

#[test]
fn given_cursor_outside_when_scale_changes_then_first_position_selects_nothing() {
    for scales in [
        &[Scale::Percent100, Scale::Percent150][..],
        &[Scale::Percent150, Scale::Percent100, Scale::Percent150],
    ] {
        let settings = Settings {
            scale: scales[0],
            ..Settings::default()
        };
        let mut screen = Screen::with(SCREEN_SIZE_PX, Base::Light, settings);
        screen.open();
        let first = screen.row_center_after_typing("note", 0);
        screen.move_to(first);
        screen.frame(vec![Event::PointerGone]);
        for scale in &scales[1..] {
            screen.set_scale(*scale);
        }
        let resting = screen.origin_px() + screen.row_center_px(3).to_vec2();
        screen.send_cursor_position(resting);
        assert_eq!(screen.current_index(), 0, "{scales:?}");
        screen.send_cursor_position(resting + Vec2::new(1.0, 0.0));
        assert_eq!(screen.current_index(), 3, "{scales:?}");
    }
}

#[test]
fn given_cursor_inside_when_launcher_changes_its_size_then_only_a_move_selects() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    let large = screen.surface_size_px();
    let resting = screen.origin_px() + first.to_vec2();
    screen.move_to(first);
    for (cursor, current_index) in [(resting, 1), (resting + Vec2::new(1.0, 0.0), 0)] {
        screen.type_text("x");
        assert!(screen.surface_size_px().y < large.y);
        screen.press_and_release(Key::Backspace);
        assert_eq!(screen.surface_size_px(), large);
        screen.press_and_release(Key::ArrowDown);
        screen.send_cursor_position(cursor);
        assert_eq!(screen.current_index(), current_index);
    }
}

#[test]
fn given_cursor_outside_when_actions_close_then_first_position_selects_nothing() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    let second = screen.row_center_px(1);
    screen.move_to(first);
    screen.press_and_release(Key::Tab);
    screen.frame(vec![Event::PointerGone]);
    screen.press_and_release(Key::Escape);
    screen.frame(vec![Event::PointerGone]);
    screen.move_to(second);
    assert_eq!(screen.current_index(), 0);
}

#[test]
fn given_large_scale_when_launcher_moves_up_then_current_result_stays() {
    let settings = Settings {
        scale: Scale::Percent200,
        ..Settings::default()
    };
    let mut screen = Screen::with(SCREEN_SIZE_PX, Base::Light, settings);
    screen.open();
    let cursor = pos2(640.0, 250.0);
    let old_origin = screen.origin_px();
    screen.send_cursor_position(cursor);
    screen.type_text("o");
    assert!(screen.origin_px().y < old_origin.y);
    let row_index = screen.row_index_at(cursor);
    assert!(row_index > 0, "the cursor is on a different result");
    let positions = [old_origin, screen.origin_px()];
    let events = positions.map(|origin| Event::PointerMoved(cursor - origin.to_vec2()));
    screen.frame(events.to_vec());
    assert_eq!(screen.current_index(), 0);
    screen.send_cursor_position(cursor + Vec2::new(1.0, 0.0));
    assert_eq!(screen.current_index(), row_index);
}

#[test]
fn given_press_that_waits_when_launcher_moves_up_then_pressed_result_stays_current() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    let press = button_event(second, PointerButton::Primary, true);
    // When the launcher moves between a press and the frame of the press, `egui_muffin` gives that
    // frame the old place.
    let old_origin = screen.origin_px() + Vec2::new(0.0, 36.0);
    screen.frame_at(old_origin, 0.01, vec![press]);
    assert_eq!(screen.current_index(), 1);

    let cursor = old_origin + second.to_vec2();
    screen.send_cursor_position(cursor);
    assert_eq!(screen.row_index_at(cursor), 2);
    assert_eq!(screen.current_index(), 1);
    let release = cursor - screen.origin_px().to_vec2();
    assert_eq!(screen.release_button(release), None);
}

#[test]
fn given_letter_when_results_become_more_then_same_frame_has_all_of_them() {
    let mut screen = Screen::opened();
    let hint = |screen: &Screen| screen.text("Close").rect;
    let old_hint = hint(&screen);
    assert!(screen.names().is_empty());
    let old_height = screen.surface_size_px().y;

    screen.frame(vec![Event::Text("o".to_owned())]);

    assert_eq!(screen.input(), "o");
    let growth = screen.surface_size_px().y - old_height;
    assert_eq!(growth, 8.0 + screen.names().len() as f32 * 36.0);
    let hint = hint(&screen);
    assert_eq!(hint.top() - old_hint.top(), growth);
    for name in screen.names() {
        let name = screen.text(name).rect;
        assert!(name.bottom() < hint.top(), "{name:?} is not above {hint:?}");
    }
}

#[test]
fn given_move_and_press_in_one_frame_when_places_different_then_press_counts() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    let [second, third] = [1, 2].map(|row_index| screen.row_center_px(row_index));
    screen.move_to(first);
    let press = button_event(second, PointerButton::Primary, true);
    screen.frame(vec![Event::PointerMoved(third), press]);
    assert_eq!(screen.current_index(), 1);
    assert_eq!(screen.fills_px(Role::AccentPressed).len(), 1);
    screen.press_and_release(Key::ArrowUp);
    screen.move_to(second);
    assert_eq!(screen.current_index(), 0);
}

#[test]
fn given_different_button_when_released_on_a_result_then_no_action() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    for button in [PointerButton::Secondary, PointerButton::Middle] {
        for pressed in [true, false] {
            let event = button_event(second, button, pressed);
            assert_eq!(screen.frame(vec![event]), None);
            assert!(screen.fills_px(Role::AccentPressed).is_empty());
        }
    }
}

#[test]
fn given_press_on_a_result_when_released_on_a_different_one_then_no_action() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    let first = screen.row_center_px(0);
    assert_eq!(screen.names()[..2], ["Notes", "Shopping list"]);

    assert_eq!(screen.press_button(second), None);
    assert_eq!(screen.current_name(), "Shopping list");
    assert_eq!(screen.fills_px(Role::AccentPressed).len(), 1);
    screen.move_to(first);
    assert!(screen.fills_px(Role::AccentPressed).is_empty());
    assert_eq!(screen.release_button(first), None);
    assert_eq!(screen.current_name(), "Notes");
}

#[test]
fn given_press_on_a_result_when_released_outside_the_results_then_no_action() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);
    let on_input = pos2(100.0, 20.0);

    screen.press_button(second);
    screen.move_to(on_input);
    assert!(screen.fills_px(Role::AccentPressed).is_empty());
    assert_eq!(screen.release_button(on_input), None);
}

#[test]
fn given_press_on_a_result_when_released_on_it_then_opens() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);

    assert_eq!(screen.press_button(second), None);
    assert_eq!(
        screen.release_button(second),
        Some(Action::FocusWindow(WindowId(1)))
    );
}

#[test]
fn given_press_on_a_result_when_text_typed_then_input_gets_it() {
    let mut screen = Screen::opened();
    let second = screen.row_center_after_typing("note", 1);

    screen.press_button(second);
    screen.type_text("s");

    assert_eq!(screen.input(), "notes");
}

#[test]
fn given_file_found_late_when_added_then_at_the_end_and_current_result_stays() {
    let mut screen = Screen::opened();
    screen.type_text("1+1");
    screen.find_files(&["/a/1+1.txt"]);
    assert_eq!(screen.names(), ["2", "/a/1+1.txt"]);
    screen.press_and_release(Key::ArrowDown);
    screen.find_files(&["/1+1"]);
    assert_eq!(screen.names(), ["2", "/a/1+1.txt", "/1+1"]);
    assert_eq!(screen.current_name(), "/a/1+1.txt");

    screen.press_and_release(Key::Backspace);
    screen.type_text("1");
    assert_eq!(screen.names(), ["/a/1+1.txt", "/1+1", "2"]);
    assert_eq!(screen.current_index(), 0);
}

#[test]
fn given_window_that_closes_when_results_shown_then_other_results_keep_their_order() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    screen.press_and_release(Key::ArrowDown);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.names()[1], "Shopping list");
    assert_eq!(screen.current_name(), "Move the note");

    screen.launcher.set_snapshot(&empty_snapshot());
    screen.launcher.set_applications(vec![
        application("notes", "Notes"),
        application("notebook", "A notebook"),
    ]);
    screen.frame(Vec::new());
    assert!(!screen.names().contains(&"Shopping list"));
    assert!(!screen.names().contains(&"Move the note"));
    assert_eq!(screen.names()[0], "Notes");
    assert_eq!(screen.names().last(), Some(&"A notebook"));
}

#[test]
fn given_file_result_when_used_then_no_effect() {
    let mut screen = Screen::opened();
    screen.find_files(&["/home/muffin.txt"]);
    let row_center = screen.row_center_after_typing("/muffin", 0);
    screen.end_file_search();
    assert_eq!(screen.names(), ["/home/muffin.txt"]);
    screen.text("File");
    assert_eq!(screen.fills_px(Role::Accent).len(), 1);

    assert_eq!(screen.press_and_release(Key::Enter), None);
    screen.press_and_release(Key::Tab);
    assert!(!screen.session().has_open_actions());
    screen.press_button(row_center);
    assert!(screen.fills_px(Role::AccentPressed).is_empty());
    assert_eq!(screen.release_button(row_center), None);
    assert!(screen.launcher.is_open());
    assert_eq!(screen.launcher.take_unsaved_recent_items(), None);
}

#[test]
fn given_setting_and_screen_when_searched_then_largest_number_of_results() {
    let default_count = Settings::default().max_launcher_results.get();
    let count = |size_px, max_launcher_results| {
        let settings = Settings {
            max_launcher_results: MaxLauncherResults::new(max_launcher_results).unwrap(),
            ..Settings::default()
        };
        let mut screen = Screen::with(size_px, Base::Light, settings);
        screen.open();
        screen.type_text("o");
        screen.names().len()
    };
    assert_eq!(count(SCREEN_SIZE_PX, default_count), 8);
    assert_eq!(count(SCREEN_SIZE_PX, 3), 3);
    assert_eq!(count(SCREEN_SIZE_PX, 12), 12);
    let height_without_rows = 2 * 2 + 44 + 2 * 4 + 28;
    let count_on_small_screen = (300 - height_without_rows) / 36;
    assert_eq!(count((1280, 300), default_count), count_on_small_screen);

    let mut screen = Screen::opened();
    screen.type_text("o");
    screen.appearance.settings.max_launcher_results = MaxLauncherResults::new(4).unwrap();
    style::apply(&screen.ctx, screen.appearance.clone());
    screen.frame(Vec::new());
    assert_eq!(screen.names().len(), 4);
}

#[test]
fn given_each_kind_when_tab_pressed_then_its_actions() {
    for (text, actions) in [
        (
            "notes",
            &["Open the application", "Go to \"Shopping list\""][..],
        ),
        ("settings", &["Open the application"]),
        ("shopping", &["Go to the window", "Close the window"]),
        (">move", &["Run the command"]),
        ("global scale", &["Open the setting"]),
        ("=6*7", &["Copy the result", "Copy the calculation"]),
    ] {
        let mut screen = Screen::opened();
        screen.type_text(text);
        assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
        assert_eq!(screen.press_and_release(Key::Tab), None);
        assert_eq!(screen.labels_of_open_menu(), actions, "{text}");
        assert_eq!(screen.input(), text);
    }
}

#[test]
fn given_actions_when_used_with_keys_then_effect_and_one_level_closes() {
    let mut screen = Screen::opened();
    screen.type_text("shopping");
    screen.press_and_release(Key::Tab);
    assert_eq!(screen.press_and_release(Key::Escape), None);
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    screen.press_and_release(Key::Backspace);
    assert_eq!(screen.input(), "shoppin");

    screen.press_and_release(Key::Tab);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.current_name(), "Shopping list");
    assert_eq!(
        screen.press_and_release(Key::Enter),
        Some(Action::CloseWindow(WindowId(1)))
    );

    screen.open();
    screen.type_text("notes");
    screen.press_and_release(Key::Tab);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(
        screen.press_and_release(Key::Enter),
        Some(Action::FocusWindow(WindowId(1)))
    );

    screen.open();
    screen.type_text("= 6*7");
    screen.press_and_release(Key::Tab);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.press_and_release(Key::Enter), Some(Action::Close));
    assert_eq!(screen.copied, ["6*7 = 42"]);
}

#[test]
fn given_calculation_without_a_result_when_actions_shown_then_nothing_to_copy() {
    let mut screen = Screen::opened();
    screen.type_text("=5+");
    screen.press_and_release(Key::Tab);
    assert_eq!(
        screen.labels_of_open_menu(),
        ["Copy the result", "Copy the calculation"]
    );
    assert_eq!(screen.press_and_release(Key::Enter), None);
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.press_and_release(Key::Enter), None);
    assert!(screen.copied.is_empty());
    assert!(screen.launcher.is_open());
}

#[test]
fn given_open_actions_when_mouse_pressed_beside_them_then_only_they_close() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    screen.press_and_release(Key::Tab);
    assert!(!screen.labels_of_open_menu().is_empty());
    assert_eq!(screen.press_button(first), None);
    assert_eq!(screen.release_button(first), None);
    assert!(screen.launcher.is_open());
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
}

#[test]
fn given_enter_down_when_released_with_open_actions_then_result_is_not_pressed() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    screen.frame(vec![key_press(Key::Enter)]);
    screen.press_and_release(Key::Tab);
    assert_eq!(screen.frame(vec![key_release(Key::Enter)]), None);
    assert!(!screen.labels_of_open_menu().is_empty());
    screen.press_and_release(Key::Escape);
    screen.frame(Vec::new());
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    assert_eq!(screen.fills_px(Role::Accent).len(), 1);
    assert!(screen.fills_px(Role::AccentPressed).is_empty());
}

#[test]
fn given_button_down_when_released_with_open_actions_then_next_click_only_closes_them() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    screen.press_button(first);
    screen.press_and_release(Key::Tab);
    assert_eq!(screen.release_button(first), None);
    assert!(!screen.labels_of_open_menu().is_empty());
    assert_eq!(screen.press_button(first), None);
    assert_eq!(screen.release_button(first), None);
    assert!(screen.launcher.is_open());
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
}

#[test]
fn given_enter_and_button_down_when_actions_close_then_releases_open_nothing() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    screen.press_button(first);
    screen.frame(vec![key_press(Key::Enter)]);
    screen.press_and_release(Key::Tab);
    screen.press_and_release(Key::Escape);
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    assert_eq!(screen.frame(vec![key_release(Key::Enter)]), None);
    assert_eq!(screen.release_button(first), None);
    assert!(screen.launcher.is_open());
}

#[test]
fn given_enter_down_when_click_opens_the_result_then_it_is_not_pressed() {
    let mut screen = Screen::opened();
    let first = screen.row_center_after_typing("note", 0);
    screen.frame(vec![key_press(Key::Enter)]);
    screen.press_button(first);
    assert_eq!(screen.fills_px(Role::AccentPressed).len(), 1);
    let action = screen.release_button(first);
    assert_eq!(action, Some(start_program("/bin/notes", &[])));
    assert_eq!(screen.fills_px(Role::Accent).len(), 1);
    assert!(screen.fills_px(Role::AccentPressed).is_empty());
}

#[test]
fn given_tab_when_result_goes_away_in_the_same_frame_then_no_actions() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.current_name(), "Shopping list");
    screen.launcher.set_snapshot(&empty_snapshot());
    screen.frame(vec![key_press(Key::Tab)]);
    assert!(!screen.names().contains(&"Shopping list"));
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    assert!(!screen.session().has_open_actions());
}

#[test]
fn given_open_actions_when_their_window_closes_then_they_close() {
    let mut screen = Screen::opened();
    screen.type_text("shopping");
    screen.press_and_release(Key::Tab);
    assert!(!screen.labels_of_open_menu().is_empty());
    screen.launcher.set_snapshot(&empty_snapshot());
    screen.frame(Vec::new());
    screen.frame(Vec::new());
    assert!(!screen.session().has_open_actions());
    screen.press_and_release(Key::Backspace);
    assert_eq!(screen.input(), "shoppin");
}

#[test]
fn given_opened_items_when_input_empty_then_newest_first_until_removed() {
    let mut screen = Screen::opened();
    for text in ["notes", "global scale", "shopping"] {
        screen.type_text(text);
        assert!(screen.press_and_release(Key::Enter).is_some());
        screen.open();
    }
    assert_eq!(screen.names(), ["Shopping list", "Global scale", "Notes"]);
    assert!(screen.launcher.take_unsaved_recent_items().is_some());
    assert_eq!(screen.launcher.take_unsaved_recent_items(), None);

    screen.press_and_release(Key::ArrowDown);
    screen.press_and_release(Key::Tab);
    assert_eq!(
        screen.labels_of_open_menu(),
        ["Open the setting", "Remove from the recent items"]
    );
    screen.press_and_release(Key::ArrowDown);
    assert_eq!(screen.press_and_release(Key::Enter), None);
    screen.frame(Vec::new());
    assert_eq!(screen.names(), ["Shopping list", "Notes"]);
    assert_eq!(screen.current_name(), "Notes");
    assert_eq!(
        screen.launcher.take_unsaved_recent_items().as_deref(),
        Some("application\tnotes\n")
    );
    let setting = RecentItem::Setting(SettingKey::Scale);
    let mut items = screen.launcher.sources.recent_items.newest_first();
    assert!(items.all(|item| *item != setting));
}

#[test]
fn given_input_when_empty_then_hints_for_the_prefixes() {
    let mut screen = Screen::opened();
    let shown = |screen: &Screen| -> Vec<String> {
        let hints = [
            "Enter",
            "Open",
            "Tab",
            "More actions",
            "Esc",
            "Close",
            ">",
            "/",
            "=",
        ];
        let texts = screen.texts();
        let is_shown = |hint: &&str| texts.iter().any(|painted| painted.text == **hint);
        hints
            .iter()
            .filter(|hint| is_shown(hint))
            .map(ToString::to_string)
            .collect()
    };
    assert_eq!(shown(&screen).len(), 9);
    let last_hint = screen.text("Limit the search").rect;
    assert!(last_hint.right() <= 560.0 - 16.0, "{last_hint:?}");
    screen.type_text("n");
    assert_eq!(
        shown(&screen),
        ["Enter", "Open", "Tab", "More actions", "Esc", "Close"]
    );
}

#[test]
fn given_prefix_when_cursor_rests_on_its_key_cap_then_tooltip() {
    let mut screen = Screen::opened();
    for (prefix, tooltip) in [
        (">", "Search the commands"),
        ("/", "Search the files"),
        ("=", "Calculate"),
    ] {
        let has_tooltip = |screen: &Screen| {
            let mut texts = screen.texts().into_iter();
            texts.any(|painted| painted.text == tooltip)
        };
        let center = screen.text(prefix).rect.center();
        screen.move_to(center);
        assert!(!has_tooltip(&screen));
        screen.frame_after(1.0, Vec::new());
        assert!(has_tooltip(&screen), "{tooltip}");
    }
}

#[test]
fn given_shift_and_tab_when_pressed_then_input_keeps_the_focus() {
    let mut screen = Screen::opened();
    screen.type_text("no");
    for pressed in [true, false] {
        screen.frame(vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::SHIFT,
        }]);
    }
    assert_eq!(screen.labels_of_open_menu(), Vec::<String>::new());
    screen.type_text("te");
    assert_eq!(screen.input(), "note");
}

#[test]
fn given_no_result_when_search_complete_then_message() {
    let mut screen = Screen::opened();
    screen.type_text("xyz");
    let has_message = |screen: &Screen| {
        let mut texts = screen.texts().into_iter();
        texts.any(|painted| painted.text == NOTHING_FOUND)
    };
    assert!(!has_message(&screen));
    let height = screen.surface_size_px().y;
    screen.end_file_search();
    assert!(has_message(&screen));
    assert_eq!(screen.surface_size_px().y, height);
}

#[test]
fn given_long_file_search_when_150_ms_passed_then_progress_bar_until_the_end() {
    let mut screen = Screen::opened();
    screen.type_text("note");
    assert!(screen.time_secs < 0.15);
    assert_eq!(screen.progress_track_px(), None);
    screen.frame_after(0.15, Vec::new());
    let track = screen.progress_track_px().unwrap();
    assert_eq!(track.bottom(), screen.surface_size_px().y - 2.0 - 28.0);

    for text_without_file_results in [">m", "=2+2"] {
        screen.clear_text();
        screen.type_text(text_without_file_results);
        assert_eq!(
            screen.progress_track_px(),
            None,
            "{text_without_file_results}"
        );
    }
    screen.clear_text();
    screen.type_text("note");
    assert!(screen.progress_track_px().is_some());
    screen.end_file_search();
    assert_eq!(screen.progress_track_px(), None);
}

#[test]
fn given_running_search_when_frame_ends_then_next_frame_is_soon() {
    let mut screen = Screen::opened();
    let delay = |screen: &mut Screen| {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen.surface_size_px())),
            time: Some(screen.time_secs + 1.0),
            ..RawInput::default()
        };
        let output = screen.ctx.run_ui(input, |ui| {
            screen.launcher.receive_files();
            screen.launcher.ui(ui);
        });
        let delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        output.drop_without_applying_deltas();
        delay
    };
    assert!(delay(&mut screen) <= FILE_POLL_INTERVAL);
    screen.end_file_search();
    screen.frame(Vec::new());
    assert!(delay(&mut screen) > FILE_POLL_INTERVAL);
}

#[test]
fn given_long_names_when_shown_then_file_keeps_its_end_and_window_its_start() {
    let mut screen = Screen::opened();
    let long = "very ".repeat(30);
    let path = format!("/{long}/{long}match.txt");
    screen
        .launcher
        .set_snapshot(&snapshot_with_first_window_focused(
            vec![window(1, "notes", &format!("Match {long}"))],
            Vec::new(),
        ));
    screen.find_files(&[&path]);
    screen.type_text("match");
    let texts = screen.texts();
    let file = texts
        .iter()
        .find(|text| text.text.ends_with("match.txt"))
        .unwrap();
    assert!(
        file.text.starts_with("/very") && file.text.contains('…'),
        "{}",
        file.text
    );
    // The galley of a cut text keeps the full text.
    let title = texts
        .iter()
        .find(|text| text.text.starts_with("Match"))
        .unwrap();
    for text in [file, title] {
        assert!(text.rect.right() < 560.0 - 16.0 - 30.0, "{:?}", text.rect);
        assert!(text.rect.width() > 400.0, "{:?}", text.rect);
    }
}
