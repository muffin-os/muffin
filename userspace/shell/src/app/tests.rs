use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::{fs, mem};

use egui::epaint::{ClippedShape, TextShape};
use egui::{
    Color32, CursorIcon, Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, OutputCommand,
    PointerButton, Pos2, RawInput, Rect, Shape, TouchPhase, Vec2, ViewportId, pos2, vec2,
};
use muffin_settings::{Choice, Scale, Settings};
use muffin_theme::{Base, Focus, Length, Role, TextStyle, Theme};
use muffin_ui::app::{request_command, take_window_requests};
use muffin_ui::style::Appearance;
use muffin_ui::{runtime, text};
use test_directory::make_test_directory;

use super::*;
use crate::document::MAX_OUTPUT_LINES;

const SIZE_POINTS: Vec2 = vec2(640.0, 400.0);
const ROW_HEIGHT_POINTS: f32 = 20.0;
const PADDING_POINTS: f32 = 12.0;
const WHEEL_STEP_POINTS: f32 = 84.0;
const CARET_HEIGHT_POINTS: f32 = 16.0;
const FRAMES_PER_SECOND: f32 = 60.0;

struct Window {
    ctx: Context,
    app: TerminalApp,
    clipboard: Rc<RefCell<String>>,
    power_off_count: Rc<Cell<usize>>,
    clock_step_per_read: Rc<Cell<Duration>>,
    size_pixels: Vec2,
    has_focus: bool,
    shapes: Vec<ClippedShape>,
    cursor: CursorIcon,
    repaint_delay: Duration,
    time_secs: f64,
}

fn make_directory_with_long_tree(name: &str) -> PathBuf {
    let directory = make_test_directory(name);
    for index in 0..40 {
        fs::write(directory.join(format!("a/{index:02}")), "").unwrap();
    }
    directory
}

fn appearance(base: Base, scale: Scale) -> Appearance {
    Appearance {
        settings: Settings {
            scale,
            ..Settings::default()
        },
        theme: Theme::built_in(base),
    }
}

fn key_event(key: Key, is_pressed: bool, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: is_pressed,
        repeat: false,
        modifiers,
    }
}

fn wheel_event(steps_up: f32) -> Event {
    Event::MouseWheel {
        unit: MouseWheelUnit::Line,
        delta: vec2(0.0, steps_up),
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    }
}

impl Window {
    fn new() -> Self {
        Self::in_directory(Path::new("/"))
    }

    fn in_directory(cwd: &Path) -> Self {
        Self::open(cwd, appearance(Base::Light, Scale::Percent100))
    }

    fn open(cwd: &Path, appearance: Appearance) -> Self {
        let ctx = Context::default();
        let scale_factor = appearance.scale().factor();
        style::apply(&ctx, appearance);
        runtime::prepare_input(&ctx);
        let clipboard = Rc::new(RefCell::new(String::new()));
        let power_off_count = Rc::new(Cell::new(0));
        let clock_step_per_read = Rc::new(Cell::new(Duration::ZERO));
        let system = System {
            read_clipboard: Box::new({
                let clipboard = Rc::clone(&clipboard);
                move || Ok(clipboard.borrow().clone())
            }),
            power_off: Box::new({
                let count = Rc::clone(&power_off_count);
                move || count.set(count.get() + 1)
            }),
            now: Box::new({
                let step = Rc::clone(&clock_step_per_read);
                let time = Cell::new(Instant::now());
                move || {
                    time.set(time.get() + step.get());
                    time.get()
                }
            }),
        };
        let mut window = Self {
            ctx,
            app: TerminalApp::new(cwd, system),
            clipboard,
            power_off_count,
            clock_step_per_read,
            size_pixels: SIZE_POINTS * scale_factor,
            has_focus: true,
            shapes: Vec::new(),
            cursor: CursorIcon::Default,
            repaint_delay: Duration::ZERO,
            time_secs: 1.0,
        };
        window.settle();
        window
    }

    fn run_frame(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / f64::from(FRAMES_PER_SECOND);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size_pixels)),
            focused: self.has_focus,
            time: Some(self.time_secs),
            events,
            ..RawInput::default()
        };
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| self.app.show(ui));
        self.shapes = mem::take(&mut output.shapes);
        self.cursor = output.platform_output.cursor_icon;
        self.repaint_delay = output.viewport_output[&ViewportId::ROOT].repaint_delay;
        for command in &output.platform_output.commands {
            if let OutputCommand::CopyText(text) = command {
                self.clipboard.replace(text.clone());
            }
        }
        output.drop_without_applying_deltas();
    }

    fn run_until_idle(&mut self) {
        for _ in 0..1000 {
            if self.repaint_delay != Duration::ZERO {
                return;
            }
            self.run_frame(Vec::new());
        }
        panic!("the frames do not end");
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.run_frame(Vec::new());
        }
    }

    fn press_key(&mut self, keys: &str) {
        let (modifiers, key) = keys.rsplit_once('+').unwrap_or(("", keys));
        let modifiers = Modifiers {
            ctrl: modifiers.contains("Ctrl"),
            command: modifiers.contains("Ctrl"),
            shift: modifiers.contains("Shift"),
            ..Modifiers::NONE
        };
        let key = Key::from_name(key).unwrap();
        for is_pressed in [true, false] {
            self.run_frame(vec![key_event(key, is_pressed, modifiers)]);
        }
        self.settle();
    }

    fn type_text(&mut self, text: &str) {
        self.run_frame(vec![Event::Text(text.to_owned())]);
        self.settle();
    }

    fn enter(&mut self, command_line: &str) {
        self.type_text(command_line);
        self.press_key("Enter");
    }

    fn run_echo_commands(&mut self, count: usize) {
        for number in 0..count {
            self.app
                .session
                .queue_command_line(format!("echo {number}"));
        }
        self.settle();
    }

    fn send_button_event(
        &mut self,
        button: PointerButton,
        is_pressed: bool,
        position: Pos2,
        modifiers: Modifiers,
    ) {
        self.run_frame(vec![Event::PointerButton {
            pos: position,
            button,
            pressed: is_pressed,
            modifiers,
        }]);
    }

    fn press(&mut self, position: Pos2) {
        self.send_button_event(PointerButton::Primary, true, position, Modifiers::NONE);
    }

    fn release(&mut self, position: Pos2) {
        self.send_button_event(PointerButton::Primary, false, position, Modifiers::NONE);
    }

    fn move_to(&mut self, position: Pos2) {
        self.run_frame(vec![Event::PointerMoved(position)]);
        self.run_frame(Vec::new());
    }

    fn click_with(&mut self, button: PointerButton, position: Pos2, modifiers: Modifiers) {
        self.move_to(position);
        self.send_button_event(button, true, position, modifiers);
        self.send_button_event(button, false, position, modifiers);
        self.settle();
    }

    fn click(&mut self, position: Pos2) {
        self.click_with(PointerButton::Primary, position, Modifiers::NONE);
    }

    fn secondary_click(&mut self, position: Pos2) {
        self.click_with(PointerButton::Secondary, position, Modifiers::NONE);
    }

    fn single_click(&mut self, position: Pos2) {
        self.wait_past_double_click();
        self.click(position);
    }

    fn single_click_with_shift(&mut self, position: Pos2) {
        self.wait_past_double_click();
        self.click_with(PointerButton::Primary, position, Modifiers::SHIFT);
    }

    fn triple_click(&mut self, position: Pos2) {
        self.wait_past_double_click();
        for _ in 0..3 {
            self.click(position);
        }
    }

    fn wait_past_double_click(&mut self) {
        self.time_secs += 5.0;
    }

    fn drag(&mut self, from: Pos2, to: Pos2) {
        self.wait_past_double_click();
        self.move_to(from);
        self.press(from);
        self.move_to(to);
        self.release(to);
        self.settle();
    }

    fn turn_wheel_in_view(&mut self, steps_up: f32) {
        self.move_to(self.area().center());
        self.run_frame(vec![wheel_event(steps_up)]);
        self.settle();
    }

    fn texts(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    #[track_caller]
    fn text(&self, words: &str) -> &TextShape {
        self.texts()
            .filter(|shape| shape.galley.text() == words)
            .last()
            .unwrap_or_else(|| {
                let texts: Vec<_> = self.texts().map(|text| text.galley.text()).collect();
                panic!("no text {words:?} in {texts:?}")
            })
    }

    fn has_text(&self, words: &str) -> bool {
        self.texts().any(|shape| shape.galley.text() == words)
    }

    #[track_caller]
    fn place_before(&self, words: &str, column: usize) -> Pos2 {
        let line = self.text(words);
        let place = line
            .galley
            .pos_from_cursor(egui::text::CCursor::new(column));
        line.pos + place.center().to_vec2()
    }

    fn sharp_rects(&self, color: Color32) -> Vec<Rect> {
        let shapes = self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Mesh(mesh) if mesh.vertices.iter().all(|vertex| vertex.color == color) => {
                Some(mesh.calc_bounds())
            }
            _ => None,
        });
        shapes.collect()
    }

    fn color(&self, role: Role) -> Color32 {
        style::color(&self.ctx, role)
    }

    fn area(&self) -> Rect {
        let fills = self.sharp_rects(self.color(Role::SurfaceSunken));
        assert_eq!(fills.len(), 1);
        fills[0]
    }

    fn caret(&self) -> Rect {
        let fills = self.sharp_rects(self.color(Role::AccentBorder));
        assert_eq!(fills.len(), 1);
        fills[0]
    }

    fn caret_count(&self) -> usize {
        self.sharp_rects(self.color(Role::AccentBorder)).len()
    }

    fn selection(&self) -> Vec<Rect> {
        self.sharp_rects(self.color(Role::Selection))
    }

    fn take_requested_title(&self) -> Option<String> {
        take_window_requests(&self.ctx)
            .title
            .map(|title| title.text)
    }

    fn input_and_caret(&self) -> (&str, usize) {
        let document = &self.app.document;
        (&document.command_line().text, document.caret_in_input().0)
    }

    fn copy_selection(&mut self) -> String {
        self.clipboard.replace(String::new());
        self.press_key("Ctrl+C");
        self.clipboard.borrow().clone()
    }

    fn has_caret_in_view(&self) -> bool {
        self.area().contains_rect(self.caret())
    }

    fn progress_bar(&self) -> Option<Rect> {
        const SEPARATOR_HEIGHT_POINTS: f32 = 1.0;
        let color = self.color(Role::FillHover);
        self.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Rect(bar)
                if bar.fill == color && bar.rect.height() > SEPARATOR_HEIGHT_POINTS =>
            {
                Some(bar.rect)
            }
            _ => None,
        })
    }
}

#[test]
fn given_each_theme_and_scale_when_shown_then_fill_text_and_caret_of_the_design() {
    for base in [Base::Light, Base::Dark] {
        for scale in Scale::ALL.iter().copied() {
            let case = format!("{base:?} at {scale:?}");
            let mut window = Window::open(Path::new("/"), appearance(base, scale));
            window.enter("echo hello");
            window.type_text("ls");
            let appearance = style::appearance(&window.ctx);
            let factor = appearance.scale().factor();
            let to_pixels = |points: f32| points * factor;
            let to_full_pixels = |points: f32| (points * factor).round();

            let area = window.area();
            assert!((to_pixels(area.left())).abs() < 0.01, "{case}");
            assert!(
                (to_pixels(area.right()) - window.size_pixels.x).abs() < 0.01,
                "{case}"
            );
            assert!(
                (to_pixels(area.bottom()) - window.size_pixels.y).abs() < 0.01,
                "{case}"
            );
            let menu_row = to_full_pixels(appearance.theme.length(Length::SizeRow).into());
            assert!(
                (to_pixels(area.top()) - menu_row).abs() < 1.01,
                "{case}: {area:?}"
            );

            let metrics = appearance.theme.text_metrics(TextStyle::Code);
            let row = to_full_pixels(metrics.line_height.into());
            let padding = to_full_pixels(appearance.theme.length(Length::Space12).into());
            let strong = text::strong(&window.ctx, TextStyle::Code, Role::Text);
            let normal = text::format(&window.ctx, TextStyle::Code, Role::Text);
            let lines = [
                ("/> echo hello", vec![&strong, &strong, &normal]),
                ("hello", vec![&normal]),
                ("/> ls", vec![&strong, &strong, &normal]),
            ];
            for (index, (words, formats)) in lines.into_iter().enumerate() {
                let shape = window.text(words);
                let place = (shape.pos - area.min) * factor;
                let top = padding + index as f32 * row;
                assert!(
                    (place.x - padding).abs() < 0.05,
                    "{case}: {words} at {place:?}"
                );
                assert!((place.y - top).abs() < 0.05, "{case}: {words} at {place:?}");
                let sections = shape.galley.job.sections.iter();
                let shown: Vec<_> = sections.map(|section| &section.format).collect();
                assert_eq!(shown, formats, "{case}: {words}");
                let height = to_pixels(shape.galley.size().y);
                assert!((height - row).abs() < 0.05, "{case}: {words}");
            }

            let caret = window.caret();
            let width = to_full_pixels(appearance.theme.length(Length::Space2).into());
            assert!((to_pixels(caret.width()) - width).abs() < 0.05, "{case}");
            assert!(
                (to_pixels(caret.height()) - to_full_pixels(CARET_HEIGHT_POINTS)).abs() < 0.05,
                "{case}"
            );
            let end = window.place_before("/> ls", 5);
            assert!((caret.left() - end.x).abs() * factor <= 0.51, "{case}");
            assert!((caret.center().y - end.y).abs() * factor <= 0.51, "{case}");
        }
    }
}

#[test]
fn given_window_without_focus_when_shown_then_gray_caret_and_ring() {
    let mut window = Window::new();
    let ring_colors = |window: &Window| {
        let area = window.area();
        let rings = window.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(ring) if ring.rect == area && !ring.stroke.is_empty() => {
                Some(ring.stroke.color)
            }
            _ => None,
        });
        rings.collect::<Vec<_>>()
    };
    let appearance = style::appearance(&window.ctx);
    let focused = appearance.color(Role::AccentBorder, Focus::Focused);
    assert_eq!(ring_colors(&window), [focused]);
    assert_eq!(window.sharp_rects(focused).len(), 1);

    window.has_focus = false;
    window.run_frame(vec![Event::WindowFocused(false)]);
    window.settle();

    let unfocused = appearance.color(Role::AccentBorder, Focus::Unfocused);
    assert_ne!(focused, unfocused);
    assert_eq!(ring_colors(&window), [unfocused]);
    assert_eq!(window.sharp_rects(unfocused).len(), 1);
    assert!(window.sharp_rects(focused).is_empty());
}

#[test]
fn given_no_event_when_window_open_then_no_new_frame() {
    let mut window = Window::new();
    assert_eq!(window.repaint_delay, Duration::MAX);

    window.enter("echo hello");
    window.type_text("ls");
    assert_eq!(window.repaint_delay, Duration::MAX);
    let caret = window.caret();
    window.time_secs += 60.0;
    window.run_frame(Vec::new());

    assert_eq!(window.repaint_delay, Duration::MAX);
    assert_eq!(window.caret(), caret);
}

#[test]
fn given_command_when_entered_then_output_in_the_same_frame_and_title_of_the_directory() {
    let root = make_test_directory("terminal-commands");
    let mut window = Window::in_directory(&root);
    let base = root.display().to_string();
    assert_eq!(window.take_requested_title(), Some(base.clone()));

    window.type_text("cd a");
    window.run_frame(vec![key_event(Key::Enter, true, Modifiers::NONE)]);

    assert!(window.has_text(&format!("{base}> cd a")));
    assert!(window.has_text(&format!("{base}/a> ")));
    window.settle();
    assert_eq!(window.take_requested_title(), Some(format!("{base}/a")));
    window.enter("ls");
    assert!(window.has_text("x"));
    assert_eq!(window.input_and_caret(), ("", 0));
}

#[test]
fn given_keys_when_pressed_then_command_line_changes() {
    let steps: [(&str, (&str, usize)); 18] = [
        ("Left", ("echo one twö", 11)),
        ("Backspace", ("echo one tö", 10)),
        ("Delete", ("echo one t", 10)),
        ("Right", ("echo one t", 10)),
        ("Ctrl+Left", ("echo one t", 9)),
        ("Ctrl+Backspace", ("echo t", 5)),
        ("Home", ("echo t", 0)),
        ("Left", ("echo t", 0)),
        ("Backspace", ("echo t", 0)),
        ("Ctrl+Right", ("echo t", 4)),
        ("Shift+Left", ("echo t", 3)),
        ("Shift+Left", ("echo t", 2)),
        ("Left", ("echo t", 2)),
        ("Shift+End", ("echo t", 6)),
        ("Backspace", ("ec", 2)),
        ("Up", ("ec", 0)),
        ("Down", ("ec", 2)),
        ("Shift+Home", ("ec", 0)),
    ];
    let mut window = Window::new();
    window.type_text("echo one twö");

    for (index, (key, expected)) in steps.into_iter().enumerate() {
        window.press_key(key);
        assert_eq!(window.input_and_caret(), expected, "step {index}: {key}");
    }
    window.type_text("ls");
    assert_eq!(window.input_and_caret(), ("ls", 2));
    window.press_key("Shift+Left");
    window.press_key("Right");
    assert_eq!(window.input_and_caret(), ("ls", 2));
    assert!(window.selection().is_empty());
}

#[test]
fn given_long_command_line_when_shown_then_next_row_and_up_moves_one_row() {
    let mut window = Window::new();
    let line = "x".repeat(150);
    window.type_text(&line);

    let shape = window.text(&format!("/> {line}"));
    assert_eq!(shape.galley.rows.len(), 2);
    assert!(shape.galley.size().x <= SIZE_POINTS.x - 2.0 * PADDING_POINTS);
    let row_char_count = shape.galley.rows[0].char_count_excluding_newline().0;
    let caret = window.caret();
    window.press_key("Up");

    assert_eq!(window.caret().left(), caret.left());
    assert_eq!(window.caret().top(), caret.top() - ROW_HEIGHT_POINTS);
    assert_eq!(window.input_and_caret().1, 150 - row_char_count);
}

#[test]
fn given_long_output_when_keys_and_wheel_used_then_contents_move() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    let area = window.area();
    let end = window.text("39").pos.y;
    let command_line_bottom = end + 2.0 * ROW_HEIGHT_POINTS;
    assert!((area.bottom() - (command_line_bottom + PADDING_POINTS)).abs() < 0.01);

    window.turn_wheel_in_view(1.0);
    let line_38 = end - 2.0 * ROW_HEIGHT_POINTS;
    assert!((window.text("38").pos.y - (line_38 + WHEEL_STEP_POINTS)).abs() < 0.01);
    window.turn_wheel_in_view(-1.0);
    assert!((window.text("39").pos.y - end).abs() < 0.01);
    window.press_key("PageUp");
    assert!(!window.has_text("39"));
    window.press_key("PageDown");
    assert!((window.text("39").pos.y - end).abs() < 0.01);

    window.press_key("Home");
    let start = area.top() + PADDING_POINTS;
    assert!((window.text("/> echo 0").pos.y - start).abs() < 0.01);
    window.press_key("End");
    assert!(window.has_caret_in_view());
}

#[test]
fn given_typed_text_when_home_pressed_twice_then_caret_moves_and_then_the_contents() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.type_text("ls");

    window.press_key("Home");
    assert_eq!(window.input_and_caret(), ("ls", 0));
    assert!(window.has_caret_in_view());
    window.press_key("Home");
    assert!(window.has_text("/> echo 0"));
    window.type_text("a");
    assert!(window.has_caret_in_view());
    assert_eq!(window.input_and_caret(), ("als", 1));
}

#[test]
fn given_selected_input_when_home_pressed_twice_then_selection_ends_and_then_contents_move() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.type_text("ls");
    window.press_key("Shift+Home");

    window.press_key("Home");
    assert!(window.selection().is_empty());
    assert!(window.has_caret_in_view());
    window.press_key("Home");
    assert!(window.has_text("/> echo 0"));
}

#[test]
fn given_selected_output_when_home_pressed_then_contents_move() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.drag(window.place_before("39", 0), window.place_before("39", 2));

    window.press_key("Home");

    assert!(window.has_text("/> echo 0"));
}

#[test]
fn given_commands_of_the_window_menu_when_pressed_then_start_and_end() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.type_text("ls");

    window.press_key("Ctrl+Home");
    assert!(window.has_text("/> echo 0"));
    assert_eq!(window.input_and_caret(), ("ls", 2));
    window.press_key("Ctrl+End");
    assert!(window.has_caret_in_view());
}

#[test]
fn given_view_at_the_end_when_output_or_size_changes_then_stays_at_the_end() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.run_echo_commands(3);
    assert!(window.has_caret_in_view());
    for size in [vec2(300.0, 200.0), vec2(120.0, 300.0), vec2(900.0, 500.0)] {
        window.size_pixels = size;
        window.settle();
        assert!(window.has_caret_in_view(), "{size:?}");
        assert_eq!(window.repaint_delay, Duration::MAX, "{size:?}");
    }

    window.turn_wheel_in_view(2.0);
    let line = window.texts().find(|text| text.galley.text() == "38");
    let place = line.map(|line| line.pos);
    assert!(place.is_some());
    window.run_echo_commands(3);
    let line = window.texts().find(|text| text.galley.text() == "38");
    assert_eq!(line.map(|line| line.pos), place);
}

#[test]
fn given_new_output_in_the_frame_of_the_wheel_when_shown_then_wheel_moves_the_contents() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.move_to(window.area().center());

    window.app.session.queue_command_line("echo new".to_owned());
    window.run_frame(vec![wheel_event(2.0)]);
    window.settle();

    assert!(!window.has_caret_in_view());
    assert!(!window.has_text("new"));
}

#[test]
fn given_window_without_space_when_used_then_no_panic() {
    let mut window = Window::new();
    window.run_echo_commands(5);
    for size in [vec2(115.0, 60.0), vec2(20.0, 20.0), vec2(1.0, 1.0)] {
        window.size_pixels = size;
        window.settle();
        window.type_text("a");
    }
    window.size_pixels = SIZE_POINTS;
    window.settle();
    assert_eq!(window.input_and_caret().0, "aaa");
}

#[test]
fn given_low_window_when_text_changes_then_full_caret_in_the_view() {
    for scale in [Scale::Percent100, Scale::Percent150, Scale::Percent200] {
        let mut window = Window::open(Path::new("/"), appearance(Base::Light, scale));
        window.run_echo_commands(5);
        let factor = scale.factor();
        let outside = (window.size_pixels.y / factor - window.area().height()) * factor;
        for height in 16..60 {
            let case = format!("{height} at {scale:?}");
            window.size_pixels.y = outside + (height as f32 * factor).round();
            window.settle();
            let area = window.area();
            assert!((area.height() - height as f32).abs() <= 0.5, "{case}");
            let shows_caret = |window: &Window| {
                let caret = window.caret();
                assert!(
                    (caret.height() - CARET_HEIGHT_POINTS).abs() < 0.01,
                    "{case}"
                );
                area.expand(0.01).contains_rect(caret)
            };
            assert!(shows_caret(&window), "{case}: after the change of the size");
            window.run_echo_commands(1);
            assert!(shows_caret(&window), "{case}: after new output");
            window.press_key("Ctrl+Home");
            window.press_key("Ctrl+End");
            assert!(shows_caret(&window), "{case}: at the end");
            window.press_key("Ctrl+Home");
            window.type_text("a");
            assert!(shows_caret(&window), "{case}: after typed text");
            window.press_key("Enter");
            assert!(shows_caret(&window), "{case}: after Enter");
        }
    }
}

#[test]
fn given_low_window_when_command_runs_then_progress_in_the_view() {
    let root = make_directory_with_long_tree("terminal-low");
    let mut window = Window::in_directory(&root);
    window.size_pixels.y = window.size_pixels.y - window.area().height() + 27.0;
    window.clock_step_per_read.set(COMMAND_TIME_PER_FRAME);
    window.type_text("tree");
    window.press_key("Enter");
    // The theme delays the progress bar, and the frames of the typed text take that time.
    window.type_text("a");
    window.type_text("b");
    assert!(window.area().contains_rect(window.progress_bar().unwrap()));
}

#[test]
fn given_mouse_when_dragged_down_then_text_selected_and_copied() {
    let mut window = Window::new();
    window.enter("echo first line");
    window.enter("echo second");
    window.type_text("ls");

    window.drag(
        window.place_before("first line", 6),
        window.place_before("second", 3),
    );

    let rows = window.selection();
    assert_eq!(rows.len(), 3);
    assert!(rows.iter().all(|row| row.height() == ROW_HEIGHT_POINTS));
    let left = window.place_before("first line", 6).x;
    assert!((rows[0].left() - left).abs() <= 0.5);
    let line_break_width = ROW_HEIGHT_POINTS / 2.0;
    let first_right = window.place_before("first line", 10).x + line_break_width;
    assert!((rows[0].right() - first_right).abs() <= 0.5);
    let last_right = window.place_before("second", 3).x;
    assert!((rows[2].right() - last_right).abs() <= 0.5);
    assert_eq!(window.copy_selection(), "line\n/> echo second\nsec");
    assert_eq!(window.input_and_caret(), ("ls", 2));
}

#[test]
fn given_drag_up_from_the_command_line_when_text_typed_then_selection_ends() {
    let mut window = Window::new();
    window.enter("echo second");
    window.type_text("ls");

    window.drag(
        window.place_before("/> ls", 4),
        window.place_before("second", 5),
    );
    assert_eq!(window.copy_selection(), "d\n/> l");
    window.type_text("!");

    assert!(window.selection().is_empty());
    assert_eq!(window.input_and_caret(), ("l!s", 2));
}

#[test]
fn given_mouse_when_pressed_without_a_move_then_no_selection() {
    let mut window = Window::new();
    window.enter("echo second");
    window.type_text("ls");

    window.single_click(window.place_before("second", 2));
    assert!(window.selection().is_empty());
    assert_eq!(window.copy_selection(), "");
    window.single_click(window.place_before("/> ls", 3));
    assert_eq!(window.input_and_caret(), ("ls", 0));
}

#[test]
fn given_caret_when_shift_pressed_with_the_button_then_text_from_the_caret_selected() {
    let mut window = Window::new();
    window.type_text("cd c");
    window.single_click(window.place_before("/> cd c", 3));

    window.single_click_with_shift(window.place_before("/> cd c", 5));

    assert_eq!(window.copy_selection(), "cd");
}

#[test]
fn given_mouse_when_clicked_many_times_then_word_and_line() {
    let mut window = Window::new();
    window.enter("echo one /bin/two three");
    let place = window.place_before("one /bin/two three", 6);

    window.click(place);
    window.click(place);
    assert_eq!(window.copy_selection(), "/bin/two");
    window.triple_click(place);
    assert_eq!(window.copy_selection(), "one /bin/two three");
}

fn window_with_word_line_empty_line_and_input() -> Window {
    let mut window = Window::new();
    window.enter("echo one two three");
    window.enter("echo");
    window.type_text("ls");
    window
}

#[test]
fn given_click_in_the_output_when_selection_key_pressed_then_start_at_the_caret() {
    let mut window = window_with_word_line_empty_line_and_input();
    window.single_click(window.place_before("one two three", 5));

    window.press_key("Shift+Left");

    assert_eq!(window.copy_selection(), "s");
}

#[test]
fn given_drag_back_to_its_start_when_selection_key_pressed_then_start_at_the_caret() {
    let mut window = window_with_word_line_empty_line_and_input();
    let start = window.place_before("one two three", 5);
    window.move_to(start);
    window.press(start);
    window.move_to(window.place_before("one two three", 9));
    assert!(!window.selection().is_empty());
    window.move_to(start);
    window.release(start);

    window.press_key("Shift+Left");

    assert_eq!(window.copy_selection(), "s");
}

#[test]
fn given_double_click_on_an_empty_line_when_selection_key_pressed_then_start_at_the_caret() {
    let mut window = window_with_word_line_empty_line_and_input();
    let empty_line = window.place_before("/> echo", 0) + vec2(5.0, ROW_HEIGHT_POINTS);
    window.single_click(empty_line);
    window.click(empty_line);

    window.press_key("Shift+Home");

    assert_eq!(window.copy_selection(), "ls");
}

#[test]
fn given_selected_lines_that_go_when_selection_key_pressed_then_start_at_the_caret() {
    let mut window = window_with_word_line_empty_line_and_input();
    window.drag(
        window.place_before("one two three", 5),
        window.place_before("one two three", 9),
    );
    assert_eq!(window.copy_selection(), "wo t");
    for _ in 0..MAX_OUTPUT_LINES {
        window.app.document.push_output(Line::output("new"));
    }

    window.press_key("Shift+Left");

    assert_eq!(window.copy_selection(), "s");
}

#[test]
fn given_press_in_the_output_when_shift_pressed_with_the_button_then_start_at_the_press() {
    let mut window = Window::new();
    window.enter("echo one two three");
    window.type_text("ls");

    window.single_click(window.place_before("one two three", 4));
    window.single_click_with_shift(window.place_before("one two three", 7));
    assert_eq!(window.copy_selection(), "two");

    window.drag(
        window.place_before("one two three", 4),
        window.place_before("one two three", 6),
    );
    window.single_click_with_shift(window.place_before("one two three", 13));
    assert_eq!(window.copy_selection(), "two three");
}

fn window_at_start_of_full_output() -> Window {
    let mut window = Window::new();
    for number in 0..MAX_OUTPUT_LINES {
        let line = Line::output(number.to_string());
        window.app.document.push_output(line);
    }
    window.settle();
    window.press_key("Ctrl+Home");
    window
}

fn replace_20_oldest_lines(window: &mut Window) {
    for _ in 0..20 {
        window.app.document.push_output(Line::output("new"));
    }
}

#[test]
fn given_held_drag_when_all_selected_lines_go_then_selection_from_the_oldest_line() {
    let mut window = window_at_start_of_full_output();
    let start = window.place_before("0", 0);
    let end = window.place_before("6", 1);
    window.move_to(start);
    window.press(start);
    window.move_to(end);
    assert!(!window.selection().is_empty());

    for _ in 0..2 {
        replace_20_oldest_lines(&mut window);
        window.run_frame(Vec::new());
        assert!(!window.selection().is_empty());
    }
    window.release(end);
    window.settle();
    assert_eq!(window.copy_selection(), "40\n41\n42\n43\n44\n45\n4");
}

#[test]
fn given_press_when_its_line_goes_then_shift_and_press_select_from_the_oldest_line() {
    let mut window = window_at_start_of_full_output();
    window.single_click(window.place_before("6", 1));
    replace_20_oldest_lines(&mut window);
    window.settle();

    window.single_click_with_shift(window.place_before("22", 2));
    assert_eq!(window.copy_selection(), "20\n21\n22");
}

#[test]
fn given_press_in_the_output_when_word_or_line_selected_then_text_at_the_press_or_the_caret() {
    let mut window = Window::new();
    window.enter("echo one two three");
    window.enter("echo");
    window.type_text("cd ls");
    let in_two = window.place_before("one two three", 5);
    let empty_line = window.place_before("/> echo", 0) + vec2(5.0, ROW_HEIGHT_POINTS);
    let ctx = window.ctx.clone();

    for (press, word, line) in [
        (in_two, "two", "one two three"),
        (empty_line, "ls", "cd ls"),
    ] {
        for (command, expected) in [
            (MenuCommand::SelectWord, word),
            (MenuCommand::SelectLine, line),
        ] {
            window.press_key("End");
            window.single_click(press);
            assert_eq!(window.app.disabled_reason(command), None);
            window.app.run_menu_command(&ctx, command);
            window.settle();
            assert_eq!(window.copy_selection(), expected);
        }
    }
}

#[test]
fn given_selected_command_line_when_text_typed_or_deleted_then_no_prompt_in_the_selection() {
    let mut window = Window::new();
    window.enter("echo one");
    window.type_text("ls a");
    let ctx = window.ctx.clone();

    window.app.run_menu_command(&ctx, MenuCommand::SelectLine);
    window.settle();
    assert_eq!(window.copy_selection(), "ls a");
    window.press_key("Backspace");
    assert_eq!(window.input_and_caret(), ("", 0));

    window.type_text("cd c");
    let place = window.place_before("/> cd c", 4);
    window.triple_click(place);
    window.type_text("ls");
    assert_eq!(window.input_and_caret(), ("ls", 2));

    window.app.run_menu_command(&ctx, MenuCommand::SelectLine);
    window.press_key("Ctrl+X");
    assert_eq!(*window.clipboard.borrow(), "ls");
    assert_eq!(window.input_and_caret(), ("", 0));
}

#[test]
fn given_entered_command_line_when_line_selected_then_prompt_in_the_selection() {
    let mut window = Window::new();
    window.enter("echo one");
    window.single_click(window.place_before("/> echo one", 5));

    window
        .app
        .run_menu_command(&window.ctx, MenuCommand::SelectLine);
    window.settle();

    assert_eq!(window.copy_selection(), "/> echo one");
}

#[test]
fn given_mouse_wheel_when_button_held_then_selection_continues() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.press_key("Ctrl+Home");
    let start = window.place_before("/> echo 0", 0);
    window.move_to(start);
    window.press(start);

    window.turn_wheel_in_view(-5.0);
    let end = window.area().center();
    window.release(end);

    let copied = window.copy_selection();
    assert!(copied.starts_with("/> echo 0\n0\n/> echo 1\n"), "{copied}");
    assert!(copied.lines().count() > 25, "{copied}");
}

const DRAG_POINTS_ABOVE_VIEW: f32 = 20.0;
const DRAG_SCROLL_RATE_PER_SECOND: f32 = 10.0;

fn assert_scrolled_by_drag_above_view(scrolled_points: f32, frame_count: u8) {
    let points_per_second = DRAG_SCROLL_RATE_PER_SECOND * DRAG_POINTS_ABOVE_VIEW;
    let expected = points_per_second * f32::from(frame_count) / FRAMES_PER_SECOND;
    assert!(
        (scrolled_points - expected).abs() < 8.0,
        "{scrolled_points}"
    );
}

#[test]
fn given_drag_in_the_view_when_button_held_then_contents_stay() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    let start = window.place_before("39", 2);
    window.move_to(start);
    window.press(start);

    window.move_to(window.area().center());
    window.settle();

    assert_eq!(window.repaint_delay, Duration::MAX);
    assert!(window.has_caret_in_view());
}

#[test]
fn given_drag_above_the_view_when_button_held_then_contents_move_to_their_start() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    let area = window.area();
    let start = window.place_before("39", 2);
    window.move_to(start);
    window.press(start);
    let old = window.text("/> echo 35").pos.y;

    let above = pos2(area.center().x, area.top() - DRAG_POINTS_ABOVE_VIEW);
    window.run_frame(vec![Event::PointerMoved(above)]);
    for _ in 1..30 {
        window.run_frame(Vec::new());
    }
    let scrolled_points = window.text("/> echo 35").pos.y - old;
    assert_scrolled_by_drag_above_view(scrolled_points, 30);
    assert_eq!(window.repaint_delay, Duration::ZERO);
    let document = &window.app.document;
    let head_line = document
        .line(document.selection_head_or_caret().line)
        .unwrap()
        .to_string();
    assert!(window.has_text(&head_line), "{head_line}");

    window.run_until_idle();
    assert!(window.has_text("/> echo 0"));
    window.release(above);
    window.settle();
    let copied = window.copy_selection();
    assert!(copied.starts_with("/> echo 0\n0\n"), "{copied}");
    assert!(copied.ends_with("\n39"), "{copied}");
}

#[test]
fn given_drag_below_the_view_when_button_held_then_contents_move_to_their_end() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.press_key("Ctrl+Home");
    let start = window.place_before("/> echo 0", 3);
    window.move_to(start);
    window.press(start);

    let below = pos2(start.x, window.area().bottom() + 300.0);
    window.run_frame(vec![Event::PointerMoved(below)]);
    window.run_until_idle();
    assert!(window.has_caret_in_view());
    window.settle();
    assert_eq!(window.repaint_delay, Duration::MAX);
    window.release(below);

    let copied = window.copy_selection();
    assert!(copied.starts_with("echo 0\n0\n"), "{copied}");
    assert!(copied.ends_with("\n39\n/> "), "{copied}");
}

#[test]
fn given_drag_above_the_view_when_oldest_lines_go_then_only_the_drag_moves_the_text() {
    let mut window = window_at_start_of_full_output();
    window.press_key("Ctrl+End");
    let area = window.area();
    let start = window.place_before("999", 1);
    window.move_to(start);
    window.press(start);
    let old = window.text("990").pos.y;

    let above = pos2(area.center().x, area.top() - DRAG_POINTS_ABOVE_VIEW);
    window.app.document.push_output(Line::output("new"));
    window.run_frame(vec![Event::PointerMoved(above)]);
    for _ in 1..30 {
        window.app.document.push_output(Line::output("new"));
        window.run_frame(Vec::new());
    }

    let scrolled_points = window.text("990").pos.y - old;
    assert_scrolled_by_drag_above_view(scrolled_points, 30);
}

#[test]
fn given_selection_when_shortcuts_pressed_then_cut_paste_and_select_all() {
    let mut window = Window::new();
    window.enter("echo a");
    window.type_text("ls /bin");

    window.press_key("Ctrl+Shift+Left");
    window.press_key("Ctrl+X");
    assert_eq!(*window.clipboard.borrow(), "bin");
    assert_eq!(window.input_and_caret(), ("ls /", 4));
    window.press_key("Ctrl+V");
    window.press_key("Ctrl+V");
    assert_eq!(window.input_and_caret(), ("ls /binbin", 10));

    window.press_key("Ctrl+A");
    assert_eq!(window.selection().len(), 3);
    assert_eq!(window.copy_selection(), "/> echo a\na\n/> ls /binbin");
}

#[test]
fn given_selection_with_output_and_prompt_when_cut_then_no_text_removed_or_copied() {
    let mut window = Window::new();
    window.enter("echo a");
    window.type_text("ls");
    window.clipboard.replace("old".to_owned());
    window.press_key("Ctrl+A");

    window.press_key("Ctrl+X");

    assert_eq!(window.input_and_caret(), ("ls", 2));
    assert_eq!(*window.clipboard.borrow(), "old");
}

#[test]
fn given_text_with_control_characters_when_pasted_then_one_line_and_no_selection() {
    let mut window = Window::new();
    window.enter("echo a");
    window.type_text("ls ");
    let text = "one\r\ntwo\n\tthree\u{7}";
    window.clipboard.replace(text.to_owned());
    window.press_key("Ctrl+A");

    window.press_key("Ctrl+V");

    assert_eq!(window.input_and_caret(), ("ls one two  three", 17));
    assert!(window.selection().is_empty());
}

#[test]
fn given_absent_clipboard_when_pasted_then_message() {
    let mut window = Window::new();
    window.app.system.read_clipboard = Box::new(|| Err(io::Error::other("closed")));

    window.press_key("Ctrl+V");

    assert!(window.has_text("The clipboard is not available. Try again."));
}

#[test]
fn given_selected_output_when_its_lines_go_then_selection_of_the_text_that_is_left() {
    let mut window = Window::new();
    window.enter("echo first");
    window.enter("echo second");
    let start = window.place_before("/> echo second", 3);
    window.drag(start, window.place_before("second", 6));

    window.press_key("Enter");
    assert_eq!(window.copy_selection(), "echo second\nsecond");
    window.run_echo_commands((MAX_OUTPUT_LINES - 5) / 2);
    window.run_echo_commands(1);
    assert_eq!(window.app.document.output().len(), MAX_OUTPUT_LINES);
    assert_eq!(window.copy_selection(), "echo second\nsecond");
    window.run_echo_commands(1);
    assert_eq!(window.copy_selection(), "second");
    window.run_echo_commands(1);
    assert!(window.app.document.selected_range().is_none());
}

#[test]
fn given_selected_input_when_command_entered_then_no_selection() {
    let mut window = Window::new();
    window.type_text("ls");
    window.press_key("Shift+Left");
    assert_eq!(window.app.disabled_reason(MenuCommand::Copy), None);

    window.press_key("Enter");

    let reason = Some("Select text first.");
    assert_eq!(window.app.disabled_reason(MenuCommand::Copy), reason);
}

#[test]
fn given_menus_when_built_then_titles_and_reasons_of_the_design() {
    let mut window = Window::new();
    let titles = ["Terminal", "Session", "Selection", "Window"];
    let left = titles.map(|title| window.text(title).pos.x);
    assert!(left.is_sorted(), "{left:?}");

    let reasons = |window: &Window| -> Vec<_> {
        MenuCommand::all()
            .map(|command| window.app.disabled_reason(command))
            .collect()
    };
    let expected = [
        Some("No command is running."),
        Some("The output is empty."),
        Some("Select text in the command line first."),
        Some("Select text first."),
        None,
        None,
        Some("Click a word first."),
        None,
        None,
        None,
    ];
    assert_eq!(reasons(&window), expected);
    window.enter("echo a");
    window.type_text("ls");
    window.press_key("Shift+Home");
    assert_eq!(reasons(&window)[1..], [None; 9]);
}

#[test]
fn given_command_in_a_menu_when_clicked_then_it_runs_and_the_text_has_the_focus() {
    let mut window = Window::new();
    window.enter("echo a");
    window.type_text("ls");
    window.press_key("Home");

    window.click(window.place_before("Session", 2));
    window.click(window.place_before("Clear the output", 2));
    assert!(!window.has_text("a"));
    assert!(window.app.document.output().is_empty());
    assert_eq!(window.input_and_caret().0, "ls");
    window.type_text("x");
    assert_eq!(window.input_and_caret(), ("xls", 1));
}

#[test]
fn given_command_of_a_system_client_when_requested_then_same_result() {
    let mut window = Window::new();
    window.type_text("ls");
    for id in ["select-all", "copy"] {
        request_command(&window.ctx, id.to_owned());
        window.settle();
    }

    assert_eq!(*window.clipboard.borrow(), "/> ls");
}

#[test]
fn given_text_when_secondary_button_pressed_then_menu_of_the_selection() {
    let mut window = Window::new();
    window.enter("echo hello");
    window.drag(
        window.place_before("hello", 0),
        window.place_before("hello", 4),
    );

    window.secondary_click(window.place_before("hello", 2));
    for label in ["Cut", "Copy", "Paste", "Select all"] {
        assert!(window.has_text(label), "{label}");
    }
    window.click(window.place_before("Copy", 1));

    assert_eq!(*window.clipboard.borrow(), "hell");
    assert!(!window.has_text("Paste"));
    window.type_text("a");
    assert_eq!(window.input_and_caret(), ("a", 1));
}

#[test]
fn given_page_of_the_application_when_shortcut_pressed_then_terminal_again() {
    let mut window = Window::new();
    window.clipboard.replace("ls".to_owned());
    window.click(window.place_before("Terminal", 2));
    window.click(window.place_before("About Terminal", 2));
    assert!(
        window
            .sharp_rects(window.color(Role::SurfaceSunken))
            .is_empty()
    );

    window.press_key("Ctrl+V");

    assert_eq!(window.input_and_caret(), ("ls", 2));
    window.type_text("a");
    assert_eq!(window.input_and_caret(), ("lsa", 3));
}

#[test]
fn given_mouse_when_above_text_then_text_cursor_and_not_above_scrollbar() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    let area = window.area();

    window.move_to(area.center());
    assert_eq!(window.cursor, CursorIcon::Text);
    window.move_to(pos2(area.right() - 6.0, area.center().y));
    assert_ne!(window.cursor, CursorIcon::Text);
}

#[test]
fn given_scrollbar_when_dragged_then_contents_move_and_no_selection() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    let area = window.area();

    window.drag(
        pos2(area.right() - 6.0, area.top() + 20.0),
        pos2(area.center().x, area.center().y),
    );
    assert!(window.selection().is_empty());
    assert!(!window.has_caret_in_view());
}

#[test]
fn given_long_command_when_run_then_window_answers_and_shows_progress() {
    let root = make_directory_with_long_tree("terminal-long");
    let mut window = Window::in_directory(&root);
    window.clock_step_per_read.set(COMMAND_TIME_PER_FRAME);

    window.type_text("tree");
    window.press_key("Enter");
    assert!(window.has_text("|-- a"));
    assert!(!window.has_text("`-- c"));
    assert_eq!(window.repaint_delay, Duration::ZERO);
    assert_eq!(window.progress_bar(), None);
    window.type_text("echo end");
    assert_eq!(window.input_and_caret(), ("echo end", 8));
    window.press_key("Enter");
    assert!(!window.has_text("end"));
    let area = window.area();
    let bar = window.progress_bar().unwrap();
    assert_eq!(bar.height(), 4.0);
    assert!(area.contains_rect(bar) && bar.top() >= window.caret().bottom());

    window.press_key("Escape");
    assert!(window.has_text("tree: stopped"));
    assert!(window.has_text("end"));
    assert_eq!(window.progress_bar(), None);
    assert_eq!(window.repaint_delay, Duration::MAX);
}

#[test]
fn given_running_command_when_next_line_entered_then_no_extra_time_for_commands_in_the_frame() {
    let root = make_directory_with_long_tree("terminal-frame-time");
    let mut window = Window::in_directory(&root);
    window.type_text("tree");
    window.clock_step_per_read.set(COMMAND_TIME_PER_FRAME / 8);
    let press_enter = || key_event(Key::Enter, true, Modifiers::NONE);
    window.run_frame(vec![press_enter()]);
    let mut new_line_count_after = |events| {
        let old_line_count = window.app.document.output().len();
        window.run_frame(events);
        window.app.document.output().len() - old_line_count
    };

    let line_count_without_enter = new_line_count_after(Vec::new());
    let next_line = vec![Event::Text("echo end".to_owned()), press_enter()];
    let line_count_with_enter = new_line_count_after(next_line);

    // `Session::run` does one step also when no time is left.
    assert_eq!(line_count_with_enter, line_count_without_enter + 1);
}

#[test]
fn given_poweroff_when_entered_then_machine_stops_after_the_frame_with_the_answer() {
    let mut window = Window::new();
    // The output moves, so egui runs two passes for the frame.
    window.run_echo_commands(40);
    window.type_text("poweroff");

    window.run_frame(vec![key_event(Key::Enter, true, Modifiers::NONE)]);
    assert!(window.has_text("powering off"));
    assert_eq!(window.power_off_count.get(), 0);
    assert_eq!(window.repaint_delay, Duration::ZERO);
    window.run_frame(Vec::new());
    assert_eq!(window.power_off_count.get(), 1);
}

#[test]
fn given_new_scale_width_or_theme_when_applied_then_lines_have_new_rows() {
    let mut window = Window::new();
    let words = "word ".repeat(15);
    window.enter(&format!("echo {words}"));
    assert_eq!(window.text(&words).galley.rows.len(), 1);

    let assert_line_rows = |window: &mut Window, has_one_row: bool| {
        window.settle();
        let theme = &style::appearance(&window.ctx).theme;
        let row_height = f32::from(theme.text_metrics(TextStyle::Code).line_height);
        let line = window.text(&words);
        let row_count = line.galley.rows.len();
        assert_eq!(row_count == 1, has_one_row);
        let next = window.text("/> ").pos.y - line.pos.y;
        assert!((next - row_count as f32 * row_height).abs() < 0.05);
    };
    style::apply(&window.ctx, appearance(Base::Light, Scale::Percent200));
    assert_line_rows(&mut window, false);
    let same_size_in_points = 2.0 * SIZE_POINTS;
    window.size_pixels = same_size_in_points;
    assert_line_rows(&mut window, true);
    window.size_pixels.x /= 2.0;
    assert_line_rows(&mut window, false);
    window.size_pixels = SIZE_POINTS;
    style::apply(&window.ctx, appearance(Base::Light, Scale::Percent100));
    assert_line_rows(&mut window, true);
    let yaml = "name: x\nbase: light\ntokens:\n  \
                text.code: { size: 26, line-height: 40, weight: 400 }\n";
    let large_text = Appearance {
        settings: Settings::default(),
        theme: Theme::from_yaml(yaml).unwrap(),
    };
    style::apply(&window.ctx, large_text);
    assert_line_rows(&mut window, false);
}

#[test]
fn given_file_name_with_line_break_when_listed_then_one_line() {
    let root = make_test_directory("terminal-line-break");
    fs::write(root.join("a/y\nz"), "").unwrap();
    let mut window = Window::in_directory(&root.join("a"));

    window.enter("ls");

    let shape = window.text("y\nz");
    assert_eq!(shape.galley.rows.len(), 1);
}

#[test]
fn given_focus_on_a_different_control_when_shown_then_no_caret() {
    let mut window = Window::new();
    window.enter("echo hello");
    window.type_text("ls");
    window.press_key("Shift+Home");
    assert_eq!(window.caret_count(), 1);

    let menu_row_stop_count = 2;
    for _ in 0..menu_row_stop_count {
        window.press_key("Tab");
        assert_eq!(window.caret_count(), 0);
        // The selection stays, because the menu `Selection` acts on it.
        assert_eq!(window.selection().len(), 1);
        window.type_text("x");
        assert_eq!(window.input_and_caret().0, "ls");
    }
    window.press_key("Tab");
    assert_eq!(window.caret_count(), 1);

    window.press_key("Ctrl+Slash");
    assert_eq!(window.caret_count(), 0);
    window.press_key("Escape");
    assert_eq!(window.caret_count(), 1);
    window.click(window.place_before("Selection", 2));
    assert!(window.has_text("Select the line"));
    assert_eq!(window.caret_count(), 0);
    assert_eq!(window.selection().len(), 1);
    window.press_key("Escape");
    assert_eq!(window.caret_count(), 1);
    window.secondary_click(window.place_before("hello", 2));
    assert_eq!(window.caret_count(), 0);
    window.press_key("Escape");
}

#[test]
fn given_focus_on_a_different_control_when_text_clicked_then_typed_text_in_the_command_line() {
    let mut window = Window::new();
    window.type_text("ls");
    window.press_key("Tab");
    window.click(window.area().center());
    assert_eq!(window.caret_count(), 1);
    window.type_text("a");
    assert_eq!(window.input_and_caret().0, "lsa");
}

#[test]
fn given_shift_with_keys_when_pressed_then_selection_through_the_document() {
    let mut window = Window::new();
    window.enter("echo first one");
    window.enter("echo second");
    window.type_text("ls ab");
    let all = "/> echo first one\nfirst one\n/> echo second\nsecond\n/> ls ab";
    let steps = [
        ("Shift+Left", "b"),
        ("Ctrl+Shift+Left", "ab"),
        ("Shift+Home", "ls ab"),
        ("Shift+Home", "/> ls ab"),
        ("Shift+Left", "\n/> ls ab"),
        ("Shift+Left", "d\n/> ls ab"),
        ("Ctrl+Shift+Left", "second\n/> ls ab"),
        ("Shift+Up", "/> echo second\nsecond\n/> ls ab"),
        ("Shift+End", "\nsecond\n/> ls ab"),
        ("Shift+Right", "second\n/> ls ab"),
        ("Ctrl+Shift+Right", "\n/> ls ab"),
        ("Ctrl+Shift+Right", "/> ls ab"),
        ("Ctrl+Shift+Home", all),
        ("Shift+Left", all),
        ("Shift+Up", all),
        ("Shift+Down", "first one\n/> echo second\nsecond\n/> ls ab"),
        ("Shift+PageUp", all),
        ("Shift+PageDown", ""),
        ("Shift+Right", ""),
        ("Shift+Up", "\n/> ls ab"),
        ("Shift+Down", "ab"),
        ("Ctrl+Shift+End", ""),
    ];
    for (index, (key, expected)) in steps.into_iter().enumerate() {
        window.press_key(key);
        assert_eq!(window.copy_selection(), expected, "step {index}: {key}");
        assert_eq!(window.input_and_caret().0, "ls ab", "step {index}: {key}");
    }
    window.type_text("!");
    assert_eq!(window.input_and_caret(), ("ls ab!", 6));
}

#[test]
fn given_keys_only_when_used_then_one_line_and_one_word_of_the_output_copied() {
    let mut window = Window::new();
    window.enter("echo one two");
    window.enter("echo three");
    let run_with_command_search = |window: &mut Window, command: &str| {
        window.press_key("Ctrl+Slash");
        window.type_text(command);
        window.press_key("Enter");
    };

    for _ in 0..3 {
        window.press_key("Shift+Up");
    }
    let from_head_in_one_two = " two\n/> echo three\nthree\n/> ";
    assert_eq!(window.copy_selection(), from_head_in_one_two);
    run_with_command_search(&mut window, "select the line");
    assert_eq!(window.copy_selection(), "one two");
    window.press_key("Shift+Left");
    assert_eq!(window.copy_selection(), "one tw");
    run_with_command_search(&mut window, "select the word");
    assert_eq!(window.copy_selection(), "two");

    window.press_key("Shift+Home");
    window.press_key("Shift+Right");
    window.press_key("Shift+Right");
    window.press_key("Shift+Right");
    window.press_key("Shift+Right");
    assert_eq!(window.copy_selection(), "");
    window.type_text("x");
    assert_eq!(window.input_and_caret(), ("x", 1));
}

#[test]
fn given_long_line_when_selected_with_keys_then_row_by_row() {
    let mut window = Window::new();
    let words = "0123456789".repeat(18);
    window.enter(&format!("echo {words}"));
    let line = window.text(&words);
    assert_eq!(line.galley.rows.len(), 3);
    let row_char_count = line.galley.rows[0].char_count_excluding_newline().0;

    let caret_column = window.app.document.caret().column;
    let mut starts = Vec::new();
    for _ in 0..3 {
        window.press_key("Shift+Up");
        starts.push(window.app.document.selection_head_or_caret().column);
    }
    assert_eq!(
        starts,
        [
            2 * row_char_count + caret_column,
            row_char_count + caret_column,
            caret_column
        ]
    );
    window.press_key("Shift+Down");
    assert_eq!(
        window.app.document.selection_head_or_caret().column,
        row_char_count + caret_column
    );
}

#[test]
fn given_end_of_the_selection_outside_the_view_when_moved_then_view_shows_it() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.type_text("ls");

    window.press_key("Ctrl+Shift+Home");
    assert!(window.has_text("/> echo 0"));
    window.press_key("Shift+Down");
    assert_eq!(window.input_and_caret(), ("ls", 2));
    window.press_key("Ctrl+Shift+End");
    assert!(window.has_caret_in_view());
    let full_row_count_in_view = 18;
    window.press_key("Shift+PageUp");
    window.press_key("Shift+PageUp");
    assert_eq!(
        window.copy_selection().lines().count(),
        2 * full_row_count_in_view + 1
    );
    let head = window.selection()[0];
    assert!(window.area().contains_rect(head));
}

#[test]
fn given_selection_head_outside_the_view_when_left_pressed_then_view_shows_the_caret() {
    let mut window = Window::new();
    window.run_echo_commands(40);
    window.type_text("ls");
    window.press_key("Ctrl+Shift+Home");
    assert!(!window.has_text("39"));

    window.press_key("Left");

    assert!(window.selection().is_empty());
    assert!(window.has_caret_in_view());
    assert_eq!(window.input_and_caret(), ("ls", 1));
}

#[test]
fn given_older_output_in_the_view_when_oldest_lines_go_then_same_text_at_the_same_place() {
    let mut window = Window::new();
    window.run_echo_commands(MAX_OUTPUT_LINES / 2);
    window.turn_wheel_in_view(3.0);
    let line = "/> echo 490";
    let place = window.text(line).pos;

    window.run_echo_commands(3);
    assert_eq!(window.text(line).pos, place);
    assert_eq!(window.app.document.output().len(), MAX_OUTPUT_LINES);
}

#[test]
fn given_view_at_the_end_when_oldest_lines_go_then_view_at_the_end() {
    let mut window = window_at_start_of_full_output();
    window.press_key("Ctrl+End");

    window.run_echo_commands(3);

    assert!(window.has_caret_in_view());
}

#[test]
fn given_view_at_the_start_when_oldest_lines_go_then_oldest_line_that_is_left() {
    let mut window = window_at_start_of_full_output();

    replace_20_oldest_lines(&mut window);
    window.settle();

    assert!(window.has_text("20"));
}

#[test]
fn given_selected_command_line_when_prompt_changes_then_no_selection() {
    let root = make_test_directory("terminal-prompt");
    let mut window = Window::in_directory(&root);
    window.type_text("ls");
    window.press_key("Shift+Home");
    assert_eq!(window.app.disabled_reason(MenuCommand::Copy), None);

    window.app.session.queue_command_line("cd a".to_owned());
    window.settle();

    let reason = Some("Select text first.");
    assert_eq!(window.app.disabled_reason(MenuCommand::Copy), reason);
    assert_eq!(window.input_and_caret().0, "ls");
}

#[test]
fn given_time_for_commands_when_compared_then_not_longer_than_one_frame() {
    let frame = Duration::from_millis(16);
    assert!(COMMAND_TIME_PER_FRAME <= frame);
}
