use std::io;
use std::os::unix::io::AsRawFd;
use std::rc::Rc;

use compositor_protocol::seat::{KeyChange, KeyEvent, SeatEvent};
use compositor_protocol::window::{
    DamageRequest, DamageResponse, DestroyRequest, DestroyResponse, DisplayInfoRequest,
    DisplayInfoResponse, FinishRequest, FinishResponse, NewWindowRequest, NewWindowResponse,
    WindowRequest, WindowResponse, call,
};
use compositor_protocol::{Connection, Request};
use gfx::api::{CommandRecorder, GfxFence, GfxQueue};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioQueue, VirtioTexture};
use gfx::error::GfxError;
use muffin_theme::Rgb;
use muffin_ui::probe::print_widget;

pub fn gfx_error(e: GfxError) -> io::Error {
    io::Error::other(format!("gfx {e:?}"))
}

pub fn full_damage(texture: &VirtioTexture) -> DamageRequest {
    DamageRequest {
        x: 0,
        y: 0,
        width: texture.width(),
        height: texture.height(),
    }
}

pub fn content_place(content: ScreenRect) -> WindowRect {
    let ScreenRect {
        x,
        y,
        width,
        height,
    } = content;
    WindowRect {
        x,
        y,
        width,
        height,
    }
}

fn unexpected(response: WindowResponse) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

/// This is a window on the screen. The compositor removes it after
/// [`ColorWindow::destroy`] or when the client ends.
pub struct ColorWindow {
    stream: UnixStream,
}

impl ColorWindow {
    /// Shows a window that has the color `color` in each pixel. `place` gets
    /// the width and the height of the screen and returns the rectangle of the
    /// window. The function prints this rectangle as the widget `name`.
    pub fn show(name: &str, color: Rgb, place: impl FnOnce(u32, u32) -> Rect) -> io::Result<Self> {
        let stream = connect()?;
        let rect = match call(&stream, WindowRequest::DisplayInfo(DisplayInfoRequest {}))? {
            WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => {
                place(width, height)
            }
            other => return Err(unexpected(other)),
        };
        let request = NewWindowRequest {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        };
        match call(&stream, WindowRequest::NewWindow(request))? {
            WindowResponse::NewWindow(NewWindowResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let fd = muffin_sys::recv_fd(stream.as_raw_fd())
            .map_err(|e| io::Error::other(format!("recv_fd {e:?}")))?;
        let texture = VirtioBackend::new(self.device.clone())
            .import_texture_fd(fd, width, height)
            .map_err(gfx_error)?;
        let fence = VirtioQueue::new(self.device.clone(), &texture)
            .and_then(|mut queue| {
                queue.submit(|rec| {
                    rec.clear(scene_colors::argb(color));
                    Ok(())
                })
            })
            .map_err(gfx_error)?;

        let damage = DamageRequest {
            x: 0,
            y: 0,
            width: rect.width,
            height: rect.height,
        };
        match call(&stream, WindowRequest::Damage(damage))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let finish = FinishRequest { fence: fence.id() };
        match call(&stream, WindowRequest::Finish(finish))? {
            WindowResponse::Finish(FinishResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        println!(
            "scene-{name}: widget {name} x={} y={} w={} h={}",
            rect.x, rect.y, rect.width, rect.height
        );
        Ok(Self { stream })
    }

    /// Removes the window. The connection to the compositor stays open.
    pub fn destroy(&self) -> io::Result<()> {
        match call(&self.stream, WindowRequest::Destroy(DestroyRequest {}))? {
            WindowResponse::Destroy(DestroyResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }
}
