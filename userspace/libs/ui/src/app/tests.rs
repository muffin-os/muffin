use std::mem;
use std::sync::Arc;
use std::time::Duration;

use egui::epaint::{ClippedShape, RectShape, TextShape};
use egui::{
    Color32, Event, Key, Modifiers, PointerButton, Pos2, RawInput, Sense, Shape, Vec2, ViewportId,
    pos2,
};
use muffin_settings::{Choice, MenuRowMode, Scale, Shortcut, ShortcutTable};
use muffin_theme::{Focus, Typeface};

use super::search::SearchTerm;
use super::*;
use crate::controls::checkbox::Checkbox;
use crate::controls::dialog::{self, Dialog};
use crate::controls::list::{List, ListState, Row};
use crate::controls::menu::{Command, Entry, Submenu};
use crate::controls::select::{Select, SelectOption};
use crate::controls::text_input::{TextInput, TextInputOutput};
use crate::menu_structure::MAX_ITEMS;
use crate::overlay::popup_tests::TestCompositor;
use crate::overlay::{Overlay, OverlayKind, OverlayPlace};
use crate::states::{Control, Interaction, State};
use crate::style::Appearance;
use crate::style::tests::{appearance_with, context};
use crate::{focus_ring, fonts, runtime};

mod small_dialog;

const MEDIUM: Vec2 = vec2(600.0, 400.0);
const NARROW: Vec2 = vec2(400.0, 300.0);
const SIDEBAR_BUTTON: Pos2 = pos2(22.0, 46.0);
const SENTENCE: &str = "There are no notes. Press Ctrl+N to make a note.";
const FULL_FOLDER: &str = "The folder is full.";
const NO_OLDER_VERSION: &str = "This note has no older version.";
const SETTING_COUNT: usize = 3;
const SETTING_THAT_CAN_BE_DISABLED: usize = 1;

fn shortcut(keys: &str) -> Shortcut {
    keys.parse().unwrap()
}

fn editor() -> Id {
    Id::unique("editor")
}

fn places() -> Id {
    Id::unique("places")
}

fn control_below_places() -> Id {
    Id::unique("control below places")
}

fn setting(index: usize) -> Id {
    Id::unique(("setting", index))
}

fn note_row(index: usize) -> Id {
    Id::unique(("note row", index))
}

#[derive(Clone, Copy)]
enum NoteContents {
    Editor,
    DisabledControlAndEditor,
    Empty,
    EmptyUntilEditorOpensInNextFrame,
    LongTextWithoutControls,
    Rows { count: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum OpenDialog {
    Empty,
    RenameForm,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
enum NoteFormat {
    #[default]
    Markdown,
    PlainText,
}

#[derive(Default)]
struct RenameForm {
    format: NoteFormat,
    includes_pictures: bool,
    confirm_disabled_reason: Option<&'static str>,
    controls: Option<RenameFormControls>,
}

#[derive(Clone, Copy)]
struct RenameFormControls {
    name_input: Id,
    pictures_checkbox: Id,
}

#[derive(Default)]
struct ShownAreas {
    toolbar: Option<Rect>,
    tab_strip: Option<Rect>,
    sidebar: Option<Rect>,
    content: Option<Rect>,
    settings: Option<Rect>,
}

struct Notes {
    has_sidebar: bool,
    has_toolbar: bool,
    has_tab_strip: bool,
    has_status_line: bool,
    has_settings: bool,
    dialog: Option<OpenDialog>,
    does_rename_open_form: bool,
    form: RenameForm,
    note: NoteContents,
    should_open_place_in_next_frame: bool,
    should_go_back_in_next_frame: bool,
    is_setting_disabled: bool,
    has_control_below_places: bool,
    has_unsaved_changes: bool,
    is_new_disabled: bool,
    is_restore_disabled: bool,
    has_revert_before_restore: bool,
    status: &'static str,
    query: String,
    places: ListState<&'static str>,
    started_commands: Vec<String>,
    editor_activation_count: usize,
    areas: ShownAreas,
    new_button: Option<Interaction>,
    search: Option<TextInputOutput>,
}

impl Default for Notes {
    fn default() -> Self {
        Self {
            has_sidebar: true,
            has_toolbar: true,
            has_tab_strip: true,
            has_status_line: true,
            has_settings: true,
            dialog: None,
            does_rename_open_form: false,
            form: RenameForm::default(),
            note: NoteContents::Editor,
            should_open_place_in_next_frame: false,
            should_go_back_in_next_frame: false,
            is_setting_disabled: false,
            has_control_below_places: false,
            has_unsaved_changes: false,
            is_new_disabled: false,
            is_restore_disabled: false,
            has_revert_before_restore: false,
            status: "5 notes",
            query: String::new(),
            places: ListState::new(),
            started_commands: Vec::new(),
            editor_activation_count: 0,
            areas: ShownAreas::default(),
            new_button: None,
            search: None,
        }
    }
}

impl Notes {
    fn menus(&self) -> Menus {
        let command = |id: &'static str, label: &str| Command::new(id, label);
        let sort_by = Submenu::new(
            "Sort by",
            [
                command("sort-name", "Name").into(),
                command("sort-date", "Date").into(),
            ],
        );
        let mut restore = command("restore", "Restore a version…");
        if self.is_restore_disabled {
            restore = restore.disabled(NO_OLDER_VERSION);
        }
        let mut note = vec![
            command("new", "New").shortcut(shortcut("Ctrl+N")).into(),
            command("rename", "Rename").into(),
        ];
        if self.has_revert_before_restore {
            note.push(command("revert", "Revert").into());
        }
        note.push(restore.into());
        Menus::new("Notes")
            .document(Menu::new("Note", note))
            .selection([command("copy", "Copy").into()])
            .window(
                [command("zoom-in", "Zoom in").into(), Entry::Separator],
                [sort_by.into()],
            )
            .other(Menu::new("Table", [command("row", "Insert a row").into()]))
    }

    fn show(&mut self, ui: &mut Ui) -> FrameOutput {
        self.areas = ShownAreas::default();
        let content = match self.note {
            NoteContents::LongTextWithoutControls => Content::text(Self::show_note).scrollable(),
            NoteContents::Rows { .. } => Content::form(Self::show_note).scrollable(),
            NoteContents::Editor
            | NoteContents::DisabledControlAndEditor
            | NoteContents::Empty
            | NoteContents::EmptyUntilEditorOpensInNextFrame => Content::form(Self::show_note),
        };
        let mut frame =
            AppFrame::new(self.menus(), content).title("Shopping list", self.has_unsaved_changes);
        if self.has_toolbar {
            frame = frame.toolbar(Self::show_toolbar);
        }
        if self.has_tab_strip {
            frame = frame.tab_strip(|notes, ui| notes.areas.tab_strip = Some(ui.max_rect()));
        }
        if self.has_sidebar {
            frame = frame.sidebar(Self::show_sidebar);
        }
        if self.has_status_line {
            frame = frame.status_line(self.status, "Saved");
        }
        if self.has_settings {
            frame = frame.settings(Self::show_settings);
        }
        let output = frame.show(ui, self);
        if mem::take(&mut self.should_go_back_in_next_frame) {
            go_back_to_document(ui.ctx());
        }
        if let Some(command) = &output.command {
            self.started_commands.push(command.as_str().to_owned());
            match command.as_str() {
                "new" => self.status = "6 notes",
                "restore" => self.dialog = Some(OpenDialog::Empty),
                "rename" if self.does_rename_open_form => {
                    self.dialog = Some(OpenDialog::RenameForm);
                }
                _ => {}
            }
        }
        match self.dialog {
            Some(OpenDialog::RenameForm) => self.show_rename_form(ui, output.area_below_menu_row),
            Some(OpenDialog::Empty) => {
                let dialog = Overlay {
                    id: Id::unique("dialog"),
                    name: "dialog",
                    kind: OverlayKind::Dialog,
                    place: OverlayPlace::TopLeftAt(output.area_below_menu_row.min),
                    size: vec2(100.0, 100.0),
                };
                OverlayHost::show(ui, dialog, |_| {});
            }
            None => {}
        }
        output
    }

    fn show_rename_form(&mut self, ui: &Ui, area: Rect) {
        let dialog = Dialog::primary("Rename the notes", "Rename")
            .text("This is a sample. The program writes nothing to the disk.")
            .action_disabled_reason(self.form.confirm_disabled_reason);
        let output = dialog.show(ui, area, |ui| {
            let name = TextInput::new("Name", &mut self.query).show(ui);
            dialog::form_row(ui, "Format", |ui| {
                let options = [
                    SelectOption::new(NoteFormat::Markdown, "Markdown"),
                    SelectOption::new(NoteFormat::PlainText, "Plain text"),
                ];
                Select::new("Format", &options).show(ui, &mut self.form.format)
            });
            let pictures =
                Checkbox::new("Include the pictures").show(ui, &mut self.form.includes_pictures);
            self.form.controls = Some(RenameFormControls {
                name_input: name.response.id,
                pictures_checkbox: pictures.id,
            });
        });
        if output.answer().is_some() {
            self.dialog = None;
        }
    }

    fn show_toolbar(&mut self, mut toolbar: Toolbar<'_>) {
        toolbar.control("Place", |ui| self.areas.toolbar = Some(ui.max_rect()));
        let button = ToolbarButton::new(Icon::Plus, "New")
            .shortcut(shortcut("Ctrl+N"))
            .disabled_reason(self.is_new_disabled.then_some(FULL_FOLDER));
        self.new_button = Some(toolbar.button(button));
        self.search = Some(toolbar.search("Search the notes", &mut self.query));
    }

    fn show_sidebar(&mut self, ui: &mut Ui) -> SidebarOutcome {
        self.areas.sidebar = Some(ui.max_rect());
        let rows = [
            Row::new("shopping", "Shopping list"),
            Row::new("ideas", "Ideas"),
        ];
        let output = List::new(places(), &rows, SENTENCE)
            .single_selection()
            .show(ui, &mut self.places);
        if self.has_control_below_places {
            let rect = Rect::from_min_size(pos2(4.0, 200.0), vec2(80.0, 28.0));
            Control::new(control_below_places(), rect).act_on_release(ui);
        }
        if output.opened.is_some() || mem::take(&mut self.should_open_place_in_next_frame) {
            SidebarOutcome::ItemOpened
        } else {
            SidebarOutcome::NothingOpened
        }
    }

    fn show_note(&mut self, ui: &mut Ui) {
        self.areas.content = Some(ui.max_rect());
        match self.note {
            NoteContents::Editor => self.show_editor(ui),
            NoteContents::DisabledControlAndEditor => {
                let place = editor_place(ui).translate(vec2(0.0, 40.0));
                ui.add_enabled_ui(false, |ui| {
                    ui.interact(place, Id::unique("disabled control"), Sense::click())
                });
                self.show_editor(ui);
            }
            NoteContents::Empty => {
                empty_view(ui, SENTENCE);
            }
            NoteContents::EmptyUntilEditorOpensInNextFrame => {
                empty_view(ui, SENTENCE);
                ui.memory_mut(|memory| memory.request_focus(editor()));
                self.note = NoteContents::Editor;
            }
            NoteContents::LongTextWithoutControls => {
                paragraph(ui, &SENTENCE.repeat(100));
            }
            NoteContents::Rows { count } => {
                for index in 0..count {
                    let (_, rect) = ui.allocate_space(vec2(80.0, 28.0));
                    Control::new(note_row(index), rect).act_on_release(ui);
                }
            }
        }
    }

    fn show_editor(&mut self, ui: &Ui) {
        let place = editor_place(ui);
        let editor = Control::new(editor(), place).act_on_release(ui);
        if editor.has_focus {
            focus_ring::outside(ui.painter(), place);
        }
        self.editor_activation_count += usize::from(editor.is_activated);
    }

    fn show_settings(&mut self, ui: &mut Ui) {
        self.areas.settings = Some(ui.max_rect());
        for index in 0..SETTING_COUNT {
            let (_, rect) = ui.allocate_space(vec2(100.0, 28.0));
            let is_disabled = self.is_setting_disabled && index == SETTING_THAT_CAN_BE_DISABLED;
            Control::new(setting(index), rect)
                .enabled(!is_disabled)
                .act_on_press(ui);
        }
    }

    fn new_button_id(&self) -> Id {
        self.new_button.as_ref().unwrap().response.id
    }

    fn search_id(&self) -> Id {
        self.search.as_ref().unwrap().response.id
    }

    fn is_rename_form_open(&self) -> bool {
        self.dialog == Some(OpenDialog::RenameForm)
    }
}

fn editor_place(ui: &Ui) -> Rect {
    Rect::from_min_size(ui.max_rect().min, vec2(80.0, 28.0))
}

struct Window {
    ctx: Context,
    appearance: Appearance,
    size_pixels: Vec2,
    notes: Notes,
    output: Option<FrameOutput>,
    shapes: Vec<ClippedShape>,
    repaint_delay: Duration,
    has_popup_surfaces: bool,
    has_focus: bool,
    time_secs: f64,
}

impl Window {
    fn new(size_pixels: Vec2) -> Self {
        Self::with_notes(size_pixels, Notes::default())
    }

    fn with_notes(size_pixels: Vec2, notes: Notes) -> Self {
        Self::with_appearance(appearance_with(""), size_pixels, notes)
    }

    fn at_scale(scale: Scale, size_points: Vec2) -> Self {
        Self::at_scale_with_notes(scale, size_points, Notes::default())
    }

    fn at_scale_with_notes(scale: Scale, size_points: Vec2, notes: Notes) -> Self {
        Self::with_appearance(
            appearance_at_scale(scale),
            size_points * scale.factor(),
            notes,
        )
    }

    fn with_appearance(appearance: Appearance, size_pixels: Vec2, notes: Notes) -> Self {
        let ctx = context(appearance.clone());
        runtime::prepare_input(&ctx);
        let mut window = Self {
            ctx,
            appearance,
            size_pixels,
            notes,
            output: None,
            shapes: Vec::new(),
            repaint_delay: Duration::ZERO,
            has_popup_surfaces: false,
            has_focus: true,
            time_secs: 1.0,
        };
        window.run_idle_frames();
        window
    }

    fn run_frame(&mut self, events: Vec<Event>) {
        self.time_secs += 1.0 / 60.0;
        let mut input = RawInput {
            focused: self.has_focus,
            time: Some(self.time_secs),
            events,
            ..input_of_window(self.size_pixels)
        };
        if self.has_popup_surfaces {
            let viewport = input.viewports.get_mut(&ViewportId::ROOT).unwrap();
            viewport.inner_rect = input.screen_rect;
        }
        let ctx = self.ctx.clone();
        let mut output = ctx.run_ui(input, |ui| self.output = Some(self.notes.show(ui)));
        self.shapes = mem::take(&mut output.shapes);
        let viewports = output.viewport_output.values();
        self.repaint_delay = viewports
            .map(|viewport| viewport.repaint_delay)
            .min()
            .unwrap();
        output.drop_without_applying_deltas();
    }

    fn run_idle_frames(&mut self) {
        for _ in 0..3 {
            self.run_frame(Vec::new());
        }
    }

    fn run_until_frame_loop_waits(&mut self) {
        for _ in 0..10 {
            self.run_frame(Vec::new());
            if self.repaint_delay > Duration::ZERO {
                return;
            }
        }
        panic!("The frames do not end.");
    }

    fn press_keys(&mut self, keys: &str, typed: Option<&str>) {
        let press = key_press(keys);
        let text = typed.map(|text| Event::Text(text.to_owned()));
        self.run_frame([press].into_iter().chain(text).collect());
    }

    fn tap_keys(&mut self, keys: &str) {
        self.press_keys(keys, None);
        self.run_frame(vec![key_release(keys)]);
        self.run_idle_frames();
    }

    fn type_text(&mut self, text: &str) {
        for letter in text.chars() {
            let key = if letter == ' ' {
                "Space".to_owned()
            } else {
                letter.to_uppercase().to_string()
            };
            self.press_keys(&key, Some(&letter.to_string()));
            self.run_frame(vec![key_release(&key)]);
        }
        self.run_idle_frames();
    }

    fn press_mouse(&mut self, position: Pos2) {
        self.run_frame(vec![mouse_button(position, true)]);
    }

    fn release_mouse(&mut self, position: Pos2) {
        self.run_frame(vec![mouse_button(position, false)]);
    }

    fn move_cursor_to(&mut self, position: Pos2) {
        // A list that opened below the cursor ignores the first place that it gets. Thus one
        // move alone can have no effect.
        self.run_frame(vec![Event::PointerMoved(position - Vec2::splat(4.0))]);
        self.run_frame(vec![Event::PointerMoved(position)]);
    }

    fn click(&mut self, position: Pos2) {
        self.move_cursor_to(position);
        self.press_mouse(position);
        self.release_mouse(position);
        self.run_idle_frames();
    }

    fn rest_cursor_at(&mut self, position: Pos2) {
        self.move_cursor_to(position);
        self.time_secs += 10.0;
        self.run_idle_frames();
    }

    fn click_text(&mut self, text: &str) {
        let position = self.text_rect(text).unwrap().center();
        self.click(position);
    }

    fn start_from_menu(&mut self, menu_title: &str, item: &str) {
        self.click_text(menu_title);
        self.click_text(item);
    }

    fn tap_alt(&mut self) {
        self.run_frame(vec![Event::ModifiersChanged(Modifiers::ALT)]);
        self.run_frame(vec![Event::ModifiersChanged(Modifiers::NONE)]);
        self.run_idle_frames();
    }

    fn focus(&mut self, control: Id) {
        self.ctx.memory_mut(|memory| memory.request_focus(control));
        self.run_idle_frames();
    }

    fn focused(&self) -> Option<Id> {
        self.ctx.memory(|memory| memory.focused())
    }

    fn display_pixel(&self) -> f32 {
        self.appearance.scale().points_per_pixel()
    }

    fn is_focus_ring(&self, shape: &RectShape) -> bool {
        shape.stroke.color == self.color(Role::AccentBorder)
            && shape.stroke.width == self.appearance.length(Length::LineFocus)
    }

    fn focus_ring_rect(&self) -> Option<Rect> {
        self.shapes.iter().find_map(|shape| match &shape.shape {
            Shape::Rect(rect) if self.is_focus_ring(rect) => Some(rect.rect),
            _ => None,
        })
    }

    fn is_full_focus_ring_visible_in(&self, area: Rect) -> bool {
        let Some(control) = self.focused().and_then(|id| self.ctx.read_response(id)) else {
            return false;
        };
        // The places have small rounding errors at some scales.
        let contains = |outer: Rect, inner| outer.expand(0.01).contains_rect(inner);
        // The gap of the ring can be one display pixel narrower than its rounded length.
        let is_around = |place, ring: Rect| {
            contains(place, ring) && contains(ring.expand(self.display_pixel()), place)
        };
        let outside = control.rect.expand(focus_ring::outset(&self.ctx));
        contains(area, control.rect)
            && self.shapes.iter().any(|shape| match &shape.shape {
                Shape::Rect(ring) => {
                    self.is_focus_ring(ring)
                        && (is_around(control.rect, ring.rect) || is_around(outside, ring.rect))
                        && contains(shape.clip_rect, ring.rect)
                }
                _ => false,
            })
    }

    fn area_below_menu_row(&self) -> Rect {
        self.output.as_ref().unwrap().area_below_menu_row
    }

    fn menu_row(&self) -> Rect {
        Rect::from_min_max(Pos2::ZERO, self.area_below_menu_row().right_top())
    }

    fn text_shapes(&self) -> impl Iterator<Item = &TextShape> {
        self.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Text(text) if shape.clip_rect.intersects(text.visual_bounding_rect()) => {
                Some(text)
            }
            _ => None,
        })
    }

    fn text_shape(&self, text: &str) -> Option<&TextShape> {
        self.text_shapes()
            .filter(|shape| shape.galley.text() == text)
            .last()
    }

    fn text_rect(&self, text: &str) -> Option<Rect> {
        self.text_shape(text)
            .map(|shape| Rect::from_min_size(shape.pos, shape.galley.size()))
    }

    fn visible_fill_at(&self, position: Pos2) -> Color32 {
        self.shapes
            .iter()
            .rev()
            .find_map(|shape| match &shape.shape {
                Shape::Rect(rect)
                    if rect.fill != Color32::TRANSPARENT
                        && rect.rect.contains(position)
                        && shape.clip_rect.contains(position) =>
                {
                    Some(rect.fill)
                }
                _ => None,
            })
            .unwrap()
    }

    fn color(&self, role: Role) -> Color32 {
        self.appearance.color(role, Focus::Focused)
    }

    fn take_requests(&self) -> WindowRequests {
        take_window_requests(&self.ctx)
    }

    // The launcher takes the keyboard from the window.
    fn open_launcher(&mut self) {
        self.has_focus = false;
        self.run_idle_frames();
    }

    fn start_from_launcher(&self, command: &str) {
        request_command(&self.ctx, command.to_owned());
    }

    #[track_caller]
    fn check_text_look(&self, words: &str, style: TextStyle, role: Role) {
        let shape = self.text_shape(words).unwrap();
        let format = &shape.galley.job.sections[0].format;
        let metrics = self.appearance.theme.text_metrics(style);
        let font = fonts::font_id(Typeface::Ui, metrics.weight, f32::from(metrics.size));
        assert_eq!(format.font_id, font, "{words}");
        let line_height = self.appearance.line_height(style);
        assert_eq!(format.line_height, Some(line_height), "{words}");
        let color = shape.override_text_color.unwrap_or(format.color);
        assert_eq!(color, self.color(role), "{words}");
    }
}

fn appearance_at_scale(scale: Scale) -> Appearance {
    let mut appearance = appearance_with("");
    appearance.settings.scale = scale;
    appearance
}

fn appearance_with_menu_row(menu_row: MenuRowMode) -> Appearance {
    let mut appearance = appearance_with("");
    appearance.settings.menu_row = menu_row;
    appearance
}

fn input_of_window(size_pixels: Vec2) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, size_pixels)),
        ..RawInput::default()
    }
}

fn key_press(keys: &str) -> Event {
    let (modifiers, key) = keys.rsplit_once('+').unwrap_or(("", keys));
    let is_ctrl = modifiers.contains("Ctrl");
    Event::Key {
        key: Key::from_name(key).unwrap(),
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            ctrl: is_ctrl,
            command: is_ctrl,
            shift: modifiers.contains("Shift"),
            alt: modifiers.contains("Alt"),
            ..Modifiers::NONE
        },
    }
}

fn key_repeat(keys: &str) -> Event {
    let mut event = key_press(keys);
    if let Event::Key { repeat, .. } = &mut event {
        *repeat = true;
    }
    event
}

fn key_release(keys: &str) -> Event {
    let mut event = key_press(keys);
    if let Event::Key { pressed, .. } = &mut event {
        *pressed = false;
    }
    event
}

fn mouse_button(position: Pos2, is_pressed: bool) -> Event {
    Event::PointerButton {
        pos: position,
        button: PointerButton::Primary,
        pressed: is_pressed,
        modifiers: Modifiers::NONE,
    }
}

#[track_caller]
fn check_near(scale: Scale, actual: Rect, expected: Rect, max_distance: f32) {
    let distance = (actual.min - expected.min).abs() + (actual.max - expected.max).abs();
    assert!(
        distance.max_elem() <= max_distance,
        "{scale:?} {actual} {expected}"
    );
}

fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
    Rect::from_min_max(pos2(left, top), pos2(right, bottom))
}

fn labels(menu: &Menu) -> Vec<&str> {
    menu.entries
        .iter()
        .map(|entry| match entry {
            Entry::Command(command) => command.label.as_str(),
            Entry::Submenu(submenu) => submenu.label.as_str(),
            Entry::Separator => "-",
        })
        .collect()
}

#[test]
fn given_window_widths_when_areas_placed_then_sizes_of_the_design() {
    let appearance = appearance_with("");
    for (width, sidebar_width) in [
        (1000.0, 240.0),
        (960.0, 240.0),
        (800.0, 200.0),
        (600.0, 168.0),
        (480.0, 168.0),
    ] {
        let mut free = FreeSpace::new(rect(0.0, 28.0, width, 400.0), &appearance);
        let toolbar = free.take_row_at_top(Length::SizeRowLarge);
        assert_eq!(toolbar, rect(0.0, 28.0, width, 64.0));
        let tab_strip = free.take_row_at_top(Length::SizeRow);
        assert_eq!(tab_strip, rect(0.0, 64.0, width, 92.0));
        let status_line = free.take_row_at_bottom(Length::SizeStatusLine);
        assert_eq!(status_line, rect(0.0, 376.0, width, 400.0));
        let sidebar = free.take_sidebar();
        assert_eq!(sidebar, rect(0.0, 92.0, sidebar_width, 376.0));
        assert_eq!(free.rect(), rect(sidebar_width, 92.0, width, 376.0));
    }
}

#[test]
fn given_theme_with_sidebar_minimum_above_the_maximum_when_shown_then_minimum_width() {
    let appearance = appearance_with("size.sidebar-min: 300, size.sidebar-max: 200");
    let window = Window::with_appearance(appearance, MEDIUM, Notes::default());
    let line_width = 1.0;
    let sidebar = window.notes.areas.sidebar.unwrap();
    assert_eq!(sidebar.width(), 300.0 - line_width);
}

#[test]
fn given_window_without_optional_areas_when_shown_then_content_has_the_space() {
    let notes = Notes {
        has_toolbar: false,
        has_tab_strip: false,
        has_sidebar: false,
        has_status_line: false,
        ..Notes::default()
    };
    let window = Window::with_notes(MEDIUM, notes);

    assert_eq!(
        window.notes.areas.content,
        Some(rect(16.0, 44.0, 584.0, 384.0))
    );
    assert_eq!(window.area_below_menu_row(), rect(0.0, 28.0, 600.0, 400.0));
}

#[test]
fn given_each_scale_when_shown_then_areas_and_paddings_are_full_pixels() {
    let sizes_between_two_pixels_at_some_scales =
        "size.row: 27, size.row-large: 37, size.status-line: 23, size.sidebar-min: 167";
    for scale in Scale::ALL.iter().copied() {
        let mut appearance = appearance_with(sizes_between_two_pixels_at_some_scales);
        appearance.settings.scale = scale;
        let size_pixels = MEDIUM * scale.factor();
        let window = Window::with_appearance(appearance, size_pixels, Notes::default());
        let pixels = |points: f32| window.appearance.scale().round(points);
        let line = pixels(1.0);
        let notes = &window.notes;
        let check_area = |actual: Option<Rect>, expected| {
            // egui rounds the place of a `Ui` to 1/32 of a point.
            check_near(scale, actual.unwrap(), expected, 1.0 / 32.0);
        };
        let toolbar_top = pixels(27.0);
        let strip_top = toolbar_top + pixels(37.0);
        let top = strip_top + pixels(27.0);
        let bottom = 400.0 - pixels(23.0);
        let sidebar = pixels(167.0);
        check_area(
            notes.areas.toolbar,
            rect(8.0, toolbar_top + 4.0, 592.0, strip_top - 4.0),
        );
        check_area(notes.areas.tab_strip, rect(0.0, strip_top, 600.0, top));
        check_area(
            notes.areas.sidebar,
            rect(0.0, top + 4.0, sidebar - line, bottom),
        );
        check_area(
            notes.areas.content,
            rect(sidebar + 16.0, top + 16.0, 584.0, bottom - 16.0),
        );
    }
}

#[test]
fn given_window_when_shown_then_fills_and_lines_of_the_design() {
    let window = Window::new(MEDIUM);
    let surface = window.color(Role::Surface);
    let raised = window.color(Role::SurfaceRaised);
    let border = window.color(Role::Border);
    for (x, y, expected) in [
        (300.0, 0.5, raised),
        (300.0, 27.5, border),
        (300.0, 28.5, surface),
        (300.0, 62.5, surface),
        (300.0, 63.5, border),
        (300.0, 90.5, raised),
        (300.0, 91.5, border),
        (100.0, 300.5, raised),
        (166.5, 300.5, raised),
        (167.5, 300.5, border),
        (168.5, 300.5, surface),
        (300.0, 375.5, surface),
        (300.0, 376.5, border),
        (300.0, 377.5, raised),
        (300.0, 399.5, raised),
    ] {
        assert_eq!(window.visible_fill_at(pos2(x, y)), expected, "({x}, {y})");
    }
}

#[test]
fn given_status_line_when_shown_then_caption_at_the_two_ends() {
    let window = Window::new(MEDIUM);

    for words in ["5 notes", "Saved"] {
        window.check_text_look(words, TextStyle::Caption, Role::TextMuted);
        let text = window.text_rect(words).unwrap();
        assert_eq!((text.top(), text.bottom()), (380.0, 396.0), "{words}");
    }
    assert_eq!(window.text_rect("5 notes").unwrap().left(), 12.0);
    let right = window.text_rect("Saved").unwrap().right();
    assert!((587.0..=588.5).contains(&right), "{right}");

    let widths_with_different_digits = ["11 notes", "44 notes"].map(|status| {
        let notes = Notes {
            status,
            ..Notes::default()
        };
        let window = Window::with_notes(MEDIUM, notes);
        window.text_rect(status).unwrap().width()
    });
    assert_eq!(
        widths_with_different_digits[0],
        widths_with_different_digits[1]
    );

    let long_status =
        "Each note of this folder has a title, a date, and a very long text in its line";
    let notes = Notes {
        status: long_status,
        ..Notes::default()
    };
    let window = Window::with_notes(NARROW, notes);
    let left_text = window.text_rect(long_status).unwrap();
    let right_text = window.text_rect("Saved").unwrap();
    let gap = right_text.left() - left_text.right();
    assert!((16.0..40.0).contains(&gap), "{left_text} {right_text}");
}

#[test]
fn given_content_without_padding_and_title_when_shown_then_edge_to_edge_and_name_of_the_application()
 {
    let ctx = context(appearance_with(""));
    let mut place = None;
    ctx.run_ui(input_of_window(MEDIUM), |ui| {
        let content =
            Content::without_padding(|place: &mut Option<Rect>, ui| *place = Some(ui.max_rect()));
        AppFrame::new(Menus::new("Notes"), content).show(ui, &mut place);
    })
    .drop_without_applying_deltas();

    assert_eq!(place, Some(rect(0.0, 28.0, 600.0, 400.0)));
    let title = WindowTitle {
        text: "Notes".to_owned(),
        has_unsaved_changes: false,
    };
    assert_eq!(take_window_requests(&ctx).title, Some(title));
}

#[test]
fn given_toolbar_when_window_narrow_then_icons_only_and_button_for_the_sidebar() {
    for (width, has_labels) in [(960.0, true), (480.0, true), (479.0, false), (240.0, false)] {
        let mut window = Window::new(vec2(width, 300.0));
        assert_eq!(window.text_rect("New").is_some(), has_labels, "{width}");
        let new_button = window.notes.new_button.clone().unwrap().response.rect;
        let sidebar_button_and_gap = if has_labels { 0.0 } else { 28.0 + 8.0 };
        let left = 8.0 + sidebar_button_and_gap;
        let size = vec2(if has_labels { new_button.width() } else { 28.0 }, 28.0);
        assert_eq!(new_button, Rect::from_min_size(pos2(left, 32.0), size));

        let search = window.notes.search.clone().unwrap().rect;
        assert_eq!(search.right(), width - 8.0);
        assert_eq!(search.y_range(), new_button.y_range());
        let free_width = width - 8.0 - new_button.right() - 8.0;
        assert_eq!(search.width(), free_width.min(200.0), "{width}");

        let id_before_resize = window.notes.new_button_id();
        window.size_pixels.x = 1000.0;
        window.run_idle_frames();
        assert_eq!(window.notes.new_button_id(), id_before_resize);
    }

    let window = Window::new(vec2(100.0, 300.0));
    let search_past_the_edge = window.notes.search.unwrap().rect;
    assert_eq!(search_past_the_edge, rect(80.0, 32.0, 120.0, 60.0));
}

#[test]
fn given_each_scale_when_control_in_a_row_of_buttons_has_the_focus_then_full_ring_visible() {
    for &scale in Scale::ALL {
        let mut window = Window::at_scale(scale, MEDIUM);
        let row_below_menus = |window: &Window| {
            let space = window.area_below_menu_row();
            let height = window.appearance.length(Length::SizeRowLarge);
            space.with_max_y(space.top() + height)
        };
        let toolbar = row_below_menus(&window);
        let button = window.notes.new_button_id();
        let search = window.notes.search_id();
        for control in [button, search] {
            window.focus(control);
            assert!(window.is_full_focus_ring_visible_in(toolbar), "{scale:?}");
        }

        window.tap_keys("Ctrl+,");
        let page_header = row_below_menus(&window);
        assert!(
            window.is_full_focus_ring_visible_in(page_header),
            "{scale:?}"
        );
    }
}

#[test]
fn given_disabled_toolbar_button_when_cursor_rests_then_reason() {
    let notes = Notes {
        is_new_disabled: true,
        ..Notes::default()
    };
    let mut window = Window::with_notes(MEDIUM, notes);
    let button = window.notes.new_button.clone().unwrap();
    assert_eq!(button.state, State::Disabled);

    window.rest_cursor_at(button.response.rect.center());

    let mut texts = window.text_shapes().map(|shape| shape.galley.text());
    assert!(texts.any(|text| text.contains(FULL_FOLDER)));
}

#[test]
fn given_scale_when_window_has_many_pixels_then_width_class_in_points() {
    let window = Window::at_scale(Scale::Percent200, vec2(400.0, 300.0));
    assert_eq!(window.size_pixels.x, 800.0);
    assert!(window.notes.areas.sidebar.is_none());

    for (width, class) in [
        (479.0, WidthClass::Narrow),
        (480.0, WidthClass::Medium),
        (959.0, WidthClass::Medium),
        (960.0, WidthClass::Wide),
    ] {
        let window = Window::new(vec2(width, 300.0));
        let mut found = None;
        window
            .ctx
            .run_ui(input_of_window(window.size_pixels), |ui| {
                found = Some(WidthClass::of(ui.ctx()))
            })
            .drop_without_applying_deltas();
        assert_eq!(found, Some(class));
    }
}

#[test]
fn given_narrow_window_when_sidebar_button_used_then_sidebar_in_the_place_of_the_content() {
    let mut window = Window::new(NARROW);
    assert!(window.notes.areas.sidebar.is_none() && window.notes.areas.content.is_some());
    let content = window.notes.areas.content;
    assert_eq!(content, Some(rect(16.0, 108.0, 384.0, 260.0)));

    window.click(SIDEBAR_BUTTON);
    assert_eq!(window.notes.areas.content, None);
    assert_eq!(
        window.notes.areas.sidebar,
        Some(rect(0.0, 96.0, 400.0, 276.0))
    );
    let fill_without_line = window.color(Role::SurfaceRaised);
    assert_eq!(
        window.visible_fill_at(pos2(399.5, 250.5)),
        fill_without_line
    );
    window.click(SIDEBAR_BUTTON);
    assert!(window.notes.areas.sidebar.is_none() && window.notes.areas.content.is_some());

    window.click(SIDEBAR_BUTTON);
    window.focus(places());
    window.tap_keys("Down");
    assert!(window.notes.areas.sidebar.is_some());
    window.tap_keys("Enter");
    assert!(window.notes.areas.sidebar.is_none() && window.notes.areas.content.is_some());
}

#[test]
fn given_narrow_window_with_sidebar_when_wide_for_some_time_then_sidebar_hidden_again() {
    let mut window = Window::new(NARROW);
    window.click(SIDEBAR_BUTTON);
    window.size_pixels = MEDIUM;
    window.run_idle_frames();
    assert!(window.notes.areas.sidebar.is_some() && window.notes.areas.content.is_some());
    window.size_pixels = NARROW;
    window.run_idle_frames();
    assert!(window.notes.areas.sidebar.is_none() && window.notes.areas.content.is_some());
}

#[test]
fn given_note_without_controls_when_opened_in_narrow_window_then_toolbar_has_the_focus() {
    let notes = Notes {
        note: NoteContents::Empty,
        ..Notes::default()
    };
    let mut window = Window::with_notes(NARROW, notes);
    window.click(SIDEBAR_BUTTON);
    window.focus(places());
    window.tap_keys("Down");
    window.tap_keys("Enter");
    assert!(window.notes.areas.sidebar.is_none());

    window.tap_keys("Space");
    let is_sidebar_button_activated = window.notes.areas.sidebar.is_some();
    assert!(is_sidebar_button_activated);
}

#[test]
fn given_dialog_when_window_gets_narrow_then_visible_control_has_the_focus_after_it() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    window.notes.dialog = Some(OpenDialog::Empty);
    window.run_idle_frames();
    window.size_pixels = NARROW;
    window.run_idle_frames();
    assert!(window.notes.areas.sidebar.is_none());

    window.notes.dialog = None;
    window.run_idle_frames();

    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_sidebar_with_the_focus_when_program_removes_it_then_visible_control_has_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());

    window.notes.has_sidebar = false;
    window.run_idle_frames();

    assert!(window.notes.areas.sidebar.is_none());
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_dialog_over_removed_control_when_program_moves_the_focus_then_focus_of_the_program() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    window.notes.dialog = Some(OpenDialog::Empty);
    window.run_idle_frames();
    window.size_pixels = NARROW;
    window.run_idle_frames();
    let search = window.notes.search_id();
    window.focus(search);
    window.notes.dialog = None;
    window.run_idle_frames();
    assert_eq!(window.focused(), Some(search));
}

#[test]
fn given_open_overlay_when_areas_change_then_control_from_before_has_the_focus_after_it() {
    type Part = (&'static str, fn(&mut Window));
    let always = MenuRowMode::Always;
    let after_alt = MenuRowMode::AfterAlt;
    let openers: [Part; 3] = [
        ("place", |window| window.focus(places())),
        ("search", |window| {
            let search = window.notes.search_id();
            window.focus(search);
        }),
        ("editor", |window| window.focus(editor())),
    ];
    let overlays: [Part; 3] = [
        ("dialog", |window| {
            window.start_from_launcher("rename");
            window.run_idle_frames();
            assert_eq!(
                window.focused(),
                Some(window.notes.form.controls.unwrap().name_input)
            );
        }),
        ("command search", |window| window.tap_keys("Ctrl+/")),
        ("menu", |window| window.click_text("Note")),
    ];
    let looks_before_and_during_overlay = [
        vec![(NARROW, always), (MEDIUM, always)],
        vec![(NARROW, always), (MEDIUM, always), (NARROW, always)],
        vec![(MEDIUM, always), (NARROW, always), (MEDIUM, always)],
        vec![(MEDIUM, always), (MEDIUM, after_alt)],
        vec![(MEDIUM, after_alt), (MEDIUM, always)],
    ];
    for looks in looks_before_and_during_overlay {
        for (opener, focus) in openers {
            for (overlay, open) in overlays {
                let (size, menu_row) = looks[0];
                if opener == "place" && size == NARROW || overlay == "menu" && menu_row == after_alt
                {
                    continue;
                }
                let case = format!("{opener}, {overlay}, {looks:?}");
                let notes = Notes {
                    does_rename_open_form: true,
                    ..Notes::default()
                };
                let mut window =
                    Window::with_appearance(appearance_with_menu_row(menu_row), size, notes);
                focus(&mut window);
                let before = window.focused();
                open(&mut window);
                assert_ne!(window.focused(), before, "{case}");
                for (size, menu_row) in &looks[1..] {
                    style::apply(&window.ctx, appearance_with_menu_row(*menu_row));
                    window.size_pixels = *size;
                    window.run_until_frame_loop_waits();
                }
                window.press_keys("Esc", None);
                window.run_until_frame_loop_waits();
                assert_eq!(window.focused(), before, "{case}");
                let has_ring_around_control = opener != "place";
                if has_ring_around_control {
                    let area = Rect::from_min_size(Pos2::ZERO, window.size_pixels);
                    assert!(window.is_full_focus_ring_visible_in(area), "{case}");
                }
            }
        }
    }
}

#[test]
fn given_list_with_the_focus_when_window_gets_narrow_then_ring_in_the_next_frame() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    assert_eq!(window.repaint_delay, Duration::MAX);

    window.size_pixels = NARROW;
    window.run_frame(Vec::new());
    assert!(window.notes.areas.sidebar.is_none());
    assert_eq!(window.repaint_delay, Duration::ZERO);
    window.run_frame(Vec::new());

    let ring_around_editor = rect(12.0, 104.0, 100.0, 140.0);
    assert_eq!(window.focus_ring_rect(), Some(ring_around_editor));
}

#[test]
fn given_change_without_event_when_frame_loop_waits_then_screen_shows_all_of_it() {
    type Step = fn(&mut Window);
    let changes_with_names_and_preparations: [(&str, Step, Step); 12] = [
        (
            "the window gets narrow",
            |window| window.focus(places()),
            |window| window.size_pixels = NARROW,
        ),
        (
            "the window gets wide",
            |window| {
                window.size_pixels = NARROW;
                window.run_idle_frames();
                window.click(SIDEBAR_BUTTON);
            },
            |window| window.size_pixels = MEDIUM,
        ),
        (
            "the window gets narrow while a menu is open",
            |window| {
                window.focus(places());
                window.click_text("Note");
            },
            |window| window.size_pixels = NARROW,
        ),
        (
            "a dialog ends in a window that got narrow",
            |window| {
                window.focus(places());
                window.notes.dialog = Some(OpenDialog::Empty);
                window.run_idle_frames();
                window.size_pixels = NARROW;
                window.run_idle_frames();
            },
            |window| window.notes.dialog = None,
        ),
        (
            "a larger scale makes the window narrow",
            |window| window.focus(places()),
            |window| {
                style::apply(&window.ctx, appearance_at_scale(Scale::Percent200));
            },
        ),
        (
            "a setting hides the menu row",
            |window| window.tap_keys("Tab"),
            |window| {
                style::apply(&window.ctx, appearance_with_menu_row(MenuRowMode::AfterAlt));
            },
        ),
        (
            "the program removes its settings",
            |window| {
                window.focus(editor());
                window.tap_keys("Ctrl+,");
            },
            |window| window.notes.has_settings = false,
        ),
        (
            "the program goes back to the document",
            |window| {
                window.focus(editor());
                window.tap_keys("Ctrl+,");
            },
            |window| window.notes.should_go_back_in_next_frame = true,
        ),
        (
            "the program opens a place",
            |window| {
                window.size_pixels = NARROW;
                window.run_idle_frames();
                window.click(SIDEBAR_BUTTON);
            },
            |window| window.notes.should_open_place_in_next_frame = true,
        ),
        (
            "a system client starts a command of the program",
            Window::open_launcher,
            |window| window.start_from_launcher("new"),
        ),
        (
            "a system client opens the settings",
            |window| {
                window.focus(editor());
                window.open_launcher();
            },
            |window| window.start_from_launcher("settings"),
        ),
        (
            "a system client turns the sidebar off",
            |window| {
                window.focus(places());
                window.open_launcher();
            },
            |window| window.start_from_launcher("sidebar"),
        ),
    ];
    for (name, prepare, change) in changes_with_names_and_preparations {
        let mut window = Window::new(MEDIUM);
        prepare(&mut window);
        assert!(window.repaint_delay > Duration::ZERO, "{name}");
        let before = window.shapes.clone();

        change(&mut window);
        window.run_until_frame_loop_waits();

        let shown = window.shapes.clone();
        assert!(shown != before, "{name}");
        window.run_idle_frames();
        assert!(window.shapes == shown, "{name}");
    }
}

#[test]
fn given_program_that_changes_its_controls_when_shown_then_frame_does_not_move_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.notes.note = NoteContents::Empty;
    window.run_idle_frames();
    assert_eq!(window.focused(), None);

    window.focus(places());
    window.notes.note = NoteContents::EmptyUntilEditorOpensInNextFrame;
    window.run_idle_frames();
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_disabled_control_when_area_appears_then_next_control_has_the_focus() {
    let notes = Notes {
        note: NoteContents::DisabledControlAndEditor,
        ..Notes::default()
    };
    let mut window = Window::with_notes(MEDIUM, notes);
    window.focus(places());

    window.start_from_menu("Window", "Sidebar");

    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_alt_when_areas_change_then_esc_gives_the_focus_to_a_visible_control() {
    for menu_row in [MenuRowMode::Always, MenuRowMode::AfterAlt] {
        let window = |size| {
            Window::with_appearance(appearance_with_menu_row(menu_row), size, Notes::default())
        };

        let mut settings = window(MEDIUM);
        settings.focus(editor());
        settings.tap_alt();
        settings.tap_keys("Ctrl+,");
        settings.tap_keys("Esc");
        assert!(settings.notes.areas.settings.is_some(), "{menu_row:?}");
        settings.tap_keys("Space");
        assert!(settings.notes.areas.content.is_some(), "{menu_row:?}");
        assert_eq!(settings.focused(), Some(editor()), "{menu_row:?}");

        let mut sidebar = window(NARROW);
        sidebar.focus(editor());
        sidebar.tap_alt();
        sidebar.click(SIDEBAR_BUTTON);
        sidebar.tap_keys("Esc");
        assert!(sidebar.notes.areas.sidebar.is_some(), "{menu_row:?}");
        assert_eq!(sidebar.focused(), Some(places()), "{menu_row:?}");

        let mut narrow = window(MEDIUM);
        narrow.focus(places());
        narrow.tap_alt();
        narrow.size_pixels = NARROW;
        narrow.run_idle_frames();
        narrow.tap_keys("Esc");
        assert_eq!(narrow.focused(), Some(editor()), "{menu_row:?}");
    }
}

#[test]
fn given_open_menu_when_window_gets_narrow_then_visible_control_has_the_focus_after_it() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    window.click_text("Note");
    window.size_pixels = NARROW;
    window.run_idle_frames();
    window.tap_keys("Esc");
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_title_with_the_focus_when_window_gets_narrow_then_menu_row_keeps_the_focus() {
    for menu_row in [MenuRowMode::Always, MenuRowMode::AfterAlt] {
        let appearance = appearance_with_menu_row(menu_row);
        let mut window = Window::with_appearance(appearance, MEDIUM, Notes::default());
        window.focus(editor());
        window.tap_alt();
        for _ in 0..4 {
            window.tap_keys("Right");
        }
        assert!(window.text_rect("Window").is_some(), "{menu_row:?}");
        assert!(
            window.is_full_focus_ring_visible_in(window.menu_row()),
            "{menu_row:?}"
        );

        window.size_pixels = vec2(240.0, 300.0);
        window.run_until_frame_loop_waits();
        assert_eq!(window.text_rect("Window"), None, "{menu_row:?}");
        assert!(
            window.is_full_focus_ring_visible_in(window.menu_row()),
            "{menu_row:?}"
        );
        window.tap_keys("Esc");
        assert_eq!(window.focused(), Some(editor()), "{menu_row:?}");
    }
}

#[test]
fn given_title_with_the_focus_when_setting_hides_the_row_then_visible_control_has_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Tab");
    style::apply(&window.ctx, appearance_with_menu_row(MenuRowMode::AfterAlt));
    window.run_idle_frames();
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_window_without_focused_control_when_page_opens_then_back_button_has_the_focus() {
    let open: [fn(&mut Window); 3] = [
        |window| window.tap_keys("Ctrl+,"),
        |window| window.start_from_menu("Notes", "Settings"),
        |window| {
            window.tap_alt();
            window.tap_keys("Ctrl+,");
            window.tap_keys("Esc");
        },
    ];
    for open in open {
        let mut window = Window::new(MEDIUM);
        assert_eq!(window.focused(), None);
        open(&mut window);
        assert!(window.notes.areas.settings.is_some());
        window.tap_keys("Space");
        assert!(window.notes.areas.content.is_some());
    }
}

#[test]
fn given_setting_with_the_focus_when_program_disables_it_then_tab_goes_to_the_next_one() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+,");
    window.tap_keys("Tab");
    window.tap_keys("Tab");
    let disabled_setting = setting(SETTING_THAT_CAN_BE_DISABLED);
    assert_eq!(window.focused(), Some(disabled_setting));

    window.notes.is_setting_disabled = true;
    window.run_idle_frames();
    assert_eq!(window.focused(), None);

    window.tap_keys("Tab");
    let next_setting = setting(SETTING_THAT_CAN_BE_DISABLED + 1);
    assert_eq!(window.focused(), Some(next_setting));
}

#[test]
fn given_disabled_setting_with_the_focus_when_user_clicks_back_then_control_from_before() {
    for has_editor in [true, false] {
        let mut window = Window::new(MEDIUM);
        window.focus(editor());
        window.tap_keys("Ctrl+,");
        window.tap_keys("Tab");
        window.tap_keys("Tab");
        let disabled_setting = setting(SETTING_THAT_CAN_BE_DISABLED);
        assert_eq!(window.focused(), Some(disabled_setting));
        window.notes.is_setting_disabled = true;
        window.run_idle_frames();
        assert_eq!(window.focused(), None);

        if !has_editor {
            window.notes.note = NoteContents::Empty;
        }
        window.click_text("Back");

        assert!(window.notes.areas.content.is_some());
        let first_control_below_menu_row = window.notes.new_button_id();
        let expected = if has_editor {
            editor()
        } else {
            first_control_below_menu_row
        };
        assert_eq!(window.focused(), Some(expected));
    }
}

#[test]
fn given_control_from_before_a_page_that_is_disabled_when_user_goes_back_then_next_control() {
    let mut window = Window::new(MEDIUM);
    let new = window.notes.new_button_id();
    window.focus(new);
    window.tap_keys("Ctrl+,");
    window.notes.is_new_disabled = true;

    window.tap_keys("Space");

    assert!(window.notes.areas.settings.is_none());
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_disabled_setting_and_disabled_control_from_before_when_back_clicked_then_next_control() {
    let mut window = Window::new(MEDIUM);
    let new = window.notes.new_button_id();
    window.focus(new);
    window.tap_keys("Ctrl+,");
    window.tap_keys("Tab");
    window.tap_keys("Tab");
    let disabled_setting = setting(SETTING_THAT_CAN_BE_DISABLED);
    assert_eq!(window.focused(), Some(disabled_setting));
    window.notes.is_setting_disabled = true;
    window.notes.is_new_disabled = true;
    window.run_idle_frames();

    window.click_text("Back");

    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_two_pages_when_user_goes_back_then_control_from_before_the_first_one_has_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    window.tap_keys("Ctrl+,");
    window.tap_keys("Tab");
    assert_eq!(window.focused(), Some(setting(0)));

    window.start_from_menu("Notes", "About Notes");
    window.click_text("Back");

    assert!(window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(places()));
}

#[test]
fn given_settings_page_when_program_goes_back_then_document_and_same_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.tap_keys("Ctrl+,");
    assert!(window.notes.areas.settings.is_some());

    go_back_to_document(&window.ctx);
    window.run_idle_frames();

    assert!(window.notes.areas.settings.is_none() && window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_window_without_toolbar_when_sidebar_item_used_then_sidebar_shown() {
    let notes = Notes {
        has_toolbar: false,
        ..Notes::default()
    };
    let mut window = Window::with_notes(vec2(470.0, 400.0), notes);
    assert!(window.notes.areas.sidebar.is_none());
    window.focus(editor());

    window.start_from_menu("Window", "Sidebar");
    assert!(window.notes.areas.sidebar.is_some() && window.notes.areas.content.is_none());
    assert_eq!(window.focused(), Some(places()));

    window.start_from_menu("Window", "Sidebar");
    assert!(window.notes.areas.sidebar.is_none() && window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));
    assert_eq!(window.notes.started_commands, Vec::<String>::new());
}

#[test]
fn given_scrolled_content_when_other_content_opens_then_its_first_visible_control_has_the_focus() {
    for row_count in [3, 12] {
        let notes = Notes {
            note: NoteContents::Rows { count: 40 },
            ..Notes::default()
        };
        let mut window = Window::with_notes(NARROW, notes);
        window.focus(note_row(0));
        window.tap_keys("Shift+Tab");
        for _ in 0..40 {
            window.tap_keys("Tab");
        }
        let is_view_scrolled_down = window.notes.areas.content.unwrap().top() < -400.0;
        assert!(is_view_scrolled_down);

        window.click(SIDEBAR_BUTTON);
        assert_eq!(window.focused(), Some(places()));
        window.notes.note = NoteContents::Rows { count: row_count };
        window.tap_keys("Enter");
        let view = window.area_below_menu_row();
        let is_visible = |index: &usize| {
            let row = window.ctx.read_response(note_row(*index)).unwrap();
            view.intersect(row.interact_rect).is_positive()
        };
        let first = (0..row_count).find(is_visible).unwrap();
        assert_eq!(window.focused(), Some(note_row(first)), "{row_count}");
    }
}

#[test]
fn given_long_text_without_controls_when_its_area_gets_the_focus_then_ring_visible() {
    let window = || {
        let notes = Notes {
            has_toolbar: false,
            note: NoteContents::LongTextWithoutControls,
            ..Notes::default()
        };
        Window::with_notes(MEDIUM, notes)
    };
    let mut narrow = window();
    narrow.focus(places());
    narrow.size_pixels = NARROW;
    narrow.run_until_frame_loop_waits();
    assert!(narrow.notes.areas.sidebar.is_none());
    assert!(narrow.is_full_focus_ring_visible_in(narrow.area_below_menu_row()));

    let mut page = window();
    page.size_pixels = NARROW;
    page.run_idle_frames();
    assert_eq!(page.focused(), None);
    page.tap_keys("Ctrl+,");
    page.click_text("Back");
    assert!(page.notes.areas.settings.is_none());
    assert!(page.is_full_focus_ring_visible_in(page.area_below_menu_row()));
}

#[test]
fn given_wide_window_when_sidebar_item_used_then_sidebar_off_until_used_again() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());

    window.start_from_menu("Window", "Sidebar");
    assert_eq!(window.notes.areas.sidebar, None);
    assert_eq!(
        window.notes.areas.content,
        Some(rect(16.0, 108.0, 584.0, 360.0))
    );
    assert_eq!(window.focused(), Some(editor()));

    window.size_pixels = NARROW;
    window.run_idle_frames();
    window.size_pixels = MEDIUM;
    window.run_idle_frames();
    assert_eq!(window.notes.areas.sidebar, None);
    window.start_from_menu("Window", "Sidebar");
    assert!(window.notes.areas.sidebar.is_some());
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_tab_when_pressed_then_areas_in_the_order_of_the_design() {
    let mut window = Window::new(MEDIUM);
    let mut order = Vec::new();
    for _ in 0..6 {
        window.tap_keys("Tab");
        order.push(window.focused().unwrap());
    }
    let notes = &window.notes;
    assert_eq!(order[1], SearchTitle::id());
    assert_eq!(
        order[2..],
        [notes.new_button_id(), notes.search_id(), places(), editor(),]
    );
    window.tap_keys("Tab");
    let row_of_menu_titles = order[0];
    assert_eq!(window.focused(), Some(row_of_menu_titles));
}

#[test]
fn given_control_at_the_bottom_of_the_sidebar_when_tab_pressed_then_it_is_before_the_content() {
    let mut window = Window::new(MEDIUM);
    window.notes.has_control_below_places = true;
    window.run_idle_frames();
    window.focus(places());
    window.tap_keys("Tab");
    assert_eq!(window.focused(), Some(control_below_places()));
    window.tap_keys("Tab");
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_settings_when_opened_and_left_then_page_with_back_button_and_same_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());

    window.tap_keys("Ctrl+,");
    let notes = &window.notes;
    assert!(
        notes.areas.content.is_none()
            && notes.areas.sidebar.is_none()
            && notes.areas.toolbar.is_none()
    );
    window.check_text_look("Settings", TextStyle::Heading, Role::Text);
    let heading = window.text_rect("Settings").unwrap();
    assert_eq!(heading.min, pos2(16.0, 28.0 + 36.0 + 16.0));
    assert_eq!(notes.areas.settings.unwrap().left(), 16.0);
    let back = window.text_rect("Back").unwrap();
    assert_eq!(back.center().y, 28.0 + 4.0 + 14.0);
    assert_eq!(
        window.visible_fill_at(pos2(300.0, 63.5)),
        window.color(Role::Border)
    );
    assert!(window.text_rect("5 notes").is_none());

    window.tap_keys("Space");
    assert!(window.notes.areas.settings.is_none() && window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));
    window.tap_keys("Space");
    assert_eq!(window.notes.editor_activation_count, 1);

    window.start_from_menu("Notes", "Settings");
    assert!(window.notes.areas.settings.is_some());
    window.click_text("Back");
    assert!(window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));

    let search = window.notes.search_id();
    window.focus(search);
    window.tap_keys("Ctrl+,");
    window.tap_keys("Space");
    assert_eq!(window.focused(), Some(search));
}

#[test]
fn given_settings_page_when_command_of_the_application_started_then_document_shown() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+,");

    window.start_from_menu("Note", "Rename");

    assert_eq!(window.notes.started_commands, ["rename"]);
    assert!(window.notes.areas.content.is_some());
}

#[test]
fn given_page_when_menus_built_then_sidebar_item_disabled_with_a_reason() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+,");
    let commands = window.take_requests().changed_commands.unwrap();
    let sidebar = commands.iter().find(|command| command.id == "sidebar");
    assert_eq!(
        sidebar.unwrap().disabled_reason.as_deref(),
        Some("This page has no sidebar. Press Back first.")
    );
}

#[test]
fn given_settings_page_when_application_removes_it_then_document_shown() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.tap_keys("Ctrl+,");
    window.notes.has_settings = false;
    window.run_idle_frames();

    assert!(window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));
    let commands = window.take_requests().changed_commands.unwrap();
    let sidebar = commands.iter().find(|command| command.id == "sidebar");
    assert_eq!(sidebar.unwrap().disabled_reason, None);
}

#[test]
fn given_application_without_settings_when_shortcut_pressed_then_nothing() {
    let notes = Notes {
        has_settings: false,
        ..Notes::default()
    };
    let mut window = Window::with_notes(MEDIUM, notes);

    window.tap_keys("Ctrl+,");

    assert!(window.notes.areas.content.is_some());
    let commands = window.take_requests().changed_commands.unwrap();
    assert_eq!(commands[0].label, "Settings");
    assert_eq!(
        commands[0].disabled_reason.as_deref(),
        Some("This application has no settings.")
    );

    window.start_from_menu("Notes", "About Notes");
    window.tap_keys("Ctrl+,");
    assert!(window.text_rect("About Notes").is_some() && window.notes.areas.content.is_none());
}

#[test]
fn given_about_when_opened_then_licenses_of_the_typefaces() {
    let mut window = Window::new(vec2(1000.0, 6000.0));
    window.focus(editor());
    window.start_from_menu("Notes", "About Notes");

    window.check_text_look("About Notes", TextStyle::Heading, Role::Text);
    let heading = window.text_rect("About Notes").unwrap();
    assert_eq!(heading.min, pos2(24.0, 28.0 + 36.0 + 24.0));
    window.check_text_look("License of Inter", TextStyle::Title, Role::Text);
    for typeface in &fonts::EMBEDDED_TYPEFACES {
        window.check_text_look(typeface.license, TextStyle::Body, Role::Text);
    }
    window.tap_keys("Space");
    assert!(window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_shortcuts_of_the_frame_when_pressed_then_requests_to_the_window() {
    let mut window = Window::new(MEDIUM);
    assert!(!window.take_requests().should_quit);
    window.start_from_menu("Notes", "Keyboard shortcuts");
    let requests = window.take_requests();
    assert!(requests.should_show_shortcut_sheet && !requests.should_quit);
    assert!(!window.take_requests().should_show_shortcut_sheet);

    window.tap_keys("Ctrl+Q");
    assert!(window.take_requests().should_quit);
    window.start_from_menu("Notes", "Quit");
    assert!(window.take_requests().should_quit);
}

#[test]
fn given_changed_shortcuts_when_pressed_then_only_the_new_ones() {
    let mut appearance = appearance_with("");
    let table = &mut appearance.settings.shortcuts;
    for (action, keys) in [
        (Action::QuitApplication, "Ctrl+W"),
        (Action::OpenApplicationSettings, "F2"),
        (Action::SearchCommands, "Ctrl+Shift+P"),
    ] {
        table.set(action, shortcut(keys)).unwrap();
    }
    let mut window = Window::with_appearance(appearance, MEDIUM, Notes::default());
    let shown = window.take_requests().changed_commands.unwrap();
    assert_eq!(shown[0].shortcut.as_deref(), Some("F2"));

    for keys in ["Ctrl+Q", "Ctrl+,", "Ctrl+/", "Ctrl+P"] {
        window.tap_keys(keys);
        assert!(!window.take_requests().should_quit && window.notes.areas.content.is_some());
        assert_eq!(
            window.text_rect(search::LABEL).map(|text| text.top()),
            Some(4.0)
        );
    }
    window.tap_keys("Ctrl+Shift+P");
    assert!(window.text_shapes().filter(is_search_label).count() == 2);
    window.tap_keys("Esc");
    window.tap_keys("F2");
    assert!(window.notes.areas.settings.is_some());
    window.tap_keys("Ctrl+W");
    assert!(window.take_requests().should_quit);
}

fn is_search_label(shape: &&TextShape) -> bool {
    shape.galley.text() == search::LABEL
}

#[test]
fn given_dialog_when_shortcut_pressed_then_nothing() {
    let mut window = Window::new(MEDIUM);
    window.notes.dialog = Some(OpenDialog::Empty);
    window.run_idle_frames();

    for keys in ["Ctrl+Q", "Ctrl+,", "Ctrl+/"] {
        window.tap_keys(keys);
    }
    window.click_text(search::LABEL);

    assert!(!window.take_requests().should_quit && window.notes.areas.content.is_some());
    assert_eq!(window.text_shapes().filter(is_search_label).count(), 1);
}

fn have_same_look(first: &Window, second: &Window) -> bool {
    first.shapes.len() == second.shapes.len()
        && first
            .shapes
            .iter()
            .zip(&second.shapes)
            .all(|(first, second)| {
                let (Shape::Text(first_text), Shape::Text(second_text)) =
                    (&first.shape, &second.shape)
                else {
                    return first == second;
                };
                // The galleys also have the places of the letters in the font texture, which can
                // be different in the two windows.
                let look = |text: &TextShape| (text.pos, text.override_text_color);
                first.clip_rect == second.clip_rect
                    && look(first_text) == look(second_text)
                    && first_text.galley.job == second_text.galley.job
            })
}

#[test]
fn given_command_of_a_system_client_when_run_then_same_result_as_from_the_menu() {
    for (menu, label, id) in [
        ("Notes", "Settings", "settings"),
        ("Notes", "Keyboard shortcuts", "keyboard-shortcuts"),
        ("Notes", "About Notes", "about"),
        ("Notes", "Quit", "quit"),
        ("Note", "New", "new"),
        ("Note", "Restore a version…", "restore"),
        ("Window", "Sidebar", "sidebar"),
    ] {
        for is_page_open in [false, true] {
            let is_disabled = is_page_open && id == "sidebar";
            if is_disabled {
                continue;
            }
            let open = || {
                let mut window = Window::new(MEDIUM);
                window.focus(editor());
                if is_page_open {
                    window.tap_keys("Ctrl+,");
                }
                window.take_requests();
                window
            };
            let mut expected = open();
            expected.start_from_menu(menu, label);

            let mut window = open();
            window.open_launcher();
            window.start_from_launcher(id);
            window.run_until_frame_loop_waits();

            let name = format!("{id}, page: {is_page_open}");
            assert_eq!(window.take_requests(), expected.take_requests(), "{name}");
            window.has_focus = true;
            for window in [&mut window, &mut expected] {
                window.run_frame(vec![Event::PointerGone]);
                window.run_idle_frames();
            }
            assert_eq!(
                window.notes.started_commands, expected.notes.started_commands,
                "{name}"
            );
            assert_eq!(window.focused(), expected.focused(), "{name}");
            assert!(have_same_look(&window, &expected), "{name}");
        }
    }
}

#[test]
fn given_commands_of_a_system_client_when_frames_run_then_one_in_each_frame_in_sequence() {
    let mut window = Window::new(MEDIUM);
    window.open_launcher();
    for command in ["sort-date", "settings", "new", "rename"] {
        window.start_from_launcher(command);
    }

    window.run_frame(Vec::new());
    assert_eq!(window.notes.started_commands, ["sort-date"]);
    window.run_frame(Vec::new());
    assert!(window.notes.areas.settings.is_some());
    window.run_frame(Vec::new());
    assert_eq!(window.notes.started_commands, ["sort-date", "new"]);
    assert!(window.notes.areas.content.is_some());
    window.run_until_frame_loop_waits();
    assert_eq!(
        window.notes.started_commands,
        ["sort-date", "new", "rename"]
    );
}

#[test]
fn given_commands_that_are_absent_or_disabled_after_the_request_when_frame_runs_then_next_one() {
    let mut window = Window::new(MEDIUM);
    for command in ["restore", "unknown", "new"] {
        window.start_from_launcher(command);
    }
    window.notes.is_restore_disabled = true;

    window.run_frame(Vec::new());

    assert_eq!(window.notes.started_commands, ["new"]);
}

#[test]
fn given_requested_settings_page_when_sidebar_command_follows_then_sidebar_stays_on() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());

    window.start_from_launcher("settings");
    window.start_from_launcher("sidebar");
    window.run_until_frame_loop_waits();

    assert!(window.notes.areas.settings.is_some());
    window.tap_keys("Space");
    assert!(window.notes.areas.sidebar.is_some());
    assert_eq!(window.notes.started_commands, [""; 0]);
}

#[test]
fn given_requested_settings_when_program_removes_them_before_the_frame_then_document_stays() {
    let mut window = Window::new(MEDIUM);

    window.start_from_launcher("settings");
    window.notes.has_settings = false;
    window.run_until_frame_loop_waits();
    window.notes.has_settings = true;
    window.run_idle_frames();

    assert!(window.notes.areas.content.is_some());
    assert_eq!(window.notes.started_commands, [""; 0]);
}

#[test]
fn given_dialog_when_command_requested_then_nothing_also_after_the_dialog() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.take_requests();
    let command_that_opens_dialog = "restore";
    for command in [command_that_opens_dialog, "new", "settings", "quit"] {
        window.start_from_launcher(command);
    }
    window.run_until_frame_loop_waits();
    window.start_from_launcher("new");
    window.run_until_frame_loop_waits();
    window.notes.dialog = None;
    window.run_idle_frames();
    assert_eq!(window.notes.started_commands, ["restore"]);
    assert!(!window.take_requests().should_quit && window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(editor()));

    window.start_from_launcher("new");
    window.run_until_frame_loop_waits();
    assert_eq!(window.notes.started_commands, ["restore", "new"]);
}

#[test]
fn given_dialog_that_the_program_ends_when_command_requested_then_it_runs() {
    let mut window = Window::new(MEDIUM);
    window.start_from_launcher("restore");
    window.run_until_frame_loop_waits();
    assert!(window.notes.dialog.is_some());

    window.notes.dialog = None;
    window.start_from_launcher("rename");
    window.start_from_launcher("new");
    window.run_until_frame_loop_waits();
    assert_eq!(window.notes.started_commands, ["restore", "rename", "new"]);
}

#[test]
fn given_each_way_to_start_a_command_when_it_opens_a_dialog_then_its_input_has_the_focus() {
    type Way = (&'static str, fn(&mut Window));
    let ways: [Way; 5] = [
        ("mouse", |window| window.start_from_menu("Note", "Rename")),
        ("mouse after Alt", |window| {
            window.tap_alt();
            window.start_from_menu("Note", "Rename");
        }),
        ("search", |window| {
            window.tap_keys("Ctrl+/");
            window.type_text("rename");
            window.tap_keys("Enter");
        }),
        ("menu after Alt", |window| {
            window.tap_alt();
            for keys in ["Right", "Down", "Down", "Enter"] {
                window.tap_keys(keys);
            }
        }),
        ("launcher", |window| {
            window.start_from_launcher("rename");
            window.run_idle_frames();
        }),
    ];
    for menu_row in [MenuRowMode::Always, MenuRowMode::AfterAlt] {
        for (name, start) in ways {
            if name == "mouse" && menu_row == MenuRowMode::AfterAlt {
                continue;
            }
            for has_editor_focus in [true, false] {
                let case = format!("{name}, {menu_row:?}, {has_editor_focus}");
                let notes = Notes {
                    does_rename_open_form: true,
                    ..Notes::default()
                };
                let mut window =
                    Window::with_appearance(appearance_with_menu_row(menu_row), MEDIUM, notes);
                let control = if has_editor_focus {
                    editor()
                } else {
                    window.notes.search_id()
                };
                window.focus(control);
                start(&mut window);
                assert!(window.notes.is_rename_form_open(), "{case}");
                let name_input = window.notes.form.controls.unwrap().name_input;
                assert_eq!(window.focused(), Some(name_input), "{case}");
                window.tap_keys("Esc");
                assert!(!window.notes.is_rename_form_open(), "{case}");
                assert_eq!(window.focused(), Some(control), "{case}");
            }
        }
    }
}

#[test]
fn given_open_menu_when_command_requested_then_nothing_also_after_the_menu() {
    let mut window = Window::new(MEDIUM);
    window.click_text("Note");
    window.start_from_launcher("new");
    window.run_until_frame_loop_waits();
    window.tap_keys("Esc");
    assert_eq!(window.text_rect("Rename"), None);
    assert_eq!(window.notes.started_commands, [""; 0]);

    window.start_from_launcher("new");
    window.run_until_frame_loop_waits();
    assert_eq!(window.notes.started_commands, ["new"]);
}

#[test]
fn given_shortcut_and_requested_command_in_one_frame_when_run_then_both() {
    let mut window = Window::new(MEDIUM);
    window.start_from_launcher("rename");
    window.press_keys("Ctrl+,", None);
    assert!(window.notes.areas.settings.is_some() && window.notes.started_commands.is_empty());
    assert_eq!(window.repaint_delay, Duration::ZERO);

    window.run_until_frame_loop_waits();
    assert_eq!(window.notes.started_commands, ["rename"]);
    assert!(window.notes.areas.content.is_some());
}

#[test]
fn given_repeated_key_when_shortcut_taken_then_one_command() {
    #[derive(Debug, PartialEq, Eq)]
    struct TakenShortcut {
        is_pressed: bool,
        is_press_left_in_input: bool,
    }
    let starts_command = TakenShortcut {
        is_pressed: true,
        is_press_left_in_input: false,
    };
    let has_no_effect = TakenShortcut {
        is_pressed: false,
        is_press_left_in_input: false,
    };
    let is_left_for_other_controls = TakenShortcut {
        is_pressed: false,
        is_press_left_in_input: true,
    };
    let ctx = context(appearance_with(""));
    let take_keys = |keys: &str, event: Event| {
        let mut result = None;
        let input = RawInput {
            events: vec![event],
            ..RawInput::default()
        };
        ctx.run_ui(input, |ui| {
            let is_pressed = take_shortcut(ui, shortcut(keys));
            let is_press_left_in_input = ui.input(|input| {
                let mut events = input.events.iter();
                events.any(|event| matches!(event, Event::Key { pressed: true, .. }))
            });
            result = Some(TakenShortcut {
                is_pressed,
                is_press_left_in_input,
            });
        })
        .drop_without_applying_deltas();
        result.unwrap()
    };
    let take = |event| take_keys("Ctrl+N", event);
    assert_eq!(take(key_press("Ctrl+N")), starts_command);
    assert_eq!(take(key_repeat("Ctrl+N")), has_no_effect);
    assert_eq!(take(key_release("Ctrl+N")), has_no_effect);
    for other in ["N", "Ctrl+Shift+N", "Ctrl+Alt+N", "Ctrl+M"] {
        assert_eq!(take(key_press(other)), is_left_for_other_controls);
    }
    // egui has no modifier for `Super`, so it reports only the key.
    let press = key_press("N");
    assert_eq!(take_keys("Super+N", press), is_left_for_other_controls);
}

#[test]
fn given_menus_when_built_then_structure_of_the_design() {
    let shortcuts = ShortcutTable::default();
    let standard = |sidebar| FrameCommandStates {
        shortcuts: &shortcuts,
        settings_disabled_reason: None,
        sidebar,
    };
    let sidebar = SidebarCommandState {
        is_on: true,
        disabled_reason: None,
    };
    let menus = Notes::default()
        .menus()
        .with_frame_commands(&standard(Some(sidebar)));
    let shown: Vec<_> = menus
        .iter()
        .map(|menu| (menu.title.as_str(), labels(menu)))
        .collect();
    assert_eq!(
        shown,
        [
            (
                "Notes",
                vec!["Settings", "Keyboard shortcuts", "About Notes", "-", "Quit"]
            ),
            ("Note", vec!["New", "Rename", "Restore a version…"]),
            ("Selection", vec!["Copy"]),
            ("Window", vec!["Zoom in", "-", "Sidebar", "Sort by"]),
            ("Table", vec!["Insert a row"]),
        ]
    );
    let outlines: Vec<_> = menus.iter().map(Menu::outline).collect();
    assert_eq!(menu_structure::violations(&outlines), []);
    let keys: Vec<_> = menus::listed_commands(&menus)[..4]
        .iter()
        .map(menus::ListedCommand::shortcut)
        .collect();
    let expected = [Some("Ctrl+,"), Some("Super+/"), None, Some("Ctrl+Q")];
    assert_eq!(keys, expected.map(|keys| keys.map(ToOwned::to_owned)));
    let writing = |label: &str, kind| crate::writing::violations(kind, label, &["Notes"]).len();
    for entry in &outlines[0].entries {
        let crate::audit::MenuEntry::Item { kind, label, .. } = entry else {
            panic!("the first menu has no submenu");
        };
        assert_eq!(writing(label, *kind), 0, "{label}");
    }

    let menus_without_sidebar = Menus::new("Notes").with_frame_commands(&standard(None));
    assert_eq!(menus_without_sidebar.len(), 1);
}

#[test]
fn given_menus_when_changed_then_commands_sent_one_time() {
    let mut window = Window::new(MEDIUM);
    let requests = window.take_requests();
    let title = |has_unsaved_changes| {
        Some(WindowTitle {
            text: "Shopping list".to_owned(),
            has_unsaved_changes,
        })
    };
    assert_eq!(requests.title, title(false));
    let commands = requests.changed_commands.unwrap();
    let ids: Vec<_> = commands.iter().map(|command| command.id.as_str()).collect();
    assert_eq!(
        ids,
        [
            "settings",
            "keyboard-shortcuts",
            "about",
            "quit",
            "new",
            "rename",
            "restore",
            "copy",
            "zoom-in",
            "sidebar",
            "sort-name",
            "sort-date",
            "row",
        ]
    );
    assert_eq!(commands[0].other_names, ["Preferences", "Options"]);
    assert_eq!(commands[4].shortcut.as_deref(), Some("Ctrl+N"));
    assert_eq!(commands[10].label, "Sort by › Name");

    window.notes.has_unsaved_changes = true;
    window.run_idle_frames();
    let requests = window.take_requests();
    assert_eq!(requests.title, title(true));
    assert_eq!(requests.changed_commands, None);

    window.notes.is_restore_disabled = true;
    window.run_idle_frames();
    let commands = window.take_requests().changed_commands.unwrap();
    assert_eq!(
        commands[6].disabled_reason.as_deref(),
        Some(NO_OLDER_VERSION)
    );
}

#[test]
fn given_disabled_menu_when_commands_listed_then_its_reason() {
    let command = |id: &'static str| Command::new(id, id);
    let submenu = Submenu::new("Sort by", [command("name").into()]).disabled("No notes.");
    let move_to = Submenu::new("Move to", [command("ideas").into()]);
    let menus = [
        Menu::new("Note", [command("new").into(), move_to.into()]).disabled("No folder."),
        Menu::new("Window", [submenu.into(), command("zoom").into()]),
    ];
    let reasons: Vec<_> = menus::listed_commands(&menus)
        .iter()
        .map(|command| command.disabled_reason)
        .collect();
    let no_folder = Some("No folder.");
    assert_eq!(reasons, [no_folder, no_folder, Some("No notes."), None]);
}

#[test]
fn given_text_when_commands_searched_then_best_names_first() {
    let command = |label: &'static str| Command::new(label, label);
    let many = (0..20).map(|_| Command::new("many", "Table row").into());
    let menus = [
        Menu::new(
            "Note",
            [
                command("Reset the settings").into(),
                command("Settings")
                    .other_names(["Preferences", "Options"])
                    .into(),
                command("Presettings").into(),
                command("Settle").into(),
                command("Übersicht").into(),
                Submenu::new("Sort by", [command("Name").into()]).into(),
            ],
        ),
        Menu::new("Table", many),
        Menu::new(
            "Other",
            [
                command("Table").into(),
                command("Prefer this note").into(),
                command("Make the text optimal").into(),
            ],
        ),
    ];
    let commands = menus::listed_commands(&menus);
    let search = |query: &str| -> Vec<String> {
        let term = SearchTerm::new(query);
        let found = term.map(|term| term.best_matches(&commands));
        found
            .unwrap_or_default()
            .iter()
            .map(|command| command.label.clone().into_owned())
            .collect()
    };
    assert_eq!(
        search("sett"),
        ["Settings", "Settle", "Reset the settings", "Presettings"]
    );
    assert_eq!(search("SETTINGS")[0], "Settings");
    assert_eq!(search("preferences"), ["Settings"]);
    // `Settings` has the other name `Preferences`, and a label counts more.
    assert_eq!(search("pref"), ["Prefer this note", "Settings"]);
    assert_eq!(search("opti"), ["Make the text optimal", "Settings"]);
    assert_eq!(search("übers"), ["Übersicht"]);
    assert_eq!(search("name"), ["Sort by › Name"]);
    assert_eq!(search("sort by"), ["Sort by › Name"]);
    assert_eq!(search("ttings").len(), 3);
    assert_eq!(search("print"), Vec::<String>::new());
    assert_eq!(search(""), Vec::<String>::new());
    let found = search("table");
    assert_eq!((found.len(), found[0].as_str()), (MAX_ITEMS, "Table"));
}

#[test]
fn given_command_search_when_command_typed_then_enter_starts_it() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());

    window.tap_keys("Ctrl+/");
    window.type_text("rename");
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, ["rename"]);
    assert_eq!(window.focused(), Some(editor()));
    window.tap_keys("Space");
    assert_eq!(window.notes.editor_activation_count, 1);
}

#[test]
fn given_command_search_when_space_typed_then_it_is_a_part_of_the_text() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+/");
    window.type_text("zoom i");
    assert_eq!(window.notes.started_commands, Vec::<String>::new());
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, ["zoom-in"]);
}

#[test]
fn given_settings_from_the_search_when_space_pressed_then_back_button_has_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.tap_keys("Ctrl+/");
    window.type_text("preferences");
    window.tap_keys("Enter");
    assert!(window.notes.areas.settings.is_some());
    window.tap_keys("Space");
    assert!(window.notes.areas.content.is_some());
}

#[test]
fn given_command_search_when_arrow_keys_used_then_different_command() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+/");
    window.type_text("sort");
    let results = ["Sort by › Name", "Sort by › Date"];
    assert!(
        results
            .iter()
            .all(|label| window.text_rect(label).is_some())
    );
    window.tap_keys("Down");
    window.tap_keys("Down");
    window.tap_keys("Up");
    // This text finds a command only if the arrow keys did not move the caret.
    window.type_text(" by");
    window.tap_keys("Down");
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, ["sort-date"]);
}

#[test]
fn given_command_search_when_commands_change_then_same_current_command() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+/");
    window.type_text("re");
    window.tap_keys("Down");
    window.check_text_look("Restore a version…", TextStyle::Body, Role::OnAccent);
    window.notes.is_restore_disabled = true;
    window.run_idle_frames();
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, Vec::<String>::new());
    window.notes.is_restore_disabled = false;
    window.notes.has_revert_before_restore = true;
    window.run_idle_frames();
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, ["restore"]);
}

#[test]
fn given_command_search_when_closed_without_command_then_focus_back_and_empty_again() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    for closes_with_mouse in [false, true] {
        window.tap_keys("Ctrl+/");
        window.type_text("ren");
        assert!(window.text_rect("Rename").is_some());
        if closes_with_mouse {
            window.click(pos2(100.0, 300.0));
        } else {
            window.tap_keys("Esc");
        }
        assert!(window.text_rect("Rename").is_none());
        assert_eq!(window.focused(), Some(editor()));
    }
    window.tap_keys("Ctrl+/");
    assert_eq!(window.text_shapes().filter(is_search_label).count(), 2);
    assert_eq!(window.notes.started_commands, Vec::<String>::new());
}

#[test]
fn given_search_title_when_used_then_panel_at_its_place() {
    let mut window = Window::new(MEDIUM);
    window.check_text_look(search::LABEL, TextStyle::Body, Role::TextMuted);
    let label = window.text_rect(search::LABEL).unwrap();
    let right = 600.0 - 12.0;
    assert!((right - 1.0..=right).contains(&label.right()), "{label}");
    let title_left = label.left() - 8.0 - 16.0 - 12.0;
    let raised = window.color(Role::SurfaceRaised);
    let hover_place = pos2(title_left + 2.0, 5.0);
    assert_eq!(window.visible_fill_at(hover_place), raised);
    window.move_cursor_to(label.center());
    window.run_idle_frames();
    assert_eq!(
        window.visible_fill_at(hover_place),
        window.color(Role::Fill)
    );
    window.check_text_look(search::LABEL, TextStyle::Body, Role::Text);

    window.press_mouse(label.center());
    window.run_idle_frames();
    let panel_without_text = Rect::from_min_size(pos2(240.0, 0.0), vec2(360.0, 44.0));
    assert_eq!(search_panel(&window), Some(panel_without_text));
    window.release_mouse(label.center());
    window.run_idle_frames();
    window.type_text("re");
    // The results are `Rename`, `Restore a version…`, and `Settings`, which has the other name
    // `Preferences`.
    let rows_height = 3.0 * 28.0;
    let height = 8.0 + 28.0 + 4.0 + 4.0 + rows_height + 4.0;
    let panel_with_rows = Rect::from_min_size(panel_without_text.min, vec2(360.0, height));
    assert_eq!(search_panel(&window), Some(panel_with_rows));
    let row = window.text_rect("Restore a version…").unwrap();
    assert_eq!(row.min.y, 44.0 + 28.0 + 4.0);
    window.click(row.center());
    assert_eq!(window.notes.started_commands, ["restore"]);
    assert_eq!(search_panel(&window), None);
}

#[test]
fn given_each_scale_when_search_used_with_the_keyboard_then_sizes_of_the_design() {
    for scale in Scale::ALL.iter().copied() {
        let mut window = Window::at_scale(scale, MEDIUM);
        let factor = scale.factor();
        let global_scale = window.appearance.scale();
        let pixels = |points: f32| global_scale.round(points);
        window.focus(SearchTitle::id());
        window.check_text_look(search::LABEL, TextStyle::Body, Role::TextMuted);
        let label = window.text_rect(search::LABEL).unwrap();
        let label_width = (label.width() * factor).ceil() / factor;
        let label_left = 600.0 - 12.0 - label_width;
        assert!((label.left() - label_left).abs() < 0.01, "{scale:?}");
        let title = rect(label_left - 36.0, 0.0, 600.0, pixels(28.0));
        let ring_width = window.appearance.length(Length::LineFocus);
        assert!((ring_width - pixels(2.0)).abs() < 0.01, "{scale:?}");
        check_near(scale, window.focus_ring_rect().unwrap(), title, 0.01);
        let icon_place = pos2(title.left() + 12.0, 6.0);
        let icon = Rect::from_min_size(icon_place, Vec2::splat(16.0));
        let is_icon = |shape: &ClippedShape| {
            let place = shape.shape.visual_bounding_rect();
            place.is_positive() && icon.expand(0.5).contains_rect(place)
        };
        assert!(window.shapes.iter().any(is_icon), "{scale:?}");

        window.tap_keys("Space");
        check_near(
            scale,
            search_panel(&window).unwrap(),
            rect(240.0, 0.0, 600.0, 44.0),
            0.01,
        );
        window.type_text("re");
        let height = 40.0 + 4.0 + 3.0 * pixels(28.0) + 4.0;
        check_near(
            scale,
            search_panel(&window).unwrap(),
            rect(240.0, 0.0, 600.0, height),
            0.01,
        );
        window.check_text_look("Rename", TextStyle::Body, Role::OnAccent);
        window.tap_keys("Esc");
        assert_eq!(window.focused(), Some(SearchTitle::id()), "{scale:?}");
    }
}

#[test]
fn given_search_title_when_cursor_rests_then_name_and_shortcut() {
    let mut window = Window::new(MEDIUM);
    let label = window.text_rect(search::LABEL).unwrap();

    window.rest_cursor_at(label.center());

    assert!(window.text_rect("Search commands  Ctrl+/").is_some());
}

#[test]
fn given_disabled_command_when_found_then_reason() {
    let mut window = Window::new(MEDIUM);
    window.notes.is_restore_disabled = true;
    window.tap_keys("Ctrl+/");
    window.type_text("restore");

    assert!(window.text_rect(NO_OLDER_VERSION).is_some());
}

#[test]
fn given_settings_from_the_search_when_key_follows_immediately_then_back_button_gets_it() {
    let mut window = Window::new(MEDIUM);
    let input = window.notes.search_id();
    window.focus(input);
    window.tap_keys("Ctrl+/");
    window.type_text("preferences");
    for key in ["Enter", "Space"] {
        window.run_frame(vec![key_press(key)]);
        window.run_frame(vec![key_release(key)]);
    }
    window.run_idle_frames();

    assert!(window.notes.areas.settings.is_none() && window.notes.areas.content.is_some());
    assert_eq!(window.focused(), Some(input));
}

#[test]
fn given_settings_from_the_search_after_alt_when_esc_pressed_then_back_button_has_the_focus() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.tap_alt();
    window.click_text(search::LABEL);
    window.type_text("preferences");
    window.tap_keys("Enter");
    window.tap_keys("Esc");
    assert!(window.notes.areas.settings.is_some());
    window.tap_keys("Space");
    let is_back_button_activated = window.notes.areas.settings.is_none();
    assert!(is_back_button_activated);
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_command_search_when_window_gets_narrow_then_visible_control_has_the_focus_after_it() {
    let mut window = Window::new(MEDIUM);
    window.focus(places());
    window.tap_keys("Ctrl+/");
    window.size_pixels = NARROW;
    window.run_idle_frames();
    window.tap_keys("Esc");
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_command_search_when_window_loses_the_focus_then_closed() {
    let mut window = Window::new(MEDIUM);
    window.focus(editor());
    window.tap_keys("Ctrl+/");
    window.type_text("ren");

    window.has_focus = false;
    window.run_frame(vec![Event::WindowFocused(false)]);
    window.run_idle_frames();
    assert_eq!(search_panel(&window), None);

    window.has_focus = true;
    window.run_frame(vec![Event::WindowFocused(true)]);
    window.run_idle_frames();
    assert_eq!(search_panel(&window), None);
    assert_eq!(window.focused(), Some(editor()));
}

fn search_panel(window: &Window) -> Option<Rect> {
    let menu_outline = window.color(Role::BorderStrong);
    let menu_fill = window.color(Role::SurfaceRaised);
    window.shapes.iter().find_map(|shape| match &shape.shape {
        Shape::Rect(rect) if rect.stroke.color == menu_outline && rect.fill == menu_fill => {
            Some(rect.rect)
        }
        _ => None,
    })
}

#[test]
fn given_unknown_name_when_searched_then_sentence() {
    let mut window = Window::new(MEDIUM);
    window.tap_keys("Ctrl+/");
    window.type_text("print");

    window.check_text_look(search::NO_COMMAND, TextStyle::Body, Role::TextMuted);
    let message = window.text_rect(search::NO_COMMAND).unwrap();
    assert_eq!(message.min, pos2(240.0 + 12.0, 44.0));
    assert_eq!(
        search_panel(&window).unwrap().height(),
        44.0 + 2.0 * 20.0 + 8.0
    );
    window.tap_keys("Enter");
    assert_eq!(window.notes.started_commands, Vec::<String>::new());
    assert!(search_panel(&window).is_some());
}

#[test]
fn given_search_in_a_popup_when_used_then_command_and_no_lost_key() {
    let mut window = Window::new(MEDIUM);
    let compositor = TestCompositor::install(&window.ctx);
    compositor.use_for_overlays(&window.ctx);
    window.has_popup_surfaces = true;
    window.run_idle_frames();
    window.focus(editor());
    window.tap_keys("Ctrl+/");
    let send_to_both = |window: &mut Window, popup_events: &[Event], events: Vec<Event>| {
        for popup in &mut *compositor.popups() {
            popup.events_in_pixels.extend(popup_events.iter().cloned());
        }
        compositor.begin_frame();
        window.run_frame(events);
        compositor.close_popups_not_shown();
    };
    let send = |window: &mut Window, events: Vec<Event>| send_to_both(window, &events, Vec::new());
    let surface_pixels = |compositor: &TestCompositor| compositor.popups()[0].screen_rect_pixels;
    let height = |compositor: &TestCompositor| surface_pixels(compositor).height();
    assert_eq!(height(&compositor), 44.0);
    assert_eq!(surface_pixels(&compositor).right_top(), pos2(600.0, 0.0));

    let press = |letter: &str| {
        let text = Event::Text(letter.to_lowercase());
        vec![key_press(letter), text]
    };
    // A fast user types the first letter before the popup has the keyboard.
    send_to_both(&mut window, &[], press("Z"));
    send(&mut window, vec![key_release("Z")]);
    send(&mut window, press("O"));
    send(&mut window, vec![key_release("O")]);
    assert_eq!(height(&compositor), 40.0 + 4.0 + 28.0 + 4.0);
    send(&mut window, vec![key_press("Enter")]);
    send(&mut window, vec![key_release("Enter")]);
    assert_eq!(window.notes.started_commands, ["zoom-in"]);

    window.run_frame(vec![key_press("Space")]);
    window.run_frame(vec![key_release("Space")]);
    assert_eq!(window.notes.editor_activation_count, 1);
}

#[test]
fn given_menu_row_after_alt_when_search_used_then_same_as_with_the_row() {
    let appearance = appearance_with_menu_row(MenuRowMode::AfterAlt);
    let mut window = Window::with_appearance(appearance, MEDIUM, Notes::default());
    assert_eq!(window.area_below_menu_row().top(), 0.0);
    assert!(window.text_rect(search::LABEL).is_none());
    window.focus(editor());

    window.tap_keys("Ctrl+/");
    assert_eq!(search_panel(&window).unwrap().right_top(), pos2(600.0, 0.0));
    window.tap_keys("Esc");
    window.tap_keys("Ctrl+,");
    window.click_text("Back");
    assert_eq!(window.focused(), Some(editor()));
}

#[test]
fn given_search_from_a_row_after_alt_when_esc_pressed_then_each_one_closes_one_level() {
    let appearance = appearance_with_menu_row(MenuRowMode::AfterAlt);
    let mut window = Window::with_appearance(appearance, MEDIUM, Notes::default());
    window.focus(editor());
    window.tap_alt();
    assert_eq!(window.area_below_menu_row().top(), 28.0);
    window.click_text(search::LABEL);
    assert!(search_panel(&window).is_some());
    window.tap_keys("Esc");
    assert_eq!(search_panel(&window), None);
    assert_eq!(window.area_below_menu_row().top(), 28.0);
    window.tap_keys("Esc");
    assert_eq!(window.focused(), Some(editor()));
    assert_eq!(window.area_below_menu_row().top(), 0.0);
}

#[test]
fn given_row_after_alt_when_tab_pressed_then_first_control_below_the_row_has_the_focus() {
    let appearance = appearance_with_menu_row(MenuRowMode::AfterAlt);
    let mut window = Window::with_appearance(appearance, MEDIUM, Notes::default());
    window.focus(editor());
    window.tap_alt();
    window.tap_keys("Tab");
    assert_eq!(window.area_below_menu_row().top(), 0.0);
    assert_eq!(window.focused(), Some(window.notes.new_button_id()));
}

#[test]
fn given_small_window_when_shown_then_cut_off_and_usable() {
    for size in [
        vec2(240.0, 300.0),
        vec2(100.0, 60.0),
        vec2(30.0, 20.0),
        vec2(1.0, 1.0),
    ] {
        for scale in [Scale::Percent100, Scale::Percent200] {
            let appearance = appearance_at_scale(scale);
            let mut window = Window::with_appearance(appearance, size, Notes::default());
            let toolbar_past_the_edge = window.notes.areas.toolbar.unwrap();
            assert_eq!(toolbar_past_the_edge.top(), 32.0);
            assert_eq!(toolbar_past_the_edge.height(), 28.0);
            window.focus(editor());
            window.tap_keys("Ctrl+/");
            window.type_text("rename");
            window.tap_keys("Enter");
            assert_eq!(window.notes.started_commands, ["rename"]);
            window.tap_keys("Ctrl+,");
            assert!(window.notes.areas.settings.is_some());
            let is_back_button_visible = size.y > 40.0 * scale.factor();
            if is_back_button_visible {
                window.tap_keys("Space");
                assert!(window.notes.areas.content.is_some());
            }
        }
    }
}

#[test]
fn given_window_that_cuts_off_controls_when_tab_pressed_then_each_stop_is_visible() {
    for &scale in Scale::ALL {
        let mut window = Window::at_scale(scale, vec2(75.0, 300.0));
        let search = window.notes.search_id();
        let is_visible = |window: &Window, control| {
            let response = window.ctx.read_response(control).unwrap();
            response.interact_rect.is_positive()
        };
        assert!(!is_visible(&window, search), "{scale:?}");

        for keys in ["Tab", "Shift+Tab"] {
            let mut stops = Vec::new();
            for _ in 0..6 {
                window.tap_keys(keys);
                let focused = window.focused().unwrap();
                assert!(is_visible(&window, focused), "{scale:?} {keys}");
                stops.push(focused);
            }
            assert!(stops.contains(&editor()), "{scale:?} {keys}");
        }
    }
}

#[test]
fn given_control_with_the_focus_when_smaller_window_cuts_it_off_then_visible_control_has_it() {
    for &scale in Scale::ALL {
        let window = || Window::at_scale(scale, NARROW);
        let resize = |window: &mut Window, size: Vec2| {
            window.size_pixels = size * scale.factor();
            window.run_until_frame_loop_waits();
        };

        let mut narrow = window();
        let search = narrow.notes.search_id();
        narrow.focus(search);
        resize(&mut narrow, vec2(75.0, 300.0));
        assert_eq!(narrow.focused(), Some(editor()), "{scale:?}");

        let height_that_shows_only_the_toolbar = 60.0;
        let mut low = window();
        low.focus(editor());
        resize(&mut low, vec2(400.0, height_that_shows_only_the_toolbar));
        let focused = low.ctx.read_response(low.focused().unwrap()).unwrap();
        let toolbar = low.notes.areas.toolbar.unwrap();
        assert!(toolbar.contains_rect(focused.rect), "{scale:?}");
        assert!(focused.interact_rect.is_positive(), "{scale:?}");

        let height_that_shows_no_control = 20.0;
        let mut lower = window();
        lower.focus(editor());
        resize(&mut lower, vec2(400.0, height_that_shows_no_control));
        assert_eq!(lower.focused(), Some(editor()), "{scale:?}");
        resize(&mut lower, NARROW);
        assert_eq!(lower.focused(), Some(editor()), "{scale:?}");
    }
}

#[test]
fn given_long_paragraph_when_shown_in_a_wide_window_then_lines_of_80_characters_at_the_left() {
    let words = "The market closes at 18:00 on Saturday. ".repeat(20);
    let wide = "MWMW MWMWM ".repeat(60);
    let narrow = "il ili lil ".repeat(60);
    let unbroken = "l".repeat(500);
    for text in [&words, &wide, &narrow, &unbroken] {
        for width in [200.0, 1600.0, 6000.0] {
            let ctx = context(appearance_with(""));
            let mut available_width = None;
            let input = input_of_window(vec2(width, 900.0));
            let mut output = ctx.run_ui(input, |ui| {
                available_width = Some(ui.available_width());
                paragraph(ui, text);
            });
            let shapes = mem::take(&mut output.shapes);
            output.drop_without_applying_deltas();
            let galley = shapes.iter().find_map(|shape| match &shape.shape {
                Shape::Text(text) => Some((text.pos.x, Arc::clone(&text.galley))),
                _ => None,
            });
            let (left, galley) = galley.unwrap();
            assert_eq!(left, 0.0);
            assert!(galley.size().x <= available_width.unwrap());
            let line_lengths = galley.rows.iter().map(|row| row.glyphs.len());
            let longest_line_characters = line_lengths.max().unwrap();
            assert!(longest_line_characters <= 80);
            if width > 1000.0 {
                assert!(longest_line_characters > 60, "{longest_line_characters}");
            }
        }
    }
}

#[test]
fn given_empty_view_when_shown_then_muted_sentence_at_the_top_left() {
    let mut window = Window::new(MEDIUM);
    let ctx = window.ctx.clone();
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        empty_view(ui, SENTENCE);
    });
    window.shapes = mem::take(&mut output.shapes);
    output.drop_without_applying_deltas();

    window.check_text_look(SENTENCE, TextStyle::Body, Role::TextMuted);
    assert_eq!(window.text_rect(SENTENCE).unwrap().min, Pos2::ZERO);
}

#[test]
fn given_scrollable_text_when_shown_then_padding_of_24_and_scrollbar_at_the_edge() {
    let ctx = context(appearance_with(""));
    let mut place = None;
    let mut run_frame = || {
        ctx.run_ui(input_of_window(vec2(1000.0, 400.0)), |ui| {
            let content = Content::text(|place: &mut Option<Rect>, ui: &mut Ui| {
                *place = Some(ui.max_rect());
                ui.allocate_exact_size(vec2(10.0, 1000.0), Sense::hover());
            });
            AppFrame::new(Menus::new("Notes"), content.scrollable()).show(ui, &mut place);
        })
        .drop_without_applying_deltas();
    };
    run_frame();
    run_frame();
    let place = place.unwrap();
    assert_eq!(place.min, pos2(24.0, 28.0 + 24.0));
    let scrollbar_width = 12.0;
    assert_eq!(place.right(), 1000.0 - scrollbar_width - 24.0);
}
