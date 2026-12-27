use std::io;
use std::time::{Duration, Instant};

use compositor_heartbeat::{Beat, Heartbeat};
use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, DestroyRequest, DestroyResponse,
    DisplayInfoRequest, DisplayInfoResponse, FinishRequest, FinishResponse, NewBufferRequest,
    NewBufferResponse, NewWindowRequest, NewWindowResponse, OpenWindowRequest, OpenWindowResponse,
    PingEvent, PongRequest, PongResponse, SetCommandsRequest, SetCommandsResponse, SetTitleRequest,
    SetTitleResponse, WindowCommand, WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use super::{Answer, WindowChange};
use crate::gfx_error;

pub struct Window {
    data: WindowData,
    /// This is the place that the compositor gives to the window.
    rect: Rect,
    rank: Rank,
    /// The user sees this buffer.
    shown: Option<SurfaceId>,
    /// The client draws into this buffer. It is hidden until the next `Finish`
    /// that has damage.
    next: Option<SurfaceId>,
    /// The client changed this part of its last buffer since its last `Finish`.
    damage: Option<Rect>,
    heartbeat: Heartbeat,
}

impl Window {
    /// The new window is above all older windows. It has no buffer.
    fn open(data: WindowData, rect: Rect, screen: &mut Screen) -> Self {
        println!("compositor: new window {}x{}", rect.width, rect.height);
        Self {
            data,
            rect,
            rank: screen.scene_mut().surfaces_mut().next_rank(),
            shown: None,
            next: None,
            damage: None,
            heartbeat: Heartbeat::new(Instant::now()),
        }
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

    /// This function makes a buffer with the size of the window. The client
    /// draws only into the last buffer.
    fn add_buffer<'a>(&mut self, screen: &'a mut Screen) -> io::Result<&'a VirtioTexture> {
        if let Some(unused) = self.next.take() {
            screen.scene_mut().surfaces_mut().remove(unused);
        }
        self.damage = None;
        let buffer = screen
            .scene_mut()
            .add_at(self.rank, self.rect, Layer::Window, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        let buffer = self.next.insert(buffer);
        Ok(screen.scene().surfaces().get(buffer).texture())
    }

    pub fn has_surface(&self, id: &SurfaceId) -> bool {
        self.shown.as_ref() == Some(id)
    }

    /// The window with the highest rank is above all other windows.
    pub fn rank(&self) -> Rank {
        self.rank
    }

    /// This function returns the position of the top-left corner on the screen.
    pub fn origin(&self) -> (u32, u32) {
        (self.rect.x, self.rect.y)
    }

    fn configure_event(&self) -> ConfigureEvent {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        ConfigureEvent {
            x,
            y,
            width,
            height,
        }
    }

    fn rect_on_screen(&self, screen: &Screen) -> Option<Rect> {
        screen
            .scene()
            .surfaces()
            .rect_on_screen(self.shown.as_ref()?)
    }

    fn add_damage(&mut self, request: &DamageRequest, screen: &Screen) -> io::Result<()> {
        let &DamageRequest {
            x,
            y,
            width,
            height,
        } = request;
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        let buffer = self
            .next
            .as_ref()
            .or(self.shown.as_ref())
            .ok_or_else(|| io::Error::other("the client has no buffer"))?;
        if let Some(rect) = screen.scene().surfaces().get(buffer).clip(rect) {
            self.damage = Some(self.damage.map_or(rect, |damage| damage.union(rect)));
        }
        Ok(())
    }

    /// This function shows the damage of the last buffer. The first damage makes
    /// the full buffer visible in place of the old one. The function returns
    /// `true` for this first damage.
    fn finish(&mut self, screen: &mut Screen, is_probing: bool) -> io::Result<bool> {
        let Some(damage) = self.damage.take() else {
            return Ok(false);
        };
        let surfaces = screen.scene_mut().surfaces_mut();
        let is_new_buffer = if let Some(next) = self.next.take() {
            surfaces.show(&next);
            if let Some(old) = self.shown.replace(next) {
                surfaces.remove(old);
            }
            true
        } else {
            if let Some(shown) = &self.shown {
                surfaces.mark_changed(shown, damage);
            }
            false
        };
        screen.refresh().map_err(gfx_error)?;
        if is_probing
            && is_new_buffer
            && let Some(shown) = self.rect_on_screen(screen)
        {
            print_first_pixel("blit", shown, screen)?;
        }
        Ok(is_new_buffer)
    }

    /// This function removes the window from the screen.
    pub fn close(self, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let shown = self.rect_on_screen(screen);
        for buffer in self.shown.into_iter().chain(self.next) {
            screen.scene_mut().surfaces_mut().remove(buffer);
        }
        screen.refresh().map_err(gfx_error)?;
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
                opened.configure_event(),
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
            let texture = window.add_buffer(screen)?;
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
            fd = Some(opened.add_buffer(screen)?.fd());
            change = Some(opening);
            WindowResponse::NewWindow(NewWindowResponse {})
        }
        WindowRequest::Damage(request) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            window.add_damage(&request, screen)?;
            WindowResponse::Damage(DamageResponse {})
        }
        WindowRequest::Finish(FinishRequest { fence }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            if fence != 0 {
                screen
                    .wait_fence(fence)
                    .map_err(|_| io::Error::other("fence"))?;
            }
            if window.finish(screen, is_probing)? {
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
