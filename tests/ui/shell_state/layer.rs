//! This program shows one layer surface of the tests of this package. The name of the
//! program file selects the surface: `shell-bar`, `shell-launcher`, `shell-sheet`, or
//! `shell-notification`.
//!
//! - The bar is visible from the start. It shows one cell for each workspace, and a press on
//!   a cell goes to the workspace. While the bar has the keyboard, it sends the commands in
//!   [`Bar::do_action`]. `Esc` gives the keyboard back.
//! - The launcher needs [`LAUNCHER_DELAY`] after its activation to appear. With the action
//!   `ignore`, it does nothing. With the action `refuse`, it gives the keyboard back.
//! - The shortcut sheet appears immediately after its activation.
//! - After an activation with the action `add`, the program gives the keyboard back and
//!   shows the notification. It sets the status value [`COUNT`] to the number of these
//!   activations. With the action `quit`, the program ends. With a different action or
//!   without an action, the notification appears. Before the first `add`, the program has
//!   nothing to show, so it gives the keyboard back.
//!
//! `Esc` hides each surface other than the bar. `Enter` in the launcher or in the shortcut
//! sheet gives the focus to the focused window. `F5` to `F11` there send `ExpectWindow` and
//! hide the surface. Then each key does this:
//!
//! - `F5` starts `shell-two` after [`START_DELAY`]. The other keys start no program.
//! - `F6` does nothing more.
//! - `F7` sends `FocusWindow` for the focused window.
//! - `F8` sends `GoToWorkspace` for the active workspace.
//! - `F9` calls the bar.
//! - `F10` shows the surface again.
//! - `F11` calls the launcher and sends `ExpectWindow` one more time.
//!
//! The program prints `ready` after its first frame. It prints each activation, each change
//! of the focus, each typed text, and when the compositor hides the surface. The bar also
//! prints the places of its cells, each change of the status value, and a line after the
//! commands without an effect.

use std::path::Path;
use std::process::{Command, exit};
use std::time::Duration;
use std::{env, io, thread};

use egui::{
    Align2, CentralPanel, Color32, Event, FontId, Frame, Key, PointerButton, Rect, Ui, pos2, vec2,
};
use egui_muffin::{
    ActivateEvent, Anchor, Bounds, Edge, ExclusiveZone, KeyboardMode, Layer, LayerApp,
    LayerOptions, LayerRole, Placement, ShellClient, ShellState, ShellView, WindowId,
};
use muffin_settings::WorkspaceNumber;
use muffin_theme::{Base, Focus, Length, Rgb, Role, TextStyle, Theme};

/// The user types some characters in this time.
const LAUNCHER_DELAY: Duration = Duration::from_millis(500);
/// The user types some characters before the new window opens.
const START_DELAY: Duration = Duration::from_millis(500);
const COUNT: &str = "notifications.count";

fn theme() -> Theme {
    Theme::built_in(Base::Light)
}

fn length(length: Length) -> u32 {
    u32::from(theme().length(length))
}

fn color(role: Role) -> Color32 {
    let Rgb { red, green, blue } = theme().color(role, Focus::Focused);
    Color32::from_rgb(red, green, blue)
}

fn bar() -> LayerOptions {
    let height = length(Length::SizeRow);
    LayerOptions {
        role: LayerRole::Bar,
        layer: Layer::Bar,
        placement: Placement {
            bounds: Bounds::Screen {
                exclusive_zone: Some(ExclusiveZone {
                    edge: Edge::Top,
                    depth: height,
                }),
            },
            horizontal: Anchor::Fill,
            vertical: Anchor::Start {
                margin: 0,
                length: height,
            },
        },
        keyboard_mode: KeyboardMode::OnActivation,
        fade_time: Duration::ZERO,
    }
}

/// Returns the options of a surface in the center of the work area.
fn centered(role: LayerRole, layer: Layer, keyboard_mode: KeyboardMode) -> LayerOptions {
    LayerOptions {
        role,
        layer,
        placement: Placement {
            bounds: Bounds::WorkArea,
            horizontal: Anchor::Center {
                length: length(Length::SizeLauncherWidth),
            },
            vertical: Anchor::Center {
                length: length(Length::SizeRowInput),
            },
        },
        keyboard_mode,
        fade_time: Duration::ZERO,
    }
}

/// The content of each surface.
struct Panel {
    name: String,
    typed: String,
    has_focus: bool,
    /// The user pressed these keys in the last frame.
    pressed_keys: Vec<Key>,
}

impl Panel {
    fn new(name: String) -> Self {
        Self {
            name,
            typed: String::new(),
            has_focus: false,
            pressed_keys: Vec::new(),
        }
    }

    fn ui(&mut self, ui: &mut Ui) {
        self.pressed_keys.clear();
        ui.input(|input| {
            if self.has_focus != input.focused {
                self.has_focus = input.focused;
                println!("{}: focus={}", self.name, self.has_focus);
            }
            for event in &input.events {
                match event {
                    Event::Text(text) => {
                        self.typed.push_str(text);
                        println!("{}: text={}", self.name, self.typed);
                    }
                    Event::Key {
                        key, pressed: true, ..
                    } => self.pressed_keys.push(*key),
                    _ => {}
                }
            }
        });
        CentralPanel::default()
            .frame(Frame::NONE.fill(color(Role::SurfaceRaised)))
            .show(ui, |_| {});
    }

    /// Runs one frame, and prints a line for an activation and when the compositor hid the
    /// surface.
    fn next_frame(
        &mut self,
        app: &mut LayerApp,
        mut content: impl FnMut(&mut Ui),
    ) -> io::Result<Option<ActivateEvent>> {
        let was_visible = app.is_visible();
        app.next_frame(|ui| {
            self.ui(ui);
            content(ui);
        })?;
        if was_visible && !app.is_visible() {
            println!("{}: hidden by the compositor", self.name);
        }
        let activation = app.take_activation();
        if let Some(ActivateEvent { action, anchor: _ }) = &activation {
            println!("{}: activated action={action:?}", self.name);
        }
        Ok(activation)
    }

    /// Opens the surface and draws its first frame.
    fn open(&mut self, options: LayerOptions) -> io::Result<LayerApp> {
        let mut app = LayerApp::open(options)?;
        self.next_frame(&mut app, |_| {})?;
        println!("{}: ready", self.name);
        Ok(app)
    }

    fn is_pressed(&self, key: Key) -> bool {
        self.pressed_keys.contains(&key)
    }
}

/// The bar sends its commands on its own connection.
struct Bar {
    view: ShellView,
    client: ShellClient,
    /// The bar printed the places of the cells for these workspaces.
    printed_cells: Vec<WorkspaceNumber>,
    printed_notification_count: Option<String>,
}

impl Bar {
    fn ui(&mut self, ui: &mut Ui) {
        let state = self.view.state();
        let numbers: Vec<_> = state
            .snapshot
            .workspaces
            .iter()
            .map(|workspace| workspace.number)
            .collect();
        let height = length(Length::SizeRow) as f32;
        let size = vec2(3.0 * height, height);
        let font = FontId::proportional(f32::from(theme().text_metrics(TextStyle::Body).size));
        let pressed = ui.input(|input| {
            input.events.iter().find_map(|event| match *event {
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed: true,
                    ..
                } => Some(pos),
                _ => None,
            })
        });
        for (index, workspace) in state.snapshot.workspaces.iter().enumerate() {
            let cell = Rect::from_min_size(pos2(index as f32 * size.x, 0.0), size);
            let (fill, text) = if workspace.number == state.snapshot.active_workspace {
                (Role::Accent, Role::OnAccent)
            } else {
                (Role::Surface, Role::Text)
            };
            ui.painter().rect_filled(cell, 0.0, color(fill));
            ui.painter().text(
                cell.center(),
                Align2::CENTER_CENTER,
                format!("{} ({})", workspace.number, workspace.windows.len()),
                font.clone(),
                color(text),
            );
            if self.printed_cells != numbers {
                // The bar starts at the top left corner of the screen, so the place of a cell
                // on the surface is also its place on the screen.
                println!(
                    "shell-bar: widget cell-{} x={} y={} w={} h={}",
                    workspace.number, cell.min.x, cell.min.y, size.x, size.y
                );
            }
            if pressed.is_some_and(|pos| cell.contains(pos))
                && let Err(e) = self.client.go_to_workspace(workspace.number)
            {
                println!("shell-bar: FAIL {e}");
            }
        }
        self.printed_cells = numbers;
        let count = state.statuses.get(COUNT);
        if self.printed_notification_count.as_ref() != count {
            self.printed_notification_count = count.cloned();
            println!("shell-bar: count={:?}", self.printed_notification_count);
        }
    }

    fn do_action(&mut self, key: Key, app: &mut LayerApp) -> io::Result<()> {
        let mut call_notification = |action: &str| {
            let activation = ActivateEvent {
                action: Some(action.to_owned()),
                anchor: None,
            };
            app.activate_role(LayerRole::Notification, activation)
        };
        let state = self.view.state().clone();
        let focused = focused_window(&state);
        match key {
            Key::Num1 => self.go_to(1)?,
            Key::Num2 => self.go_to(2)?,
            // The first window on the screen that does not have the focus closes.
            Key::F1 => {
                let (shown, _) = windows(&state);
                if let Some(other) = shown.into_iter().find(|&id| Some(id) != focused) {
                    self.client.close_window(other)?;
                }
            }
            // The first window that is not on the screen gets the focus.
            Key::F2 => {
                let (_, hidden) = windows(&state);
                if let Some(&first) = hidden.first() {
                    self.client.focus_window(first)?;
                }
            }
            Key::F3 => {
                if let Some(focused) = focused {
                    self.client.run_command(focused, "new-window")?;
                }
            }
            // These commands have no effect.
            Key::F4 => {
                if let Some(focused) = focused {
                    self.client.run_command(focused, "export")?;
                    self.client.run_command(focused, "unknown")?;
                }
                let closed = WindowId(u64::MAX);
                self.client.run_command(closed, "new-window")?;
                self.client.focus_window(closed)?;
                self.client.close_window(closed)?;
                println!("shell-bar: sent the commands without an effect");
            }
            // The first window that is not on the screen closes.
            Key::F5 => {
                let (_, hidden) = windows(&state);
                if let Some(&first) = hidden.first() {
                    self.client.close_window(first)?;
                }
            }
            Key::F6 => call_notification("add")?,
            Key::F7 => call_notification("quit")?,
            Key::Escape => app.release_keyboard()?,
            _ => {}
        }
        Ok(())
    }

    fn go_to(&mut self, number: u8) -> io::Result<()> {
        let number = WorkspaceNumber::new(number).expect("the workspace exists");
        self.client.go_to_workspace(number)
    }
}

fn focused_window(state: &ShellState) -> Option<WindowId> {
    let focused = state.snapshot.focused_window.as_ref()?;
    Some(focused.id)
}

/// Returns the windows of the active workspace, and then the windows of the others.
fn windows(state: &ShellState) -> (Vec<WindowId>, Vec<WindowId>) {
    let (mut active, mut others) = (Vec::new(), Vec::new());
    for workspace in &state.snapshot.workspaces {
        let windows = if workspace.number == state.snapshot.active_workspace {
            &mut active
        } else {
            &mut others
        };
        windows.extend(workspace.windows.iter().map(|window| window.id));
    }
    (active, others)
}

fn run_bar(mut panel: Panel) -> io::Result<()> {
    let mut app = LayerApp::open(bar())?;
    let mut bar = Bar {
        view: app.subscribe_to_shell()?,
        client: ShellClient::open()?,
        printed_cells: Vec::new(),
        printed_notification_count: None,
    };
    app.show();
    let mut is_ready = false;
    loop {
        panel.next_frame(&mut app, |ui| bar.ui(ui))?;
        if !is_ready {
            is_ready = true;
            println!("{}: ready", panel.name);
        }
        for key in panel.pressed_keys.clone() {
            bar.do_action(key, &mut app)?;
        }
    }
}

fn run_overlay(mut panel: Panel, role: LayerRole, delay: Duration) -> io::Result<()> {
    let options = centered(role, Layer::Overlay, KeyboardMode::Exclusive);
    let mut app = panel.open(options)?;
    let view = app.subscribe_to_shell()?;
    let mut client = ShellClient::open()?;
    loop {
        if let Some(ActivateEvent { action, anchor: _ }) = panel.next_frame(&mut app, |_| {})? {
            match action.as_deref() {
                None => {
                    thread::sleep(delay);
                    app.show();
                }
                Some("refuse") => app.release_keyboard()?,
                Some(_) => {}
            }
        }
        if panel.is_pressed(Key::Enter)
            && let Some(focused) = focused_window(&view.state())
        {
            client.focus_window(focused)?;
        }
        let start_keys = [
            Key::F5,
            Key::F6,
            Key::F7,
            Key::F8,
            Key::F9,
            Key::F10,
            Key::F11,
        ];
        if let Some(key) = start_keys.into_iter().find(|&key| panel.is_pressed(key)) {
            client.expect_window()?;
            app.hide()?;
            match key {
                Key::F5 => {
                    thread::sleep(START_DELAY);
                    Command::new("/bin/shell-two").spawn()?;
                }
                Key::F7 => {
                    if let Some(focused) = focused_window(&view.state()) {
                        client.focus_window(focused)?;
                    }
                }
                Key::F8 => {
                    let active = view.state().snapshot.active_workspace;
                    client.go_to_workspace(active)?;
                }
                Key::F9 => {
                    let activation = ActivateEvent {
                        action: None,
                        anchor: None,
                    };
                    app.activate_role(LayerRole::Bar, activation)?;
                }
                Key::F10 => app.show(),
                Key::F11 => {
                    let activation = ActivateEvent {
                        action: None,
                        anchor: None,
                    };
                    app.activate_role(LayerRole::Launcher, activation)?;
                    client.expect_window()?;
                }
                _ => {}
            }
        }
        if panel.is_pressed(Key::Escape) {
            app.hide()?;
        }
    }
}

fn run_notification(mut panel: Panel) -> io::Result<()> {
    let options = centered(
        LayerRole::Notification,
        Layer::Notification,
        KeyboardMode::OnActivation,
    );
    let mut app = panel.open(options)?;
    let mut client = ShellClient::open()?;
    let mut count = 0;
    loop {
        if let Some(ActivateEvent { action, anchor: _ }) = panel.next_frame(&mut app, |_| {})? {
            match action.as_deref() {
                Some("add") => {
                    count += 1;
                    client.set_status(COUNT, Some(&count.to_string()))?;
                    app.release_keyboard()?;
                    app.show();
                }
                Some("quit") => return Ok(()),
                _ if count == 0 => app.release_keyboard()?,
                _ => app.show(),
            }
        }
        if panel.is_pressed(Key::Escape) {
            app.hide()?;
        }
    }
}

fn main() {
    let program = env::args().next().unwrap_or_default();
    let file = Path::new(&program).file_name();
    let name = file.and_then(|name| name.to_str()).unwrap_or_default();
    let panel = Panel::new(name.to_owned());
    let result = match name {
        "shell-bar" => run_bar(panel),
        "shell-launcher" => run_overlay(panel, LayerRole::Launcher, LAUNCHER_DELAY),
        "shell-sheet" => run_overlay(panel, LayerRole::ShortcutSheet, Duration::ZERO),
        "shell-notification" => run_notification(panel),
        _ => Err(io::Error::other("no surface has this name")),
    };
    if let Err(e) = result {
        println!("{name}: FAIL {e}");
        exit(1);
    }
}
