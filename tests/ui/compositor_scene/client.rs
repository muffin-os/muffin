use std::io;
use std::os::unix::io::AsRawFd;
use std::rc::Rc;

use compositor_protocol::seat::{KeyChange, KeyEvent, SeatEvent};
use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, DestroyRequest, DestroyResponse,
    DisplayInfoRequest, DisplayInfoResponse, FinishRequest, FinishResponse, NewBufferRequest,
    NewBufferResponse, OpenWindowRequest, OpenWindowResponse, WindowRequest, WindowResponse,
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

fn call(connection: &mut Connection, request: WindowRequest) -> io::Result<WindowResponse> {
    connection.call(&Request::Window(request))?.try_into()
}

/// This is a window on the screen. The compositor removes it after
/// [`ColorWindow::destroy`] or when the client ends.
pub struct ColorWindow {
    connection: Connection,
    device: Rc<VirtioDevice>,
    place: ScreenRect,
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

        let damage = DamageRequest {
            x: 0,
            y: 0,
            width,
            height,
        };
        match call(&mut connection, WindowRequest::Damage(damage))? {
            WindowResponse::Damage(DamageResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let finish = FinishRequest { fence: fence.id() };
        match call(&mut connection, WindowRequest::Finish(finish))? {
            WindowResponse::Finish(FinishResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        let ConfigureEvent {
            x,
            y,
            width,
            height,
        } = place;
        println!("scene-{name}: widget {name} x={x} y={y} w={width} h={height}");
        Ok(Self { connection })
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
