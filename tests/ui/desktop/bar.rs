use std::io;
use std::process::Command;

use egui::{Key, Ui};
use egui_muffin::LayerApp;
use muffin_theme::{Length, Role};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{probe, style};
use test_guest::{
    FocusReport, change_settings, exit_on_error, light_length, pressed_keys, select_dark_theme,
    top_bar,
};

const NAME: &str = "desktop-bar";

fn print_settings_name(name: &str) {
    println!("{NAME}: settings {name}");
}

fn use_settings(name: &str, yaml: &str) -> io::Result<()> {
    change_settings(yaml).map(|()| print_settings_name(name))
}

fn do_action(key: Key) -> io::Result<()> {
    match key {
        Key::F1 => use_settings("light", "theme: light\n"),
        Key::F2 => select_dark_theme().map(|()| print_settings_name("dark")),
        Key::F3 => use_settings("no-hint", "workspace.hint: false\n"),
        Key::F4 => use_settings(
            "scaled",
            "scale: 150\nshortcut.open-launcher: Super+Shift+P\n",
        ),
        Key::F5 => use_settings("plain", "theme: plain\n"),
        Key::F6 => Command::new("/bin/desktop-one").spawn().map(drop),
        Key::F7 => Command::new("/bin/desktop-two").spawn().map(drop),
        _ => Ok(()),
    }
}

fn run() -> io::Result<()> {
    let mut app = LayerApp::open(top_bar(light_length(Length::SizeRow)))?;
    style::apply(app.context(), ThemeSource::system().load());
    probe::install(app.context(), NAME);
    app.show();
    let mut focus = FocusReport::new(NAME);
    loop {
        let mut keys = Vec::new();
        app.next_frame(|ui: &mut Ui| {
            let bar = ui.max_rect();
            ui.painter()
                .rect_filled(bar, 0.0, style::color(ui.ctx(), Role::SurfaceRaised));
            probe::widget(ui.ctx(), "bar", bar);
            focus.update(ui);
            keys = pressed_keys(ui);
        })?;
        probe::frame_shown(app.context(), app.surface_rect());
        for key in keys {
            do_action(key)?;
        }
    }
}

fn main() {
    exit_on_error(NAME, run());
}
