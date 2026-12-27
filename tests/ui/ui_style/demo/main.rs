//! This program shows the text styles, the surface colors, the spacing scale, and
//! the desktop pattern of `muffin_ui`.

use egui::{Align, CentralPanel, Layout, Rect, Response, Sense, Ui, UiBuilder, Vec2, vec2};
use muffin_theme::{Length, Role, TextStyle};
use muffin_ui::{pattern, probe, runtime, style, text};
use test_guest::exit_on_error;
use ui_style_parts::{EQUAL_WIDTH_NUMBERS, SPACES, SURFACES};

const NAME: &str = "ui-style";

/// The size of the window in pixels of the design. The window fits on a screen
/// of 1280 x 800 pixels at a scale of 200 %.
const WINDOW: Vec2 = vec2(640.0, 400.0);
const TEXT_COLUMN_WIDTH: f32 = 288.0;
const SWATCH_COLUMN_WIDTH: f32 = 96.0;
const SWATCHES_PER_ROW: usize = 3;

const TEXT_SAMPLES: [(TextStyle, &str); TextStyle::ALL.len()] = [
    (TextStyle::Clock, "14:32"),
    (TextStyle::Display, "Wednesday"),
    (TextStyle::Heading, "Shopping list"),
    (TextStyle::InputLarge, "muffin recipe"),
    (TextStyle::Title, "Export the note"),
    (TextStyle::Body, "The market closes at 18:00 on Saturday."),
    (TextStyle::BodyStrong, "Shopping list"),
    (TextStyle::Code, "make test && echo 0123456789"),
    (TextStyle::Caption, "Edited today at 14:30"),
];

fn show(ui: &mut Ui) {
    let padding = style::appearance(ui.ctx()).length(Length::Space16);
    CentralPanel::no_frame().show(ui, |ui| {
        let area = ui.max_rect().shrink(padding);
        let (text_area, token_area) = area.split_left_right_at_x(area.left() + TEXT_COLUMN_WIDTH);
        show_text_styles(&mut column(ui, text_area));
        show_tokens(&mut column(ui, token_area));
    });
}

fn column(ui: &mut Ui, area: Rect) -> Ui {
    ui.new_child(UiBuilder::new().max_rect(area))
}

fn show_text_styles(ui: &mut Ui) {
    for (style, sample) in TEXT_SAMPLES {
        let line = label(ui, sample, style, Role::Text);
        probe::widget(ui.ctx(), style.name(), line.rect);
    }
}

fn show_tokens(ui: &mut Ui) {
    let (first_row, second_row) = SURFACES.split_at(SWATCHES_PER_ROW);
    ui.horizontal(|ui| show_surfaces(ui, first_row));
    ui.horizontal(|ui| {
        show_surfaces(ui, second_row);
        show_swatch(ui, "pattern", |ui, rect| {
            pattern::paint_desktop(ui.painter(), rect)
        });
    });
    show_spaces(ui);

    ui.spacing_mut().item_spacing.y = 0.0;
    show_numbers_of_equal_width(ui);
    show_cut_texts(ui);
    let link = text::link(ui, "Read the guide", TextStyle::Body);
    probe::widget(ui.ctx(), "link", link.rect);
}

fn show_surfaces(ui: &mut Ui, roles: &[Role]) {
    for &role in roles {
        show_swatch(ui, role.name(), |ui, rect| {
            let appearance = style::appearance(ui.ctx());
            let fill = style::color(ui.ctx(), role);
            ui.painter()
                .rect_filled(rect, appearance.corner_radius(), fill);
        });
    }
}

fn show_swatch(ui: &mut Ui, name: &str, paint: impl FnOnce(&Ui, Rect)) {
    let appearance = style::appearance(ui.ctx());
    ui.vertical(|ui| {
        ui.set_width(SWATCH_COLUMN_WIDTH);
        ui.spacing_mut().item_spacing.y = appearance.length(Length::Space4);
        let size = Vec2::splat(appearance.length(Length::Space48));
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        // One of the surfaces has the color of the window behind it. Without an
        // outline, its swatch is not visible.
        ui.painter().rect_filled(
            rect,
            appearance.corner_radius(),
            style::color(ui.ctx(), Role::Border),
        );
        paint(ui, rect.shrink(appearance.length(Length::LineWidth)));
        probe::widget(ui.ctx(), name, rect);
        label(ui, name, TextStyle::Caption, Role::TextMuted);
    });
}

fn show_spaces(ui: &mut Ui) {
    let row = vec2(
        ui.available_width(),
        style::appearance(ui.ctx()).length(Length::Space48),
    );
    ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::BOTTOM), |ui| {
        for space in SPACES {
            let size = Vec2::splat(style::appearance(ui.ctx()).length(space));
            let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter()
                .rect_filled(rect, 0.0, style::color(ui.ctx(), Role::TextDisabled));
            probe::widget(ui.ctx(), space.name(), rect);
        }
    });
}

fn show_numbers_of_equal_width(ui: &mut Ui) {
    for number in EQUAL_WIDTH_NUMBERS {
        let job = text::tabular_numbers(ui.ctx(), number, TextStyle::Body, Role::Text);
        let line = ui.label(job);
        probe::widget(ui.ctx(), number, line.rect);
    }
}

fn show_cut_texts(ui: &mut Ui) {
    let max_width = 2.0 * SWATCH_COLUMN_WIDTH;
    let cut_end = text::cut_end(
        ui.ctx(),
        "The market closes at 18:00 on Saturday.",
        TextStyle::Body,
        Role::Text,
        max_width,
    );
    let cut_middle = text::cut_middle(
        ui.ctx(),
        "Shopping list for the bakery.pdf",
        TextStyle::Body,
        Role::Text,
        max_width,
    );
    ui.label(cut_end);
    ui.label(cut_middle);
}

fn label(ui: &mut Ui, text: &str, style: TextStyle, role: Role) -> Response {
    let job = text::job(ui.ctx(), text, style, role);
    ui.label(job)
}

fn run() -> io::Result<()> {
    let appearance = ThemeSource::system().load();
    let window = WINDOW * appearance.scale().factor();
    let mut app = App::open(window.x as u32, window.y as u32)?;
    style::apply(app.context(), appearance);
    probe::install(app.context(), NAME);
    loop {
        app.next_frame(show)?;
        probe::frame_shown(app.context(), app.window_rect());
    }
}

fn main() {
    exit_on_error(NAME, runtime::run(NAME, show));
}
