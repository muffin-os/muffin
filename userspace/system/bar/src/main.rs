use std::io;
use std::path::Path;
use std::process::exit;
use std::time::{Duration, SystemTime};

use bar_app::{ApplicationNames, Bar, Request, store_keyboard_layout};
use compositor_protocol::Connection;
use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};
use egui_muffin::{
    ActivateEvent, Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerApp,
    LayerOptions, LayerRole, Placement, ShellClient,
};
use muffin_settings::{KeyboardLayout, SETTINGS_PATH, Settings};
use muffin_ui::style::{self, Appearance};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{audit, probe, runtime};

const NAME: &str = "bar";

fn placement(appearance: &Appearance) -> Placement {
    let height_px = (Bar::height(appearance) * appearance.scale().factor()).round() as u32;
    Placement {
        bounds: Bounds::Screen {
            exclusive_zone: Some(ExclusiveZone {
                edge: Edge::Top,
                depth: height_px,
            }),
        },
        horizontal: Anchor::Fill,
        vertical: Anchor::Start {
            margin: 0,
            length: height_px,
        },
    }
}

fn set_keyboard_layout(layout: KeyboardLayout, current_settings: &Settings) {
    let file = Path::new(SETTINGS_PATH);
    if let Err(error) = store_keyboard_layout(file, layout, current_settings) {
        println!("{NAME}: the keyboard layout is not stored: {error}");
    } else if let Err(error) = notify_config_changed() {
        println!("{NAME}: the layout is stored, but the message to the compositor failed: {error}");
    }
}

fn notify_config_changed() -> io::Result<()> {
    let connection = Connection::open()?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(connection.stream(), request)?;
    Ok(())
}

fn do_request(app: &mut LayerApp, request: Request) -> io::Result<()> {
    match request {
        Request::ActivateRole {
            role,
            action,
            pressed_item,
        } => {
            let activation = ActivateEvent {
                action: action.map(str::to_owned),
                anchor: Some(app.rect_on_screen(pressed_item)),
            };
            app.activate_role(role, activation)
        }
        Request::SetKeyboardLayout(layout) => {
            set_keyboard_layout(layout, &style::appearance(app.context()).settings);
            Ok(())
        }
        Request::ReleaseKeyboard => app.release_keyboard(),
    }
}

fn run() -> io::Result<()> {
    let source = ThemeSource::system();
    let mut app = LayerApp::open(LayerOptions {
        role: LayerRole::Bar,
        layer: Layer::Bar,
        placement: placement(&source.load()),
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Duration::ZERO,
    })?;
    // The settings can have changed since `placement` used them. The first frame then corrects
    // the placement.
    style::apply(app.context(), source.load());
    runtime::prepare_input(app.context());
    probe::install(app.context(), NAME);
    audit::install(app.context());
    let mut bar = Bar::new(app.context(), ApplicationNames::system());
    let shell = app.subscribe_to_shell()?;
    let mut client = ShellClient::open()?;
    app.show();
    loop {
        let mut workspace_result = Ok(());
        app.next_frame_with_placement(|ui| {
            bar.show(ui, &shell.state(), SystemTime::now(), &mut |number| {
                workspace_result = client.go_to_workspace(number);
            });
            Some(placement(&style::appearance(ui.ctx())))
        })?;
        workspace_result?;
        probe::frame_shown(app.context(), app.surface_rect());
        let was_called = app.take_activation().is_some();
        for request in bar.finish_frame(app.context(), was_called) {
            do_request(&mut app, request)?;
        }
        if app.take_config_changed() {
            style::apply(app.context(), source.load());
        }
    }
}

fn main() {
    if let Err(error) = run() {
        println!("{NAME}: FAIL {error}");
        exit(1);
    }
}
