use egui::{Id, Key, Pos2, Rect, Response, Ui, UiBuilder, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::select::{Select, SelectOption};
use muffin_ui::{keys, probe, runtime, style, text};
use test_guest::{WindowReport, exit_on_error, print_records, report_error, select_dark_theme};

const NAME: &str = "select-demo";
const SELECT_WIDTH: f32 = 240.0;

const COLORS: [&str; 6] = ["Peach", "Rose", "Butter", "Sage", "Sky", "Lavender"];
const CITIES: [&str; 16] = [
    "Amsterdam",
    "Berlin",
    "Cairo",
    "Dublin",
    "Edinburgh",
    "Florence",
    "Geneva",
    "Helsinki",
    "Istanbul",
    "Jakarta",
    "Kyoto",
    "Lisbon",
    "Madrid",
    "Nairobi",
    "Oslo",
    "Paris",
];
const SIZES: [&str; 5] = ["Tiny", "Small", "Medium", "Large", "Huge"];

struct Field {
    name: &'static str,
    label: &'static str,
    place: FieldPlace,
    options: Vec<SelectOption<'static, &'static str>>,
    disabled_reason: Option<&'static str>,
    value: &'static str,
}

#[derive(Clone, Copy)]
enum FieldPlace {
    TopRow { column: u8 },
    BottomLeft,
}

impl FieldPlace {
    fn min(self, ui: &Ui) -> Pos2 {
        let window = ui.max_rect();
        let appearance = style::appearance(ui.ctx());
        let margin = appearance.length(Length::Space24);
        match self {
            Self::TopRow { column } => {
                window.min + vec2(margin + f32::from(column) * (SELECT_WIDTH + margin), margin)
            }
            Self::BottomLeft => {
                let caption = appearance.theme.text_metrics(TextStyle::Caption);
                let field_height = f32::from(caption.line_height)
                    + appearance.length(Length::Space4)
                    + appearance.length(Length::SizeRow);
                window.left_bottom() + vec2(margin, -field_height - margin)
            }
        }
    }
}

impl Field {
    fn new(
        name: &'static str,
        label: &'static str,
        place: FieldPlace,
        options: &[&'static str],
        value: &'static str,
    ) -> Self {
        Self {
            name,
            label,
            place,
            options: options
                .iter()
                .map(|option| SelectOption::new(*option, option))
                .collect(),
            disabled_reason: None,
            value,
        }
    }

    fn show(&mut self, ui: &mut Ui) -> Response {
        let ctx = ui.ctx().clone();
        let place = Rect::from_min_size(self.place.min(ui), vec2(SELECT_WIDTH, f32::INFINITY));
        let builder = UiBuilder::new().max_rect(place).id_salt(self.name);
        let mut ui = ui.new_child(builder);
        ui.spacing_mut().item_spacing.y = style::appearance(&ctx).length(Length::Space4);
        let caption = |content| text::job(&ctx, content, TextStyle::Caption, Role::TextMuted);
        ui.label(caption(self.label));
        let select = Select::new(self.label, &self.options)
            .disabled_reason(self.disabled_reason)
            .show(&mut ui, &mut self.value);
        if let Some(reason) = self.disabled_reason {
            ui.label(caption(reason));
        }
        if select.changed() {
            println!("{NAME}: value {}={}", self.name, self.value);
        }
        probe::widget(&ctx, self.name, select.rect);
        select
    }
}

#[derive(Default)]
struct RecordPrinter {
    printed: Vec<Record>,
}

impl RecordPrinter {
    fn print_changed(&mut self, records: Vec<Record>) {
        if self.printed != records {
            print_records(NAME, &records);
            self.printed = records;
        }
    }
}

struct Demo {
    report: WindowReport,
    fields: [Field; 5],
    focused_select: Option<Id>,
    active_record_printer: Option<RecordPrinter>,
}

impl Demo {
    fn new() -> Self {
        let column = |column| FieldPlace::TopRow { column };
        let accent = Field::new("accent", "Accent color", column(0), &COLORS, "Peach");
        let city = Field::new("city", "City", column(1), &CITIES, "Helsinki");
        let mut size = Field::new("size", "Text size", column(2), &SIZES, "Tiny");
        size.options[1] = size.options[1].disabled("This typeface has no small size.");
        let layout = Field {
            disabled_reason: Some("The system has only one layout."),
            ..Field::new(
                "layout",
                "Keyboard layout",
                column(3),
                &["US English"],
                "US English",
            )
        };
        let edge = Field::new(
            "edge",
            "Second accent color",
            FieldPlace::BottomLeft,
            &COLORS,
            "Peach",
        );
        Self {
            report: WindowReport::new(NAME),
            fields: [accent, city, size, layout, edge],
            focused_select: None,
            active_record_printer: None,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        // The option `US English` has the name of a language. Without this call, the
        // audit refuses its capital letter, because it is not the first word.
        audit::add_name(ui.ctx(), "English");
        self.report.update(ui);
        if ui.input(|input| input.key_pressed(Key::F5)) {
            report_error(NAME, select_dark_theme());
        }
        if ui.input(|input| input.key_pressed(Key::F7)) {
            self.active_record_printer = match self.active_record_printer {
                Some(_) => None,
                None => Some(RecordPrinter::default()),
            };
        }

        let mut focused_select = None;
        for field in &mut self.fields {
            let select = field.show(ui);
            if keys::has_focus(ui.ctx(), select.id) {
                focused_select = Some(select.id);
                if self.focused_select != focused_select {
                    println!("{NAME}: focus {}", field.name);
                }
            }
        }
        self.focused_select = focused_select;

        if let Some(printer) = &mut self.active_record_printer {
            printer.print_changed(audit::take_records(ui.ctx()));
        }
    }
}

fn main() {
    let mut demo = Demo::new();
    exit_on_error(NAME, runtime::run(NAME, |ui| demo.show(ui)));
}
