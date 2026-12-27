//! This module holds a compositor window that the GPU draws.

use std::ffi::c_int;
use std::io;
use std::os::unix::io::AsRawFd;
use std::rc::Rc;
use std::time::{Duration, Instant};

use compositor_protocol::window::{
    DamageRequest, DamageResponse, DisplayInfoRequest, DisplayInfoResponse, FinishRequest,
    FinishResponse, NewWindowRequest, NewWindowResponse, WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event, Request};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioTexture};
use kernel_abi::{PollEvents, PollFd};
use muffin_sys::EINTR;

use crate::gfx_error;
use crate::input::WindowRect;

/// `Window` holds one window of the compositor and the render device that draws it.
pub struct Window {
    connection: Connection,
    device: Rc<VirtioDevice>,
    texture: VirtioTexture,
    rect: WindowRect,
}

impl Window {
    /// `Window::open` asks the compositor for a window in the center of the
    /// screen. `size` gets the screen width and height and returns the window
    /// width and height. A window larger than the screen gets the screen size.
    pub fn open(size: impl FnOnce(u32, u32) -> (u32, u32)) -> io::Result<Self> {
        let mut connection = Connection::open()?;
        let display_info = WindowRequest::DisplayInfo(DisplayInfoRequest {});
        let screen @ (width, height) = match call(&mut connection, display_info)? {
            WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => (width, height),
            other => return Err(unexpected(other)),
        };
        let rect = WindowRect::centered(screen, size(width, height));
        let fd = create_window(
            &mut connection,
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
            connection,
            device,
            texture,
            rect,
        })
    }

    pub fn rect(&self) -> WindowRect {
        self.rect
    }

    pub fn device(&self) -> &Rc<VirtioDevice> {
        &self.device
    }

    pub fn texture(&self) -> &VirtioTexture {
        &self.texture
    }

    /// `Window::present` shows the full window after the GPU work of `fence`.
    /// It returns when the compositor puts the frame on the screen.
    pub fn present(&mut self, fence: u64) -> io::Result<()> {
        let damage = DamageRequest {
            x: 0,
            y: 0,
            width: self.rect.width,
            height: self.rect.height,
        };
        match call(&mut self.connection, WindowRequest::Damage(damage))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        match call(
            &mut self.connection,
            WindowRequest::Finish(FinishRequest { fence }),
        )? {
            WindowResponse::Finish(FinishResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    /// `Window::wait_events` waits for an event of the compositor until
    /// `deadline`, or without a limit for `None`. It adds the event and all
    /// other events that already arrived to `out`. It does not wait when an
    /// event arrived during [`Window::present`].
    pub fn wait_events(
        &mut self,
        mut deadline: Option<Instant>,
        out: &mut Vec<Event>,
    ) -> io::Result<()> {
        while let Some(event) = self.connection.take_early_event() {
            out.push(event);
            deadline = Some(Instant::now());
        }
        while self.has_event_before(deadline)? {
            out.push(self.connection.next_event()?);
            deadline = Some(Instant::now());
        }
        Ok(())
    }

    /// This function also returns `true` when the compositor closed the
    /// connection. The next read then gives the error.
    fn has_event_before(&self, deadline: Option<Instant>) -> io::Result<bool> {
        let mut fds = [PollFd::new(
            self.connection.stream().as_raw_fd(),
            PollEvents::IN,
        )];
        loop {
            let timeout =
                deadline.map(|at| round_up_to_millis(at.saturating_duration_since(Instant::now())));
            match muffin_sys::poll(&mut fds, timeout) {
                Ok(ready) => return Ok(ready != 0),
                Err(EINTR) => {}
                Err(e) => return Err(io::Error::other(format!("poll {e:?}"))),
            }
        }
    }
}

/// Rounds `timeout` up to a whole number of milliseconds.
fn round_up_to_millis(timeout: Duration) -> Duration {
    // `poll` drops the part of a millisecond. If we give it the timeout as it
    // is, an app runs some frames immediately before its repaint time.
    match timeout.subsec_nanos() % 1_000_000 {
        0 => timeout,
        part => timeout.saturating_add(Duration::from_nanos(u64::from(1_000_000 - part))),
    }
}

fn call(connection: &mut Connection, request: WindowRequest) -> io::Result<WindowResponse> {
    connection.call(&Request::Window(request))?.try_into()
}

fn unexpected(response: WindowResponse) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

fn create_window(connection: &mut Connection, request: NewWindowRequest) -> io::Result<c_int> {
    match call(connection, WindowRequest::NewWindow(request))? {
        WindowResponse::NewWindow(NewWindowResponse {}) => {}
        other => return Err(unexpected(other)),
    }
    muffin_sys::recv_fd(connection.stream().as_raw_fd())
        .map_err(|e| io::Error::other(format!("recv_fd {e:?}")))
}
