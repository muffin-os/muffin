//! This program shows the checkbox, the radio button, and the toggle. The top
//! half has each value in each state as a picture. The bottom half has controls
//! that the user can use.
//!
//! The program prints the position of each part, and a line for each change of a
//! value and of the focus. F5 selects the dark theme in the settings file. F6
//! starts `toggle-controls-strip`, which can take the focus from this window. F7
//! prints the audit records of the frame.

use std::fmt::Debug;
use std::process::{Command, exit};
use std::{fs, io};

use egui::{Key, Pos2, Rect, Response, Ui, UiBuilder, Vec2, pos2, vec2};
use muffin_settings::SETTINGS_PATH;
use muffin_theme::{Base, Role, TextStyle};
use muffin_ui::controls::checkbox::{Checkbox, Look, Value};
use muffin_ui::controls::radio_button::{RadioGroup, RadioOption};
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::states::State;
use muffin_ui::{audit, keys, probe, runtime, style, text};

const NAME: &str = "toggle-controls";
const WINDOW: Vec2 = vec2(640.0, 640.0);
const ROW: f32 = 28.0;

// The rows and the columns of the pictures. They also fit in a window that has
// half the width of the screen.
const FIRST_CELL: Pos2 = pos2(72.0, 28.0);
const CELL_DISTANCE: Vec2 = vec2(100.0, 36.0);
const PICTURES: [(&str, &str, Picture); 7] = [
    ("checkbox-off", "Off", Picture::Checkbox(Value::Off)),
    ("checkbox-on", "On", Picture::Checkbox(Value::On)),
    ("checkbox-mixed", "Mixed", Picture::Checkbox(Value::Mixed)),
    ("radio-off", "Off", Picture::RadioButton(false)),
    ("radio-on", "On", Picture::RadioButton(true)),
    ("toggle-off", "Off", Picture::Toggle(false)),
    ("toggle-on", "On", Picture::Toggle(true)),
];
const COLUMNS: [(&str, State); 5] = [
    ("default", State::Default),
    ("hover", State::Hover),
    ("focus", State::Default),
    ("pressed", State::Pressed),
    ("disabled", State::Disabled),
];

/// The top edge of the controls. The strip covers the space above them.
const CONTROLS_TOP: f32 = 336.0;
const LEFT_COLUMN: f32 = 16.0;
const RIGHT_COLUMN: f32 = 336.0;
const COLUMN_WIDTH: f32 = 288.0;

const SIZES: [RadioOption<&str>; 3] = [
    RadioOption::new("Small", "Small"),
    RadioOption::new("Medium", "Medium"),
    RadioOption::new("Large", "Large"),
];

#[derive(Clone, Copy)]
enum Picture {
    Checkbox(Value),
    RadioButton(bool),
    Toggle(bool),
}

impl Picture {
    fn show(self, ui: &mut Ui, look: Look) -> Rect {
        match self {
            Self::Checkbox(value) => Checkbox::new("Sound").show_picture(ui, value, look),
            Self::RadioButton(is_on) => RadioOption::new((), "Large").show_picture(ui, is_on, look),
            Self::Toggle(is_on) => Toggle::new("Wi-Fi").show_picture(ui, is_on, look),
        }
    }
}

/// Adds contents at `min`, which are not wider than `width`.
fn show_at<T>(ui: &mut Ui, min: Pos2, width: f32, show: impl FnOnce(&mut Ui) -> T) -> T {
    let place = Rect::from_min_size(ui.max_rect().min + min.to_vec2(), vec2(width, ROW));
    show(&mut ui.new_child(UiBuilder::new().max_rect(place)))
}

fn show_caption(ui: &mut Ui, min: Pos2, words: &str) -> Response {
    let caption = text::job(ui.ctx(), words, TextStyle::Caption, Role::TextMuted);
    show_at(ui, min, COLUMN_WIDTH, |ui| ui.label(caption))
}

fn show_pictures(ui: &mut Ui) {
    let cell_left = |column: usize| FIRST_CELL.x + column as f32 * CELL_DISTANCE.x;
    for (column, (state_name, _)) in COLUMNS.into_iter().enumerate() {
        show_caption(ui, pos2(cell_left(column), 8.0), state_name);
    }
    for (row, (name, value, picture)) in PICTURES.into_iter().enumerate() {
        let top = FIRST_CELL.y + row as f32 * CELL_DISTANCE.y;
        show_caption(ui, pos2(LEFT_COLUMN, top + 6.0), value);
        for (column, (state_name, state)) in COLUMNS.into_iter().enumerate() {
            let left = cell_left(column);
            let look = Look {
                state,
                has_focus: state_name == "focus",
            };
            let place = show_at(ui, pos2(left, top), CELL_DISTANCE.x, |ui| {
                picture.show(ui, look)
            });
            probe::widget(ui.ctx(), &format!("{name}-{state_name}"), place);
        }
    }
}

struct Demo {
    has_completed: bool,
    has_images: bool,
    has_documents: bool,
    size: &'static str,
    is_quiet: bool,
    focus: Option<String>,
    base: Base,
    has_window_focus: bool,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report_window(ui);
        show_pictures(ui);
        self.show_checkboxes(ui);
        self.show_size(ui);
        self.show_quiet_mode(ui);
        show_disabled_controls(ui);
        if ui.input(|input| input.key_pressed(Key::F5)) {
            report_error(select_dark_theme());
        }
        if ui.input(|input| input.key_pressed(Key::F6)) {
            let strip = Command::new("/bin/toggle-controls-strip").spawn();
            report_error(strip.map(drop));
        }
        if ui.input(|input| input.key_pressed(Key::F7)) {
            for record in audit::take_records(ui.ctx()) {
                println!("{NAME}: record {record:?}");
            }
            println!("{NAME}: end of records");
        }
    }

    fn report_window(&mut self, ui: &Ui) {
        let base = style::appearance(ui.ctx()).theme.base();
        if self.base != base {
            self.base = base;
            println!("{NAME}: theme {}", base.name());
        }
        let has_window_focus = ui.input(|input| input.focused);
        if self.has_window_focus != has_window_focus {
            self.has_window_focus = has_window_focus;
            println!("{NAME}: window focus={has_window_focus}");
        }
    }

    /// Prints a change of the value and of the focus. `focus_name` is the name of
    /// the part that has the focus if this control has it.
    fn report(&mut self, name: &str, focus_name: &str, control: &Response, value: impl Debug) {
        probe::widget(&control.ctx, name, control.rect);
        if control.changed() {
            println!("{NAME}: changed {name} to {value:?}");
        }
        if keys::has_focus(&control.ctx, control.id) && self.focus.as_deref() != Some(focus_name) {
            println!("{NAME}: focus {focus_name}");
            self.focus = Some(focus_name.to_owned());
        }
    }

    fn show_checkboxes(&mut self, ui: &mut Ui) {
        let place = |row: u8| pos2(LEFT_COLUMN, CONTROLS_TOP + f32::from(row) * ROW);
        let item_place = |row| place(row) + vec2(24.0, 0.0);

        let include = show_at(ui, place(0), COLUMN_WIDTH, |ui| {
            Checkbox::new("Include the completed items").show(ui, &mut self.has_completed)
        });
        self.report("include", "include", &include, self.has_completed);

        let mut value = Value::of_group([self.has_images, self.has_documents]);
        let group = show_at(ui, place(1), COLUMN_WIDTH, |ui| {
            Checkbox::new("Attachments").show_for_group(ui, &mut value)
        });
        if group.changed() {
            self.has_images = value == Value::On;
            self.has_documents = value == Value::On;
        }
        self.report("attachments", "attachments", &group, value);

        let images = show_at(ui, item_place(2), COLUMN_WIDTH, |ui| {
            Checkbox::new("Images").show(ui, &mut self.has_images)
        });
        self.report("images", "images", &images, self.has_images);
        let documents = show_at(ui, item_place(3), COLUMN_WIDTH, |ui| {
            Checkbox::new("Documents").show(ui, &mut self.has_documents)
        });
        self.report("documents", "documents", &documents, self.has_documents);
    }

    fn show_size(&mut self, ui: &mut Ui) {
        let place = pos2(RIGHT_COLUMN, CONTROLS_TOP);
        let group = show_at(ui, place, COLUMN_WIDTH, |ui| {
            RadioGroup::new(&SIZES).show(ui, &mut self.size)
        });
        self.report("size", self.size, &group, self.size);
    }

    fn show_quiet_mode(&mut self, ui: &mut Ui) {
        let place = pos2(RIGHT_COLUMN, CONTROLS_TOP + 3.0 * ROW);
        let toggle = show_at(ui, place, COLUMN_WIDTH, |ui| {
            let toggle = Toggle::new("Quiet mode").full_width();
            toggle.show(ui, &mut self.is_quiet)
        });
        self.report("quiet", "quiet", &toggle, self.is_quiet);
    }
}

/// Shows disabled controls. Each one has its reason as a text below it.
fn show_disabled_controls(ui: &mut Ui) {
    let place = |left, row: u8| pos2(left, CONTROLS_TOP + f32::from(row) * ROW);

    let reason = "The archive is empty.";
    let archive = show_at(ui, place(LEFT_COLUMN, 5), COLUMN_WIDTH, |ui| {
        let checkbox = Checkbox::new("Include the archive").disabled(reason);
        checkbox.show(ui, &mut true)
    });
    show_caption(ui, place(LEFT_COLUMN, 6), reason);

    let reason = "The computer has no Bluetooth.";
    let bluetooth = show_at(ui, place(RIGHT_COLUMN, 5), COLUMN_WIDTH, |ui| {
        let toggle = Toggle::new("Bluetooth").full_width().disabled(reason);
        toggle.show(ui, &mut false)
    });
    show_caption(ui, place(RIGHT_COLUMN, 6), reason);

    let reason = "The printer has one paper size.";
    let paper = show_at(ui, place(RIGHT_COLUMN, 7), COLUMN_WIDTH, |ui| {
        let options = [
            RadioOption::new("A4", "Paper A4"),
            RadioOption::new("A5", "Paper A5"),
        ];
        let group = RadioGroup::new(&options).disabled(reason);
        group.show(ui, &mut "A4")
    });
    show_caption(ui, place(RIGHT_COLUMN, 9), reason);

    for (name, control) in [
        ("archive", archive),
        ("bluetooth", bluetooth),
        ("paper", paper),
    ] {
        probe::widget(ui.ctx(), name, control.rect);
        if control.changed() {
            println!("{NAME}: changed {name}");
        }
    }
}

fn report_error(result: io::Result<()>) {
    if let Err(error) = result {
        println!("{NAME}: FAIL {error}");
    }
}

/// Changes the settings file and tells the compositor. The runtime of each
/// program then loads the settings again.
fn select_dark_theme() -> io::Result<()> {
    use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};

    fs::write(SETTINGS_PATH, "theme: dark\n")?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(&compositor_protocol::connect()?, request)?;
    Ok(())
}

fn main() {
    let mut demo = Demo {
        has_completed: false,
        has_images: true,
        has_documents: false,
        size: "Medium",
        is_quiet: false,
        focus: None,
        base: Base::Light,
        has_window_focus: false,
    };
    if let Err(error) = runtime::run(NAME, WINDOW, |ui| demo.show(ui)) {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
