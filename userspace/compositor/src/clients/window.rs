use std::io;
use std::time::{Duration, Instant};

use compositor_heartbeat::{Beat, Heartbeat};
use compositor_protocol::window::{
    DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest, DisplayInfoResponse,
    FinishRequest, FinishResponse, NewBufferRequest, NewBufferResponse, OpenWindowRequest,
    PingEvent, PongRequest, PongResponse, SetCommandsRequest, SetCommandsResponse,
    SetFullScreenRequest, SetFullScreenResponse, SetTitleRequest, SetTitleResponse, WindowCommand,
    WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::Layer;
use gfx::api::Rect;

use super::frame::WindowFrame;
use super::opened_surface::OpenedSurface;
use super::surface::{ClientSurface, FadeStep, FinishedBuffer, Visibility};
use super::{ClientId, Clients};

#[derive(Default)]
struct WindowData {
    title: String,
    app_id: String,
    icon: String,
    has_unsaved_changes: bool,
    commands: Vec<WindowCommand>,
}

impl WindowData {
    fn print(&self) {
        let Self {
            title,
            app_id,
            icon,
            has_unsaved_changes,
            commands: _,
        } = self;
        println!(
            "compositor: window {title:?} app={app_id} icon={icon} unsaved={has_unsaved_changes}"
        );
    }

    /// This function returns `true` when the title or the mark for unsaved changes is new.
    fn set_title(&mut self, title: String, has_unsaved_changes: bool) -> bool {
        if self.title == title && self.has_unsaved_changes == has_unsaved_changes {
            return false;
        }
        self.title = title;
        self.has_unsaved_changes = has_unsaved_changes;
        self.print();
        true
    }

    fn set_commands(&mut self, commands: Vec<WindowCommand>) {
        if self.commands == commands {
            return;
        }
        self.commands = commands;
        let ids: Vec<_> = self.commands.iter().map(|command| &command.id).collect();
        println!("compositor: window {:?} commands={ids:?}", self.title);
    }
}

pub struct Window {
    data: WindowData,
    surface: ClientSurface,
    heartbeat: Heartbeat,
}

impl Window {
    /// The new window is hidden and has no buffer.
    pub fn open(request: OpenWindowRequest, rect: Rect, screen: &mut Screen) -> Self {
        let OpenWindowRequest {
            title,
            app_id,
            icon,
            cause: _,
        } = request;
        println!("compositor: new window {}x{}", rect.width, rect.height);
        let data = WindowData {
            title,
            app_id,
            icon,
            ..WindowData::default()
        };
        data.print();
        Self {
            data,
            surface: ClientSurface::new(rect, Layer::Window, Appearance::Hidden, screen),
            heartbeat: Heartbeat::new(Instant::now()),
        }
    }

    pub fn title(&self) -> &str {
        &self.data.title
    }

    fn set_title(&mut self, title: String, has_unsaved_changes: bool) {
        if self.data.title == title && self.data.has_unsaved_changes == has_unsaved_changes {
            return;
        }
        self.data.title = title;
        self.data.has_unsaved_changes = has_unsaved_changes;
        self.data.print();
        self.frame.invalidate_picture();
    }

    pub fn commands(&self) -> &[WindowCommand] {
        &self.data.commands
    }

    fn set_commands(&mut self, commands: Vec<WindowCommand>) {
        if self.data.commands == commands {
            return;
        }
        let ids: Vec<_> = commands.iter().map(|command| &command.id).collect();
        println!("compositor: window {:?} commands={ids:?}", self.data.title);
        self.data.commands = commands;
    }

    pub fn can_run_command(&self, id: &str) -> bool {
        self.data
            .commands
            .iter()
            .any(|command| command.id == id && command.is_enabled())
    }

    pub fn describe(&self, id: shell::WindowId) -> shell::ShellWindow {
        let WindowData {
            title,
            app_id,
            icon,
            ..
        } = &self.data;
        shell::ShellWindow {
            id,
            title: title.clone(),
            app_id: app_id.clone(),
            icon: icon.clone(),
        }
    }

    pub fn surface(&self) -> &ClientSurface {
        &self.surface
    }

    pub fn surface_mut(&mut self) -> &mut ClientSurface {
        &mut self.surface
    }

    pub fn close<T>(self, stack: &mut SurfaceStack<T>) {
        self.frame.close(stack);
        self.surface.close(stack);
    }

    pub fn next_beat(&self) -> Option<Instant> {
        self.heartbeat.next_beat()
    }

    pub fn beat(&mut self, now: Instant) -> Option<PingEvent> {
        match self.heartbeat.beat(now)? {
            Beat::Ping(serial) => Some(PingEvent { serial }),
            Beat::NoAnswer => {
                println!("compositor: window {:?} gives no answer", self.data.title);
                None
            }
        }
    }

    fn receive_pong(&mut self, serial: u32) {
        if self.heartbeat.receive_pong(serial, Instant::now()) {
            println!("compositor: window {:?} answers again", self.data.title);
        }
    }
}

impl Clients {
    pub(super) fn serve_window(
        &mut self,
        id: ClientId,
        request: WindowRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        match request {
            WindowRequest::DisplayInfo(DisplayInfoRequest {}) => {
                let (width, height) = screen.size();
                let response = DisplayInfoResponse { width, height };
                self.respond_window(id, WindowResponse::DisplayInfo(response));
            }
            WindowRequest::OpenWindow(request) => self.open_window(id, request, screen)?,
            WindowRequest::SetTitle(SetTitleRequest {
                title,
                has_unsaved_changes,
            }) => {
                let window = self.window_mut(id)?;
                window.data.set_title(title.clone(), has_unsaved_changes);
                self.respond_window(id, WindowResponse::SetTitle(SetTitleResponse {}));
                self.windows
                    .set_title(id.into(), title)
                    .map_err(io::Error::other)?;
                // The window management reports only a new title of the focused window, but
                // the system clients show the title of each window.
                self.shell.mark_snapshot_old();
                if self.windows.has_effects() {
                    self.update_screen_and_seat(screen);
                }
            }
            WindowRequest::SetCommands(SetCommandsRequest { commands }) => {
                self.require_window(id)?.set_commands(commands);
                self.respond_window(id, WindowResponse::SetCommands(SetCommandsResponse {}));
                self.shell.mark_snapshot_old();
            }
            WindowRequest::SetFullScreen(SetFullScreenRequest { is_full_screen }) => {
                self.require_window(id)?;
                let response = SetFullScreenResponse {};
                self.respond_window(id, WindowResponse::SetFullScreen(response));
                self.windows
                    .set_full_screen(id.into(), is_full_screen)
                    .map_err(io::Error::other)?;
                self.update_screen_and_seat(screen);
            }
            WindowRequest::Pong(PongRequest { serial }) => {
                self.require_window(id)?.receive_pong(serial);
                self.respond_window(id, WindowResponse::Pong(PongResponse {}));
            }
            WindowRequest::NewBuffer(NewBufferRequest {}) => {
                let surface = self.require_opened_surface(id)?.surface_mut();
                let texture = surface.add_buffer(screen)?;
                let response = NewBufferResponse {
                    width: texture.width(),
                    height: texture.height(),
                };
                let response = Response::Window(WindowResponse::NewBuffer(response));
                self.client_mut(id)?
                    .outbox
                    .push_response_with_fd(response, texture.fd())?;
            }
            WindowRequest::Damage(request) => {
                let surface = self.require_opened_surface(id)?.surface_mut();
                surface.add_damage(&request, screen)?;
                self.respond_window(id, WindowResponse::Damage(DamageResponse {}));
            }
            WindowRequest::Finish(FinishRequest { fence }) => {
                let is_probing = self.is_probing;
                let surface = self.require_opened_surface(id)?;
                if fence != 0 {
                    screen
                        .wait_fence(fence)
                        .map_err(|_| io::Error::other("fence"))?;
                }
                let finished_buffer = surface.finish(screen, is_probing)?;
                self.respond_window(id, WindowResponse::Finish(FinishResponse {}));
                if finished_buffer == FinishedBuffer::Replaced {
                    self.update_screen_and_seat(screen);
                }
            }
            WindowRequest::Destroy(DestroyRequest {}) => {
                self.require_opened_surface(id)?;
                self.respond_window(id, WindowResponse::Destroy(DestroyResponse {}));
                self.close_surface(id, screen)?;
            }
        }
        Ok(())
    }

    pub(super) fn require_opened_surface(
        &mut self,
        id: ClientId,
    ) -> io::Result<&mut OpenedSurface> {
        self.client_mut(id)?
            .opened_surface
            .as_mut()
            .ok_or_else(|| io::Error::other("the client has no surface"))
    }

    fn require_window(&mut self, id: ClientId) -> io::Result<&mut Window> {
        self.window_mut(id)
            .ok_or_else(|| io::Error::other("the client has no window"))
    }
}
