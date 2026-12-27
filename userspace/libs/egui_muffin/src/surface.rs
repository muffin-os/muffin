use std::cell::{RefCell, RefMut};
use std::os::unix::io::AsRawFd;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{fmt, io};

use compositor_protocol::layer::{
    ActivateEvent, ActivateRoleRequest, ActivateRoleResponse, LayerRequest, LayerResponse,
    LayerRole,
};
use compositor_protocol::popup::{
    GetSurfaceIdRequest, GetSurfaceIdResponse, PopupRequest, PopupResponse, SurfaceId,
};
use compositor_protocol::seat::{
    CursorShape, GetClipboardRequest, GetClipboardResponse, MAX_CLIPBOARD_BYTES, SeatRequest,
    SeatResponse, SetClipboardRequest, SetClipboardResponse, SetCursorRequest, SetCursorResponse,
};
use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, FinishRequest, FinishResponse, NewBufferRequest,
    NewBufferResponse, PingEvent, PongRequest, PongResponse, ScreenRect, WindowEvent,
    WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event, Request};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioQueue, VirtioTexture};
use kernel_abi::{PollEvents, PollFd};
use muffin_sys::EINTR;

use crate::gfx_error;
use crate::input::WindowRect;

/// `Surface` is the common part of a window, a layer surface, and a popup.
pub struct Surface {
    // A popup asks on the connection of its parent for the id of the parent.
    connection: Rc<RefCell<Connection>>,
    device: Rc<VirtioDevice>,
    texture: VirtioTexture,
    screen_origin: (u32, u32),
    cursor_shape: CursorShape,
}

impl Surface {
    pub(crate) fn new(connection: Connection) -> io::Result<Self> {
        let device = VirtioDevice::open_render().map_err(gfx_error)?;
        Self::with_device(connection, device)
    }

    pub(crate) fn with_device(
        mut connection: Connection,
        device: Rc<VirtioDevice>,
    ) -> io::Result<Self> {
        let ScreenRect { x, y, .. } = connection.next_configure()?.content;
        let texture = new_buffer(&mut connection, &device)?;
        Ok(Self {
            connection: Rc::new(RefCell::new(connection)),
            device,
            texture,
            screen_origin: (x, y),
            cursor_shape: CursorShape::default(),
        })
    }

    pub(crate) fn connection_mut(&self) -> RefMut<'_, Connection> {
        self.connection.borrow_mut()
    }

    pub(crate) fn connection(&self) -> &Rc<RefCell<Connection>> {
        &self.connection
    }

    pub fn rect(&self) -> WindowRect {
        let (x, y) = self.screen_origin;
        WindowRect {
            x,
            y,
            width: self.texture.width(),
            height: self.texture.height(),
        }
    }

    pub fn set_cursor(&mut self, shape: CursorShape) -> io::Result<()> {
        if self.cursor_shape == shape {
            return Ok(());
        }
        let request = SeatRequest::SetCursor(SetCursorRequest { shape });
        match call_seat(&mut self.connection_mut(), request)? {
            SeatResponse::SetCursor(SetCursorResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        self.cursor_shape = shape;
        Ok(())
    }

    /// A text of more than [`MAX_CLIPBOARD_BYTES`] does not change the clipboard.
    pub fn set_clipboard(&mut self, text: String) -> io::Result<()> {
        if text.len() > MAX_CLIPBOARD_BYTES {
            println!(
                "egui_muffin: the clipboard cannot hold a text of {} bytes",
                text.len()
            );
            return Ok(());
        }
        let request = SeatRequest::SetClipboard(SetClipboardRequest { text });
        match call_seat(&mut self.connection_mut(), request)? {
            SeatResponse::SetClipboard(SetClipboardResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    pub fn clipboard(&mut self) -> io::Result<String> {
        let request = SeatRequest::GetClipboard(GetClipboardRequest {});
        match call_seat(&mut self.connection_mut(), request)? {
            SeatResponse::GetClipboard(GetClipboardResponse { text }) => Ok(text),
            other => Err(unexpected(other)),
        }
    }

    /// Returns `true` when the surface has a new texture.
    pub fn configure(&mut self, event: ConfigureEvent) -> io::Result<bool> {
        self.screen_origin = (event.content.x, event.content.y);
        if self.rect() == WindowRect::from(event) {
            return Ok(false);
        }
        let texture = new_buffer(&mut self.connection_mut(), &self.device)?;
        self.texture = texture;
        Ok(true)
    }

    pub fn device(&self) -> &Rc<VirtioDevice> {
        &self.device
    }

    pub fn texture(&self) -> &VirtioTexture {
        &self.texture
    }

    pub(crate) fn new_render_queue(&self) -> io::Result<VirtioQueue> {
        VirtioQueue::new(self.device.clone(), &self.texture).map_err(gfx_error)
    }

    /// Shows the texture after the GPU work of `fence`. Returns when the compositor puts the
    /// frame on the screen. A hidden layer surface keeps the frame until it appears.
    pub fn present(&mut self, fence: u64) -> io::Result<()> {
        let damage = DamageRequest {
            x: 0,
            y: 0,
            width: self.texture.width(),
            height: self.texture.height(),
        };
        match call(&mut self.connection_mut(), WindowRequest::Damage(damage))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        match call(
            &mut self.connection_mut(),
            WindowRequest::Finish(FinishRequest { fence }),
        )? {
            WindowResponse::Finish(FinishResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    pub(crate) fn receive_events_and_answer_pings(
        &mut self,
        out: &mut Vec<Event>,
    ) -> io::Result<()> {
        loop {
            let queued_event = self.connection_mut().take_queued_event();
            let event = match queued_event {
                Some(event) => event,
                None if wait_readable([&*self], deadline)? => self.connection_mut().next_event()?,
                None => return Ok(()),
            };
            if let Event::Window(WindowEvent::Ping(PingEvent { serial })) = event {
                self.pong(serial)?;
            } else {
                out.push(event);
            }
        }
    }

    pub fn activate_role(&mut self, role: LayerRole, activation: ActivateEvent) -> io::Result<()> {
        let request = LayerRequest::ActivateRole(ActivateRoleRequest { role, activation });
        match call_layer(&mut self.connection_mut(), request)? {
            LayerResponse::ActivateRole(ActivateRoleResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    fn pong(&mut self, serial: u32) -> io::Result<()> {
        let request = WindowRequest::Pong(PongRequest { serial });
        match call(&mut self.connection_mut(), request)? {
            WindowResponse::Pong(PongResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }
}

/// `wait_readable` waits until the compositor sent an event to one of `surfaces`. It
/// returns `false` when no event arrives before `deadline`. It does not see the events
/// that arrived during a request.
///
/// This function also returns `true` when the compositor closed a connection. The
/// next read then gives the error.
pub(crate) fn wait_readable<'a>(
    surfaces: impl IntoIterator<Item = &'a Surface>,
    deadline: Option<Instant>,
) -> io::Result<bool> {
    let mut fds: Vec<PollFd> = surfaces
        .into_iter()
        .map(|surface| {
            let fd = surface.connection.borrow().stream().as_raw_fd();
            PollFd::new(fd, PollEvents::IN)
        })
        .collect();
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

fn round_up_to_millis(timeout: Duration) -> Duration {
    // `poll` drops the part of a millisecond. If we give it the timeout as it
    // is, an app runs some frames immediately before its repaint time.
    const NANOS_PER_MILLI: u32 = 1_000_000;
    match timeout.subsec_nanos() % NANOS_PER_MILLI {
        0 => timeout,
        part => timeout.saturating_add(Duration::from_nanos((NANOS_PER_MILLI - part).into())),
    }
}

pub(crate) fn call(
    connection: &mut Connection,
    request: WindowRequest,
) -> io::Result<WindowResponse> {
    connection.call(&Request::Window(request))?.try_into()
}

fn call_seat(connection: &mut Connection, request: SeatRequest) -> io::Result<SeatResponse> {
    connection.call(&Request::Seat(request))?.try_into()
}

pub(crate) fn call_layer(
    connection: &mut Connection,
    request: LayerRequest,
) -> io::Result<LayerResponse> {
    connection.call(&Request::Layer(request))?.try_into()
}

pub(crate) fn call_popup(
    connection: &mut Connection,
    request: PopupRequest,
) -> io::Result<PopupResponse> {
    connection.call(&Request::Popup(request))?.try_into()
}

/// `surface_id` returns the name that a popup gives as its parent.
pub(crate) fn surface_id(connection: &mut Connection) -> io::Result<SurfaceId> {
    let request = PopupRequest::GetSurfaceId(GetSurfaceIdRequest {});
    match call_popup(connection, request)? {
        PopupResponse::GetSurfaceId(GetSurfaceIdResponse { id }) => Ok(id),
        other => Err(unexpected(other)),
    }
}

pub(crate) fn unexpected(response: impl fmt::Debug) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

fn new_buffer(connection: &mut Connection, device: &Rc<VirtioDevice>) -> io::Result<VirtioTexture> {
    let (width, height) = match call(connection, WindowRequest::NewBuffer(NewBufferRequest {}))? {
        WindowResponse::NewBuffer(NewBufferResponse { width, height }) => (width, height),
        other => return Err(unexpected(other)),
    };
    let fd = muffin_sys::recv_fd(connection.stream().as_raw_fd())
        .map_err(|e| io::Error::other(format!("recv_fd {e:?}")))?;
    VirtioBackend::new(device.clone())
        .import_texture_fd(fd, width, height)
        .map_err(gfx_error)
}
