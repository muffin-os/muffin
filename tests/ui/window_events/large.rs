//! This client asks for a window that is larger than the screen. It fills the
//! window with one color. After a key press it gets a second buffer and fills it
//! with a different color. After the next key press it shows the second buffer.

use std::io;

use compositor_protocol::seat::{KeyEvent, SeatEvent};
use compositor_protocol::window::{
    DamageRequest, DamageResponse, FinishRequest, FinishResponse, NewBufferRequest,
    NewBufferResponse, OpenWindowRequest, OpenWindowResponse, PingEvent, PongRequest, PongResponse,
    WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event, Request};
use gfx::api::{CommandRecorder, GfxFence, GfxQueue};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioQueue, VirtioTexture};
use gfx::error::GfxError;
use libinput::KeyState;
use muffin_theme::{Base, Focus, Rgb, Role, Theme};

/// Each side is longer than each side of the screen of the test.
const PREFERRED_SIDE: u32 = 5000;

fn gfx_error(e: GfxError) -> io::Error {
    io::Error::other(format!("gfx {e:?}"))
}

fn unexpected(response: WindowResponse) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

struct Client {
    connection: Connection,
    device: Rc<VirtioDevice>,
}

/// This is a buffer of the window with one color.
struct Buffer {
    texture: VirtioTexture,
    fence: u64,
}

impl Client {
    fn call(&mut self, request: WindowRequest) -> io::Result<WindowResponse> {
        self.connection.call(&Request::Window(request))?.try_into()
    }

    fn new_buffer(&mut self, role: Role) -> io::Result<Buffer> {
        let (width, height) = match self.call(WindowRequest::NewBuffer(NewBufferRequest {}))? {
            WindowResponse::NewBuffer(NewBufferResponse { width, height }) => (width, height),
            other => return Err(unexpected(other)),
        };
        let fd = muffin_sys::recv_fd(self.connection.stream().as_raw_fd())
            .map_err(|e| io::Error::other(format!("recv_fd {e:?}")))?;
        let texture = VirtioBackend::new(self.device.clone())
            .import_texture_fd(fd, width, height)
            .map_err(gfx_error)?;
        let Rgb { red, green, blue } = Theme::built_in(Base::Light).color(role, Focus::Focused);
        let fence = VirtioQueue::new(self.device.clone(), &texture)
            .and_then(|mut queue| {
                queue.submit(|rec| {
                    rec.clear(u32::from_be_bytes([u8::MAX, red, green, blue]));
                    Ok(())
                })
            })
            .map_err(gfx_error)?;
        Ok(Buffer {
            texture,
            fence: fence.id(),
        })
    }

    fn show(&mut self, buffer: &Buffer) -> io::Result<()> {
        let damage = DamageRequest {
            x: 0,
            y: 0,
            width: buffer.texture.width(),
            height: buffer.texture.height(),
        };
        match self.call(WindowRequest::Damage(damage))? {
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

    fn wait_for_key_press(&mut self) -> io::Result<()> {
        loop {
            match self.connection.next_event()? {
                Event::Seat(SeatEvent::Key(KeyEvent {
                    state: KeyState::Pressed,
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
}

fn run() -> io::Result<()> {
    let mut client = Client {
        connection: Connection::open()?,
        device: VirtioDevice::open_render().map_err(gfx_error)?,
    };
    let request = WindowRequest::OpenWindow(OpenWindowRequest {
        title: "large".to_owned(),
        app_id: "large".to_owned(),
        icon: "window".to_owned(),
        preferred_width: PREFERRED_SIDE,
        preferred_height: PREFERRED_SIDE,
    });
    match client.call(request)? {
        WindowResponse::OpenWindow(OpenWindowResponse {}) => {}
        other => return Err(unexpected(other)),
    }
    let place = client.connection.next_configure()?.content;
    let first = client.new_buffer(Role::Accent)?;
    if (first.texture.width(), first.texture.height()) != (place.width, place.height) {
        return Err(io::Error::other("the buffer has a different size"));
    }
    client.show(&first)?;
    println!(
        "large: widget large x={} y={} w={} h={}",
        place.x, place.y, place.width, place.height
    );

    window.wait_for_key_press()?;
    let second = window.paint_buffer(scene_colors::color(Role::InfoFill))?;
    println!("large: second buffer drawn");
    window.wait_for_key_press()?;
    window.show(&second)?;
    println!("large: second buffer shown");
    loop {
        window.wait_for_key_press()?;
    }
}

fn main() {
    exit_on_error("large", run());
}
