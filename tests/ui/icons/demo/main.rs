//! This program shows all icons at the scales 1 and 2, as the mock
//! `docs/design/mocks/icons.svg` does.

use egui::{Align2, Pos2, Rect, Ui, Vec2, vec2};
use icon_drawings::widget_name;
use muffin_theme::{Length, Role, Scale, TextStyle};
use muffin_ui::icons::{self, Icon};
use muffin_ui::{probe, runtime, style, text};
use test_guest::exit_on_error;

const NAME: &str = "icons";

const COLUMN_COUNT: usize = 8;
const CELL_SIZE: Vec2 = vec2(95.0, 76.0);
const LABEL_CENTER_IN_CELL: Vec2 = vec2(47.5, 64.0);

struct Drawing {
    scale: Scale,
    corner_in_cell: Vec2,
}

const DRAWINGS: [Drawing; 2] = [
    Drawing {
        scale: Scale::Percent200,
        corner_in_cell: vec2(20.0, 16.0),
    },
    Drawing {
        scale: Scale::Percent100,
        corner_in_cell: vec2(60.0, 24.0),
    },
];

fn show(ui: &mut Ui) {
    for (index, icon) in Icon::ALL.into_iter().enumerate() {
        let (row, column) = (index / COLUMN_COUNT, index % COLUMN_COUNT);
        let cell_corner = Pos2::ZERO + vec2(column as f32, row as f32) * CELL_SIZE;
        show_icon(ui, cell_corner, icon);
    }
}

fn show_icon(ui: &Ui, cell_corner: Pos2, icon: Icon) {
    let ctx = ui.ctx();
    let side = style::appearance(ctx).length(Length::SizeIcon);
    let color = style::color(ctx, Role::Text);
    for Drawing {
        scale,
        corner_in_cell,
    } in DRAWINGS
    {
        let size = Vec2::splat(side * scale.factor());
        let square = Rect::from_min_size(cell_corner + corner_in_cell, size);
        icons::paint(ui.painter(), square, icon, color);
        probe::widget(ctx, &widget_name(icon, scale), square);
    }
    let label = text::job(ctx, icon.name(), TextStyle::Caption, Role::TextMuted);
    let label = ui.painter().layout_job(label);
    let label_rect =
        Align2::CENTER_CENTER.anchor_size(cell_corner + LABEL_CENTER_IN_CELL, label.size());
    ui.painter()
        .galley(place.min, label, style::color(ctx, Role::TextMuted));
}

fn run() -> io::Result<()> {
    let mut app = App::open(WINDOW.x as u32, WINDOW.y as u32)?;
    style::apply(app.context(), ThemeSource::system().load());
    probe::install(app.context(), NAME);
    loop {
        app.next_frame(show)?;
        probe::frame_shown(app.context(), app.window_rect());
    }
}

fn main() {
    exit_on_error(NAME, runtime::run(NAME, show));
}
