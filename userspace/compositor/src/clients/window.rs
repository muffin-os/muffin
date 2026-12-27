use std::io;

use compositor_protocol::Response;
use compositor_protocol::window::{
    DamageRequest, DamageResponse, DisplayInfoRequest, DisplayInfoResponse, FinishRequest,
    FinishResponse, NewWindowRequest, NewWindowResponse, WindowRequest, WindowResponse,
};
use gfx::api::{GfxAllocator, Rect};
use gfx::backend::virtio::VirtioTexture;
use kernel_abi::gfx::{TextureDesc, TextureFormat};

use super::Answer;
use crate::{Frame, gfx_error};

pub struct Window {
    pub texture: VirtioTexture,
    /// The screen position of the top-left window pixel.
    pub x: u32,
    pub y: u32,
    damage: Option<Rect>,
    has_blitted: bool,
}

impl Window {
    fn new(texture: VirtioTexture, x: u32, y: u32) -> Self {
        Self {
            texture,
            x,
            y,
            damage: None,
            has_blitted: false,
        }
    }

    fn damage(&mut self, request: &DamageRequest) {
        let width = self.texture.width();
        let height = self.texture.height();
        let x = request.x.min(width);
        let y = request.y.min(height);
        let width = request.x.saturating_add(request.width).min(width) - x;
        let height = request.y.saturating_add(request.height).min(height) - y;
        if width == 0 || height == 0 {
            return;
        }
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        self.damage = Some(self.damage.map_or(rect, |damage| damage.union(rect)));
    }
}

fn no_window() -> io::Error {
    io::Error::other("request before NewWindow")
}

/// This function answers `request` of one client. `window` is the window of
/// that client, or `None` when the client has no window.
pub fn answer(
    window: &mut Option<Window>,
    request: WindowRequest,
    frame: &mut Frame,
) -> io::Result<Answer> {
    let mut fd = None;
    let response = match request {
        WindowRequest::DisplayInfo(DisplayInfoRequest {}) => {
            WindowResponse::DisplayInfo(DisplayInfoResponse {
                width: frame.width,
                height: frame.height,
            })
        }
        WindowRequest::NewWindow(NewWindowRequest {
            x,
            y,
            width,
            height,
        }) => {
            let texture = frame
                .backend
                .alloc_texture(&TextureDesc {
                    width,
                    height,
                    format: TextureFormat::Rgba8Unorm,
                })
                .map_err(gfx_error)?;
            println!("compositor: new window {width}x{height}");
            let created = window.insert(Window::new(texture, x, y));
            fd = Some(created.texture.fd());
            WindowResponse::NewWindow(NewWindowResponse {})
        }
        WindowRequest::Damage(request) => {
            window.as_mut().ok_or_else(no_window)?.damage(&request);
            WindowResponse::Damage(DamageResponse {})
        }
        WindowRequest::Finish(FinishRequest { fence }) => {
            let window = window.as_mut().ok_or_else(no_window)?;
            if fence != 0 {
                frame
                    .device
                    .wait_fence(fence)
                    .map_err(|_| io::Error::other("fence"))?;
            }
            if let Some(rect) = window.damage.take()
                && let Some(shown) = frame.blit_region(window, rect)?
                && frame.is_probing
                && !window.has_blitted
            {
                window.has_blitted = true;
                let first = frame.probe((shown.x, shown.y))?;
                println!(
                    "compositor: blit {}x{} first=0x{first:08x}",
                    shown.width, shown.height
                );
            }
            WindowResponse::Finish(FinishResponse {})
        }
    };
    Ok(Answer {
        response: Response::Window(response),
        fd,
    })
}
