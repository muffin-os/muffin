use std::io;
use std::os::unix::io::AsRawFd;
use std::rc::Rc;

use compositor_protocol::seat::{KeyChange, KeyEvent, SeatEvent};
use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, DestroyRequest, DestroyResponse,
    DisplayInfoRequest, DisplayInfoResponse, FinishRequest, FinishResponse, NewBufferRequest,
    NewBufferResponse, OpenWindowRequest, OpenWindowResponse, WindowCause, WindowRequest,
    WindowResponse,
};
use compositor_protocol::{Connection, Event, Request};
use egui_muffin::WindowRect;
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

/// A window whose client speaks the protocol of the compositor without egui. The compositor
/// removes the window when this value drops.
pub struct RawWindow {
    name: &'static str,
    connection: Connection,
    device: Rc<VirtioDevice>,
    place: ScreenRect,
}

pub struct PaintedBuffer {
    texture: VirtioTexture,
    fence: u64,
}

impl ColorWindow {
    /// Shows a window that has the color `color` in each pixel. `size` gets the
    /// width and the height of the screen and returns the size that the window
    /// prefers. The function prints the rectangle of the window as the widget
    /// `name`.
    pub fn show(
        name: &str,
        color: Rgb,
        size: impl FnOnce(u32, u32) -> (u32, u32),
    ) -> io::Result<Self> {
        let mut connection = Connection::open()?;
        let request = WindowRequest::DisplayInfo(DisplayInfoRequest {});
        let (preferred_width, preferred_height) = match call(&mut connection, request)? {
            WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => {
                size(width, height)
            }
            other => return Err(unexpected(other)),
        };
        let request = WindowRequest::OpenWindow(OpenWindowRequest {
            title: name.to_owned(),
            app_id: name.to_owned(),
            icon: "window".to_owned(),
            preferred_width,
            preferred_height,
            cause: WindowCause::ProgramStart,
        });
        match connection.call(&Request::Window(request))?.try_into()? {
            WindowResponse::OpenWindow(OpenWindowResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        Ok(Self {
            name,
            place: connection.next_configure()?.content,
            connection,
            device: VirtioDevice::open_render().map_err(gfx_error)?,
        })
    }

    fn call(&mut self, request: WindowRequest) -> io::Result<WindowResponse> {
        self.connection.call(&Request::Window(request))?.try_into()
    }

    /// The compositor does not show the buffer before [`RawWindow::show`].
    pub fn paint_buffer(&mut self, color: Rgb) -> io::Result<PaintedBuffer> {
        let (width, height) = match self.call(WindowRequest::NewBuffer(NewBufferRequest {}))? {
            WindowResponse::NewBuffer(NewBufferResponse { width, height }) => (width, height),
            other => return Err(unexpected(other)),
        };
        let fd = muffin_sys::recv_fd(self.connection.stream().as_raw_fd())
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
        Ok(PaintedBuffer {
            texture,
            fence: fence.id(),
        })
    }

    pub fn check_size(&self, buffer: &PaintedBuffer) -> io::Result<()> {
        let size = buffer.size();
        let expected = (self.place.width, self.place.height);
        if size == expected {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "the buffer has the size {size:?} and the window has the size {expected:?}"
            )))
        }
    }

    pub fn show(&mut self, buffer: &PaintedBuffer) -> io::Result<()> {
        match self.call(WindowRequest::Damage(full_damage(&buffer.texture)))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let finish = FinishRequest {
            fence: buffer.fence,
        };
        match self.call(WindowRequest::Finish(finish))? {
            WindowResponse::Finish(FinishResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    pub fn show_color(&mut self, color: Rgb) -> io::Result<()> {
        let buffer = self.paint_buffer(color)?;
        self.show(&buffer)
    }

    pub fn print_place(&self) {
        print_widget(self.name, self.name, content_place(self.place));
    }

    pub fn wait_for_new_place(&mut self) -> io::Result<()> {
        self.place = self.connection.next_configure()?.content;
        Ok(())
    }

    /// Also answers each `Ping` that arrives during the wait.
    pub fn wait_for_key_press(&mut self) -> io::Result<()> {
        loop {
            match self.connection.next_event()? {
                Event::Seat(SeatEvent::Key(KeyEvent {
                    change: KeyChange::Pressed { .. },
                    ..
                })) => return Ok(()),
                Event::Window(WindowEvent::Ping(PingEvent { serial })) => {
                    match self.call(WindowRequest::Pong(PongRequest { serial }))? {
                        WindowResponse::Pong(PongResponse {}) => {}
                        other => return Err(unexpected(other)),
                    }
                }
                _ => {}
            }
        }
    }

    pub fn destroy(mut self) -> io::Result<Connection> {
        match self.call(WindowRequest::Destroy(DestroyRequest {}))? {
            WindowResponse::Destroy(DestroyResponse {}) => Ok(self.connection),
            other => Err(unexpected(other)),
        }
    }
}
