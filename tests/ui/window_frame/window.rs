use std::process::Command;
use std::{array, io};

use egui::{Color32, Id, Key, Rect, Ui, pos2, vec2};
use egui_muffin::{App, Popup, PopupKind, Side, WindowOptions};
use muffin_theme::{Focus, Role};
use test_guest::{
    FocusReport, InputReport, PlaceReport, change_settings, exit_on_error, fill_surface,
    light_color, pressed_keys, program_name,
};

const OPEN_MENU_KEY: Key = Key::F2;
const START_SLOW_CLIENT_KEY: Key = Key::F3;
const START_SILENT_CLIENT_KEY: Key = Key::F4;
const NEXT_SETTINGS_KEY: Key = Key::F5;
const TOGGLE_UNSAVED_CHANGES_KEY: Key = Key::F6;
const TOGGLE_FULL_SCREEN_KEY: Key = Key::F8;

const SETTINGS_IN_SEQUENCE: [&str; 3] = ["theme: dark\n", "scale: 150\n", "scale: 100\n"];

struct Program {
    name: &'static str,
    title: &'static str,
    icon: &'static str,
    starts_with_unsaved_changes: bool,
    program_after_first_frame: Option<&'static str>,
}

const HOME: Program = Program {
    name: "frame-home",
    title: "Home",
    icon: "folder",
    starts_with_unsaved_changes: false,
    program_after_first_frame: Some("/bin/frame-note"),
};

const NOTE: Program = Program {
    name: "frame-note",
    title: "Shopping list",
    icon: "note",
    starts_with_unsaved_changes: true,
    program_after_first_frame: None,
};

impl Program {
    fn window_options(&self) -> WindowOptions {
        WindowOptions {
            title: self.title.to_owned(),
            app_id: self.name.to_owned(),
            icon: self.icon.to_owned(),
        }
    }
}

struct Window {
    program: &'static Program,
    focus_report: FocusReport,
    input_report: InputReport,
    place_report: PlaceReport,
    is_menu_open: bool,
    has_unsaved_changes: bool,
    is_full_screen: bool,
    remaining_settings: array::IntoIter<&'static str, { SETTINGS_IN_SEQUENCE.len() }>,
}

// The empty content area of the compositor has a different color.
fn content_color() -> Color32 {
    light_color(Role::SurfaceSunken, Focus::Focused)
}

impl Window {
    fn new(program: &'static Program) -> Self {
        Self {
            program,
            focus_report: FocusReport::new(program.name),
            input_report: InputReport::new(program.name),
            place_report: PlaceReport::new(program.name, program.name),
            is_menu_open: false,
            has_unsaved_changes: program.starts_with_unsaved_changes,
            is_full_screen: false,
            remaining_settings: SETTINGS_IN_SEQUENCE.into_iter(),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.focus_report.update(ui);
        self.input_report.update(ui);
        fill_surface(ui, content_color());
        if self.is_menu_open {
            self.show_menu(ui);
        }
    }

    fn show_menu(&mut self, ui: &Ui) {
        let menu = Popup {
            id: Id::unique("menu"),
            kind: PopupKind::Menu,
            anchor_px: Rect::from_min_size(pos2(0.0, 0.0), vec2(1.0, 1.0)),
            side: Side::Below,
            gap_px: 0,
            size_px: vec2(120.0, 40.0),
        };
        let shown = menu.show(ui.ctx(), |ui| fill_surface(ui, content_color()));
        if shown.is_none() {
            self.is_menu_open = false;
            println!("{}: menu closed", self.program.name);
        }
    }

    fn apply_key(&mut self, key: Key, app: &mut App) -> io::Result<()> {
        let name = self.program.name;
        match key {
            OPEN_MENU_KEY => {
                self.is_menu_open = true;
                println!("{name}: menu opens");
                app.context().request_repaint();
            }
            START_SLOW_CLIENT_KEY => {
                Command::new("/bin/frame-slow").spawn()?;
            }
            START_SILENT_CLIENT_KEY => {
                Command::new("/bin/frame-silent").spawn()?;
            }
            NEXT_SETTINGS_KEY => {
                let settings = self
                    .remaining_settings
                    .next()
                    .ok_or_else(|| io::Error::other("no more settings"))?;
                change_settings(settings)?;
                println!("{name}: settings changed");
            }
            TOGGLE_UNSAVED_CHANGES_KEY => {
                self.has_unsaved_changes = !self.has_unsaved_changes;
                app.set_title(self.program.title, self.has_unsaved_changes)?;
            }
            TOGGLE_FULL_SCREEN_KEY => {
                self.is_full_screen = !self.is_full_screen;
                app.set_full_screen(self.is_full_screen)?;
            }
            _ => {}
        }
        Ok(())
    }
}

fn run(program: &'static Program) -> io::Result<()> {
    let mut app = App::open_with(program.window_options())?;
    app.set_title(program.title, program.starts_with_unsaved_changes)?;
    let mut window = Window::new(program);
    let mut program_after_first_frame = program.program_after_first_frame;
    while !app.close_requested() {
        let mut keys = Vec::new();
        app.next_frame(|ui| {
            keys.extend(pressed_keys(ui));
            window.ui(ui);
        })?;
        window.place_report.update(app.window_rect());
        if let Some(path) = program_after_first_frame.take() {
            Command::new(path).spawn()?;
        }
        for key in keys {
            window.apply_key(key, &mut app)?;
        }
    }
    println!("{}: closes", program.name);
    Ok(())
}

fn main() {
    let name = program_name();
    let program = [&HOME, &NOTE]
        .into_iter()
        .find(|program| program.name == name)
        .ok_or_else(|| io::Error::other("no window has this name"));
    exit_on_error(name, program.and_then(run));
}
