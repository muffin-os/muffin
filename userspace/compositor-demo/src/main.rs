use std::f32::consts::TAU;
use std::io;
use std::os::unix::io::AsRawFd;
use std::process::exit;
use std::rc::Rc;
use std::time::{Duration, Instant};

use compositor_protocol::window::{
    CloseRequestedEvent, DamageRequest, DamageResponse, FinishRequest, FinishResponse,
    NewBufferRequest, NewBufferResponse, OpenWindowRequest, OpenWindowResponse, PingEvent,
    PongRequest, PongResponse, WindowCause, WindowEvent, WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, Event, Request};
use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxFence, GfxQueue, PipelineDesc,
};
use gfx::backend::virtio::tgsi::{
    GOURAUD_ATTRIBUTES, GOURAUD_FRAGMENT, GOURAUD_STRIDE, GOURAUD_VERTEX,
};
use gfx::backend::virtio::{
    VirtioBackend, VirtioBuffer, VirtioDevice, VirtioPipeline, VirtioQueue, VirtioRecorder,
    VirtioTexture,
};
use gfx::error::GfxError;
use kernel_abi::gfx::BufferDesc;

const PREFERRED_WIDTH: u32 = 256;
const PREFERRED_HEIGHT: u32 = 128;
const PIXEL: u32 = 0xFF20_60C0;

const TURN: Duration = Duration::from_secs(8);
const REPORT_PERIOD: Duration = Duration::from_secs(1);
/// After this many frame reports the demo goes silent and keeps drawing.
const MAX_REPORTS: u32 = 3;

/// Leaves a margin so the window background stays visible around the circle.
const CIRCLE_RADIUS_PX: u32 = 56;
const CIRCLE_SEGMENTS: u32 = 64;

const TRIANGLE: [[f32; 2]; 3] = [[0.0, 0.75], [-0.75, -0.75], [0.75, -0.75]];
/// Circumcircle of `TRIANGLE`, so each corner keeps its pure colour on the rim.
const CIRCUMCENTER_Y: f32 = -0.1875;
const CIRCUMRADIUS: f32 = 0.9375;

fn gfx_error(e: GfxError) -> io::Error {
    io::Error::other(format!("gfx {e:?}"))
}

// The barycentric weights double as the RGB channels; the fragment shader
// saturates weights outside the triangle.
fn triangle_color(x: f32, y: f32) -> [f32; 3] {
    let [[ax, ay], [bx, by], [cx, cy]] = TRIANGLE;
    let det = (by - cy) * (ax - cx) + (cx - bx) * (ay - cy);
    let a = ((by - cy) * (x - cx) + (cx - bx) * (y - cy)) / det;
    let b = ((cy - ay) * (x - cx) + (ax - cx) * (y - cy)) / det;
    [a, b, 1.0 - a - b]
}

fn rim_vertex(segment: u32, phase: f32, window_size: (u32, u32)) -> [f32; 5] {
    let angle = segment as f32 * TAU / CIRCLE_SEGMENTS as f32;
    let (sin, cos) = angle.sin_cos();
    let (color_sin, color_cos) = (angle + phase).sin_cos();
    let [r, g, b] = triangle_color(
        CIRCUMRADIUS * color_cos,
        CIRCUMCENTER_Y + CIRCUMRADIUS * color_sin,
    );
    let radius = CIRCLE_RADIUS_PX as f32;
    let (window_width, window_height) = window_size;
    [
        radius * cos / (window_width as f32 / 2.0),
        radius * sin / (window_height as f32 / 2.0),
        r,
        g,
        b,
    ]
}

fn circle_vertices(phase: f32, window_size: (u32, u32)) -> Vec<u8> {
    let [r, g, b] = triangle_color(0.0, CIRCUMCENTER_Y);
    let center = [0.0, 0.0, r, g, b];
    (0..CIRCLE_SEGMENTS)
        .flat_map(|segment| {
            [
                center,
                rim_vertex(segment, phase, window_size),
                rim_vertex((segment + 1) % CIRCLE_SEGMENTS, phase, window_size),
            ]
        })
        .flatten()
        .flat_map(f32::to_ne_bytes)
        .collect()
}

struct Circle {
    pipeline: VirtioPipeline,
    vertices: VirtioBuffer,
}

impl Circle {
    fn new(backend: &mut VirtioBackend) -> io::Result<Self> {
        let vert = backend.compile_shader(GOURAUD_VERTEX).map_err(gfx_error)?;
        let frag = backend
            .compile_shader(GOURAUD_FRAGMENT)
            .map_err(gfx_error)?;
        let pipeline = backend
            .compile_pipeline(&PipelineDesc {
                vertex_shader: &vert,
                pixel_shader: &frag,
                vertex_stride: GOURAUD_STRIDE,
                vertex_attributes: &GOURAUD_ATTRIBUTES,
                blend: BlendMode::Replace,
                scissor: false,
            })
            .map_err(gfx_error)?;
        let vertices = backend
            .alloc_buffer(&BufferDesc {
                size: CIRCLE_SEGMENTS as usize * 3 * GOURAUD_STRIDE,
                is_dynamic: true,
            })
            .map_err(gfx_error)?;
        Ok(Self { pipeline, vertices })
    }

    fn set_phase(&mut self, phase: f32, window_size: (u32, u32)) {
        self.vertices
            .data_mut()
            .copy_from_slice(&circle_vertices(phase, window_size));
    }

    fn record(&self, rec: &mut VirtioRecorder) -> gfx::error::Result<()> {
        rec.bind_pipeline(&self.pipeline);
        rec.bind_vertex_buffer(&self.vertices);
        rec.draw(CIRCLE_SEGMENTS * 3)
    }
}

struct DrawnFrame {
    fence: u64,
    damage: DamageRequest,
}

struct Canvas {
    texture: VirtioTexture,
    queue: VirtioQueue,
    is_empty: bool,
}

impl Canvas {
    fn new(
        connection: &mut Connection,
        device: &Rc<VirtioDevice>,
        backend: &mut VirtioBackend,
    ) -> io::Result<Self> {
        let request = WindowRequest::NewBuffer(NewBufferRequest {});
        let (width, height) = match call(connection, request)? {
            WindowResponse::NewBuffer(NewBufferResponse { width, height }) => (width, height),
            other => return Err(unexpected(other)),
        };
        let fd = muffin_sys::recv_fd(connection.stream().as_raw_fd())
            .map_err(|e| io::Error::other(format!("recv_fd {e:?}")))?;
        let texture = backend
            .import_texture_fd(fd, width, height)
            .map_err(gfx_error)?;
        Ok(Self {
            queue: VirtioQueue::new(device.clone(), &texture).map_err(gfx_error)?,
            texture,
            is_empty: true,
        })
    }

    fn draw(&mut self, circle: &mut Circle, phase: f32) -> io::Result<DrawnFrame> {
        let (width, height) = (self.texture.width(), self.texture.height());
        circle.set_phase(phase, (width, height));
        let is_first = self.is_empty;
        let fence = self
            .queue
            .submit(|rec| {
                // The later frames need no clear. Only the colours of the circle change, so each
                // frame covers the circle of the frame before it.
                if is_first {
                    rec.clear(PIXEL);
                }
                circle.record(rec)
            })
            .map_err(gfx_error)?;
        self.is_empty = false;
        let damage = if is_first {
            DamageRequest {
                x: 0,
                y: 0,
                width,
                height,
            }
        } else {
            DamageRequest {
                x: (width / 2).saturating_sub(CIRCLE_RADIUS_PX),
                y: (height / 2).saturating_sub(CIRCLE_RADIUS_PX),
                width: 2 * CIRCLE_RADIUS_PX,
                height: 2 * CIRCLE_RADIUS_PX,
            }
        };
        Ok(DrawnFrame {
            fence: fence.id(),
            damage,
        })
    }
}

fn phase(elapsed: Duration) -> f32 {
    (elapsed.as_millis() % TURN.as_millis()) as f32 * TAU / TURN.as_millis() as f32
}

fn unexpected(response: WindowResponse) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

fn call(connection: &mut Connection, request: WindowRequest) -> io::Result<WindowResponse> {
    connection.call(&Request::Window(request))?.try_into()
}

fn open_window(connection: &mut Connection) -> io::Result<()> {
    let request = WindowRequest::OpenWindow(OpenWindowRequest {
        title: "Compositor demo".to_owned(),
        app_id: "compositor-demo".to_owned(),
        icon: "window".to_owned(),
        preferred_width: PREFERRED_WIDTH,
        preferred_height: PREFERRED_HEIGHT,
        cause: WindowCause::ProgramStart,
    });
    match call(connection, request)? {
        WindowResponse::OpenWindow(OpenWindowResponse {}) => {}
        other => return Err(unexpected(other)),
    }
    connection.next_configure()?;
    Ok(())
}

fn pong(connection: &mut Connection, serial: u32) -> io::Result<()> {
    match call(connection, WindowRequest::Pong(PongRequest { serial }))? {
        WindowResponse::Pong(PongResponse {}) => Ok(()),
        other => Err(unexpected(other)),
    }
}

fn present(connection: &mut Connection, frame: DrawnFrame) -> io::Result<()> {
    let DrawnFrame { fence, damage } = frame;
    match call(connection, WindowRequest::Damage(damage))? {
        WindowResponse::Damage(DamageResponse {}) => {}
        other => return Err(unexpected(other)),
    }
    match call(connection, WindowRequest::Finish(FinishRequest { fence }))? {
        WindowResponse::Finish(FinishResponse {}) => Ok(()),
        other => Err(unexpected(other)),
    }
}

fn run() -> io::Result<()> {
    let mut connection = Connection::open()?;
    println!("compositor-demo: connected");

    open_window(&mut connection)?;
    let device = VirtioDevice::open_render().map_err(gfx_error)?;
    let mut backend = VirtioBackend::new(device.clone());
    let mut canvas = Canvas::new(&mut connection, &device, &mut backend)?;
    println!("compositor-demo: window created");

    let mut circle = Circle::new(&mut backend)?;
    let start = Instant::now();
    let mut report_start = Instant::now();
    let mut report_frames = 0u32;
    let mut reports_left = MAX_REPORTS;
    loop {
        let frame = canvas.draw(&mut circle, phase(start.elapsed()))?;
        present(&mut connection, frame)?;
        // `next_event` would block until an event arrives, and the circle would stop. The
        // requests of `present` already read the events that came before their responses.
        while let Some(event) = connection.take_queued_event() {
            match event {
                Event::Window(WindowEvent::Configure(_)) => {
                    canvas = Canvas::new(&mut connection, &device, &mut backend)?;
                }
                Event::Window(WindowEvent::Ping(PingEvent { serial })) => {
                    pong(&mut connection, serial)?;
                }
                Event::Window(WindowEvent::CloseRequested(CloseRequestedEvent {})) => {
                    return Ok(());
                }
                _ => {}
            }
        }
        report_frames += 1;
        if reports_left > 0 && report_start.elapsed() >= REPORT_PERIOD {
            println!(
                "compositor-demo: {report_frames} frames in the last {}ms",
                report_start.elapsed().as_millis()
            );
            report_start = Instant::now();
            report_frames = 0;
            reports_left -= 1;
        }
    }
}

fn main() {
    if let Err(e) = run() {
        println!("compositor-demo: FAIL {e}");
        exit(1);
    }
}
