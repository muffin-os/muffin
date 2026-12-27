use std::path::Path;
use std::process::{Child, Command, exit};
use std::time::Duration;
use std::{fs, io, mem};

use egui_muffin::{
    KeyboardMode, Layer, LayerApp, LayerOptions, LayerRole, Placement, ShellClient, WindowId,
    screen_size_px,
};
use launcher_core::applications::{self, APPLICATIONS_DIR, LoadError, LoadedApplications};
use launcher_core::launcher::{Action, Launcher, PROGRAM_NAME};
use launcher_core::recent::{RECENT_ITEMS_PATH, RecentItems};
use muffin_ui::theme_source::ThemeSource;
use muffin_ui::{audit, probe, runtime, style};

const FILE_SEARCH_ROOT: &str = "/";

#[derive(Default)]
struct ApplicationLoader {
    printed_errors: Vec<LoadError>,
}

impl ApplicationLoader {
    fn load_into(&mut self, launcher: &mut Launcher) {
        let LoadedApplications {
            applications,
            errors,
        } = applications::load(Path::new(APPLICATIONS_DIR));
        if self.printed_errors != errors {
            for error in &errors {
                println!("{PROGRAM_NAME}: refused {error}");
            }
            self.printed_errors = errors;
        }
        launcher.set_applications(applications);
    }
}

fn load_recent_items() -> RecentItems {
    match fs::read_to_string(RECENT_ITEMS_PATH) {
        Ok(text) => RecentItems::from_text(&text),
        Err(error) => {
            println!("{PROGRAM_NAME}: {RECENT_ITEMS_PATH}: {error}");
            RecentItems::default()
        }
    }
}

fn save_unsaved_recent_items(launcher: &mut Launcher) {
    if let Some(text) = launcher.take_unsaved_recent_items()
        && let Err(error) = fs::write(RECENT_ITEMS_PATH, text)
    {
        println!("{PROGRAM_NAME}: {RECENT_ITEMS_PATH}: {error}");
    }
}

fn hide_and_perform(
    action: Action,
    app: &mut LayerApp,
    client: &mut ShellClient,
    programs: &mut Vec<Child>,
) -> io::Result<()> {
    if let Action::FocusWindow(window) | Action::RunCommand { window, .. } = &action {
        // If the window is still open, this also hides the launcher. If the launcher hid itself
        // first, a menu bar that is activated would get the keyboard before the window.
        client.focus_window(*window)?;
    }
    app.hide()?;
    match action {
        Action::Close => app.hide(),
        Action::StartProgram { program, arguments } => {
            client.expect_window()?;
            app.hide()?;
            match Command::new(&program).args(arguments).spawn() {
                Ok(child) => programs.push(child),
                Err(error) => println!("{PROGRAM_NAME}: {program}: {error}"),
            }
            Ok(())
        }
        Action::FocusWindow(window) => focus_window_and_hide(window, app, client),
        Action::CloseWindow(window) => {
            app.hide()?;
            client.close_window(window)
        }
        Action::RunCommand { window, command_id } => {
            focus_window_and_hide(window, app, client)?;
            client.run_command(window, &command_id)
        }
    }
}

fn focus_window_and_hide(
    window: WindowId,
    app: &mut LayerApp,
    client: &mut ShellClient,
) -> io::Result<()> {
    // If we hide the launcher first, a menu bar that is activated gets the keyboard before the
    // window.
    client.focus_window(window)?;
    // A focus request for a closed window has no effect, so the request does not always hide the
    // launcher.
    app.hide()
}

fn open_hidden_surface(placement: Placement) -> io::Result<LayerApp> {
    LayerApp::open(LayerOptions {
        role: LayerRole::Launcher,
        layer: Layer::Overlay,
        placement,
        keyboard_mode: KeyboardMode::Exclusive,
        fade_time: Duration::ZERO,
    })
}

fn run() -> io::Result<()> {
    let source = ThemeSource::system();
    let screen_size_px = screen_size_px()?;
    // A client that subscribes must read each change. The surface subscribes later, so we end the
    // connection that gives this first snapshot.
    let (first_state, _) = ShellClient::open()?.subscribe()?;
    let mut client = ShellClient::open()?;
    let recent_items = load_recent_items();
    let mut launcher = Launcher::new(
        screen_size_px,
        FILE_SEARCH_ROOT,
        first_state.snapshot,
        recent_items,
    );
    let mut application_loader = ApplicationLoader::default();
    application_loader.load_into(&mut launcher);

    let placement = launcher.placement(&source.load());
    let mut app = open_hidden_surface(placement)?;
    // The surface gets no event for a change of the settings before its connection, so we read
    // them again. The first frame corrects the placement.
    let mut appearance = source.load();
    let shell = app.subscribe_to_shell()?;
    style::apply(app.context(), appearance.clone());
    runtime::prepare_input(app.context());
    probe::install(app.context(), PROGRAM_NAME);
    audit::install(app.context());

    let mut programs: Vec<Child> = Vec::new();
    let mut is_first_frame_after_opening = false;
    loop {
        let was_open = launcher.is_open();
        let mut is_first_pass = true;
        app.next_frame_with_placement(|ui| {
            // The surface gets its height after the first pass. The number of the results must
            // then stay, so new windows and files wait for the next frame.
            if mem::take(&mut is_first_pass) {
                launcher.set_snapshot(&shell.state().snapshot);
                launcher.receive_files();
            }
            launcher.ui(ui);
            Some(launcher.placement(&appearance))
        })?;
        probe::frame_shown(app.context(), app.surface_rect());

        if let Some(action) = launcher.close_if_action_chosen(&appearance) {
            hide_and_perform(action, &mut app, &mut client, &mut programs)?;
        }
        save_unsaved_recent_items(&mut launcher);
        let is_hidden_by_compositor = launcher.is_open() && !app.is_visible();
        if is_hidden_by_compositor {
            launcher.close(&appearance);
        }
        if was_open && !launcher.is_open() {
            // This frame gives the hidden surface the height for the next opening.
            app.request_frame();
        }
        if app.take_config_changed() {
            appearance = source.load();
            style::apply(app.context(), appearance.clone());
        }
        if is_first_frame_after_opening {
            // We read the disk only when the launcher is on the screen, so the user does not wait for
            // the disk. The compositor gives the keyboard to the surface after this frame, and the
            // focus event starts a frame that shows the new applications.
            application_loader.load_into(&mut launcher);
            // The kernel keeps a program that ended until its parent asks for its status.
            programs.retain_mut(|program| matches!(program.try_wait(), Ok(None)));
        }
        let is_activated = app.take_activation().is_some() && !launcher.is_open();
        if is_activated {
            launcher.open(app.context());
            app.show();
        }
        is_first_frame_after_opening = is_activated;
    }
}

fn main() {
    if let Err(error) = run() {
        println!("{PROGRAM_NAME}: FAIL {error}");
        exit(1);
    }
}
