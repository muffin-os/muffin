use std::io;
use std::time::{Duration, Instant};

use compositor_frame::picture::{Caption, Look};
use compositor_frame::{FramePainter, FrameSizes};
use compositor_heartbeat::{Beat, Heartbeat};
use compositor_protocol::window::{
    ConfigureEvent, DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest,
    DisplayInfoResponse, FinishRequest, FinishResponse, NewBufferRequest, NewBufferResponse,
    OpenWindowRequest, PingEvent, PongRequest, PongResponse, SetCommandsRequest,
    SetCommandsResponse, SetFullScreenRequest, SetFullScreenResponse, SetTitleRequest,
    SetTitleResponse, WindowCommand, WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, SurfaceStack, Texture};
use gfx::api::Rect;
use muffin_ui::icons::Icon;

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
}

pub struct Window {
    data: WindowData,
    frame: WindowFrame,
    surface: ClientSurface,
    heartbeat: Heartbeat,
    is_abandoned: bool,
}

impl Window {
    pub fn open_hidden(
        request: OpenWindowRequest,
        tile: Rect,
        sizes: FrameSizes,
        screen: &mut Screen,
    ) -> io::Result<Self> {
        let OpenWindowRequest {
            title,
            app_id,
            icon,
            cause: _,
        } = request;
        let content = sizes.content(tile);
        println!(
            "compositor: new window {}x{}",
            content.width, content.height
        );
        let data = WindowData {
            title,
            app_id,
            icon,
            ..WindowData::default()
        };
        data.print();
        // A new surface is above the older ones, and the buffers of the client must be above
        // the frame.
        let frame = WindowFrame::new(tile, sizes, screen)?;
        let surface = ClientSurface::new(content, Layer::Window, Visibility::Hidden, screen);
        Ok(Self {
            data,
            frame,
            surface,
            heartbeat: Heartbeat::new(Instant::now()),
            is_abandoned: false,
        })
    }

    pub fn frame(&self) -> &WindowFrame {
        &self.frame
    }

    pub fn set_tile<T: Texture>(&mut self, tile: Rect, stack: &mut SurfaceStack<T>) {
        self.frame.set_tile(tile, stack);
    }

    pub fn arrange_content<T: Texture>(
        &mut self,
        is_full_screen_window: bool,
        screen_bounds: Rect,
        stack: &mut SurfaceStack<T>,
    ) -> Option<ConfigureEvent> {
        self.frame.update_full_screen(
            is_full_screen_window,
            self.surface.is_hidden(),
            screen_bounds,
        );
        self.surface.set_place(self.frame.content(), stack)
    }

    pub fn show<T>(&mut self, fade_time: Duration, stack: &mut SurfaceStack<T>) {
        self.surface.show(fade_time, stack);
        self.surface.show_like_surface(self.frame.backdrop(), stack);
    }

    pub fn hide<T>(&mut self, stack: &mut SurfaceStack<T>) {
        self.surface.hide(stack);
        stack.hide(self.frame.backdrop());
    }

    pub fn advance_fade<T>(
        &mut self,
        now: Instant,
        stack: &mut SurfaceStack<T>,
    ) -> Option<FadeStep> {
        let step = self.surface.advance_fade(now, stack)?;
        stack.set_opacity(self.frame.backdrop(), step.opacity);
        Some(step)
    }

    pub fn restyle_frame(&mut self, sizes: FrameSizes) {
        self.frame.restyle(sizes);
    }

    pub fn draw_frame(
        &mut self,
        look: Look,
        painter: &mut FramePainter,
        screen: &mut Screen,
    ) -> io::Result<()> {
        let caption = Caption {
            icon: Icon::of_window(&self.data.icon),
            title: &self.data.title,
            has_unsaved_changes: self.data.has_unsaved_changes,
            is_unresponsive: self.heartbeat.is_unresponsive(),
        };
        self.frame
            .draw(&self.surface, caption, look, painter, screen)
    }

    pub fn print_changed_places(&mut self) {
        self.frame.print_changed_places(&self.data.app_id);
    }

    pub fn is_unresponsive(&self) -> bool {
        self.heartbeat.is_unresponsive()
    }

    pub fn abandon(&mut self) {
        self.is_abandoned = true;
    }

    pub fn is_abandoned(&self) -> bool {
        self.is_abandoned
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
            Beat::SendPing { serial } => Some(PingEvent { serial }),
            Beat::BecameUnresponsive => {
                self.frame.invalidate_picture();
                println!("compositor: window {:?} gives no answer", self.data.title);
                None
            }
        }
    }

    fn receive_pong(&mut self, serial: u32) {
        let was_unresponsive = self.heartbeat.is_unresponsive();
        self.heartbeat.receive_pong(serial, Instant::now());
        if was_unresponsive && !self.heartbeat.is_unresponsive() {
            self.frame.invalidate_picture();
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
                self.require_window(id)?
                    .set_title(title.clone(), has_unsaved_changes);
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
