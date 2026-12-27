use std::fmt::Debug;

use egui::{Rect, Response, Ui, Vec2, vec2};
use muffin_ui::controls::checkbox::{Checkbox, Value};
use muffin_ui::controls::radio_button::{RadioGroup, RadioOption};
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::{keys, probe, runtime};
use pictured_state::PicturedState;
use test_guest::{
    PictureGrid, WindowReport, exit_on_error, handle_test_keys, show_at, show_caption,
};

const NAME: &str = "toggle-controls";
const ROW_HEIGHT: f32 = 28.0;

const PICTURE_GRID: PictureGrid = PictureGrid {
    first_picture: vec2(72.0, 28.0),
    pitch: vec2(100.0, 36.0),
};
const PICTURE_ROWS: [(&str, &str, Picture); 7] = [
    ("checkbox-off", "Off", Picture::Checkbox(Value::Off)),
    ("checkbox-on", "On", Picture::Checkbox(Value::On)),
    ("checkbox-mixed", "Mixed", Picture::Checkbox(Value::Mixed)),
    ("radio-off", "Off", Picture::RadioButton { is_on: false }),
    ("radio-on", "On", Picture::RadioButton { is_on: true }),
    ("toggle-off", "Off", Picture::Toggle { is_on: false }),
    ("toggle-on", "On", Picture::Toggle { is_on: true }),
];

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
    RadioButton { is_on: bool },
    Toggle { is_on: bool },
}

impl Picture {
    fn show(self, ui: &mut Ui, state: PicturedState) -> Rect {
        let look = state.look();
        match self {
            Self::Checkbox(value) => Checkbox::new("Sound").show_picture(ui, value, look),
            Self::RadioButton { is_on } => {
                RadioOption::new((), "Large").show_picture(ui, is_on, look)
            }
            Self::Toggle { is_on } => Toggle::new("Wi-Fi").show_picture(ui, is_on, look),
        }
    }
}

fn show_pictures(ui: &mut Ui) {
    PICTURE_GRID.show_state_names(ui);
    for (row, (name, value, picture)) in (0..).zip(PICTURE_ROWS) {
        let caption = vec2(LEFT_COLUMN, PICTURE_GRID.row_top(row) + 6.0);
        show_caption(ui, caption, COLUMN_WIDTH, value);
        PICTURE_GRID.show_row(ui, row, name, |ui, state| picture.show(ui, state));
    }
}

fn place_in_column(left: f32, row: u8) -> Vec2 {
    vec2(left, CONTROLS_TOP + f32::from(row) * ROW_HEIGHT)
}

struct Demo {
    report: WindowReport,
    are_completed_included: bool,
    has_images: bool,
    has_documents: bool,
    size: &'static str,
    is_quiet: bool,
    focused_part: Option<String>,
}

impl Demo {
    fn show(&mut self, ui: &mut Ui) {
        self.report.update(ui);
        show_pictures(ui);
        self.show_checkboxes(ui);
        self.show_size(ui);
        self.show_quiet_mode(ui);
        show_disabled_controls(ui);
        handle_test_keys(NAME, ui);
    }

    fn report_control(&mut self, name: &str, control: &Response, value: impl Debug) {
        self.report_part_of_control(name, name, control, value);
    }

    fn report_part_of_control(
        &mut self,
        name: &str,
        part: &str,
        control: &Response,
        value: impl Debug,
    ) {
        probe::widget(&control.ctx, name, control.rect);
        if control.changed() {
            println!("{NAME}: changed {name} to {value:?}");
        }
        let has_focus = keys::has_focus(&control.ctx, control.id);
        if has_focus && self.focused_part.as_deref() != Some(part) {
            println!("{NAME}: focus {part}");
            self.focused_part = Some(part.to_owned());
        }
    }

    fn show_checkboxes(&mut self, ui: &mut Ui) {
        let place = |row| place_in_column(LEFT_COLUMN, row);
        let item_place = |row| place(row) + vec2(24.0, 0.0);

        let include = show_at(ui, place(0), COLUMN_WIDTH, |ui| {
            Checkbox::new("Include the completed items").show(ui, &mut self.are_completed_included)
        });
        self.report_control("include", &include, self.are_completed_included);

        let mut value = Value::of_group([self.has_images, self.has_documents]);
        let group = show_at(ui, place(1), COLUMN_WIDTH, |ui| {
            Checkbox::new("Attachments").show_for_group(ui, &mut value)
        });
        if group.changed() {
            self.has_images = value == Value::On;
            self.has_documents = value == Value::On;
        }
        self.report_control("attachments", &group, value);

        let images = show_at(ui, item_place(2), COLUMN_WIDTH, |ui| {
            Checkbox::new("Images").show(ui, &mut self.has_images)
        });
        self.report_control("images", &images, self.has_images);
        let documents = show_at(ui, item_place(3), COLUMN_WIDTH, |ui| {
            Checkbox::new("Documents").show(ui, &mut self.has_documents)
        });
        self.report_control("documents", &documents, self.has_documents);
    }

    fn show_size(&mut self, ui: &mut Ui) {
        let place = place_in_column(RIGHT_COLUMN, 0);
        let group = show_at(ui, place, COLUMN_WIDTH, |ui| {
            RadioGroup::new(&SIZES).show(ui, &mut self.size)
        });
        // The group shows the focus ring on the selected option.
        self.report_part_of_control("size", self.size, &group, self.size);
    }

    fn show_quiet_mode(&mut self, ui: &mut Ui) {
        let place = place_in_column(RIGHT_COLUMN, 3);
        let toggle = show_at(ui, place, COLUMN_WIDTH, |ui| {
            let toggle = Toggle::new("Quiet mode").full_width();
            toggle.show(ui, &mut self.is_quiet)
        });
        self.report_control("quiet", &toggle, self.is_quiet);
    }
}

fn show_disabled_controls(ui: &mut Ui) {
    let reason = "The archive is empty.";
    let archive = show_at(ui, place_in_column(LEFT_COLUMN, 5), COLUMN_WIDTH, |ui| {
        let checkbox = Checkbox::new("Include the archive").disabled(reason);
        checkbox.show(ui, &mut true)
    });
    show_caption(ui, place_in_column(LEFT_COLUMN, 6), COLUMN_WIDTH, reason);

    let reason = "The computer has no Bluetooth.";
    let bluetooth = show_at(ui, place_in_column(RIGHT_COLUMN, 5), COLUMN_WIDTH, |ui| {
        let toggle = Toggle::new("Bluetooth").full_width().disabled(reason);
        toggle.show(ui, &mut false)
    });
    show_caption(ui, place_in_column(RIGHT_COLUMN, 6), COLUMN_WIDTH, reason);

    let reason = "The printer has one paper size.";
    let paper = show_at(ui, place_in_column(RIGHT_COLUMN, 7), COLUMN_WIDTH, |ui| {
        let options = [
            RadioOption::new("A4", "Paper A4"),
            RadioOption::new("A5", "Paper A5"),
        ];
        let group = RadioGroup::new(&options).disabled(reason);
        group.show(ui, &mut "A4")
    });
    show_caption(ui, place_in_column(RIGHT_COLUMN, 9), COLUMN_WIDTH, reason);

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

fn main() {
    let mut demo = Demo {
        report: WindowReport::new(NAME),
        are_completed_included: false,
        has_images: true,
        has_documents: false,
        size: "Medium",
        is_quiet: false,
        focused_part: None,
    };
    exit_on_error(NAME, runtime::run(NAME, |ui| demo.show(ui)));
}
