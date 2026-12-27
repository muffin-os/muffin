//! This program shows a window with one color. Each press of Enter gives the
//! cursor the next shape.

use std::io;

use egui::{CursorIcon, Key, Ui};
use egui_muffin::{App, request_progress_cursor};
use muffin_theme::{Focus, Role};
use muffin_ui::probe;
use test_guest::{exit_on_error, fill_surface, light_color};

const NAME: &str = "cursor-shapes";

#[derive(Clone, Copy)]
enum Shape {
    Icon(CursorIcon),
    ProgressRequest,
}

const SHAPES: [Shape; 8] = [
    Shape::Icon(CursorIcon::Default),
    Shape::Icon(CursorIcon::PointingHand),
    Shape::Icon(CursorIcon::Text),
    Shape::Icon(CursorIcon::ResizeHorizontal),
    Shape::Icon(CursorIcon::ResizeVertical),
    Shape::Icon(CursorIcon::Move),
    Shape::Icon(CursorIcon::NotAllowed),
    Shape::ProgressRequest,
];

fn show(ui: &mut Ui, shape_index: &mut usize) {
    probe::widget(ui.ctx(), "window", ui.max_rect());
    if ui.input(|input| input.key_pressed(Key::Enter)) {
        *shape_index = (*shape_index + 1) % SHAPES.len();
    }
    match SHAPES[*shape_index] {
        Shape::Icon(icon) => ui.set_cursor_icon(icon),
        Shape::ProgressRequest => request_progress_cursor(ui.ctx()),
    }
    let color_absent_from_cursor = light_color(Role::FillPressed, Focus::Focused);
    fill_surface(ui, color_absent_from_cursor);
}

fn run() -> io::Result<()> {
    let mut app = App::open()?;
    probe::install(app.context(), NAME);
    let mut shape_index = 0;
    loop {
        let shown_shape_index = shape_index;
        app.next_frame(|ui| show(ui, &mut shape_index))?;
        probe::frame_shown(app.context(), app.window_rect());
        if shape_index != shown_shape_index {
            println!("{NAME}: shape {shape_index}");
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
