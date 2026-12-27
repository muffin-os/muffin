//! This program is an application or the menu bar of the launcher test. The name of the
//! program file selects it.
//!
//! - `notes`, `songs`, and `settings` show a window. The window has two commands. The
//!   program prints its arguments, the place and the focus of the window, each typed text,
//!   each press of the primary button, each pasted text, each command that a system client
//!   starts, and when the user closes the window. F5 selects the dark theme, F6 also selects
//!   a scale of 150 %, F7 prints the file with the recent items of the launcher, and F8
//!   makes the file of a new application.
//! - `bar` shows a layer surface at the top of the screen, which gets the keyboard after
//!   `Super`+`B`. The program prints `bar: ready` after its first frame, and the same lines
//!   for the focus, the texts, and the presses as a window. Its next frames ask for the
//!   places of [`PLACES`], and the program prints the width of the bar after each of them.

use std::path::Path;
use std::process::exit;
use std::time::Duration;
use std::{env, fs, io};

use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};
use egui::{CentralPanel, Color32, Event, Frame, Key, PointerButton, Ui};
use egui_muffin::{
    Anchor, App, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerApp, LayerOptions,
    LayerRole, Placement, WindowCommand, WindowOptions, WindowRect,
};
use muffin_theme::{Base, Focus, Length, Rgb, Role, Theme};

const SETTINGS_FILE: &str = "/etc/muffin/settings.yaml";
const RECENT_ITEMS_FILE: &str = "/var/lib/muffin/launcher-recent";
const NEW_APPLICATION_FILE: &str = "/usr/share/applications/planner.yaml";
const NEW_APPLICATION: &str = "name: Calendar\nexec: /bin/songs\nicon: note\n";

fn commands() -> Vec<WindowCommand> {
    let command = |id: &str, label: &str| WindowCommand {
        id: id.to_owned(),
        label: label.to_owned(),
        other_names: Vec::new(),
        shortcut: None,
        disabled_reason: None,
    };
    vec![
        WindowCommand {
            shortcut: Some("Ctrl+M".to_owned()),
            ..command("mute-sound", "Mute the sound")
        },
        WindowCommand {
            disabled_reason: Some("The list is empty.".to_owned()),
            ..command("mute-list", "Mute the list")
        },
    ]
}

/// The parts that a window and the bar have.
struct Panel {
    name: String,
    typed: String,
    has_focus: bool,
}

impl Panel {
    fn ui(&mut self, ui: &mut Ui) {
        let name = &self.name;
        ui.input(|input| {
            if self.has_focus != input.focused {
                self.has_focus = input.focused;
                println!("{name}: focus={}", self.has_focus);
            }
            for event in &input.events {
                match event {
                    Event::Text(text) => {
                        self.typed.push_str(text);
                        println!("{name}: text={}", self.typed);
                    }
                    Event::Paste(text) => println!("{name}: paste={text}"),
                    Event::PointerButton {
                        button: PointerButton::Primary,
                        pressed: true,
                        ..
                    } => println!("{name}: press"),
                    Event::Key {
                        key, pressed: true, ..
                    } => {
                        if let Err(error) = do_action(name, *key) {
                            println!("{name}: FAIL {error}");
                        }
                    }
                    _ => {}
                }
            }
        });
        let Rgb { red, green, blue } =
            Theme::built_in(Base::Light).color(Role::Surface, Focus::Focused);
        CentralPanel::default()
            .frame(Frame::NONE.fill(Color32::from_rgb(red, green, blue)))
            .show(ui, |_| {});
    }
}

fn do_action(name: &str, key: Key) -> io::Result<()> {
    match key {
        Key::F5 => store_settings("theme: dark\n"),
        Key::F6 => store_settings("theme: dark\nscale: 150\n"),
        Key::F8 => {
            fs::write(NEW_APPLICATION_FILE, NEW_APPLICATION)?;
            println!("{name}: new application");
            Ok(())
        }
        Key::F7 => {
            for line in fs::read_to_string(RECENT_ITEMS_FILE)?.lines() {
                println!("{name}: recent {}", line.replace('\t', " "));
            }
            println!("{name}: end of the recent items");
            Ok(())
        }
        _ => Ok(()),
    }
}

fn store_settings(yaml: &str) -> io::Result<()> {
    fs::write(SETTINGS_FILE, yaml)?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(&compositor_protocol::connect()?, request)?;
    Ok(())
}

/// After the first frame of the bar, each pass asks for the next of these places, and the later
/// passes ask for the last one again. The first place is a different [`Placement`] for the full
/// width, so the compositor sends no `Configure`, and its frame has one pass. The first pass of
/// the next frame asks for the narrow bar, and its second pass asks for the full width.
const PLACES: [Anchor; 3] = [
    Anchor::Start {
        margin: 0,
        length: u32::MAX,
    },
    Anchor::Start {
        margin: 0,
        length: 600,
    },
    Anchor::Fill,
];

fn run_bar(mut panel: Panel) -> io::Result<()> {
    let height = u32::from(Theme::built_in(Base::Light).length(Length::SizeRow));
    let placement = |horizontal| Placement {
        bounds: Bounds::Screen {
            exclusive_zone: Some(ExclusiveZone {
                edge: Edge::Top,
                depth: height,
            }),
        },
        horizontal,
        vertical: Anchor::Start {
            margin: 0,
            length: height,
        },
    };
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Bar,
        layer: Layer::Bar,
        placement: placement(Anchor::Fill),
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Duration::ZERO,
    })?;
    app.show();
    app.next_frame(|ui| panel.ui(ui))?;
    println!("{}: ready", panel.name);

    let mut places = PLACES.into_iter();
    // The first two frames need a request. The third one must start without a request, because
    // the last pass before it asked for a new place.
    for has_request in [true, true, false] {
        if has_request {
            app.request_frame();
        }
        app.next_frame_with_placement(|ui| {
            panel.ui(ui);
            Some(placement(places.next().unwrap_or(Anchor::Fill)))
        })?;
        println!("{}: width={}", panel.name, app.surface_rect().width);
    }
    loop {
        app.next_frame(|ui| panel.ui(ui))?;
    }
}

fn run_window(mut panel: Panel, title: &str) -> io::Result<()> {
    let arguments: Vec<_> = env::args().skip(1).collect();
    println!("{}: arguments={arguments:?}", panel.name);
    let mut app = App::open_with(WindowOptions {
        title: title.to_owned(),
        ..WindowOptions::default()
    })?;
    app.set_commands(commands())?;
    let mut last_place = None;
    loop {
        app.next_frame(|ui| panel.ui(ui))?;
        let name = &panel.name;
        let place = app.window_rect();
        if last_place != Some(place) {
            last_place = Some(place);
            let WindowRect {
                x,
                y,
                width,
                height,
            } = place;
            println!("{name}: widget {name} x={x} y={y} w={width} h={height}");
        }
        while let Some(command) = app.take_requested_command_id() {
            println!("{name}: command {command}");
        }
        if app.close_requested() {
            println!("{name}: closes");
            return Ok(());
        }
    }
}

fn main() {
    let program = env::args().next().unwrap_or_default();
    let file = Path::new(&program).file_name();
    let name = file.and_then(|name| name.to_str()).unwrap_or_default();
    let panel = Panel {
        name: name.to_owned(),
        typed: String::new(),
        has_focus: false,
    };
    let result = match name {
        "bar" => run_bar(panel),
        "notes" => run_window(panel, "Shopping list"),
        "songs" => run_window(panel, "Music"),
        "settings" => run_window(panel, "Settings"),
        _ => Err(io::Error::other("no program has this name")),
    };
    if let Err(error) = result {
        println!("{name}: FAIL {error}");
        exit(1);
    }
}
