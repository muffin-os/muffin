use std::io;
use std::time::{Duration, Instant};

use compositor_heartbeat::{Beat, Heartbeat};
use compositor_layers::placement;
use compositor_protocol::window::{
    ConfigureEvent, DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest,
    DisplayInfoResponse, FinishRequest, FinishResponse, NewBufferRequest, NewBufferResponse,
    NewWindowRequest, NewWindowResponse, OpenWindowRequest, OpenWindowResponse, PingEvent,
    PongRequest, PongResponse, SetCommandsRequest, SetCommandsResponse, SetTitleRequest,
    SetTitleResponse, WindowCommand, WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, SurfaceStack};
use gfx::api::Rect;

use super::frame::WindowFrame;
use super::opened_surface::OpenedSurface;
use super::surface::{ClientSurface, FadeStep, FinishedBuffer, Visibility};
use super::{ClientId, Clients};

/// This is the data that the client gives about its window.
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
    /// The window prefers this width and height. This is `None` when the client
    /// decided the place of its window itself.
    preferred_size: Option<(u32, u32)>,
    surface: ClientSurface,
    heartbeat: Heartbeat,
}

impl Window {
    /// This function opens a window in the center of the work area.
    fn open_centered(
        data: WindowData,
        preferred_size: (u32, u32),
        work_area: Rect,
        screen: &mut Screen,
    ) -> Self {
        Self {
            preferred_size: Some(preferred_size),
            ..Self::open_at(data, placement::center(work_area, preferred_size), screen)
        }
    }

    /// The new window is above all older windows. It has no buffer.
    fn open_at(data: WindowData, rect: Rect, screen: &mut Screen) -> Self {
        println!("compositor: new window {}x{}", rect.width, rect.height);
        Self {
            data,
            preferred_size: None,
            surface: ClientSurface::new(rect, Layer::Window, Appearance::Opaque, screen),
            heartbeat: Heartbeat::new(Instant::now()),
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

    /// This function moves the window into a new work area. It returns the event for
    /// the client when the place of the window changes.
    pub fn set_work_area<T>(
        &mut self,
        work_area: Rect,
        stack: &mut SurfaceStack<T>,
    ) -> Option<ConfigureEvent> {
        let rect = placement::center(work_area, self.preferred_size?);
        self.surface.set_rect(rect, stack)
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

fn window_of(top_level: &mut Option<TopLevel>) -> io::Result<&mut Window> {
    top_level
        .as_mut()
        .and_then(TopLevel::window_mut)
        .ok_or_else(|| io::Error::other("the client has no window"))
}

fn no_surface() -> io::Error {
    io::Error::other("the client has no surface")
}

/// This function closes the surface that the client has. The client gets a new one.
fn close_old(
    top_level: &mut Option<TopLevel>,
    screen: &mut Screen,
    is_probing: bool,
) -> io::Result<SurfaceChange> {
    match top_level.take() {
        Some(old) => {
            old.close(screen, is_probing)?;
            Ok(SurfaceChange::Closed)
        }
        None => Ok(SurfaceChange::Updated),
    }
}

/// This function answers `request` of one client. `top_level` is the surface of
/// that client, or `None` when the client has no surface.
pub fn answer(
    top_level: &mut Option<TopLevel>,
    request: WindowRequest,
    work_area: Rect,
    screen: &mut Screen,
    is_probing: bool,
) -> io::Result<Answer> {
    let mut fd = None;
    let mut event = None;
    let mut change = None;
    let response = match request {
        WindowRequest::DisplayInfo(DisplayInfoRequest {}) => {
            WindowResponse::DisplayInfo(DisplayInfoResponse {
                width: screen.width(),
                height: screen.height(),
            })
        }
        WindowRequest::OpenWindow(OpenWindowRequest {
            title,
            app_id,
            icon,
            preferred_width,
            preferred_height,
        }) => {
            let data = WindowData {
                title,
                app_id,
                icon,
                ..WindowData::default()
            };
            change = Some(close_old(top_level, screen, is_probing)?);
            let preferred_size = (preferred_width, preferred_height);
            let window = Window::open_centered(data, preferred_size, work_area, screen);
            window.data.print();
            event = Some(Event::Window(WindowEvent::Configure(
                window.surface.configure_event(),
            )));
            *top_level = Some(TopLevel::Window(window));
            WindowResponse::OpenWindow(OpenWindowResponse {})
        }
        WindowRequest::SetTitle(SetTitleRequest {
            title,
            has_unsaved_changes,
        }) => {
            let window = window_of(top_level)?;
            window.data.set_title(title, has_unsaved_changes);
            WindowResponse::SetTitle(SetTitleResponse {})
        }
        WindowRequest::SetCommands(SetCommandsRequest { commands }) => {
            window_of(top_level)?.data.set_commands(commands);
            WindowResponse::SetCommands(SetCommandsResponse {})
        }
        WindowRequest::Pong(PongRequest { serial }) => {
            window_of(top_level)?.receive_pong(serial);
            WindowResponse::Pong(PongResponse {})
        }
        WindowRequest::NewBuffer(NewBufferRequest {}) => {
            let top_level = top_level.as_mut().ok_or_else(no_surface)?;
            let texture = top_level.surface_mut().add_buffer(screen)?;
            fd = Some(texture.fd());
            WindowResponse::NewBuffer(NewBufferResponse {
                width: texture.width(),
                height: texture.height(),
            })
        }
        WindowRequest::NewWindow(NewWindowRequest {
            x,
            y,
            width,
            height,
        }) => {
            let rect = Rect {
                x,
                y,
                width,
                height,
            };
            change = Some(close_old(top_level, screen, is_probing)?);
            let mut window = Window::open_at(WindowData::default(), rect, screen);
            fd = Some(window.surface.add_buffer(screen)?.fd());
            *top_level = Some(TopLevel::Window(window));
            WindowResponse::NewWindow(NewWindowResponse {})
        }
        WindowRequest::Damage(request) => {
            let top_level = top_level.as_mut().ok_or_else(no_surface)?;
            top_level.surface_mut().add_damage(&request, screen)?;
            WindowResponse::Damage(DamageResponse {})
        }
        WindowRequest::Finish(FinishRequest { fence }) => {
            let top_level = top_level.as_mut().ok_or_else(no_surface)?;
            if fence != 0 {
                screen
                    .wait_fence(fence)
                    .map_err(|_| io::Error::other("fence"))?;
            }
            if top_level.finish(screen, is_probing)? {
                change = Some(SurfaceChange::Updated);
            }
            WindowResponse::Finish(FinishResponse {})
        }
        WindowRequest::Destroy(DestroyRequest {}) => {
            let top_level = top_level.take().ok_or_else(no_surface)?;
            top_level.close(screen, is_probing)?;
            change = Some(SurfaceChange::Closed);
            WindowResponse::Destroy(DestroyResponse {})
        }
    };
    Ok(Answer {
        response: Response::Window(response),
        fd,
        event,
        change,
    })
}
