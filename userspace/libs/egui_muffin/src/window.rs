//! This module holds a compositor window that the GPU draws.

use std::os::unix::io::AsRawFd;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};
use std::{env, fmt, io};

use compositor_protocol::seat::{
    CursorShape, GetClipboardRequest, GetClipboardResponse, MAX_CLIPBOARD_BYTES, SeatRequest,
    SeatResponse, SetClipboardRequest, SetClipboardResponse, SetCursorRequest, SetCursorResponse,
};
use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, DisplayInfoRequest, DisplayInfoResponse,
    FinishRequest, FinishResponse, NewBufferRequest, NewBufferResponse, OpenWindowRequest,
    OpenWindowResponse, PingEvent, PongRequest, PongResponse, SetCommandsRequest,
    SetCommandsResponse, SetTitleRequest, SetTitleResponse, WindowCommand, WindowEvent,
    WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event, Request, connect};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioTexture};
use kernel_abi::{PollEvents, PollFd};
use muffin_sys::EINTR;

use crate::gfx_error;
use crate::input::WindowRect;

/// An app of [`WindowOptions::new`] has this icon.
const DEFAULT_ICON: &str = "window";

/// The program has or had a window.
static HAD_WINDOW: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowOptions {
    /// The title is the name of the document or the place that the window shows.
    pub title: String,
    /// All windows of one app have the same id.
    pub app_id: String,
    /// This is the name of an icon, for example `terminal`.
    pub icon: String,
    /// The compositor decides the real size. The two sides are in display pixels.
    pub preferred_width: u32,
    pub preferred_height: u32,
}

impl Default for WindowOptions {
    /// The title and the application id are the file name of the program.
    fn default() -> Self {
        let program = env::args()
            .next()
            .as_deref()
            .and_then(|path| Path::new(path).file_name()?.to_str())
            .unwrap_or("app")
            .to_owned();
        Self {
            title: program.clone(),
            app_id: program,
            icon: DEFAULT_ICON.to_owned(),
            preferred_width,
            preferred_height,
        }
    }
}

pub fn screen_size_px() -> io::Result<(u32, u32)> {
    let request = WindowRequest::DisplayInfo(DisplayInfoRequest {});
    match compositor_protocol::window::call(&connect()?, request)? {
        WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => Ok((width, height)),
        other => Err(unexpected(other)),
    }
}

/// `Window` holds one window of the compositor and the render device that draws it.
pub struct Window {
    connection: Connection,
    device: Rc<VirtioDevice>,
    /// This is the last buffer of the window. It has the size of the window.
    texture: VirtioTexture,
    /// This is the screen position of the top-left corner.
    origin: (u32, u32),
    title: String,
    has_unsaved_changes: bool,
    commands: Vec<WindowCommand>,
    cursor_shape: CursorShape,
}

impl Window {
    /// `Window::open` asks the compositor for a window and waits for its size.
    pub fn open(options: WindowOptions) -> io::Result<Self> {
        let WindowOptions {
            title,
            app_id,
            icon,
            preferred_width,
            preferred_height,
        } = options;
        let mut connection = Connection::open()?;
        let request = WindowRequest::OpenWindow(OpenWindowRequest {
            title: title.clone(),
            app_id,
            icon,
            preferred_width,
            preferred_height,
        });
        match call(&mut connection, request)? {
            WindowResponse::OpenWindow(OpenWindowResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let ConfigureEvent { x, y, .. } = connection.next_configure()?;
        let device = VirtioDevice::open_render().map_err(gfx_error)?;
        let texture = new_buffer(&mut connection, &device)?;
        Ok(Self {
            connection,
            device,
            texture,
            origin: (x, y),
            title,
            has_unsaved_changes: false,
            commands: Vec::new(),
            cursor_shape: CursorShape::default(),
        })
    }

    pub fn rect(&self) -> WindowRect {
        let (x, y) = self.origin;
        WindowRect {
            x,
            y,
            width: self.texture.width(),
            height: self.texture.height(),
        }
    }

    /// `Window::set_title` sends only a change, so an app can call it for each
    /// frame.
    pub fn set_title(&mut self, title: &str, has_unsaved_changes: bool) -> io::Result<()> {
        if self.title == title && self.has_unsaved_changes == has_unsaved_changes {
            return Ok(());
        }
        let request = WindowRequest::SetTitle(SetTitleRequest {
            title: title.to_owned(),
            has_unsaved_changes,
        });
        match call(&mut self.connection, request)? {
            WindowResponse::SetTitle(SetTitleResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        title.clone_into(&mut self.title);
        self.has_unsaved_changes = has_unsaved_changes;
        Ok(())
    }

    pub fn set_commands(&mut self, commands: Vec<WindowCommand>) -> io::Result<()> {
        if self.commands == commands {
            return Ok(());
        }
        let request = WindowRequest::SetCommands(SetCommandsRequest {
            commands: commands.clone(),
        });
        match call(&mut self.connection, request)? {
            WindowResponse::SetCommands(SetCommandsResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        self.commands = commands;
        Ok(())
    }

    /// `Window::set_cursor` selects the shape of the cursor above the window. It
    /// sends only a change.
    pub fn set_cursor(&mut self, shape: CursorShape) -> io::Result<()> {
        if self.cursor_shape == shape {
            return Ok(());
        }
        let request = SeatRequest::SetCursor(SetCursorRequest { shape });
        match call_seat(&mut self.connection, request)? {
            SeatResponse::SetCursor(SetCursorResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        self.cursor_shape = shape;
        Ok(())
    }

    /// `Window::set_clipboard` puts `text` into the clipboard of the system. A
    /// text that is too long does not change the clipboard.
    pub fn set_clipboard(&mut self, text: String) -> io::Result<()> {
        if text.len() > MAX_CLIPBOARD_BYTES {
            println!(
                "egui_muffin: the clipboard cannot hold a text of {} bytes",
                text.len()
            );
            return Ok(());
        }
        let request = SeatRequest::SetClipboard(SetClipboardRequest { text });
        match call_seat(&mut self.connection, request)? {
            SeatResponse::SetClipboard(SetClipboardResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    /// `Window::clipboard` returns the text in the clipboard of the system.
    pub fn clipboard(&mut self) -> io::Result<String> {
        let request = SeatRequest::GetClipboard(GetClipboardRequest {});
        match call_seat(&mut self.connection, request)? {
            SeatResponse::GetClipboard(GetClipboardResponse { text }) => Ok(text),
            other => Err(unexpected(other)),
        }
    }

    /// `Window::configure` obeys an event of [`Window::wait_events`]. It returns
    /// `true` when the window has a new texture. The next frame must draw the
    /// full texture.
    pub fn configure(&mut self, event: ConfigureEvent) -> io::Result<bool> {
        let ConfigureEvent {
            x,
            y,
            width,
            height,
        } = event;
        self.origin = (x, y);
        if (self.texture.width(), self.texture.height()) == (width, height) {
            return Ok(false);
        }
        self.texture = new_buffer(&mut self.connection, &self.device)?;
        Ok(true)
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
            width: self.texture.width(),
            height: self.texture.height(),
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
    /// event arrived during a request.
    ///
    /// The function answers each `Ping` itself and does not return for it.
    pub fn wait_events(
        &mut self,
        mut deadline: Option<Instant>,
        out: &mut Vec<Event>,
    ) -> io::Result<()> {
        loop {
            let event = match self.connection.take_early_event() {
                Some(event) => event,
                None if self.has_event_before(deadline)? => self.connection.next_event()?,
                None => return Ok(()),
            };
            if let Event::Window(WindowEvent::Ping(PingEvent { serial })) = event {
                self.pong(serial)?;
            } else {
                out.push(event);
                deadline = Some(Instant::now());
            }
        }
    }

    fn pong(&mut self, serial: u32) -> io::Result<()> {
        let request = WindowRequest::Pong(PongRequest { serial });
        match call(&mut self.connection, request)? {
            WindowResponse::Pong(PongResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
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

fn call_seat(connection: &mut Connection, request: SeatRequest) -> io::Result<SeatResponse> {
    connection.call(&Request::Seat(request))?.try_into()
}

fn unexpected(response: impl fmt::Debug) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

/// `new_buffer` gets a texture with the size of the window from the compositor.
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
