//! The messages of the `shell` area. A system client, for example the menu bar, uses them to read
//! the state of the windows and the workspaces and to change it. A client without a surface can
//! send them too.
//!
//! A request with a [`WindowId`] has no effect when the window does not exist, because the window
//! can close before the request arrives.
//!
//! [`KeyboardMode::OnActivation`], [`HiddenEvent`], and [`ClosedEvent`] tell the effects of
//! [`GoToWorkspaceRequest`] and [`FocusWindowRequest`] on the layer surfaces and the menus.
//!
//! [`KeyboardMode::OnActivation`]: crate::layer::KeyboardMode::OnActivation
//! [`HiddenEvent`]: crate::layer::HiddenEvent
//! [`ClosedEvent`]: crate::popup::ClosedEvent

use std::collections::BTreeMap;
use std::io;

use muffin_settings::WorkspaceNumber;
pub use muffin_wm::workspace::FillPosition;
use serde::{Deserialize, Serialize};

use crate::window::WindowCommand;
use crate::{Connection, Event, Request, unexpected_response};

/// The id stays the same when a client replaces its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct WindowId(pub u64);

/// The fields are those of [`OpenWindowRequest`](crate::window::OpenWindowRequest), with the last
/// title that the client set.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellWindow {
    pub id: WindowId,
    pub title: String,
    pub app_id: String,
    pub icon: String,
}

/// A workspace exists while it has a window or while it is on the screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    #[serde(with = "workspace_number")]
    pub number: WorkspaceNumber,
    /// The windows are in the order of the layout.
    pub windows: Vec<ShellWindow>,
    pub needs_attention: bool,
}

/// This window can be without the keyboard. The [`layer`](crate::layer) area tells which surface
/// has it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusedWindow {
    pub id: WindowId,
    pub commands: Vec<WindowCommand>,
    /// The other windows of the workspace are not on the screen.
    pub fills_workspace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Snapshot {
    /// The workspaces are in the order of their numbers.
    pub workspaces: Vec<Workspace>,
    /// This is the workspace on the screen. It is one of `workspaces`.
    #[serde(with = "workspace_number")]
    pub active_workspace: WorkspaceNumber,
    /// The focused window is on the active workspace. This is `None` when that workspace has no
    /// window.
    pub focused_window: Option<FocusedWindow>,
}

impl Snapshot {
    #[must_use]
    pub fn focused_shell_window(&self) -> Option<&ShellWindow> {
        let id = self.focused_window.as_ref()?.id;
        self.windows_of_active_workspace()
            .iter()
            .find(|window| window.id == id)
    }

    /// Returns `None` when no window fills the active workspace.
    #[must_use]
    pub fn fill_position(&self) -> Option<FillPosition> {
        let focused = self.focused_window.as_ref()?;
        if !focused.fills_workspace {
            return None;
        }
        FillPosition::find(self.windows_of_active_workspace(), |window| {
            window.id == focused.id
        })
    }

    /// The focused window is the nearest one. The other windows of the active workspace come
    /// next, and then the windows of the other workspaces.
    #[must_use]
    pub fn nearest_window(&self, app_id: &str) -> Option<WindowId> {
        let (active, others): (Vec<_>, Vec<_>) = self
            .workspaces
            .iter()
            .partition(|workspace| workspace.number == self.active_workspace);
        let windows = active
            .into_iter()
            .chain(others)
            .flat_map(|workspace| &workspace.windows);
        self.focused_shell_window()
            .into_iter()
            .chain(windows)
            .find(|window| window.app_id == app_id)
            .map(|window| window.id)
    }

    fn windows_of_active_workspace(&self) -> &[ShellWindow] {
        self.workspaces
            .iter()
            .find(|workspace| workspace.number == self.active_workspace)
            .map_or(&[], |workspace| &workspace.windows)
    }
}

/// The key of the number of notifications in [`ShellState::statuses`]. The value is absent when
/// there is no notification.
pub const NOTIFICATION_COUNT_KEY: &str = "notifications.count";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ShellState {
    pub snapshot: Snapshot,
    pub statuses: BTreeMap<String, String>,
}

impl ShellState {
    pub fn apply(&mut self, event: ShellEvent) {
        match event {
            ShellEvent::Snapshot(snapshot) => self.snapshot = snapshot,
            ShellEvent::StatusChanged(StatusChangedEvent { key, value }) => {
                match value {
                    Some(value) => self.statuses.insert(key, value),
                    None => self.statuses.remove(&key),
                };
            }
        }
    }
}

/// The client gets the full [`ShellState`] with the response, and then each change with a
/// [`ShellEvent`].
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscribeRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubscribeResponse {
    pub state: ShellState,
}

/// The request does not end the activation of the menu bar, so that the user can go to one more
/// workspace from there.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoToWorkspaceRequest {
    #[serde(with = "workspace_number")]
    pub number: WorkspaceNumber,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoToWorkspaceResponse {}

/// Shows the workspace of the window and gives the keyboard to the window.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusWindowRequest {
    pub window: WindowId,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FocusWindowResponse {}

/// Sends [`CloseRequestedEvent`](crate::window::CloseRequestedEvent) to the client of the window,
/// so the window can stay open. [`PingEvent`](crate::window::PingEvent) tells what happens when the
/// client does not answer.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseWindowRequest {
    pub window: WindowId,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CloseWindowResponse {}

/// Sends [`CommandRequestedEvent`](crate::window::CommandRequestedEvent) to the client of the
/// window. The request has no effect when the window has no such command or when the command is
/// disabled.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommandRequest {
    pub window: WindowId,
    pub command_id: String,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunCommandResponse {}

/// The user starts a program, and the client expects its first window. The client sends the
/// request before it starts the program. A client that hides its surface for this sends the
/// request before it hides the surface.
///
/// The user can type immediately. Thus the compositor keeps the keys, and the next window that
/// the user opens gets them. The keys go to the surface that has the keyboard in these cases:
///
/// - No such window opens for 2 seconds. For example, the program ends before that.
/// - The user presses `Super` or a mouse button. Such a press has no delay, and the earlier
///   keys go before it.
/// - A client sends [`FocusWindowRequest`], [`GoToWorkspaceRequest`], or an
///   [`ActivateRoleRequest`](crate::layer::ActivateRoleRequest) with an effect. After an
///   activation, the keys can wait for the activated surface.
/// - A layer surface appears and takes the keyboard. For example, the user called the launcher
///   again before this request arrived.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectWindowRequest {}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExpectWindowResponse {}

/// Sets a text for all subscribers, for example the number of notifications. `None` removes the
/// value, also when a different client set it.
///
/// The value goes away when the connection that set it last ends, because its client can then not
/// correct it.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetStatusRequest {
    pub key: String,
    pub value: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetStatusResponse {}

/// `None` means that the value does not exist after the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusChangedEvent {
    pub key: String,
    pub value: Option<String>,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellRequest {
    Subscribe(SubscribeRequest),
    GoToWorkspace(GoToWorkspaceRequest),
    FocusWindow(FocusWindowRequest),
    CloseWindow(CloseWindowRequest),
    RunCommand(RunCommandRequest),
    SetStatus(SetStatusRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellResponse {
    Subscribe(SubscribeResponse),
    GoToWorkspace(GoToWorkspaceResponse),
    FocusWindow(FocusWindowResponse),
    CloseWindow(CloseWindowResponse),
    RunCommand(RunCommandResponse),
    SetStatus(SetStatusResponse),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShellEvent {
    /// A client that reads slowly does not get each snapshot, but it gets the last one.
    Snapshot(Snapshot),
    StatusChanged(StatusChangedEvent),
}

/// The later [`ShellEvent`]s arrive on `connection`, between the events of the surface that the
/// connection has.
pub fn subscribe(connection: &mut Connection) -> io::Result<ShellState> {
    call(connection, SubscribeRequest {}).map(|SubscribeResponse { state }| state)
}

trait ShellCall {
    type Response;

    fn into_request(self) -> ShellRequest;

    fn response_from(response: ShellResponse) -> io::Result<Self::Response>;
}

macro_rules! impl_shell_call {
    ($($message:ident($request:ty, $response:ty)),* $(,)?) => {$(
        impl ShellCall for $request {
            type Response = $response;

            fn into_request(self) -> ShellRequest {
                ShellRequest::$message(self)
            }

            fn response_from(response: ShellResponse) -> io::Result<$response> {
                match response {
                    ShellResponse::$message(response) => Ok(response),
                    other => Err(unexpected_response(&other)),
                }
            }
        }
    )*};
}

impl_shell_call!(
    Subscribe(SubscribeRequest, SubscribeResponse),
    GoToWorkspace(GoToWorkspaceRequest, GoToWorkspaceResponse),
    FocusWindow(FocusWindowRequest, FocusWindowResponse),
    CloseWindow(CloseWindowRequest, CloseWindowResponse),
    RunCommand(RunCommandRequest, RunCommandResponse),
    SetStatus(SetStatusRequest, SetStatusResponse),
    ExpectWindow(ExpectWindowRequest, ExpectWindowResponse),
);

fn call<C: ShellCall>(connection: &mut Connection, request: C) -> io::Result<C::Response> {
    let response = connection.call(&Request::Shell(request.into_request()))?;
    C::response_from(response.try_into()?)
}

/// A program with a surface can use this second connection to send requests while it draws a frame.
pub struct ShellClient {
    connection: Connection,
}

impl ShellClient {
    /// Waits for the compositor as [`crate::connect`] does.
    pub fn open() -> io::Result<Self> {
        Connection::open().map(Self::new)
    }

    fn new(connection: Connection) -> Self {
        Self { connection }
    }

    /// See [`SubscribeRequest`].
    pub fn subscribe(mut self) -> io::Result<(ShellState, ShellSubscription)> {
        let state = subscribe(&mut self.connection)?;
        Ok((state, ShellSubscription { client: self }))
    }

    /// See [`GoToWorkspaceRequest`].
    pub fn go_to_workspace(&mut self, number: WorkspaceNumber) -> io::Result<()> {
        self.call(GoToWorkspaceRequest { number })
            .map(|GoToWorkspaceResponse {}| ())
    }

    /// See [`FocusWindowRequest`].
    pub fn focus_window(&mut self, window: WindowId) -> io::Result<()> {
        self.call(FocusWindowRequest { window })
            .map(|FocusWindowResponse {}| ())
    }

    /// See [`CloseWindowRequest`].
    pub fn close_window(&mut self, window: WindowId) -> io::Result<()> {
        self.call(CloseWindowRequest { window })
            .map(|CloseWindowResponse {}| ())
    }

    /// See [`RunCommandRequest`].
    pub fn run_command(&mut self, window: WindowId, command_id: &str) -> io::Result<()> {
        let request = RunCommandRequest {
            window,
            command_id: command_id.to_owned(),
        };
        self.call(request).map(|RunCommandResponse {}| ())
    }

    /// See [`SetStatusRequest`].
    pub fn set_status(&mut self, key: &str, value: Option<&str>) -> io::Result<()> {
        let request = SetStatusRequest {
            key: key.to_owned(),
            value: value.map(str::to_owned),
        };
        self.call(request).map(|SetStatusResponse {}| ())
    }

    fn call(&mut self, request: ShellRequest) -> io::Result<ShellResponse> {
        let response = call(&mut self.connection, request);
        // A program that only sends requests never empties the queue of the connection. Without
        // this, each `ConfigChanged` would stay in memory.
        self.connection
            .retain_queued_events(|event| matches!(event, Event::Shell(_)));
        response
    }
}

pub struct ShellSubscription {
    client: ShellClient,
}

impl ShellSubscription {
    pub fn client(&mut self) -> &mut ShellClient {
        &mut self.client
    }

    /// Blocks until a change arrives.
    pub fn next_event(&mut self) -> io::Result<ShellEvent> {
        loop {
            if let Event::Shell(event) = self.client.connection.next_event()? {
                return Ok(event);
            }
        }
    }
}

mod workspace_number {
    use muffin_settings::WorkspaceNumber;
    use serde::de::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<S: Serializer>(
        number: &WorkspaceNumber,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        number.get().serialize(serializer)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<WorkspaceNumber, D::Error> {
        let number = u8::deserialize(deserializer)?;
        WorkspaceNumber::new(number)
            .ok_or_else(|| D::Error::custom(format!("no workspace has the number {number}")))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::os::unix::net::UnixStream;

    use super::*;
    use crate::seat::{ConfigChangedEvent, SeatEvent};
    use crate::{Response, ServerMessage, read_message, write_message};

    fn workspace(number: u8) -> Workspace {
        Workspace {
            number: WorkspaceNumber::new(number).unwrap(),
            windows: Vec::new(),
            needs_attention: false,
        }
    }

    pub(crate) fn snapshot(number: u8) -> Snapshot {
        Snapshot {
            workspaces: vec![workspace(number)],
            active_workspace: workspace(number).number,
            focused_window: None,
        }
    }

    fn status(value: Option<&str>) -> ShellEvent {
        ShellEvent::StatusChanged(StatusChangedEvent {
            key: "count".to_owned(),
            value: value.map(str::to_owned),
        })
    }

    #[test]
    fn given_snapshot_when_written_and_read_then_equal() {
        let message = ServerMessage::Event(Event::Shell(ShellEvent::Snapshot(snapshot(10))));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &message).unwrap();

        let read = read_message::<ServerMessage>(&mut bytes.as_slice()).unwrap();

        assert_eq!(read, Some(message));
    }

    #[test]
    fn given_workspace_numbers_when_read_then_only_1_to_10_are_valid() {
        for (number, is_valid) in [(0, false), (1, true), (10, true), (11, false)] {
            let body = format!(r#"{{"GoToWorkspace":{{"number":{number}}}}}"#);

            let read = serde_json::from_str::<ShellRequest>(&body);

            assert_eq!(read.is_ok(), is_valid, "{number}");
        }
    }

    #[test]
    fn given_windows_on_two_workspaces_when_searched_then_nearest_window() {
        let window = |id, app_id: &str| ShellWindow {
            id: WindowId(id),
            title: app_id.to_owned(),
            app_id: app_id.to_owned(),
            icon: "note".to_owned(),
        };
        let snapshot = Snapshot {
            workspaces: vec![
                Workspace {
                    windows: vec![window(1, "notes"), window(2, "mail")],
                    ..workspace(1)
                },
                Workspace {
                    windows: vec![
                        window(3, "terminal"),
                        window(5, "notes"),
                        window(4, "terminal"),
                    ],
                    ..workspace(2)
                },
            ],
            active_workspace: workspace(2).number,
            focused_window: Some(FocusedWindow {
                id: WindowId(4),
                commands: Vec::new(),
                fills_workspace: false,
            }),
        };

        for (app_id, expected) in [
            ("terminal", Some(4)),
            ("notes", Some(5)),
            ("mail", Some(2)),
            ("calculator", None),
        ] {
            let nearest = snapshot.nearest_window(app_id);
            assert_eq!(nearest, expected.map(WindowId), "{app_id}");
        }
    }

    #[test]
    fn given_events_when_applied_then_state_has_the_last_values() {
        let mut state = ShellState {
            snapshot: snapshot(1),
            statuses: BTreeMap::new(),
        };

        state.apply(status(Some("1")));
        state.apply(ShellEvent::Snapshot(snapshot(2)));
        state.apply(status(Some("2")));
        assert_eq!(state.snapshot, snapshot(2));
        assert_eq!(state.statuses["count"], "2");

        state.apply(status(None));
        assert_eq!(state.statuses, BTreeMap::new());
        assert_eq!(state.snapshot, snapshot(2));
    }

    #[test]
    fn given_events_before_response_when_called_then_only_shell_events_stay() {
        let (client, server) = UnixStream::pair().unwrap();
        let config_changed = SeatEvent::ConfigChanged(ConfigChangedEvent {});
        let response = ShellResponse::GoToWorkspace(GoToWorkspaceResponse {});
        for message in [
            ServerMessage::Event(Event::Seat(config_changed)),
            ServerMessage::Event(Event::Shell(status(Some("1")))),
            ServerMessage::Response(Response::Shell(response)),
        ] {
            write_message(&mut &server, &message).unwrap();
        }
        let mut shell = ShellClient::new(Connection::new(client));

        shell.go_to_workspace(workspace(3).number).unwrap();

        let kept = shell.connection.take_queued_event();
        assert_eq!(kept, Some(Event::Shell(status(Some("1")))));
        assert_eq!(shell.connection.take_queued_event(), None);
    }
}
