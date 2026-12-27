use std::io;

use compositor_protocol::Response;
use compositor_protocol::window::{
    DamageRequest, DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest,
    DisplayInfoResponse, FinishRequest, FinishResponse, NewWindowRequest, NewWindowResponse,
    WindowRequest, WindowResponse,
};
use compositor_protocol::{Response, shell};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, Opacity, Surface, SurfaceId};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use super::Answer;
use crate::gfx_error;

pub struct Window {
    surface: SurfaceId,
    /// The client changed this part of the window since its last `Finish`.
    damage: Option<Rect>,
}

impl Window {
    fn open(request: NewWindowRequest, screen: &mut Screen) -> io::Result<Self> {
        let NewWindowRequest {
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
        let surface = screen
            .scene_mut()
            .add(rect, Layer::Window, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        println!("compositor: new window {width}x{height}");
        Ok(Self {
            surface,
            damage: None,
        })
    }

    fn surface<'a>(&self, screen: &'a Screen) -> &'a Surface<VirtioTexture> {
        screen.scene().surfaces().get(&self.surface)
    }

    fn rect_on_screen(&self, screen: &Screen) -> Option<Rect> {
        screen.scene().surfaces().rect_on_screen(&self.surface)
    }

    fn add_damage(&mut self, request: &DamageRequest, screen: &Screen) {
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
        if let Some(rect) = self.surface(screen).clip(rect) {
            self.damage = Some(self.damage.map_or(rect, |damage| damage.union(rect)));
        }
    }

    /// This function shows the damage of the window. The first damage makes the
    /// full window visible.
    fn finish(&mut self, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let Some(damage) = self.damage.take() else {
            return Ok(());
        };
        let is_first = !self.surface(screen).is_visible();
        let surfaces = screen.scene_mut().surfaces_mut();
        if is_first {
            surfaces.show(&self.surface);
        } else {
            surfaces.mark_changed(&self.surface, damage);
        }
        screen.refresh().map_err(gfx_error)?;
        if is_probing
            && is_first
            && let Some(shown) = self.rect_on_screen(screen)
        {
            print_first_pixel("blit", shown, screen)?;
        }
        Ok(())
    }

    /// This function removes the window from the screen.
    pub fn close(self, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let shown = self.rect_on_screen(screen);
        screen.scene_mut().surfaces_mut().remove(self.surface);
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

/// This function answers `request` of one client. `window` is the window of
/// that client, or `None` when the client has no window.
pub fn answer(
    window: &mut Option<Window>,
    request: WindowRequest,
    screen: &mut Screen,
    is_probing: bool,
) -> io::Result<Answer> {
    let mut fd = None;
    let response = match request {
        WindowRequest::DisplayInfo(DisplayInfoRequest {}) => {
            WindowResponse::DisplayInfo(DisplayInfoResponse {
                width: screen.width(),
                height: screen.height(),
            })
        }
        WindowRequest::NewWindow(request) => {
            if let Some(replaced) = window.take() {
                replaced.close(screen, is_probing)?;
            }
            let created = window.insert(Window::open(request, screen)?);
            fd = Some(created.surface(screen).texture().fd());
            WindowResponse::NewWindow(NewWindowResponse {})
        }
        WindowRequest::Damage(request) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            window.add_damage(&request, screen);
            WindowResponse::Damage(DamageResponse {})
        }
        WindowRequest::Finish(FinishRequest { fence }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            if fence != 0 {
                screen
                    .wait_fence(fence)
                    .map_err(|_| io::Error::other("fence"))?;
            }
            window.finish(screen, is_probing)?;
            WindowResponse::Finish(FinishResponse {})
        }
        WindowRequest::Destroy(DestroyRequest {}) => {
            let window = window.take().ok_or_else(no_window)?;
            window.close(screen, is_probing)?;
            WindowResponse::Destroy(DestroyResponse {})
        }
    };
    Ok(Answer {
        response: Response::Window(response),
        fd,
    })
}
