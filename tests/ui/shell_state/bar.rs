use std::collections::BTreeMap;
use std::io;

use egui::{Align2, FontId, Key, Pos2, Rect, Ui, pos2, vec2};
use egui_muffin::{LayerRole, ShellClient, ShellView, Snapshot, WindowId, WindowRect, Workspace};
use muffin_settings::WorkspaceNumber;
use muffin_theme::{Focus, Length, Role};
use shell_common::{NOTIFICATION_COUNT_STATUS_KEY, command_id, notification_action};
use test_clients::TestLayer;
use test_guest::{PlaceReport, exit_on_error, light_color, light_length, program_name, top_bar};

const FIRST: WorkspaceNumber = WorkspaceNumber::new(1).unwrap();
const SECOND: WorkspaceNumber = WorkspaceNumber::new(2).unwrap();

struct WorkspaceCells {
    program: &'static str,
    places: BTreeMap<WorkspaceNumber, PlaceReport>,
}

impl WorkspaceCells {
    fn show_and_find_pressed_workspace(
        &mut self,
        ui: &Ui,
        snapshot: &Snapshot,
    ) -> Option<WorkspaceNumber> {
        let pressed_point = primary_press(ui);
        let mut pressed_workspace = None;
        for (index, workspace) in (0..).zip(&snapshot.workspaces) {
            let place = cell_place(index);
            // The bar starts at the top left corner of the screen, so the place on the bar is also
            // the place on the screen.
            self.report_place(workspace.number, place);
            let cell = Rect::from_min_size(
                pos2(place.x as f32, place.y as f32),
                vec2(place.width as f32, place.height as f32),
            );
            paint_cell(ui, cell, workspace, snapshot.active_workspace);
            if pressed_point.is_some_and(|point| cell.contains(point)) {
                pressed_workspace = Some(workspace.number);
            }
        }
        pressed_workspace
    }

    fn report_place(&mut self, number: WorkspaceNumber, place: WindowRect) {
        self.places
            .entry(number)
            .or_insert_with(|| PlaceReport::new(self.program, format!("cell-{number}")))
            .update(place);
    }
}

fn cell_place(index: u32) -> WindowRect {
    let height = light_length(Length::SizeRow);
    let width = 3 * height;
    WindowRect {
        x: index * width,
        y: 0,
        width,
        height,
    }
}

fn paint_cell(ui: &Ui, cell: Rect, workspace: &Workspace, active: WorkspaceNumber) {
    let (fill, text) = if workspace.number == active {
        (Role::Accent, Role::OnAccent)
    } else {
        (Role::Surface, Role::Text)
    };
    ui.painter()
        .rect_filled(cell, 0.0, light_color(fill, Focus::Focused));
    ui.painter().text(
        cell.center(),
        Align2::CENTER_CENTER,
        format!("{} ({})", workspace.number, workspace.windows.len()),
        FontId::default(),
        light_color(text, Focus::Focused),
    );
}

fn primary_press(ui: &Ui) -> Option<Pos2> {
    ui.input(|input| {
        let pointer = &input.pointer;
        pointer
            .primary_pressed()
            .then(|| pointer.interact_pos())
            .flatten()
    })
}

struct Bar {
    layer: TestLayer,
    view: ShellView,
    client: ShellClient,
}

impl Bar {
    fn answer_key(&mut self, key: Key) -> io::Result<()> {
        let snapshot = self.view.state().snapshot.clone();
        match key {
            Key::Num1 => self.client.go_to_workspace(FIRST)?,
            Key::Num2 => self.client.go_to_workspace(SECOND)?,
            Key::F1 => {
                if let Some(window) = visible_window_without_focus(&snapshot) {
                    self.client.close_window(window)?;
                }
            }
            Key::F2 => {
                if let Some(window) = window_on_hidden_workspace(&snapshot) {
                    self.client.focus_window(window)?;
                }
            }
            Key::F3 => {
                if let Some(window) = focused_window(&snapshot) {
                    self.client.run_command(window, command_id::NEW_WINDOW)?;
                }
            }
            Key::F4 => {
                if let Some(window) = focused_window(&snapshot) {
                    self.send_commands_without_effect(window)?;
                }
            }
            Key::F5 => {
                if let Some(window) = window_on_hidden_workspace(&snapshot) {
                    self.client.close_window(window)?;
                }
            }
            Key::F6 => self
                .layer
                .activate_role(LayerRole::Notification, Some(notification_action::ADD))?,
            Key::F7 => self
                .layer
                .activate_role(LayerRole::Notification, Some(notification_action::QUIT))?,
            Key::Escape => self.layer.app.release_keyboard()?,
            _ => {}
        }
        Ok(())
    }

    fn send_commands_without_effect(&mut self, window: WindowId) -> io::Result<()> {
        self.client
            .run_command(window, command_id::DISABLED_EXPORT)?;
        self.client.run_command(window, command_id::UNKNOWN)?;
        let missing_window = WindowId(u64::MAX);
        self.client
            .run_command(missing_window, command_id::NEW_WINDOW)?;
        self.client.focus_window(missing_window)?;
        self.client.close_window(missing_window)?;
        println!("{}: sent the commands without an effect", program_name());
        Ok(())
    }
}

fn focused_window(snapshot: &Snapshot) -> Option<WindowId> {
    let focused = snapshot.focused_window.as_ref()?;
    Some(focused.id)
}

fn visible_window_without_focus(snapshot: &Snapshot) -> Option<WindowId> {
    let focused = focused_window(snapshot);
    let is_visible = |workspace: &&Workspace| workspace.number == snapshot.active_workspace;
    let visible = &snapshot.workspaces.iter().find(is_visible)?.windows;
    let mut ids = visible.iter().map(|window| window.id);
    ids.find(|&id| Some(id) != focused)
}

fn window_on_hidden_workspace(snapshot: &Snapshot) -> Option<WindowId> {
    let mut hidden = snapshot
        .workspaces
        .iter()
        .filter(|workspace| workspace.number != snapshot.active_workspace);
    let window = hidden.find_map(|workspace| workspace.windows.first())?;
    Some(window.id)
}

fn run(name: &'static str) -> io::Result<()> {
    let mut layer = TestLayer::open(name, top_bar(light_length(Length::SizeRow)))?;
    let view = layer.app.subscribe_to_shell()?;
    layer.app.show();
    let mut bar = Bar {
        layer,
        view,
        client: ShellClient::open()?,
    };
    let mut cells = WorkspaceCells {
        program: name,
        places: BTreeMap::new(),
    };
    let mut printed_count = None;
    loop {
        let mut pressed_workspace = None;
        let input = bar.layer.next_frame(|ui| {
            let pressed = cells.show_and_find_pressed_workspace(ui, &bar.view.state().snapshot);
            pressed_workspace = pressed_workspace.or(pressed);
        })?;
        if let Some(number) = pressed_workspace {
            bar.client.go_to_workspace(number)?;
        }
        let count = bar
            .view
            .state()
            .statuses
            .get(NOTIFICATION_COUNT_STATUS_KEY)
            .cloned();
        if count != printed_count {
            println!("{name}: count={count:?}");
            printed_count = count;
        }
        for key in input.pressed_keys {
            bar.answer_key(key)?;
        }
    }
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
