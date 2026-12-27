//! `settings --setting <key>` opens the page of one setting and gives its control the
//! focus. The key is the one of the settings file, for example `window.layout`.

use std::process::exit;
use std::{env, io};

use compositor_protocol::Connection;
use compositor_protocol::seat::{NotifyConfigChangedRequest, SeatRequest, call};
use muffin_ui::icons::Icon;
use muffin_ui::runtime;
use settings_app::{Files, SettingsApp, requested_setting};

fn announce_config_change() -> io::Result<()> {
    let connection = Connection::open()?;
    let request = SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {});
    call(connection.stream(), request)?;
    Ok(())
}

fn main() {
    let opened_setting = requested_setting(env::args().skip(1)).unwrap_or_else(|error| {
        println!("settings: {error}");
        None
    });
    let mut app = SettingsApp::new(Files::system(), opened_setting, announce_config_change);
    if let Err(error) = runtime::run_application("settings", Icon::Settings, |ui| app.show(ui)) {
        println!("settings: FAIL {error}");
        exit(1);
    }
}
