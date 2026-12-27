use std::cell::Cell;
use std::collections::HashSet;
use std::path::Path;
use std::rc::Rc;
use std::{fs, mem};

use egui::epaint::{ClippedShape, TextShape};
use egui::{
    Event, Key, Modifiers, MouseWheelSource, MouseWheelUnit, Order, PointerButton, Pos2, RawInput,
    Response, Sense, Shape, Stroke, StrokeKind, TouchPhase, Vec2, pos2, vec2,
};
use muffin_settings::{Action, Choice, MenuBarItem, Scale, Shortcut};
use muffin_theme::{Base, Focus, Length, Role, TextStyle, Theme};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::writing::{TextKind, violations};
use muffin_ui::{focus_ring, runtime, text};

use super::*;

const WIDE: Vec2 = vec2(1000.0, 2400.0);
const MEDIUM: Vec2 = vec2(600.0, 800.0);
const NARROW: Vec2 = vec2(400.0, 800.0);

const WIDE_SIDEBAR_WIDTH: f32 = 240.0;
const MIN_SIDEBAR_WIDTH: f32 = 168.0;
const PAGE_PADDING: f32 = 16.0;
const GAP: f32 = 8.0;
const ROW_HEIGHT: f32 = 28.0;
const MENU_ROW_HEIGHT: f32 = 28.0;
const TOOLBAR_HEIGHT: f32 = 36.0;
const SIDEBAR_BUTTON: Pos2 = pos2(
    GAP + ROW_HEIGHT / 2.0,
    MENU_ROW_HEIGHT + TOOLBAR_HEIGHT / 2.0,
);

const PAGE_WIDTH: f32 = page::MAX_PAGE_WIDTH as f32;
const CONTROL_WIDTH: f32 = page::CONTROL_WIDTH as f32;
const SHORTCUT_SELECT_WIDTH: f32 = page::SHORTCUT_SELECT_WIDTH as f32;
const RESET_BUTTON_WIDTH: f32 = page::RESET_BUTTON_WIDTH as f32;
const MOVE_BUTTON_WIDTH: f32 = page::MOVE_BUTTON_WIDTH as f32;
const WIDE_PAGE_RIGHT: f32 = WIDE_SIDEBAR_WIDTH + PAGE_PADDING + PAGE_WIDTH;
const WIDE_CONTROLS_RIGHT: f32 = WIDE_PAGE_RIGHT - RESET_BUTTON_WIDTH - GAP;

const REFUSED_SUPER_F: &str =
    "Super+F is the shortcut of \"Fill the workspace\". This command keeps Super+Q.";

struct Window {
    ctx: Context,
    files: Files,
    app: SettingsApp,
    announced_count: Rc<Cell<usize>>,
    received_count: usize,
    size_pixels: Vec2,
    has_focus: bool,
    shapes: Vec<ClippedShape>,
    time_secs: f64,
}

fn empty_files(test: &str) -> Files {
    let base = std::env::var_os("TEST_TMPDIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let directory = base.join(format!("settings-app-{test}"));
    let _ = fs::remove_dir_all(&directory);
    let themes_directory = directory.join("themes");
    fs::create_dir_all(&themes_directory).unwrap();
    Files {
        settings_file: directory.join("settings.yaml"),
        themes_directory,
    }
}

impl Window {
    fn new(test: &str, size_points: Vec2) -> Self {
        Self::open(empty_files(test), None, size_points)
    }

    fn open(files: Files, opened_setting: Option<&str>, size_points: Vec2) -> Self {
        let ctx = Context::default();
        let appearance = ThemeSource::new(&files.settings_file, &files.themes_directory).load();
        let size_pixels = size_points * appearance.scale().factor();
        style::apply(&ctx, appearance);
        runtime::prepare_input(&ctx);
        let announced_count = Rc::new(Cell::new(0));
        let count = Rc::clone(&announced_count);
        let opened_setting = opened_setting.map(|key| key.parse().unwrap());
        let app = SettingsApp::new(files.clone(), opened_setting, move || {
            count.set(count.get() + 1);
            Ok(())
        });
        let mut window = Self {
            ctx,
            files,
            app,
            announced_count,
            received_count: 0,
            size_pixels,
            has_focus: true,
            shapes: Vec::new(),
            time_secs: 1.0,
        };
        window.settle();
        window
    }

    fn run_frame(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / 60.0;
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
        output.drop_without_applying_deltas();
        if self.received_count != self.announced_count.get() {
            self.received_count = self.announced_count.get();
            self.receive_announcement();
        }
    }

    fn receive_announcement(&self) {
        let source = ThemeSource::new(&self.files.settings_file, &self.files.themes_directory);
        style::apply(&self.ctx, source.load());
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.run_frame(Vec::new());
        }
    }

    fn write_settings_file(&self, text: &str) {
        fs::write(&self.files.settings_file, text).unwrap();
    }

    fn change_from_other_program(&mut self, settings_text: &str) {
        self.write_settings_file(settings_text);
        self.receive_announcement();
        self.settle();
    }

    fn leave_and_come_back(&mut self, while_away: impl FnOnce(&Self)) {
        self.has_focus = false;
        self.settle();
        while_away(self);
        self.has_focus = true;
        self.settle();
    }

    fn make_settings_file_unwritable(&mut self) -> PathBuf {
        let directory = self.files.settings_file.with_file_name("absent");
        let settings = self.stored();
        self.app.store = Store::new(directory.join("settings.yaml"), || Ok(()));
        self.app.store.take_announced_settings(settings);
        directory
    }

    fn make_announcements_fail(&mut self) {
        let file = self.files.settings_file.clone();
        self.app.store = Store::new(file, || Err(io::Error::other("no compositor")));
    }

    fn problem_message(&self) -> Option<String> {
        match &self.app.last_change_problem {
            Some(ChangeProblem::NotApplied { error, .. }) => Some(error.user_message()),
            _ => None,
        }
    }

    fn press(&mut self, keys: &str) {
        for pressed in [true, false] {
            self.run_frame(vec![key_event(keys, pressed)]);
        }
        self.settle();
    }

    fn type_letter(&mut self, letter: &str) {
        let key = letter.to_uppercase();
        self.run_frame(vec![key_event(&key, true), Event::Text(letter.to_owned())]);
        self.run_frame(vec![key_event(&key, false)]);
        self.settle();
    }

    fn click(&mut self, position: Pos2) {
        self.run_frame(vec![Event::PointerMoved(position - Vec2::splat(3.0))]);
        self.run_frame(vec![Event::PointerMoved(position)]);
        for pressed in [true, false] {
            self.run_frame(vec![mouse_button_event(position, pressed)]);
        }
        self.settle();
    }

    fn point_in_page(&self) -> Pos2 {
        pos2(self.size_pixels.x * 0.75, self.size_pixels.y - 10.0)
    }

    fn turn_wheel_up(&mut self, lines: f32) {
        self.run_frame(vec![Event::PointerMoved(self.point_in_page())]);
        self.run_frame(vec![Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, lines),
            phase: TouchPhase::Move,
            source: MouseWheelSource::Wheel,
            modifiers: Modifiers::NONE,
        }]);
        self.settle();
    }

    fn turn_wheel_down(&mut self, lines: f32) {
        self.turn_wheel_up(-lines);
    }

    #[track_caller]
    fn click_text(&mut self, text: &str) {
        let rect = self.text_rect(text);
        self.click(rect.center());
    }

    fn visible_texts(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    #[track_caller]
    fn last_text(&self, text: &str) -> &TextShape {
        self.visible_texts()
            .filter(|shape| shape.galley.text() == text)
            .last()
            .unwrap_or_else(|| panic!("no text {text:?}"))
    }

    fn has_text(&self, text: &str) -> bool {
        self.visible_texts()
            .any(|shape| shape.galley.text() == text)
    }

    #[track_caller]
    fn text_rect(&self, text: &str) -> Rect {
        let shape = self.last_text(text);
        Rect::from_min_size(shape.pos, shape.galley.size())
    }

    fn scale_factor(&self) -> f32 {
        style::appearance(&self.ctx).scale().factor()
    }

    #[track_caller]
    fn control_center(&self, label: &str) -> Pos2 {
        let x = WIDE_CONTROLS_RIGHT - CONTROL_WIDTH / 2.0;
        pos2(x, self.text_rect(label).center().y)
    }

    #[track_caller]
    fn reset_button(&self, label: &str) -> Pos2 {
        let x = WIDE_PAGE_RIGHT - RESET_BUTTON_WIDTH / 2.0;
        pos2(x, self.text_rect(label).center().y)
    }

    #[track_caller]
    fn key_select(&self, label: &str) -> Pos2 {
        let x = WIDE_CONTROLS_RIGHT - SHORTCUT_SELECT_WIDTH / 2.0;
        pos2(x, self.text_rect(label).center().y)
    }

    fn end_zone_item_y(&self, index: u8) -> f32 {
        let title_y = self.text_rect("Menu bar items at the end").center().y;
        title_y + f32::from(index + 1) * (ROW_HEIGHT + GAP)
    }

    fn section_rect(&self, section: Section) -> Option<Rect> {
        let mut rows = self.app.section_list.visible_rows().iter();
        rows.find(|(row, _)| *row == section).map(|(_, rect)| *rect)
    }

    fn setting_of_reset_command(&mut self) -> Option<String> {
        self.click_text("Setting");
        let name = self.visible_texts().find_map(|text| {
            let label = text.galley.text().strip_prefix("Reset \"")?;
            label.strip_suffix('"').map(ToOwned::to_owned)
        });
        self.press("Escape");
        name
    }

    #[track_caller]
    fn reset_all_with_the_keyboard(&mut self) {
        self.press("Ctrl+Slash");
        for letter in ["r", "e", "s", "e", "t"] {
            self.type_letter(letter);
        }
        self.run_frame(vec![Event::Text(" all".to_owned())]);
        self.settle();
        self.press("Enter");
        assert!(self.has_text("Reset all settings?"));
        self.press("Tab");
        self.press("Space");
        assert!(!self.has_text("Reset all settings?"));
        assert_eq!(self.stored(), Settings::default());
    }

    fn select_super_f_to_close_windows(&mut self) {
        self.click(self.key_select("Close the window"));
        self.type_letter("f");
        self.press("Enter");
    }

    fn focused_control(&self) -> Option<Response> {
        let id = self.ctx.memory(|memory| memory.focused())?;
        self.ctx.read_response(id)
    }

    #[track_caller]
    fn focused_rect(&self) -> Rect {
        self.focused_control()
            .expect("no control has the focus")
            .rect
    }

    #[track_caller]
    fn check_focus_at(&self, position: Pos2) {
        let focused = self.focused_rect();
        assert!(
            focused.contains(position),
            "{position:?} is not in {focused:?}"
        );
    }

    #[track_caller]
    fn check_focus_visible(&self, case: &str) {
        let control = self
            .focused_control()
            .unwrap_or_else(|| panic!("{case}: no focus"));
        let is_scroll_view = control.sense == Sense::focusable_noninteractive();
        if is_scroll_view {
            self.check_ring_inside(control.rect, case);
        } else {
            self.check_control_visible(control.rect, case);
        }
    }

    #[track_caller]
    fn check_control_visible(&self, control: Rect, case: &str) {
        let parts = self.shapes.iter().filter(|shape| {
            let part = shape.shape.visual_bounding_rect();
            part.is_positive() && control.expand(1.0).contains_rect(part)
        });
        // A part can have a smaller clip rectangle than the view of the page.
        let clip_rects = parts.map(|shape| shape.clip_rect);
        let view = clip_rects.max_by(|a, b| a.height().total_cmp(&b.height()));
        let view = view.unwrap_or_else(|| panic!("{case}: {control:?} is not visible"));
        let ring = control.expand(focus_ring::outset(&self.ctx)).y_range();
        let visible_height = view.y_range().intersection(ring).span();
        // In a view that is lower than the control and its ring, they fill the full height.
        let has_height = visible_height > ring.span().min(view.height()) - 0.6;
        let has_width = view.left() < control.left() + 0.6 && control.right() < view.right() + 0.6;
        assert!(
            has_height && has_width,
            "{case}: {control:?} is not in {view:?}"
        );
    }

    #[track_caller]
    fn check_ring_inside(&self, view: Rect, case: &str) {
        let appearance = style::appearance(&self.ctx);
        let color = appearance.color(Role::AccentBorder, Focus::Focused);
        let line = Stroke::new(appearance.length(Length::LineFocus), color);
        let window = self.ctx.content_rect();
        // The rectangles have small rounding errors at some scales.
        let contains = |outer: Rect, inner| outer.expand(0.1).contains_rect(inner);
        // `docs/design/behaviors/focus.md` puts this ring inside the edge, without a gap.
        let has_ring = self.shapes.iter().any(|shape| match &shape.shape {
            Shape::Rect(ring) => {
                (ring.stroke, ring.stroke_kind) == (line, StrokeKind::Inside)
                    && contains(ring.rect, view)
                    && contains(view, ring.rect)
                    && contains(shape.clip_rect.intersect(window), ring.rect)
            }
            _ => false,
        });
        assert!(
            has_ring,
            "{case}: the scroll view {view:?} has no full ring"
        );
    }

    fn stored(&self) -> Settings {
        let loaded = Settings::load(&self.files.settings_file).unwrap();
        assert_eq!(loaded.refused, []);
        loaded.settings
    }

    fn stored_shortcut(&self, action: Action) -> String {
        self.stored().shortcuts.get(action).to_string()
    }

    #[track_caller]
    fn check_text(&self, words: &str, style: TextStyle, role: Role) {
        let shape = self.last_text(words);
        let format = &shape.galley.job.sections[0].format;
        let expected = text::format(&self.ctx, style, role);
        assert_eq!(format.font_id, expected.font_id, "{words}");
        assert_eq!(format.line_height, expected.line_height, "{words}");
        let color = shape.override_text_color.unwrap_or(format.color);
        assert_eq!(color, expected.color, "{words}");
    }

    #[track_caller]
    fn smallest_outline_around(&self, position: Pos2) -> Rect {
        let rects = self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Rect(rect) if rect.rect.contains(position) => Some(rect.rect),
            _ => None,
        });
        rects.min_by(|a, b| a.area().total_cmp(&b.area())).unwrap()
    }
}

fn point_in_toggle(y: f32) -> Pos2 {
    pos2(300.0, y)
}

fn move_up_button(y: f32) -> Pos2 {
    let down_button_left = WIDE_PAGE_RIGHT - MOVE_BUTTON_WIDTH;
    pos2(down_button_left - GAP - MOVE_BUTTON_WIDTH / 2.0, y)
}

fn move_down_button(y: f32) -> Pos2 {
    pos2(WIDE_PAGE_RIGHT - MOVE_BUTTON_WIDTH / 2.0, y)
}

fn mouse_button_event(position: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

fn key_event(keys: &str, pressed: bool) -> Event {
    let (modifiers, key) = keys.rsplit_once('+').unwrap_or(("", keys));
    let is_ctrl = modifiers.contains("Ctrl");
    Event::Key {
        key: Key::from_name(key).unwrap(),
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers {
            ctrl: is_ctrl,
            command: is_ctrl,
            shift: modifiers.contains("Shift"),
            ..Modifiers::NONE
        },
    }
}

#[test]
fn given_each_section_when_opened_then_page_with_each_setting_of_it() {
    let mut window = Window::new("sections", WIDE);
    let mut keys = Vec::new();

    for section in Section::ALL {
        window.click_text(section.label());

        for key in section.keys() {
            assert!(window.has_text(&page::row_label(key)), "{key}");
            keys.push(key);
        }
        let reset_count = window
            .visible_texts()
            .filter(|text| text.galley.text() == "Reset")
            .count();
        let accent_row_count = usize::from(section == Section::Appearance);
        let row_count = section.keys().count() + accent_row_count;
        assert_eq!(reset_count, row_count, "{section:?}");
    }
    assert_eq!(keys.len(), SettingKey::all().count());
}

#[test]
fn given_theme_select_when_option_selected_then_stored_and_new_look() {
    let mut window = Window::new("theme", WIDE);
    let select = window.control_center("Theme");

    window.click(select);
    window.click_text("Dark");

    assert_eq!(window.stored().theme.as_str(), "dark");
    assert_eq!(window.announced_count.get(), 1);
    window.check_text("Theme", TextStyle::Body, Role::Text);
    let dark = Theme::built_in(Base::Dark);
    assert_eq!(style::appearance(&window.ctx).theme, dark);
}

#[test]
fn given_controls_of_each_kind_when_used_then_stored_immediately() {
    let mut window = Window::new("kinds", WIDE);
    window.click_text("Notifications");

    window.click(window.control_center("Corner for notifications"));
    window.click_text("Top right");
    window.click_text("Quiet mode");
    let time = window.control_center("Time of a notification");
    let slider_left = WIDE_CONTROLS_RIGHT - CONTROL_WIDTH;
    window.click(pos2(slider_left + 1.0, time.y));

    let settings = window.stored();
    assert_eq!(settings.notification_corner.id(), "top-right");
    assert!(settings.is_quiet_mode_on);
    assert_eq!(settings.notification_duration.get(), 2);
    assert!(window.has_text("2 s"));
    assert_eq!(window.announced_count.get(), 3);

    window.click(window.control_center("Number of visible notifications"));
    assert_ne!(window.stored().max_visible_notifications.get(), 3);
}

#[test]
fn given_keyboard_when_tab_used_then_each_control_changes_without_mouse() {
    let mut window = Window::open(empty_files("keyboard"), Some("notification.corner"), WIDE);
    window.check_focus_at(window.control_center("Corner for notifications"));

    window.press("Right");
    assert_eq!(window.stored().notification_corner.id(), "bottom-right");
    window.press("Tab");
    window.check_focus_at(window.reset_button("Corner for notifications"));
    window.press("Tab");
    window.press("Right");
    assert_eq!(window.stored().notification_duration.get(), 7);
    // `Tab` goes to `Reset`, to the next slider, past its disabled `Reset`, and to the
    // toggle.
    for _ in 0..3 {
        window.press("Tab");
    }
    window.press("Space");
    assert!(window.stored().is_quiet_mode_on);
}

#[test]
fn given_changed_setting_when_reset_then_default_and_focus_on_its_control() {
    let mut window = Window::open(empty_files("reset"), Some("scale"), WIDE);
    window.press("Right");
    assert_eq!(window.stored().scale, Scale::Percent125);
    window.press("Left");
    let count = window.announced_count.get();

    window.click(window.reset_button("Global scale"));
    assert_eq!(window.announced_count.get(), count);

    window.click_text("Date and time");
    window.click(window.control_center("Time format"));
    window.click_text("12 hours");
    window.click(window.control_center("Date format"));
    window.click_text("2026-12-23");
    window.press("Tab");
    window.check_focus_at(window.reset_button("Date format"));
    window.press("Space");
    let settings = window.stored();
    assert_eq!(settings.date_format, Settings::default().date_format);
    assert_eq!(settings.time_format.id(), "12-hours");
    window.check_focus_at(window.control_center("Date format"));

    window.click(window.reset_button("Time format"));
    assert_eq!(window.stored(), Settings::default());
    window.check_focus_at(window.control_center("Date format"));
}

#[test]
fn given_setting_menu_when_reset_started_then_last_used_setting_has_its_default() {
    let mut window = Window::new("menu", WIDE);
    window.click_text("Setting");
    window.click_text("Reset");
    assert_eq!(window.announced_count.get(), 0);
    window.press("Escape");

    window.click_text("Motion");
    window.click_text("Reduce motion");
    window.click_text("Desktop");
    window.click_text("Hint on an empty workspace");
    window.click_text("Setting");
    window.click_text("Reset \"Hint on an empty workspace\"");

    let settings = window.stored();
    assert!(settings.shows_workspace_hint);
    assert!(settings.is_motion_reduced);
    window.check_focus_at(window.text_rect("Hint on an empty workspace").center());
}

#[test]
fn given_focus_in_a_different_row_when_setting_used_then_menu_acts_on_it() {
    let mut window = Window::new("last-setting", WIDE);
    window.click_text("Notifications");
    window.click(window.control_center("Corner for notifications"));
    window.click_text("Top right");

    window.click_text("Quiet mode");
    window.click_text("Setting");
    window.press("Escape");
    window.check_focus_at(window.control_center("Corner for notifications"));
    window.click_text("Setting");
    window.click_text("Reset \"Quiet mode\"");
    let settings = window.stored();
    assert!(!settings.is_quiet_mode_on);
    assert_eq!(settings.notification_corner.id(), "top-right");
    window.check_focus_at(window.text_rect("Quiet mode").center());
}

#[test]
fn given_setting_used_when_focus_comes_to_a_different_row_then_menu_acts_on_that_row() {
    let files = empty_files("focus-is-use");
    let mut window = Window::open(files, Some("notification.quiet-mode"), WIDE);

    window.press("Shift+Tab");

    let name = window.setting_of_reset_command();
    assert_eq!(name.as_deref(), Some("Number of visible notifications"));
}

#[test]
fn given_control_when_pressed_without_a_change_then_menu_acts_on_its_setting() {
    let mut window = Window::new("press-is-use", WIDE);
    window.click_text("Notifications");
    window.click(window.control_center("Corner for notifications"));
    window.press("Escape");
    window.click_text("Quiet mode");

    window.click(window.control_center("Corner for notifications"));
    window.press("Escape");

    let name = window.setting_of_reset_command();
    assert_eq!(name.as_deref(), Some("Corner for notifications"));
}

#[test]
fn given_setting_used_when_section_opened_then_menu_acts_on_no_setting_until_the_next_use() {
    let mut window = Window::new("section-ends-use", WIDE);
    window.click_text("Notifications");
    window.click(window.control_center("Corner for notifications"));
    window.press("Escape");

    window.click_text("Motion");
    assert_eq!(window.setting_of_reset_command(), None);
    window.click_text("Notifications");
    assert_eq!(window.setting_of_reset_command(), None);
    window.press("Tab");
    window.check_focus_at(window.control_center("Corner for notifications"));
    let name = window.setting_of_reset_command();
    assert_eq!(name.as_deref(), Some("Corner for notifications"));
}

fn index_in_end_zone(window: &Window, item: MenuBarItem) -> Option<usize> {
    let items = window.stored().menu_bar_end;
    items.as_slice().iter().position(|found| *found == item)
}

#[test]
fn given_no_used_item_when_zone_opened_then_menu_moves_the_item_with_the_focus() {
    let mut window = Window::open(empty_files("first-item"), Some("menu-bar.end"), WIDE);
    let index = index_in_end_zone;

    window.click_text("Selection");
    window.click_text("Move down");
    assert_eq!(index(&window, MenuBarItem::KeyboardLayout), Some(1));
    window.click_text("Selection");
    window.click_text("Move up");
    assert_eq!(index(&window, MenuBarItem::KeyboardLayout), Some(0));
}

#[test]
fn given_focus_on_a_different_item_when_item_used_then_menu_moves_it() {
    let mut window = Window::open(empty_files("last-item"), Some("menu-bar.end"), WIDE);
    let index = index_in_end_zone;
    window.click(move_down_button(window.end_zone_item_y(2)));
    assert_eq!(index(&window, MenuBarItem::Sound), Some(3));
    window.click_text("Selection");
    window.click_text("Move down");

    assert_eq!(index(&window, MenuBarItem::Sound), Some(4));
    assert_eq!(index(&window, MenuBarItem::KeyboardLayout), Some(0));
    window.check_focus_at(point_in_toggle(window.end_zone_item_y(4)));

    // `Reset` moves the focus to the first item. The user did not do that, so the commands
    // act on the same item as before.
    window.press("Tab");
    while window.focused_rect().top() > window.end_zone_item_y(0) - 20.0 {
        window.press("Shift+Tab");
    }
    window.check_focus_at(window.reset_button("Menu bar items at the end"));
    window.click(move_up_button(window.end_zone_item_y(4)));
    window.press("Space");
    assert_eq!(window.stored(), Settings::default());
    window.check_focus_at(point_in_toggle(window.end_zone_item_y(0)));
    window.click_text("Selection");
    window.click_text("Move down");
    assert_eq!(index(&window, MenuBarItem::Sound), Some(3));

    window.click_text("Motion");
    window.click_text("Menu bar");
    window.click_text("Selection");
    window.click_text("Move down");
    assert_eq!(index(&window, MenuBarItem::Sound), Some(3));
}

#[test]
fn given_item_used_when_focus_comes_back_from_the_sections_then_menu_moves_the_focused_item() {
    let mut window = Window::open(empty_files("item-after-list"), Some("menu-bar.start"), WIDE);
    window.click(move_down_button(window.end_zone_item_y(2)));
    window.press("Shift+Tab");
    window.check_focus_at(window.text_rect("Menu bar").center());
    window.press("Tab");
    window.click_text("Selection");
    window.click_text("Move down");
    let items = window.stored().menu_bar_start;
    assert_eq!(
        items.as_slice(),
        [MenuBarItem::Workspaces, MenuBarItem::Launcher]
    );
}

#[test]
fn given_focus_on_reset_when_setting_gets_its_default_then_focus_on_its_control() {
    type Change = fn(&mut Window);
    let changes: [(&str, Change); 5] = [
        ("key", |window| window.press("Space")),
        ("mouse", |window| window.click_text("Quiet mode")),
        ("dialog", Window::reset_all_with_the_keyboard),
        ("menu", |window| {
            window.click_text("Setting");
            window.click_text("Reset \"Quiet mode\"");
        }),
        ("program", |window| window.change_from_other_program("")),
    ];
    for (name, change) in changes {
        let files = empty_files(&format!("focus-reset-{name}"));
        let mut window = Window::open(files, Some("notification.quiet-mode"), WIDE);
        window.press("Space");
        window.press("Tab");
        window.check_focus_at(window.reset_button("Quiet mode"));

        change(&mut window);

        assert_eq!(window.stored(), Settings::default(), "{name}");
        window.check_focus_at(window.text_rect("Quiet mode").center());
        window.press("Space");
        assert!(window.stored().is_quiet_mode_on, "{name}");
    }
}

#[test]
fn given_focus_on_reset_of_accent_when_accent_gets_its_default_then_focus_on_its_select() {
    let mut window = Window::new("focus-reset-accent", WIDE);
    window.click(window.control_center("Accent"));
    window.click_text("Sage");
    window.press("Tab");
    window.check_focus_at(window.reset_button("Accent"));
    window.press("Space");
    window.check_focus_at(window.control_center("Accent"));

    window.press("Down");
    window.press("Tab");
    window.check_focus_at(window.reset_button("Accent"));
    window.change_from_other_program("theme: dark\n");
    window.check_focus_at(window.control_center("Accent"));
}

#[test]
fn given_focus_on_reset_of_shortcut_when_reset_then_focus_on_select_of_modifiers() {
    let opened_setting = Some("shortcut.close-window");
    let mut window = Window::open(empty_files("focus-reset-shortcut"), opened_setting, WIDE);
    window.press("Tab");
    window.type_letter("f");
    window.press("Tab");
    window.check_focus_at(window.reset_button("Close the window"));
    window.press("Space");
    let key = window.key_select("Close the window");
    window.check_focus_at(key - vec2(SHORTCUT_SELECT_WIDTH + GAP, 0.0));
}

#[test]
fn given_focus_on_a_move_button_when_item_removed_then_focus_on_its_toggle() {
    let mut window = Window::open(empty_files("move-toggle"), Some("menu-bar.end"), WIDE);
    window.press("Tab");
    window.check_focus_at(move_down_button(window.end_zone_item_y(0)));
    window.click(point_in_toggle(window.end_zone_item_y(0)));
    let items = window.stored().menu_bar_end;
    assert!(!items.as_slice().contains(&MenuBarItem::KeyboardLayout));
    let row = window
        .text_rect(MenuBarItem::KeyboardLayout.label())
        .center()
        .y;
    window.check_focus_at(point_in_toggle(row));
}

#[test]
fn given_focus_on_move_up_when_other_move_makes_item_the_first_one_then_focus_on_move_down() {
    let mut window = Window::open(empty_files("move-neighbor"), Some("menu-bar.end"), WIDE);
    for _ in 0..3 {
        window.press("Tab");
    }
    window.check_focus_at(move_up_button(window.end_zone_item_y(1)));
    window.click(move_down_button(window.end_zone_item_y(0)));
    window.check_focus_at(move_down_button(window.end_zone_item_y(0)));

    window.click_text("Selection");
    window.click_text("Move down");
    let items = window.stored().menu_bar_end;
    assert_eq!(items.as_slice()[2], MenuBarItem::KeyboardLayout);
}

#[test]
fn given_focus_on_move_up_when_all_reset_makes_item_the_first_one_then_focus_on_move_down() {
    let mut window = Window::open(empty_files("move-reset-all"), Some("menu-bar.end"), WIDE);
    window.press("Tab");
    window.press("Space");
    window.press("Shift+Tab");
    window.check_focus_at(move_up_button(window.end_zone_item_y(1)));
    window.reset_all_with_the_keyboard();
    window.check_focus_at(move_down_button(window.end_zone_item_y(0)));
}

#[test]
fn given_focus_on_a_move_button_when_all_reset_removes_the_item_then_focus_on_its_toggle() {
    let mut window = Window::open(empty_files("move-reset-absent"), Some("menu-bar.end"), WIDE);
    let row = window.text_rect(MenuBarItem::Launcher.label()).center().y;
    window.click(point_in_toggle(row));
    while window.focused_rect().center().y < row - 10.0 {
        window.press("Tab");
    }
    window.press("Tab");
    window.check_focus_at(move_up_button(row));
    window.reset_all_with_the_keyboard();
    window.check_focus_at(point_in_toggle(row));
}

#[test]
fn given_focus_in_the_page_when_section_opened_then_focus_on_its_row_in_the_list() {
    let mut window = Window::open(empty_files("focus-section"), Some("motion.reduce"), WIDE);
    window.click_text("Desktop");
    window.check_focus_at(window.text_rect("Desktop").center());
    window.press("Down");
    assert!(window.has_text("Menu row of a window"));
    window.check_focus_at(window.text_rect("Menus").center());
}

#[test]
fn given_narrow_window_when_sidebar_and_page_replace_each_other_then_focus_not_lost() {
    let mut window = Window::open(empty_files("focus-narrow"), Some("motion.reduce"), NARROW);
    window.click(SIDEBAR_BUTTON);
    assert!(!window.has_text("Reduce motion"));
    assert!(window.focused_control().is_some());
    window.click_text("Desktop");
    assert!(window.has_text("Hint on an empty workspace"));
    assert!(window.focused_control().is_some());
}

#[test]
fn given_focus_on_theme_select_when_selected_theme_refused_then_focus_stays() {
    let files = empty_files("focus-theme");
    let theme = files.themes_directory.join("garden.yaml");
    fs::write(&theme, "name: Garden\nbase: light\naccent: sage\n").unwrap();
    fs::write(&files.settings_file, "theme: garden\n").unwrap();
    let mut window = Window::open(files, Some("theme"), WIDE);
    fs::write(&theme, "- a list\n").unwrap();
    window.receive_announcement();
    window.settle();
    window.check_focus_at(window.control_center("Theme"));
    window.press("Up");
    assert_eq!(window.stored().theme.as_str(), "dark");
}

#[test]
fn given_changed_settings_when_all_reset_then_defaults_only_after_confirmation() {
    let mut window = Window::new("reset-all", WIDE);
    window.click(window.control_center("Theme"));
    window.click_text("Dark");
    window.click_text("Motion");
    window.click_text("Reduce motion");

    window.click_text("Setting");
    window.click_text("Reset all settings…");
    assert!(window.has_text("Reset all settings?"));
    window.press("Escape");
    assert!(!window.has_text("Reset all settings?"));
    assert!(window.stored().is_motion_reduced);

    window.click_text("Setting");
    window.click_text("Reset all settings…");
    // The focus of a dialog with a danger button starts on `Cancel`.
    window.press("Tab");
    window.press("Space");
    assert!(!window.has_text("Reset all settings?"));
    assert_eq!(window.stored(), Settings::default());
    let light = Theme::built_in(Base::Light);
    assert_eq!(style::appearance(&window.ctx).theme, light);
}

#[test]
fn given_accent_when_selected_then_custom_theme_with_base_and_hue() {
    let mut window = Window::new("accent", WIDE);
    let custom = window.files.themes_directory.join("custom.yaml");
    for (base, accent, text) in [
        (None, "Sage", "name: Custom\nbase: light\naccent: sage\n"),
        (
            Some("Dark"),
            "Sky",
            "name: Custom\nbase: dark\naccent: sky\n",
        ),
        (None, "Rose", "name: Custom\nbase: dark\naccent: rose\n"),
    ] {
        if let Some(base) = base {
            window.click(window.control_center("Theme"));
            window.click_text(base);
        }
        window.click(window.control_center("Accent"));
        window.click_text(accent);

        assert_eq!(fs::read_to_string(&custom).unwrap(), text);
        assert_eq!(window.stored().theme.as_str(), "custom");
        assert!(window.has_text("Custom"));
        let theme = Theme::from_yaml(text).unwrap();
        assert_eq!(style::appearance(&window.ctx).theme, theme);
    }

    window.click(window.reset_button("Accent"));
    let text = "name: Custom\nbase: dark\naccent: peach\n";
    assert_eq!(fs::read_to_string(&custom).unwrap(), text);
}

fn refused_theme_message(label: &str) -> String {
    format!("The system refuses the theme \"{label}\". Use a disk with a correct file for it.")
}

#[test]
fn given_theme_files_when_listed_then_valid_ones_selectable_and_violations_shown() {
    let files = empty_files("theme-files");
    let broken = "name: Broken\nbase: dark\ntokens:\n  color.text: slate-800\n";
    for (name, text) in [
        ("broken", broken),
        ("garden", "name: Garden\nbase: light\naccent: sage\n"),
        ("light", "name: Hidden\nbase: dark\n"),
        ("text", "- a list\n"),
        (
            "violet",
            "name: Violet\nbase: light\ntokens:\n  color.accent: slate-300\n",
        ),
    ] {
        fs::write(files.themes_directory.join(format!("{name}.yaml")), text).unwrap();
    }
    fs::write(files.themes_directory.join("notes.txt"), "no theme").unwrap();
    fs::write(&files.settings_file, "theme: absent\n").unwrap();
    let mut window = Window::open(files, Some("theme"), WIDE);

    for theme in ["Broken", "absent", "text"] {
        let message = refused_theme_message(theme);
        window.check_text(&message, TextStyle::Caption, Role::DangerText);
    }
    let violations = Theme::from_yaml(broken).unwrap_err().to_string();
    for line in violations.lines() {
        window.check_text(line, TextStyle::Caption, Role::TextMuted);
    }
    assert!(!window.has_text("Hidden"));

    window.press("Down");
    assert_eq!(window.stored().theme.as_str(), "garden");
    window.press("Down");
    assert_eq!(window.stored().theme.as_str(), "violet");
    assert!(window.has_text("Other"));
    window.click(window.control_center("Theme"));
    window.click_text("Broken");
    assert_eq!(window.stored().theme.as_str(), "violet");
}

#[test]
fn given_shortcut_when_key_typed_then_new_shortcut() {
    let mut window = Window::open(empty_files("shortcut"), Some("shortcut.close-window"), WIDE);
    window.press("Tab");
    window.check_focus_at(window.key_select("Close the window"));

    window.type_letter("w");
    assert_eq!(window.stored_shortcut(Action::CloseWindow), "Super+W");

    window.click(window.reset_button("Close the window"));
    assert_eq!(window.stored(), Settings::default());
}

#[test]
fn given_shortcut_of_other_action_when_selected_then_message_and_old_value() {
    let mut window = Window::open(empty_files("conflict"), Some("shortcut.close-window"), WIDE);
    window.press("Tab");
    window.type_letter("f");

    window.check_text(REFUSED_SUPER_F, TextStyle::Caption, Role::DangerText);
    assert_eq!(window.stored(), Settings::default());
    assert_eq!(window.announced_count.get(), 0);
}

#[test]
fn given_refused_key_when_modifiers_changed_then_shortcut_with_that_key() {
    let files = empty_files("conflict-modifiers");
    let mut window = Window::open(files, Some("shortcut.close-window"), WIDE);
    window.press("Tab");
    window.type_letter("f");

    window.press("Shift+Tab");
    window.press("End");
    window.press("Down");

    assert_eq!(window.stored_shortcut(Action::CloseWindow), "Super+Ctrl+F");
    assert!(!window.has_text(REFUSED_SUPER_F));
}

#[test]
fn given_default_shortcut_of_other_action_when_reset_then_message_until_other_section() {
    let files = empty_files("conflict-default");
    fs::write(
        &files.settings_file,
        "shortcut.close-window: Super+Ctrl+F\n",
    )
    .unwrap();
    let mut window = Window::open(files, Some("shortcut.close-window"), WIDE);
    let fill = window.key_select("Fill the workspace");
    window.click(fill);
    window.type_letter("q");
    window.press("Enter");
    assert_eq!(window.stored_shortcut(Action::FillWorkspace), "Super+Q");
    window.click(window.reset_button("Close the window"));
    let message = "Super+Q is the shortcut of \"Fill the workspace\". \
                   This command keeps Super+Ctrl+F.";
    assert!(window.has_text(message));
    assert_eq!(window.stored_shortcut(Action::CloseWindow), "Super+Ctrl+F");

    window.click_text("Motion");
    window.click_text("Keyboard");
    assert!(!window.has_text(message));
}

#[test]
fn given_row_at_the_bottom_when_shortcut_refused_then_message_is_visible() {
    let size = vec2(600.0, 400.0);
    let mut window = Window::open(empty_files("message"), Some("shortcut.close-window"), size);
    window.press("Tab");
    window.type_letter("f");

    let area = Rect::from_min_size(Pos2::ZERO, size);
    assert!(area.contains_rect(window.text_rect(REFUSED_SUPER_F)));

    window.press("Tab");
    window.press("Space");
    assert!(!window.has_text(REFUSED_SUPER_F));
    assert_eq!(window.stored(), Settings::default());
}

#[test]
fn given_low_window_when_item_moved_with_the_keyboard_then_its_row_stays_visible() {
    let mut window = Window::open(empty_files("low"), Some("menu-bar.end"), VERY_LOW);
    let area = Rect::from_min_size(Pos2::ZERO, VERY_LOW);
    window.press("Tab");
    for index in 1..=5 {
        window.press("Space");
        let items = window.stored().menu_bar_end;
        assert_eq!(items.as_slice()[index], MenuBarItem::KeyboardLayout);
        let focused = window.focused_rect();
        assert!(area.contains_rect(focused), "{index}: {focused:?}");
    }
    // The last move disabled `Move down`, so `Move up` has the focus.
    window.press("Space");
    let items = window.stored().menu_bar_end;
    assert_eq!(items.as_slice()[4], MenuBarItem::KeyboardLayout);

    window.reset_all_with_the_keyboard();
    let focused = window.focused_rect();
    assert!(area.contains_rect(focused), "{focused:?}");
}

#[test]
fn given_group_of_actions_when_modifiers_listed_then_super_only_for_the_system() {
    let labels = |group| -> Vec<&str> {
        shortcuts::permitted_modifiers(group)
            .map(|(_, label)| label.as_str())
            .collect()
    };

    let system = ["Super", "Super+Ctrl", "Super+Alt", "Super+Shift"];
    assert_eq!(labels(Action::CloseWindow.group()), system);
    assert_eq!(labels(Action::GoToPreviousWorkspace.group()), system);
    assert_eq!(labels(Action::OpenLauncher.group()), system);
    let application = [
        "None",
        "Ctrl",
        "Alt",
        "Shift",
        "Ctrl+Alt",
        "Ctrl+Shift",
        "Alt+Shift",
    ];
    assert_eq!(labels(Action::Cancel.group()), application);
}

#[test]
fn given_each_default_shortcut_when_shown_then_its_keys_are_options() {
    for action in Action::all() {
        let shortcut = action.default_shortcut();
        let mut keys = shortcuts::KEY_OPTIONS.iter();
        assert!(keys.any(|(key, _)| *key == shortcut.key));
        let mut modifiers = shortcuts::permitted_modifiers(action.group());
        assert!(modifiers.any(|(modifiers, _)| *modifiers == shortcut.modifiers));
    }
}

#[test]
fn given_modifiers_of_the_options_when_set_then_only_a_conflict_is_an_error() {
    for action in Action::all() {
        let key = action.default_shortcut().key;
        for &(modifiers, _) in shortcuts::permitted_modifiers(action.group()) {
            let shortcut = Shortcut { modifiers, key };
            let result = Settings::default().set(Setting::Shortcut(action, shortcut));
            assert!(
                matches!(result, Ok(()) | Err(ShortcutError::Conflict { .. })),
                "{action:?}, {shortcut}: {result:?}"
            );
        }
    }
}

#[test]
fn given_zone_of_the_menu_bar_when_changed_then_items_in_the_new_order() {
    let mut window = Window::open(empty_files("zones"), Some("menu-bar.start"), WIDE);
    let items = |window: &Window| -> Vec<&str> {
        let items = window.stored().menu_bar_start;
        items.as_slice().iter().map(|item| item.id()).collect()
    };
    let y_in_first_zone = |window: &Window, label: &str| {
        let texts = window.visible_texts();
        let texts = texts.filter(|text| text.galley.text() == label);
        let top = texts.map(|text| text.pos.y).reduce(f32::min).unwrap();
        top + 10.0
    };
    let toggle = |window: &Window, label| point_in_toggle(y_in_first_zone(window, label));
    window.check_focus_at(toggle(&window, "Launcher button"));

    // `Move up` of the first item is disabled, so `Tab` goes to `Move down`.
    window.press("Tab");
    window.press("Space");
    assert_eq!(items(&window), ["workspaces", "launcher"]);
    window.check_focus_at(move_up_button(y_in_first_zone(&window, "Launcher button")));
    window.press("Space");
    assert_eq!(items(&window), ["launcher", "workspaces"]);
    window.check_focus_at(move_down_button(y_in_first_zone(
        &window,
        "Launcher button",
    )));

    window.click(toggle(&window, "Clock"));
    assert_eq!(items(&window), ["launcher", "workspaces", "clock"]);
    window.click(toggle(&window, "Launcher button"));
    assert_eq!(items(&window), ["workspaces", "clock"]);
    let end = window.stored().menu_bar_end;
    assert!(end.as_slice().contains(&MenuBarItem::Clock));

    window.click(window.reset_button("Menu bar items at the start"));
    assert_eq!(window.stored(), Settings::default());

    window.click(toggle(&window, "Clock"));
    window.click_text("Selection");
    window.click_text("Move up");
    assert_eq!(items(&window), ["launcher", "clock", "workspaces"]);
    window.check_focus_at(toggle(&window, "Clock"));
}

#[test]
fn given_opened_setting_when_shown_then_menu_resets_it() {
    for (key, name) in [
        ("scale", "Global scale"),
        ("menu-bar.start", "Menu bar items at the start"),
    ] {
        let mut window = Window::open(empty_files(&format!("opened-{key}")), Some(key), WIDE);
        assert_eq!(window.setting_of_reset_command().as_deref(), Some(name));
    }
}

#[test]
fn given_opened_setting_when_shown_then_its_row_is_visible_and_has_the_focus() {
    let opened_setting = Some("shortcut.move-window-to-workspace-10");
    let window = Window::open(empty_files("opened"), opened_setting, MEDIUM);

    assert!(window.has_text("Move the window to workspace 10"));
    let focused = window.focused_rect();
    let area = Rect::from_min_size(Pos2::ZERO, MEDIUM);
    assert!(area.contains_rect(focused), "{focused:?}");
}

#[test]
fn given_page_scrolled_down_when_other_section_opened_then_its_top_is_visible() {
    let opened_setting = Some("shortcut.move-window-to-workspace-10");
    let mut window = Window::open(empty_files("other-section"), opened_setting, MEDIUM);

    window.click_text("Menu bar");
    assert!(window.has_text("Menu bar items at the start"));
}

#[test]
fn given_narrow_window_when_section_pressed_then_its_page() {
    let mut window = Window::new("narrow", NARROW);
    assert!(!window.has_text("Motion"));

    for _ in ["not open", "already open"] {
        window.click(SIDEBAR_BUTTON);
        assert!(!window.has_text("Reduce motion"));
        window.click_text("Motion");
        assert!(window.has_text("Reduce motion"));
        assert!(!window.has_text("Desktop"));
    }
}

#[test]
fn given_narrow_window_when_section_selected_with_keys_then_its_page_only_after_enter() {
    let mut window = Window::new("narrow-keys", NARROW);
    window.click(SIDEBAR_BUTTON);
    window.click_text("Desktop");
    window.click(SIDEBAR_BUTTON);
    window.press("Down");
    assert!(window.has_text("Motion"));
    window.press("Enter");
    assert!(
        window.has_text("Menu row of a window"),
        "{:?}",
        window.focused_control()
    );
}

#[test]
fn given_other_program_when_it_announces_a_change_then_shown() {
    let mut window = Window::open(empty_files("other-program"), Some("format.time"), WIDE);

    window.change_from_other_program("format.time: 12-hours\n");

    assert!(window.has_text("12 hours"));
}

#[test]
fn given_file_changed_without_a_message_when_setting_changed_then_all_changes_stored() {
    let mut window = Window::open(empty_files("silent-change"), Some("format.time"), WIDE);
    window.write_settings_file("format.time: 12-hours\nmotion.reduce: true\n");

    window.click(window.control_center("Date format"));
    window.click_text("Wed Dec 23");
    let settings = window.stored();
    assert!(settings.is_motion_reduced);
    assert_eq!(settings.time_format.id(), "12-hours");
    assert_eq!(settings.date_format.id(), "weekday-month-day");
}

#[test]
fn given_new_theme_file_when_user_comes_back_then_listed() {
    let mut window = Window::new("new-file", WIDE);
    window.leave_and_come_back(|window| {
        let file = window.files.themes_directory.join("garden.yaml");
        fs::write(file, "name: Garden\nbase: light\naccent: sage\n").unwrap();
    });
    window.click(window.control_center("Theme"));
    assert!(window.has_text("Garden"));
}

#[test]
fn given_file_changed_without_a_message_when_user_comes_back_then_shown_and_announced() {
    let mut window = Window::open(empty_files("edited-file"), Some("format.time"), WIDE);
    window.leave_and_come_back(|_| {});
    assert_eq!(window.announced_count.get(), 0);

    window.write_settings_file("format.time: 12-hours\n");
    window.settle();
    assert!(window.has_text("24 hours"));
    window.leave_and_come_back(|_| {});
    assert!(window.has_text("12 hours"));
    assert_eq!(window.announced_count.get(), 1);
    let settings = style::appearance(&window.ctx).settings.clone();
    assert_eq!(settings, window.stored());
}

#[test]
fn given_refused_shortcut_when_user_comes_back_then_shown_until_the_file_changes() {
    let files = empty_files("edited-file-conflict");
    let mut window = Window::open(files, Some("shortcut.close-window"), WIDE);
    window.select_super_f_to_close_windows();

    window.leave_and_come_back(|_| {});
    assert!(window.has_text(REFUSED_SUPER_F));
    window.leave_and_come_back(|window| window.write_settings_file("motion.reduce: true\n"));
    assert!(!window.has_text(REFUSED_SUPER_F));
}

#[test]
fn given_file_without_settings_when_user_comes_back_then_settings_stay() {
    let files = empty_files("malformed-file");
    fs::write(&files.settings_file, "motion.reduce: true\n").unwrap();
    let mut window = Window::open(files, None, WIDE);

    window.leave_and_come_back(|window| window.write_settings_file("- a list\n"));

    assert_eq!(window.announced_count.get(), 0);
    assert!(window.app.store.settings().is_motion_reduced);
}

fn refused_value_message(name: &str) -> String {
    format!(
        "The system cannot use the value of \"{name}\" in the settings file, so the \
         setting has its default. Reset or change the setting."
    )
}

#[test]
fn given_refused_value_when_shown_then_message_until_reset() {
    let files = empty_files("refused-value");
    let text = "notification.time: 99\nnotification.quiet-mode: true\n";
    fs::write(&files.settings_file, text).unwrap();
    let mut window = Window::open(files, Some("notification.corner"), WIDE);

    let time = refused_value_message("Time of a notification");
    window.check_text(&time, TextStyle::Caption, Role::DangerText);
    assert!(window.has_text("6 s"));
    assert!(!window.has_text(&refused_value_message("Quiet mode")));

    window.click(window.reset_button("Time of a notification"));
    assert!(!window.has_text(&time));
    assert!(window.stored().is_quiet_mode_on);
}

#[test]
fn given_each_setting_when_its_value_refused_then_message_obeys_the_writing_rules() {
    for key in SettingKey::all() {
        let message = refused_value_message(&page::row_label(key));
        assert_eq!(violations(TextKind::Message, &message, &[]), [], "{key}");
    }
}

#[test]
fn given_file_changed_when_values_refused_then_messages_for_the_values_of_the_new_file() {
    let files = empty_files("new-refused-values");
    let mut window = Window::open(files, Some("notification.corner"), WIDE);
    let time = refused_value_message("Time of a notification");
    let quiet_mode = refused_value_message("Quiet mode");

    let text = "motion.reduce: true\nnotification.time: 99\nnotification.quiet-mode: 2\n";
    window.change_from_other_program(text);
    assert!(window.has_text(&time));
    assert!(window.has_text(&quiet_mode));

    let text = "notification.quiet-mode: 2\n";
    window.leave_and_come_back(|window| window.write_settings_file(text));
    assert!(!window.has_text(&time));
    assert!(window.has_text(&quiet_mode));
}

#[test]
fn given_refused_shortcut_in_the_file_when_shown_then_message_with_the_name_of_the_action() {
    let files = empty_files("refused-shortcut-value");
    fs::write(&files.settings_file, "shortcut.close-window: 3\n").unwrap();
    let window = Window::open(files, Some("shortcut.close-window"), WIDE);

    let message = refused_value_message("Close the window");
    window.check_text(&message, TextStyle::Caption, Role::DangerText);
}

#[test]
fn given_open_dialog_when_other_program_changes_settings_then_dialog_stays() {
    let files = empty_files("dialog-program");
    let mut window = Window::open(files, Some("shortcut.close-window"), WIDE);
    window.click_text("Motion");
    window.click_text("Reduce motion");
    window.click_text("Keyboard");
    window.select_super_f_to_close_windows();
    assert!(window.has_text(REFUSED_SUPER_F));
    window.click_text("Setting");
    window.click_text("Reset all settings…");

    window.change_from_other_program("format.time: 12-hours\n");
    assert!(window.has_text("Reset all settings?"));
    window.press("Escape");
    assert!(!window.has_text(REFUSED_SUPER_F));
    assert_eq!(window.stored().time_format.id(), "12-hours");
}

#[test]
fn given_refused_shortcut_when_all_reset_then_no_message() {
    let files = empty_files("conflict-reset-all");
    fs::write(&files.settings_file, "motion.reduce: true\n").unwrap();
    let mut window = Window::open(files, Some("shortcut.close-window"), WIDE);
    window.select_super_f_to_close_windows();
    assert!(window.has_text(REFUSED_SUPER_F));

    window.reset_all_with_the_keyboard();

    assert!(!window.has_text(REFUSED_SUPER_F));
}

fn not_stored_message(directory: &Path, kind: io::ErrorKind) -> String {
    let error = ApplyError::NotStored {
        directory: directory.to_owned(),
        reason: kind.into(),
    };
    error.user_message()
}

#[test]
fn given_error_of_the_disk_when_change_not_stored_then_reason_in_words() {
    use io::ErrorKind;

    for (kind, message) in [
        (
            ErrorKind::NotFound,
            "The change is not stored, because the disk has no folder \"/etc/muffin\". \
             The system cannot make this folder, so use a disk that has it.",
        ),
        (
            ErrorKind::PermissionDenied,
            "The change is not stored, because the disk does not permit changes in the folder \
             \"/etc/muffin\". Use a disk that permits them.",
        ),
        (
            ErrorKind::StorageFull,
            "The change is not stored, because the disk is full. Use a disk with more space.",
        ),
        (
            ErrorKind::Other,
            "The change is not stored, because the system cannot write a file in the folder \
             \"/etc/muffin\". Change the setting again.",
        ),
    ] {
        assert_eq!(not_stored_message(Path::new("/etc/muffin"), kind), message);
        assert_eq!(violations(TextKind::Message, message, &[]), []);
    }
}

#[test]
fn given_no_directory_for_themes_when_accent_selected_then_message_and_old_accent() {
    let mut window = Window::new("no-themes", WIDE);
    let themes = window.files.themes_directory.clone();
    fs::remove_dir_all(&themes).unwrap();
    window.click(window.control_center("Accent"));
    window.click_text("Sage");
    let message = not_stored_message(&themes, io::ErrorKind::NotFound);
    window.check_text(&message, TextStyle::Caption, Role::DangerText);
    assert_eq!(window.stored(), Settings::default());
    assert!(window.has_text("Peach"));
}

#[test]
fn given_change_at_the_end_of_the_page_when_not_stored_then_message_is_visible() {
    let size = vec2(600.0, 400.0);
    let mut window = Window::open(empty_files("message-at-row"), Some("shortcut.cancel"), size);
    let directory = window.make_settings_file_unwritable();
    window.press("Tab");
    window.type_letter("w");
    let message = not_stored_message(&directory, io::ErrorKind::NotFound);
    let area = Rect::from_min_size(Pos2::ZERO, size);
    assert!(area.contains_rect(window.text_rect(&message)));
}

#[test]
fn given_file_that_is_not_writable_when_changed_then_message_and_old_value() {
    let mut window = Window::new("not-writable", WIDE);
    window.make_settings_file_unwritable();

    window.click(window.control_center("Theme"));
    window.click_text("Dark");

    let mut texts = window.visible_texts().map(|text| text.galley.text());
    assert!(texts.any(|text| text.starts_with("The change is not stored, because ")));
    assert!(window.has_text("Light"));
    assert!(!window.has_text("Dark"));
}

#[test]
fn given_change_when_not_announced_then_stored_and_message_until_the_next_change() {
    let mut window = Window::new("not-announced", WIDE);
    window.make_announcements_fail();
    window.click(window.control_center("Theme"));
    window.click_text("Dark");
    assert_eq!(window.stored().theme.as_str(), "dark");
    let message = "The other windows did not get the change. \
                   They get it with the next change or at their next start.";
    window.check_text(message, TextStyle::Caption, Role::DangerText);
    assert_eq!(violations(TextKind::Message, message, &[]), []);

    window.click_text("Keyboard");
    assert!(window.has_text(message));
    window.select_super_f_to_close_windows();
    assert!(!window.has_text(message));
}

#[test]
fn given_each_scale_when_shown_then_rows_have_full_pixels() {
    for scale in Scale::ALL {
        let files = empty_files(&format!("scale-{}", scale.id()));
        fs::write(&files.settings_file, format!("scale: {}\n", scale.id())).unwrap();
        fs::write(files.themes_directory.join("text.yaml"), "- a list\n").unwrap();
        let window = Window::open(files, None, WIDE);
        let factor = window.scale_factor();
        let pixels = |points: f32| (points * factor).round() / factor;

        let select = window.smallest_outline_around(window.control_center("Theme"));
        let next = window.smallest_outline_around(window.control_center("Global scale"));
        let accent = window.smallest_outline_around(window.control_center("Accent"));
        let check_near = |found: f32, expected: f32| {
            let error = ((found - pixels(expected)) * factor).abs();
            assert!(error < 0.6, "{scale:?}: {found} is not {expected}");
        };
        check_near(accent.width(), CONTROL_WIDTH);
        check_near(accent.height(), ROW_HEIGHT);
        check_near(accent.top() - select.top(), ROW_HEIGHT + GAP);
        check_near(next.top() - accent.top(), ROW_HEIGHT + GAP);
        check_near(accent.right(), WIDE_CONTROLS_RIGHT);
        for edge in [accent.left(), accent.right(), accent.top(), accent.bottom()] {
            let pixel = edge * factor;
            // The rectangle can be the outline, whose center is half a pixel inside.
            let distance = (pixel * 2.0 - (pixel * 2.0).round()).abs();
            assert!(distance < 0.02, "{scale:?}: {edge}");
        }
        window.check_text("Theme", TextStyle::Body, Role::Text);
        let message = refused_theme_message("text");
        window.check_text(&message, TextStyle::Caption, Role::DangerText);
    }
}

#[test]
fn given_small_width_when_shown_then_controls_below_their_labels() {
    let mut window = Window::new("stacked", MEDIUM);
    window.click_text("Notifications");

    let (long_label, short_label) = ("Time of a notification", "Corner for notifications");
    for (label, value) in [(long_label, "6 s"), (short_label, "Bottom left")] {
        let distance = window.text_rect(value).center().y - window.text_rect(label).center().y;
        assert_eq!(distance, ROW_HEIGHT, "{label}");
    }

    let resets = window
        .visible_texts()
        .filter(|text| text.galley.text() == "Reset");
    let mut lefts: Vec<f32> = resets.map(|text| text.pos.x).collect();
    lefts.dedup();
    assert_eq!(lefts.len(), 1);

    window.click_text("Keyboard");
    window.check_text("Shortcuts for windows", TextStyle::Title, Role::Text);
}

const LOW: Vec2 = vec2(634.0, 396.0);
const LOW_NARROW: Vec2 = vec2(317.0, 396.0);
const VERY_LOW: Vec2 = vec2(600.0, 200.0);
const LOW_SIZES: [Vec2; 3] = [LOW, LOW_NARROW, VERY_LOW];

fn open_low(
    test: &str,
    opened_setting: &str,
    other_settings: &str,
    scale: Scale,
    size_pixels: Vec2,
) -> (Window, String) {
    let case = format!(
        "{test}: {opened_setting} at {} in {size_pixels:?}",
        scale.id()
    );
    let files = empty_files(&format!(
        "low-{test}-{opened_setting}-{}-{}",
        scale.id(),
        size_pixels.x
    ));
    let text = format!("scale: {}\n{other_settings}", scale.id());
    fs::write(&files.settings_file, text).unwrap();
    let mut window = Window::open(files, Some(opened_setting), size_pixels / scale.factor());
    window.settle();
    window.check_focus_visible(&case);
    (window, case)
}

fn for_each_low_window(mut check: impl FnMut(Scale, Vec2)) {
    for size in LOW_SIZES {
        for &scale in Scale::ALL {
            check(scale, size);
        }
    }
}

const LAST_ROWS_OF_LONG_PAGES: [&str; 2] = ["shortcut.cancel", "menu-bar.end"];

#[test]
fn given_low_window_when_user_changes_the_scale_then_focus_visible() {
    for size in LOW_SIZES {
        let (mut window, case) = open_low("keys", "scale", "", Scale::Percent100, size);
        for (key, scale) in [
            ("Right", Scale::Percent125),
            ("Right", Scale::Percent150),
            ("Right", Scale::Percent175),
            ("Right", Scale::Percent200),
            ("Left", Scale::Percent175),
        ] {
            window.press(key);
            assert_eq!(window.stored().scale, scale);
            window.check_focus_visible(&format!("{case}, {scale:?}"));
        }
    }
}

#[test]
fn given_low_window_when_user_selects_the_scale_in_the_list_then_focus_visible() {
    for size in LOW_SIZES {
        let (mut window, case) = open_low("list", "scale", "", Scale::Percent100, size);
        for key in ["End", "Home"] {
            window.press("Space");
            window.press(key);
            window.press("Enter");
            window.check_focus_visible(&format!("{case}, {key}"));
        }
        assert_eq!(window.stored().scale, Scale::Percent100);
    }
}

#[test]
fn given_low_window_when_other_program_changes_the_layout_then_focus_visible() {
    let messages = "motion.reduce: true\nwindow.layout: x\nmenu-bar.start: x\n\
                    notification.corner: x\n\
                    keyboard.layout: x\nshortcut.focus-window-left: x\n";
    let high_rows = "name: High\nbase: light\ntokens:\n  size.row: 40\n";
    assert!(Theme::from_yaml(high_rows).is_ok());
    let controls = [
        ("shortcut.cancel", 0, ""),
        ("menu-bar.end", 0, ""),
        ("scale", 0, ""),
        ("notification.quiet-mode", 0, ""),
        ("notification.time", 1, "notification.time: 7\n"),
        ("menu-bar.end", 4, ""),
        (
            "shortcut.close-window",
            2,
            "shortcut.close-window: Super+W\n",
        ),
    ];
    let cases = controls
        .into_iter()
        .flat_map(|control| LOW_SIZES.map(|size| (control, size)));
    for ((opened_setting, tab_count, kept), size) in cases {
        let (mut window, case) = open_low("program", opened_setting, kept, Scale::Percent100, size);
        let case = format!("{case}, {tab_count} tabs");
        for _ in 0..tab_count {
            window.press("Tab");
        }
        window.check_focus_visible(&case);
        fs::write(window.files.themes_directory.join("high.yaml"), high_rows).unwrap();
        for scale in Scale::ALL.iter().rev() {
            for changes in ["", "theme: high\n", messages] {
                let text = format!("scale: {}\n{kept}{changes}", scale.id());
                window.change_from_other_program(&text);
                window.check_focus_visible(&format!("{case}, {text:?}"));
            }
        }
    }
}

#[test]
fn given_low_window_when_its_size_changes_then_focus_visible() {
    for &scale in Scale::ALL {
        for opened_setting in LAST_ROWS_OF_LONG_PAGES {
            let (mut window, case) = open_low("size", opened_setting, "", scale, LOW);
            for size in [
                VERY_LOW,
                LOW,
                LOW_NARROW,
                VERY_LOW,
                vec2(1272.0, 792.0),
                LOW_NARROW,
            ] {
                window.size_pixels = size;
                window.settle();
                window.check_focus_visible(&format!("{case}, {size:?}"));
            }
        }
    }
}

#[test]
fn given_low_window_when_file_changed_and_user_comes_back_then_focus_visible() {
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low("back", "shortcut.cancel", "", scale, size);
        let text = "scale: 200\nkeyboard.layout: x\nshortcut.focus-window-left: x\n";
        window.leave_and_come_back(|window| window.write_settings_file(text));
        assert_eq!(window.scale_factor(), 2.0);
        window.check_focus_visible(&case);
    });
}

#[test]
fn given_low_window_when_all_settings_reset_then_focus_visible() {
    let text = "notification.time: 7\nmenu-bar.end: [clock]\ntheme: dark\n";
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low("reset-all", "shortcut.cancel", text, scale, size);
        window.app.is_reset_dialog_open = true;
        window.settle();
        window.press("Tab");
        window.press("Space");
        assert_eq!(window.stored(), Settings::default(), "{case}");
        window.check_focus_visible(&case);
    });
}

#[test]
fn given_low_window_when_shortcut_refused_then_focus_visible() {
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low("conflict", "shortcut.close-window", "", scale, size);
        window.press("Tab");
        window.type_letter("f");
        assert!(window.app.refused_shortcut(Action::CloseWindow).is_some());
        window.check_focus_visible(&case);
    });
}

#[test]
fn given_low_window_when_change_not_stored_then_focus_visible() {
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low("not-stored", "menu-bar.end", "", scale, size);
        window.make_settings_file_unwritable();
        window.press("Space");
        assert!(window.problem_message().is_some(), "{case}");
        window.check_focus_visible(&case);
    });
}

#[test]
fn given_low_window_when_reset_disables_itself_then_focus_visible() {
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low(
            "reset",
            "notification.time",
            "notification.time: 7\n",
            scale,
            size,
        );
        window.press("Tab");
        window.check_focus_visible(&case);
        window.press("Space");
        assert_eq!(window.stored().notification_duration.get(), 6);
        window.check_focus_visible(&case);
    });
}

#[test]
fn given_low_window_when_section_opened_then_focus_visible() {
    for_each_low_window(|scale, size| {
        let (mut window, case) = open_low("section", "shortcut.cancel", "", scale, size);
        let is_narrow = WidthClass::of(&window.ctx) == WidthClass::Narrow;
        for section in [Section::Appearance, Section::Keyboard, Section::Desktop] {
            let position = if is_narrow {
                SIDEBAR_BUTTON
            } else {
                window.section_rect(window.app.section).unwrap().center()
            };
            window.click(position * window.scale_factor());
            for _ in Section::ALL {
                if window.app.section == section {
                    break;
                }
                let is_below = section as usize > window.app.section as usize;
                window.press(if is_below { "Down" } else { "Up" });
            }
            assert_eq!(window.app.section, section, "{case}");
            window.check_focus_visible(&format!("{case}, {section:?} in the list"));
            window.press("Enter");
            window.check_focus_visible(&format!("{case}, {section:?} opened"));
            // `Tab` goes from the list or from the button of the sidebar to the page. If the
            // page has a scrollbar, its scroll view comes before its first control.
            let page_left = if is_narrow {
                PAGE_PADDING
            } else {
                MIN_SIDEBAR_WIDTH + PAGE_PADDING
            };
            while window.focused_rect().left() < page_left {
                window.press("Tab");
            }
            window.check_focus_visible(&format!("{case}, {section:?}, Tab"));
        }
    });
}

#[test]
fn given_focus_in_the_sidebar_when_scale_or_size_changes_then_open_section_visible() {
    let (mut window, _) = open_low("sidebar", "theme", "", Scale::Percent100, VERY_LOW);
    window.click_text("Appearance");
    for _ in Section::ALL {
        window.press("Down");
    }
    assert_eq!(window.app.section, Section::Motion);
    let check = |window: &Window, case: &str| {
        let visible_height = window
            .section_rect(Section::Motion)
            .map_or(0.0, |rect| rect.height());
        assert_eq!(visible_height.round(), ROW_HEIGHT, "{case}");
    };
    check(&window, "start");
    for (size, scale) in [
        (vec2(600.0, 150.0), "100"),
        (VERY_LOW, "125"),
        (vec2(600.0, 150.0), "125"),
        (vec2(1000.0, 200.0), "200"),
    ] {
        window.size_pixels = size;
        window.change_from_other_program(&format!("scale: {scale}\n"));
        check(&window, &format!("{size:?} at {scale}"));
    }
}

#[test]
fn given_sidebar_in_place_of_the_page_when_scale_changes_then_focus_visible_after_it() {
    let size = vec2(420.0, 396.0);
    let (mut window, case) = open_low("covered", "scale", "", Scale::Percent100, size);
    window.click(SIDEBAR_BUTTON);
    assert!(!window.has_text("Global scale"));
    window.change_from_other_program("scale: 200\n");
    window.press("Enter");
    window.check_focus_visible(&case);
    let label = window.text_rect("Global scale");
    window.check_focus_at(label.left_bottom() + vec2(10.0, ROW_HEIGHT / 2.0));
}

#[test]
fn given_page_scrolled_with_the_wheel_when_a_row_moves_then_page_stays() {
    let opened_setting = "shortcut.focus-window-left";
    let key: SettingKey = opened_setting.parse().unwrap();
    let label = page::row_label(key);
    let (mut window, _) = open_low("wheel", opened_setting, "", Scale::Percent100, LOW);
    assert!(window.has_text(&label));
    window.turn_wheel_down(8.0);
    assert!(!window.has_text(&label));

    // The message about the layout of the keyboard is above the row and moves it.
    let text = format!("motion.reduce: true\nkeyboard.layout: x\n{opened_setting}: 3\n");
    window.change_from_other_program(&text);
    assert!(
        window
            .app
            .store
            .has_refused_value(SettingKey::KeyboardLayout)
    );
    assert!(!window.has_text(&label));

    window.click_text("Setting");
    window.click_text(&format!("Reset \"{}\"", key.name()));
    assert!(window.has_text(&label));
    window.check_focus_visible("after the command");
}

#[test]
fn given_focus_far_down_when_reset_of_all_not_announced_then_message_and_focus_visible() {
    let text = "motion.reduce: true\n";
    let opened_setting = "shortcut.cancel";
    let (mut window, case) = open_low(
        "not-announced",
        opened_setting,
        text,
        Scale::Percent100,
        LOW,
    );
    window.make_announcements_fail();
    window.reset_all_with_the_keyboard();
    assert!(window.has_text(&window.problem_message().unwrap()));
    window.check_focus_visible(&case);
}

#[test]
fn given_focus_in_a_different_row_when_mouse_change_not_announced_then_message_and_focus_visible() {
    // With the message, the page has a scrollbar. At some of these widths, the labels then
    // have no space at the left and go above the controls. In a more narrow window, they are
    // already above the controls, and the toggle is not visible.
    let widths = (600..=800u16).step_by(8);
    let width_count = widths.len();
    let mut examined_count = 0;
    for width in widths {
        let size = vec2(width.into(), 240.0);
        let opened_setting = "notification.limit";
        let (mut window, case) = open_low("mouse", opened_setting, "", Scale::Percent100, size);
        if !window.has_text("Quiet mode") {
            continue;
        }
        examined_count += 1;
        window.make_announcements_fail();
        window.click_text("Quiet mode");
        let page = Rect::from_min_max(pos2(0.0, MENU_ROW_HEIGHT), size.to_pos2());
        let message = window.text_rect(&window.problem_message().unwrap());
        assert!(page.contains_rect(message), "{case}: {message:?}");
        window.check_focus_visible(&case);
    }
    assert!(
        (1..width_count).contains(&examined_count),
        "{examined_count} of {width_count} widths"
    );
}

const MAX_CONTROL_HEIGHT: f32 = 42.0;

#[track_caller]
fn check_nothing_covered(window: &Window, page_min: Pos2, case: &str) {
    let is_in_page = |place: &Rect| place.left() >= page_min.x && place.top() >= page_min.y;
    let widgets: Vec<Rect> = window.ctx.viewport(|viewport| {
        let widgets = || {
            let layers = viewport.prev_pass.widgets.layers();
            let layers = layers.filter(|(layer, _)| layer.order == Order::Background);
            layers.flat_map(|(_, widgets)| widgets)
        };
        // egui also has a widget for each `Ui`, which is the parent of its controls.
        let parents: HashSet<Id> = widgets().map(|widget| widget.parent_id).collect();
        let controls = widgets().filter(|widget| !parents.contains(&widget.id));
        let places = controls.map(|widget| widget.rect);
        let is_row = |place: &Rect| (20.0..MAX_CONTROL_HEIGHT).contains(&place.height());
        places.filter(is_row).filter(is_in_page).collect()
    });
    let overlap = |a: Rect, b: Rect| {
        let both = a.intersect(b);
        both.width() > 0.05 && both.height() > 0.05
    };
    for (index, &a) in widgets.iter().enumerate() {
        for &b in &widgets[index + 1..] {
            assert!(!overlap(a, b), "{case}: {a:?} and {b:?}");
        }
    }

    let texts = window
        .visible_texts()
        .map(|text| (text.galley.text(), text.visual_bounding_rect()));
    let texts: Vec<(&str, Rect)> = texts.filter(|(_, place)| is_in_page(place)).collect();
    for (index, &(text, place)) in texts.iter().enumerate() {
        for (other, other_place) in &texts[index + 1..] {
            assert!(!overlap(place, *other_place), "{case}: {text} and {other}");
        }
    }
    for &widget in &widgets {
        let mut labels = texts.iter().filter(|(_, place)| overlap(widget, *place));
        let Some(&(label, place)) = labels.next() else {
            continue;
        };
        let is_inside = widget.expand(0.6).contains_rect(place);
        assert!(is_inside, "{case}: {label} at {place:?} and {widget:?}");
        let other = labels.next();
        assert!(other.is_none(), "{case}: {label} and {other:?}");
    }
}

#[track_caller]
fn check_sections_with_and_without_scrollbar(window: &mut Window, width: f32, case: &str) {
    let factor = window.scale_factor();
    for section in Section::ALL {
        window.app.section = section;
        window.app.section_list.select(section);
        window.size_pixels = vec2(width, 4000.0) * factor;
        window.run_frame(Vec::new());
        window.run_frame(Vec::new());
        let page_min = if WidthClass::of(&window.ctx) == WidthClass::Narrow {
            pos2(0.0, MENU_ROW_HEIGHT + TOOLBAR_HEIGHT)
        } else {
            let sidebar_right = window.section_rect(Section::Appearance).unwrap().right();
            pos2(sidebar_right, MENU_ROW_HEIGHT)
        };
        let case = format!("{case}, {width}, {section:?}");
        check_nothing_covered(window, page_min, &case);

        let page_bottom = window.ctx.viewport(|viewport| {
            let widgets = viewport
                .prev_pass
                .widgets
                .layers()
                .flat_map(|(_, widgets)| widgets);
            let controls = widgets.filter(|widget| widget.rect.height() < MAX_CONTROL_HEIGHT);
            controls.map(|widget| widget.rect.bottom()).reduce(f32::max)
        });
        // The page has a padding below its last control, so it needs a scrollbar at this height.
        window.size_pixels.y = page_bottom.unwrap() * factor;
        window.run_frame(Vec::new());
        window.run_frame(Vec::new());
        check_nothing_covered(window, page_min, &format!("{case}, scrollbar"));
    }
}

fn open_with_longest_values_and_messages(scale: Scale) -> Window {
    let files = empty_files(&format!("cover-{}", scale.id()));
    let text = "notification.time: 30\nnotification.limit: 6\nlauncher.results: 12\n\
                notification.quiet-mode: true\nwindow.layout: x\nformat.date: x\n\
                menu-bar.start: x\nshortcut.close-window: 3\n";
    let text = format!("scale: {}\n{text}", scale.id());
    fs::write(&files.settings_file, text).unwrap();
    fs::write(files.themes_directory.join("text.yaml"), "- a list\n").unwrap();
    Window::open(files, None, MEDIUM)
}

#[test]
fn given_window_when_shown_then_no_control_covers_a_different_one() {
    // At 200 %, one of four windows on the screen is 158.5 px wide. In the widest window, a
    // row has its largest width. Between the two, the rows change their form at some widths.
    let widths = [
        150.0, 158.5, 168.0, 181.0, 200.0, 211.0, 228.0, 254.0, 290.0, 317.0, 400.0, 481.0, 634.0,
        1000.0,
    ];
    for &scale in Scale::ALL {
        let mut window = open_with_longest_values_and_messages(scale);
        for width in widths {
            let case = format!("{scale:?}");
            check_sections_with_and_without_scrollbar(&mut window, width, &case);
        }
    }
}

#[test]
fn given_mouse_button_down_when_key_pressed_then_page_stays() {
    let opened_setting = "shortcut.focus-window-left";
    let (mut window, case) = open_low("held", opened_setting, "", Scale::Percent100, LOW);
    window.turn_wheel_down(8.0);
    let old = window.stored();
    window.run_frame(vec![mouse_button_event(window.point_in_page(), true)]);
    window.press("Down");
    assert_ne!(window.stored(), old, "{case}");
    let label = page::row_label(opened_setting.parse().unwrap());
    assert!(!window.has_text(&label), "{case}");
}

#[test]
fn given_narrow_window_when_slider_shown_then_space_for_its_value_before_reset() {
    const FIRST_WIDTH: f32 = 300.0;
    const LAST_WIDTH: f32 = 170.0;
    for &scale in Scale::ALL {
        let factor = scale.factor();
        for (opened_setting, value, shown) in [
            ("launcher.results", "12", "12"),
            ("notification.time", "30", "30 s"),
            ("notification.limit", "6", "6"),
        ] {
            let text = format!("{opened_setting}: {value}\n");
            let size = vec2(FIRST_WIDTH, 1000.0) * factor;
            let (mut window, case) = open_low("value", opened_setting, &text, scale, size);
            let slider_id = window.focused_control().unwrap().id;
            window.press("Tab");
            let reset_id = window.focused_control().unwrap().id;

            let pixel_count = ((FIRST_WIDTH - LAST_WIDTH) * factor) as u16;
            let mut one_line_count = 0;
            for removed_pixels in 0..pixel_count {
                window.size_pixels.x = size.x - f32::from(removed_pixels);
                window.settle();
                let place = |id| window.ctx.read_response(id).unwrap().rect;
                let (slider, reset) = (place(slider_id), place(reset_id));
                let is_reset_below = slider.center().y < reset.top();
                if is_reset_below {
                    break;
                }
                one_line_count += 1;
                let value_width = window.text_rect(shown).width();
                let value_width = (value_width * factor).ceil() / factor;
                let value_right = slider.right() + GAP + value_width;
                assert!(
                    value_right + GAP < reset.left() + 0.01,
                    "{case}: {value_right} and {reset:?}"
                );
            }
            assert!((1..pixel_count).contains(&one_line_count), "{case}");
        }
    }
}

#[test]
fn given_select_moved_away_with_the_wheel_when_key_pressed_then_focus_visible() {
    let opened_setting = "shortcut.focus-window-left";
    let label = page::row_label(opened_setting.parse().unwrap());
    for (key, should_change_setting) in [("Down", true), ("Home", false)] {
        let (mut window, case) = open_low("hidden", opened_setting, "", Scale::Percent100, LOW);
        let old = window.stored();
        window.turn_wheel_down(8.0);
        assert!(!window.has_text(&label), "{case}");
        window.press(key);
        let is_setting_changed = window.stored() != old;
        assert_eq!(is_setting_changed, should_change_setting, "{case}, {key}");
        window.check_focus_visible(&format!("{case}, {key}"));
    }
}

#[test]
fn given_select_moved_away_with_the_wheel_when_opened_with_a_key_then_list_at_the_select() {
    let opened_setting = "shortcut.focus-window-left";
    let label = page::row_label(opened_setting.parse().unwrap());
    let (mut window, case) = open_low("hidden-list", opened_setting, "", Scale::Percent100, LOW);
    let old = window.stored();
    window.turn_wheel_down(8.0);
    assert!(!window.has_text(&label), "{case}");

    window.press("Space");
    let distance = window.text_rect("Super+Alt").top() - window.text_rect(&label).top();
    assert!((ROW_HEIGHT..200.0).contains(&distance), "{distance}");
    window.press("Escape");

    assert_eq!(window.stored(), old);
    window.check_focus_visible(&case);
}

#[test]
fn given_toggle_moved_away_with_the_wheel_when_changed_with_a_key_then_focus_visible() {
    let toggle = "notification.quiet-mode";
    let (mut window, case) = open_low("hidden-toggle", toggle, "", Scale::Percent100, VERY_LOW);
    window.turn_wheel_up(8.0);
    assert!(!window.has_text("Quiet mode"), "{case}");
    window.press("Space");
    assert!(window.stored().is_quiet_mode_on);
    window.check_focus_visible(&case);
}

#[test]
fn given_reset_moved_away_with_the_wheel_when_default_not_stored_then_focus_visible() {
    let opened_setting = "shortcut.focus-window-left";
    let label = page::row_label(opened_setting.parse().unwrap());
    let text = format!("{opened_setting}: Super+W\n");
    let (mut window, case) = open_low(
        "hidden-reset",
        opened_setting,
        &text,
        Scale::Percent100,
        LOW,
    );
    window.press("Tab");
    window.press("Tab");
    window.turn_wheel_down(8.0);
    assert!(!window.has_text(&label), "{case}");
    window.make_settings_file_unwritable();
    window.press("Space");
    assert!(window.problem_message().is_some());
    window.check_focus_visible(&case);
}

#[test]
fn given_control_moved_away_with_the_wheel_when_all_reset_then_focus_visible() {
    let opened_setting = "shortcut.close-window";
    let text = format!("{opened_setting}: Super+W\n");
    let (mut window, case) = open_low("hidden-all", opened_setting, &text, Scale::Percent100, LOW);
    window.turn_wheel_down(8.0);
    window.reset_all_with_the_keyboard();
    window.check_focus_visible(&case);
}

#[test]
fn given_open_menu_when_rows_move_then_control_with_the_focus_stays_visible() {
    let opened_setting = "shortcut.cancel";
    let (mut window, case) = open_low("open-menu", opened_setting, "", Scale::Percent100, LOW);
    window.click_text("Setting");
    window.change_from_other_program(
        "scale: 150\nkeyboard.layout: x\nshortcut.focus-window-left: x\n",
    );
    assert!(window.has_text("Cancel"), "{case}");
}

#[test]
fn given_page_moved_with_the_wheel_when_it_comes_back_then_focus_visible() {
    let size = vec2(400.0, 400.0);
    let (mut window, case) = open_low(
        "back-to-page",
        "shortcut.cancel",
        "",
        Scale::Percent100,
        size,
    );
    window.turn_wheel_up(100.0);
    assert!(!window.has_text("Cancel"));
    window.click(SIDEBAR_BUTTON);
    window.press("Enter");
    window.check_focus_visible(&case);
}

#[test]
fn given_label_above_its_control_when_focus_goes_up_then_label_visible() {
    let opened_setting = "shortcut.cancel";
    let (mut window, case) = open_low("label", opened_setting, "", Scale::Percent100, LOW);
    for _ in 0..20 {
        window.press("Shift+Tab");
        let label_top = window.focused_rect().top() - ROW_HEIGHT;
        assert!(label_top > MENU_ROW_HEIGHT - 0.6, "{case}: {label_top}");
    }
}

#[test]
fn given_change_without_a_scroll_when_shown_then_next_frame_requested() {
    let (mut window, _) = open_low("repaint", "theme", "", Scale::Percent100, LOW);
    for _ in 0..10 {
        window.run_frame(Vec::new());
    }
    assert!(!window.ctx.has_requested_repaint());
    window.size_pixels.y -= 20.0;
    window.run_frame(Vec::new());
    assert!(window.ctx.has_requested_repaint());
}

#[test]
fn given_select_at_the_edge_when_opened_with_the_mouse_then_visible_after_its_list() {
    let size = vec2(634.0, 130.0);
    let (mut window, case) = open_low("edge", "theme", "", Scale::Percent100, size);
    let visible_part_of_select = pos2(440.0, 122.0);
    let label = window.text_rect("Global scale");
    window.run_frame(vec![Event::PointerMoved(visible_part_of_select)]);
    window.run_frame(vec![mouse_button_event(visible_part_of_select, true)]);
    window.settle();
    assert_eq!(window.text_rect("Global scale"), label);

    window.run_frame(vec![mouse_button_event(visible_part_of_select, false)]);
    window.press("Escape");
    window.check_focus_visible(&case);
}
