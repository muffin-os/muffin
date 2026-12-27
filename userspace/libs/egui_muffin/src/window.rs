//! This module holds a compositor window that the GPU draws.

use std::ffi::c_int;
use std::io;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::UnixStream;
use std::rc::Rc;

use compositor_protocol::connect;
use compositor_protocol::window::{
    DamageRequest, DamageResponse, DisplayInfoRequest, DisplayInfoResponse, FinishRequest,
    FinishResponse, NewWindowRequest, NewWindowResponse, WindowRequest, WindowResponse, call,
};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioTexture};

use crate::gfx_error;
use crate::input::WindowRect;

/// `Window` holds one window of the compositor and the render device that draws it.
pub struct Window {
    stream: UnixStream,
    device: Rc<VirtioDevice>,
    texture: VirtioTexture,
    rect: WindowRect,
    screen_width: u32,
    screen_height: u32,
}

impl Window {
    /// `Window::open` asks the compositor for a window in the center of the
    /// screen. `size` gets the screen width and height and returns the window
    /// width and height. A window larger than the screen gets the screen size.
    pub fn open(size: impl FnOnce(u32, u32) -> (u32, u32)) -> io::Result<Self> {
        let stream = connect()?;
        let (screen_width, screen_height) =
            match call(&stream, WindowRequest::DisplayInfo(DisplayInfoRequest {}))? {
                WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => {
                    (width, height)
                }
                other => return Err(unexpected(other)),
            };
        let rect = WindowRect::centered(
            (screen_width, screen_height),
            size(screen_width, screen_height),
        );
        let fd = create_window(
            &stream,
            NewWindowRequest {
                x: rect.x,
                y: rect.y,
                width: rect.width,
                height: rect.height,
            },
        )?;
        let device = VirtioDevice::open_render().map_err(gfx_error)?;
        let texture = VirtioBackend::new(device.clone())
            .import_texture_fd(fd, rect.width, rect.height)
            .map_err(gfx_error)?;
        Ok(Self {
            stream,
            device,
            texture,
            rect,
            screen_width,
            screen_height,
        })
    }

    pub fn rect(&self) -> WindowRect {
        self.rect
    }

    pub fn screen_size(&self) -> (u32, u32) {
        (self.screen_width, self.screen_height)
    }

    pub fn device(&self) -> &Rc<VirtioDevice> {
        &self.device
    }

    pub fn texture(&self) -> &VirtioTexture {
        &self.texture
    }

    /// `Window::present` shows the full window after the GPU work of `fence`.
    /// It returns when the compositor puts the frame on the screen.
    pub fn present(&self, fence: u64) -> io::Result<()> {
        let damage = DamageRequest {
            x: 0,
            y: 0,
            width: self.rect.width,
            height: self.rect.height,
        };
        match call(&self.stream, WindowRequest::Damage(damage))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        match call(&self.stream, WindowRequest::Finish(FinishRequest { fence }))? {
            WindowResponse::Finish(FinishResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }
}

fn unexpected(response: WindowResponse) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

fn create_window(stream: &UnixStream, request: NewWindowRequest) -> io::Result<c_int> {
    match call(stream, WindowRequest::NewWindow(request))? {
        WindowResponse::NewWindow(NewWindowResponse {}) => {}
        other => return Err(unexpected(other)),
    }
    muffin_sys::recv_fd(stream.as_raw_fd()).map_err(|e| io::Error::other(format!("recv_fd {e:?}")))
}
