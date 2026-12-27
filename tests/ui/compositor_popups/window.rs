//! This client has a window that prefers the size of the screen. One control is near the
//! top-left corner, and one is in the bottom-right corner.

use std::io;

use egui::{Vec2, pos2};
use egui_muffin::App;
use muffin_theme::{Length, Role};
use popup_client::{Control, ControlSurface};
use test_guest::{exit_on_error, light_length};

fn controls(surface_size: Vec2) -> Vec<Control> {
    let inset = light_length(Length::SizeRowInput) as f32;
    let bottom_right = (surface_size - Control::size()).to_pos2();
    vec![
        Control::new("title", pos2(inset, inset)),
        Control::new("corner", bottom_right),
    ]
}

fn run() -> io::Result<()> {
    let mut surface = ControlSurface::new("window", Role::Accent, controls);
    let mut app = App::open()?;
    loop {
        app.next_frame(|ui| surface.ui(ui))?;
        surface.print_places_if_new(app.window_rect());
    }
}

fn main() {
    exit_on_error("window", run());
}
