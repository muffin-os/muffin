//! This client shows a window that prefers the size of the screen. Thus the window
//! fills the work area.

use std::io;

use egui_muffin::App;
use layer_client::Panel;
use muffin_theme::Role;
use test_guest::exit_on_error;

fn run() -> io::Result<()> {
    let mut panel = Panel::new("window", Role::Accent, None);
    let mut app = App::open_for_screen(|width, height| (width, height))?;
    loop {
        app.next_frame(|ui| panel.ui(ui))?;
        panel.print_place_if_new(app.window_rect());
        for (role, activation) in panel.requested_activations(app.window_rect()) {
            app.activate_role(role, activation)?;
        }
    }
}

fn main() {
    exit_on_error("window", run());
}
