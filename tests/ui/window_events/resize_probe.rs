//! This program takes the place of the compositor and has one egui client in a
//! thread. It sends `Configure` with different sizes and positions, and it reads
//! each frame of the client back. The real compositor sends a later `Configure`
//! to a window only when the work area changes. This program can send each size
//! and each position without a layer surface.
//!
//! The program prints `resize-probe: ok` or `resize-probe: FAIL <detail>`.

use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::{io, thread};

use compositor_protocol::window::{
    ConfigureEvent, DamageRequest, DamageResponse, FinishRequest, FinishResponse,
    NewBufferResponse, OpenWindowResponse, PingEvent, PongRequest, PongResponse, ScreenRect,
    WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{
    Event, Request, Response, SOCKET_PATH, ServerMessage, read_message, write_message,
};
use egui_muffin::{App, WindowRect};
use gfx::api::{GfxAllocator, Rect};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioTexture};
use kernel_abi::gfx::{TextureDesc, TextureFormat};
use muffin_theme::{Focus, Role};
use raw_client::{content_place, full_damage, gfx_error};
use test_guest::{exit_on_error, fill_surface, light_color};

const BACKGROUND: Role = Role::Accent;

const FIRST: ScreenRect = ScreenRect {
    x: 5,
    y: 6,
    width: 64,
    height: 48,
};
const LARGER: ScreenRect = ScreenRect {
    x: 5,
    y: 6,
    width: 96,
    height: 80,
};
const NARROWER: ScreenRect = ScreenRect {
    x: 7,
    y: 6,
    width: 32,
    height: 80,
};
const MOVED: ScreenRect = ScreenRect {
    x: 70,
    y: 60,
    ..NARROWER
};

fn no_buffer() -> io::Error {
    io::Error::other("the client has no buffer")
}

fn show_app(places: &Sender<WindowRect>) -> io::Result<()> {
    let mut app = App::open()?;
    loop {
        app.next_frame(|ui| fill_surface(ui, light_color(BACKGROUND, Focus::Focused)))?;
        if places.send(app.window_rect()).is_err() {
            return Ok(());
        }
    }
}

struct ClientBuffer {
    texture: VirtioTexture,
    unfinished_damage: Option<DamageRequest>,
}

impl ClientBuffer {
    fn take_and_check_full_damage(&mut self) -> io::Result<()> {
        let expected = full_damage(&self.texture);
        let damage = self.unfinished_damage.take();
        if damage.as_ref() == Some(&expected) {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "the damage is {damage:?}, expected {expected:?}"
            )))
        }
    }

    fn check_pixels(&self, device: &VirtioDevice) -> io::Result<()> {
        let (width, height) = (self.texture.width(), self.texture.height());
        let full = Rect {
            x: 0,
            y: 0,
            width,
            height,
        };
        device.read_back(&self.texture, full).map_err(gfx_error)?;
        let expected = scene_colors::argb(scene_colors::color(BACKGROUND));
        match self
            .texture
            .pixels()
            .iter()
            .find(|&&pixel| pixel != expected)
        {
            Some(pixel) => Err(io::Error::other(format!(
                "{width}x{height}: a pixel is 0x{pixel:08x}, expected 0x{expected:08x}"
            ))),
            None => Ok(()),
        }
    }
}

// The real compositor selects the place of a window itself. The test needs a sequence of fixed
// places, so this one is at the socket.
struct FakeCompositor {
    stream: UnixStream,
    device: Rc<VirtioDevice>,
    last_place: ScreenRect,
    buffer: Option<ClientBuffer>,
    new_buffer_count: u32,
    places_after_frames: Receiver<WindowRect>,
}

#[derive(PartialEq, Eq)]
enum ServedRequest {
    Finish,
    Pong,
    Other,
}

impl FakeCompositor {
    fn send(&self, message: &ServerMessage) -> io::Result<()> {
        write_message(&mut &self.stream, message)
    }

    fn respond(&self, response: WindowResponse) -> io::Result<()> {
        self.send(&ServerMessage::Response(Response::Window(response)))
    }

    fn send_event(&self, event: WindowEvent) -> io::Result<()> {
        self.send(&ServerMessage::Event(Event::Window(event)))
    }

    fn configure(&mut self, place: ScreenRect) -> io::Result<()> {
        self.last_place = place;
        self.send_event(WindowEvent::Configure(ConfigureEvent { content: place }))
    }

    fn serve_request(&mut self) -> io::Result<ServedRequest> {
        let request = read_message::<Request>(&mut &self.stream)?
            .ok_or_else(|| io::Error::other("the client ended"))?;
        match request {
            Request::Window(WindowRequest::OpenWindow(_)) => {
                self.respond(WindowResponse::OpenWindow(OpenWindowResponse {}))?;
                self.configure(self.last_place)?;
            }
            Request::Window(WindowRequest::NewBuffer(_)) => self.give_buffer()?,
            Request::Window(WindowRequest::Damage(damage)) => {
                let buffer = self.buffer.as_mut().ok_or_else(no_buffer)?;
                buffer.unfinished_damage = Some(damage);
                self.respond(WindowResponse::Damage(DamageResponse {}))?;
            }
            Request::Window(WindowRequest::Finish(FinishRequest { fence })) => {
                self.check_finished_frame(fence)?;
                self.respond(WindowResponse::Finish(FinishResponse {}))?;
                return Ok(ServedRequest::Finish);
            }
            Request::Window(WindowRequest::Pong(PongRequest { .. })) => {
                self.respond(WindowResponse::Pong(PongResponse {}))?;
                return Ok(ServedRequest::Pong);
            }
            other => return Err(io::Error::other(format!("unexpected request {other:?}"))),
        }
        Ok(ServedRequest::Other)
    }

    fn give_buffer(&mut self) -> io::Result<()> {
        let ScreenRect { width, height, .. } = self.last_place;
        let texture = VirtioBackend::new(self.device.clone())
            .alloc_texture(&TextureDesc {
                width,
                height,
                format: TextureFormat::Rgba8Unorm,
            })
            .map_err(gfx_error)?;
        self.respond(WindowResponse::NewBuffer(NewBufferResponse {
            width,
            height,
        }))?;
        muffin_sys::send_fd(self.stream.as_raw_fd(), texture.fd())
            .map_err(|e| io::Error::other(format!("send_fd {e:?}")))?;
        self.buffer = Some(ClientBuffer {
            texture,
            unfinished_damage: None,
        });
        self.new_buffer_count += 1;
        Ok(())
    }

    fn check_finished_frame(&mut self, fence: u64) -> io::Result<()> {
        let buffer = self.buffer.as_mut().ok_or_else(no_buffer)?;
        buffer.take_and_check_full_damage()?;
        self.device.wait_fence(fence).map_err(gfx_error)?;
        buffer.check_pixels(&self.device)
    }

    fn serve_until_app_has_last_place(&mut self) -> io::Result<()> {
        let expected = content_place(self.last_place);
        loop {
            while self.serve_request()? != ServedRequest::Finish {}
            let place = self
                .places_after_frames
                .recv()
                .map_err(|_| io::Error::other("the client ended"))?;
            if place == expected {
                return Ok(());
            }
        }
    }

    fn check_new_buffer_count(&self, expected: u32) -> io::Result<()> {
        if self.new_buffer_count == expected {
            Ok(())
        } else {
            Err(io::Error::other(format!(
                "the client asked for {} buffers, expected {expected}",
                self.new_buffer_count
            )))
        }
    }
}

fn run() -> io::Result<()> {
    let listener = UnixListener::bind(SOCKET_PATH)?;
    let (place_sender, places_after_frames) = mpsc::channel();
    thread::spawn(move || {
        if let Err(e) = show_app(&place_sender) {
            println!("resize-probe-app: {e}");
        }
    });
    let (stream, _) = listener.accept()?;
    let mut compositor = FakeCompositor {
        stream,
        device: VirtioDevice::open_render().map_err(gfx_error)?,
        last_place: FIRST,
        buffer: None,
        new_buffer_count: 0,
        places_after_frames,
    };
    compositor.serve_until_app_has_last_place()?;
    for (place, expected_new_buffer_count) in [(LARGER, 2), (NARROWER, 3), (MOVED, 3)] {
        compositor.configure(place)?;
        compositor.serve_until_app_has_last_place()?;
        compositor.check_new_buffer_count(expected_new_buffer_count)?;
    }
    // egui can ask for more frames after the last `Configure`. The app sends the `Pong` after
    // them, so we also check these frames.
    compositor.send_event(WindowEvent::Ping(PingEvent { serial: 1 }))?;
    while compositor.serve_request()? != ServedRequest::Pong {}
    Ok(())
}

fn main() {
    exit_on_error("resize-probe", run());
    println!("resize-probe: ok");
}
