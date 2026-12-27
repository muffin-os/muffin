use std::collections::BTreeMap;
use std::time::Instant;

use compositor_protocol::layer::LayerRole;
use compositor_protocol::shell::{
    CloseWindowRequest, CloseWindowResponse, ExpectWindowRequest, ExpectWindowResponse,
    FocusWindowRequest, FocusWindowResponse, GoToWorkspaceRequest, GoToWorkspaceResponse,
    RunCommandRequest, RunCommandResponse, SetStatusRequest, SetStatusResponse, ShellEvent,
    ShellRequest, ShellResponse, Snapshot, SubscribeRequest, SubscribeResponse, WindowId,
};
use compositor_protocol::window::{CommandRequestedEvent, WindowEvent};
use compositor_protocol::{Event, Response};
use compositor_scene::Screen;
use compositor_seat::Awaited;
use compositor_wm::WindowManager;

use super::{Client, ClientId, Clients, window_of};

impl From<WindowId> for ClientId {
    fn from(WindowId(id): WindowId) -> Self {
        Self(id)
    }
}

impl Clients {
    pub(super) fn serve_shell(&mut self, id: ClientId, request: ShellRequest, screen: &mut Screen) {
        match request {
            ShellRequest::Subscribe(SubscribeRequest {}) => {
                self.publish_snapshot();
                let state = self.shell.subscribe(id);
                self.respond_shell(id, ShellResponse::Subscribe(SubscribeResponse { state }));
            }
            ShellRequest::GoToWorkspace(GoToWorkspaceRequest { number }) => {
                let response = GoToWorkspaceResponse {};
                self.respond_shell(id, ShellResponse::GoToWorkspace(response));
                self.windows.go_to_workspace(number);
                // Each activation ends, so that the focused window of the workspace has the
                // focus again. The exception is the bar, so that the user can go to one more
                // workspace from there.
                self.seat
                    .retain_activations(|id| self.layers.has_role(id, LayerRole::Bar));
                self.waiting_keys.end_wait_for(Awaited::NewWindow);
                self.apply_effects_and_close_overlays(screen);
                self.update_screen_and_seat(screen);
            }
            ShellRequest::FocusWindow(FocusWindowRequest { window }) => {
                self.respond_shell(id, ShellResponse::FocusWindow(FocusWindowResponse {}));
                let window = ClientId::from(window);
                if self.windows.focus_window(window.into()).is_ok() {
                    self.give_keyboard_to_windows(screen);
                    self.update_screen_and_seat(screen);
                }
            }
            ShellRequest::CloseWindow(CloseWindowRequest { window }) => {
                self.respond_shell(id, ShellResponse::CloseWindow(CloseWindowResponse {}));
                self.request_close(window.into());
            }
            ShellRequest::RunCommand(RunCommandRequest { window, command_id }) => {
                self.respond_shell(id, ShellResponse::RunCommand(RunCommandResponse {}));
                self.request_command(window.into(), command_id);
            }
            ShellRequest::SetStatus(SetStatusRequest { key, value }) => {
                self.respond_shell(id, ShellResponse::SetStatus(SetStatusResponse {}));
                if let Some(event) = self.shell.set_status(id, key, value) {
                    self.send_to_subscribers(&event);
                }
            }
            ShellRequest::ExpectWindow(ExpectWindowRequest {}) => {
                self.respond_shell(id, ShellResponse::ExpectWindow(ExpectWindowResponse {}));
                self.waiting_keys.start(Awaited::NewWindow, Instant::now());
            }
        }
    }

    fn request_command(&mut self, id: ClientId, command_id: String) {
        if window_of(&self.clients, id).is_some_and(|window| window.can_run_command(&command_id)) {
            let event = CommandRequestedEvent {
                command_id,
                input: self.seat.last_input_serial(),
            };
            self.push_event(id, Event::Window(WindowEvent::CommandRequested(event)));
        }
    }

    pub(super) fn publish_snapshot(&mut self) {
        let event = self
            .shell
            .refresh_snapshot(|| snapshot(&self.windows, &self.clients));
        if let Some(event) = event {
            self.send_to_subscribers(&event);
        }
    }

    pub(super) fn send_to_subscribers(&mut self, event: &ShellEvent) {
        for id in self.shell.subscribers() {
            if let Some(client) = self.clients.get_mut(&id) {
                client.outbox.push_event(Event::Shell(event.clone()));
            }
        }
    }

    fn respond_shell(&mut self, id: ClientId, response: ShellResponse) {
        self.respond(id, Response::Shell(response));
    }
}

pub(super) fn snapshot(windows: &WindowManager, clients: &BTreeMap<ClientId, Client>) -> Snapshot {
    let window = |id: WindowId| {
        window_of(clients, id.into()).expect("the window management knows only open windows")
    };
    compositor_shell::snapshot(
        windows.snapshot(),
        |id| window(id).describe(id),
        |id| window(id).commands().to_vec(),
    )
}
