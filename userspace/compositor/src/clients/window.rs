use std::io;
use std::time::{Duration, Instant};

use compositor_heartbeat::{Beat, Heartbeat};
use compositor_protocol::window::{
    DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest, DisplayInfoResponse,
    FinishRequest, FinishResponse, NewBufferRequest, NewBufferResponse, NewWindowRequest,
    NewWindowResponse, OpenWindowRequest, OpenWindowResponse, PingEvent, PongRequest, PongResponse,
    SetCommandsRequest, SetCommandsResponse, SetTitleRequest, SetTitleResponse, WindowCommand,
    WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::Layer;
use gfx::api::Rect;

use super::surface::ClientSurface;
use super::{Answer, WindowChange};
use crate::gfx_error;

pub struct Window {
    data: WindowData,
    surface: ClientSurface,
    heartbeat: Heartbeat,
}

impl Window {
    /// The new window is above all older windows. It has no buffer.
    fn open(data: WindowData, rect: Rect, screen: &mut Screen) -> Self {
        println!("compositor: new window {}x{}", rect.width, rect.height);
        Self {
            data,
            surface: ClientSurface::new(rect, Layer::Window, screen),
            heartbeat: Heartbeat::new(Instant::now()),
        }
    }

    pub fn surface(&self) -> &ClientSurface {
        &self.surface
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

    /// This function removes the window from the screen.
    pub fn close(self, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let shown = self.surface.rect_on_screen(screen);
        self.surface.close(screen)?;
        if is_probing && let Some(shown) = shown {
            print_first_pixel("closed", shown, screen)?;
        }
        Ok(())
    }
}

/// This function prints the size of `rect` and the pixel that the display shows
/// at its top-left corner.
fn print_first_pixel(event: &str, rect: Rect, screen: &Screen) -> io::Result<()> {
    if let Some(first) = screen.probe((rect.x, rect.y)).map_err(gfx_error)? {
        println!(
            "compositor: {event} {}x{} first=0x{first:08x}",
            rect.width, rect.height
        );
    }
    Ok(())
}

fn no_window() -> io::Error {
    io::Error::other("the client has no window")
}

/// This function puts a new window into `window`. It closes the old one.
fn replace_window<'a>(
    window: &'a mut Option<Window>,
    data: WindowData,
    rect: Rect,
    screen: &mut Screen,
    is_probing: bool,
) -> io::Result<(&'a mut Window, WindowChange)> {
    let change = match window.take() {
        Some(replaced) => {
            replaced.close(screen, is_probing)?;
            WindowChange::Replaced
        }
        None => WindowChange::Opened,
    };
    Ok((window.insert(Window::open(data, rect, screen)), change))
}

/// This function answers `request` of one client. `window` is the window of
/// that client, or `None` when the client has no window.
pub fn answer(
    window: &mut Option<Window>,
    request: WindowRequest,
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
            let rect = screen
                .scene()
                .surfaces()
                .center((preferred_width, preferred_height));
            let (opened, opening) = replace_window(window, data, rect, screen, is_probing)?;
            opened.data.print();
            event = Some(Event::Window(WindowEvent::Configure(
                opened.surface.configure_event(),
            )));
            change = Some(opening);
            WindowResponse::OpenWindow(OpenWindowResponse {})
        }
        WindowRequest::SetTitle(SetTitleRequest {
            title,
            has_unsaved_changes,
        }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            window.data.set_title(title, has_unsaved_changes);
            WindowResponse::SetTitle(SetTitleResponse {})
        }
        WindowRequest::SetCommands(SetCommandsRequest { commands }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            window.data.set_commands(commands);
            WindowResponse::SetCommands(SetCommandsResponse {})
        }
        WindowRequest::Pong(PongRequest { serial }) => {
            window.as_mut().ok_or_else(no_window)?.receive_pong(serial);
            WindowResponse::Pong(PongResponse {})
        }
        WindowRequest::NewBuffer(NewBufferRequest {}) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            let texture = window.surface.add_buffer(screen)?;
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
            let (opened, opening) =
                replace_window(window, WindowData::default(), rect, screen, is_probing)?;
            fd = Some(opened.surface.add_buffer(screen)?.fd());
            change = Some(opening);
            WindowResponse::NewWindow(NewWindowResponse {})
        }
        WindowRequest::Damage(request) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            window.surface.add_damage(&request, screen)?;
            WindowResponse::Damage(DamageResponse {})
        }
        WindowRequest::Finish(FinishRequest { fence }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            if fence != 0 {
                screen
                    .wait_fence(fence)
                    .map_err(|_| io::Error::other("fence"))?;
            }
            if window.surface.finish(screen)? {
                if is_probing && let Some(shown) = window.surface.rect_on_screen(screen) {
                    print_first_pixel("blit", shown, screen)?;
                }
                change = Some(WindowChange::Shown);
            }
            WindowResponse::Finish(FinishResponse {})
        }
        WindowRequest::Destroy(DestroyRequest {}) => {
            let window = window.take().ok_or_else(no_window)?;
            window.close(screen, is_probing)?;
            change = Some(WindowChange::Closed);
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
