//! The compositor owns the display. It serves window clients on
//! `SOCKET_PATH`, reads the input devices and draws the cursor. The worker
//! threads send events through one channel. The socket thread accepts the
//! clients and reads their requests. The input thread reads all input
//! devices through `libinput` into a ring buffer, and the forward thread
//! sends the buffered events to the channel. The main thread owns the
//! display and the windows. It draws and writes the responses.
//!
//! The scene texture holds the desktop without the cursor. Each change to
//! the screen copies the changed part of the scene to the scanout. Then it
//! draws the cursor on top. Thus a cursor movement never makes a client draw
//! again.
//!
//! With `--probe`, the compositor reads pixels back from the scanout and
//! prints them. The end-to-end test checks these lines. No other user needs
//! them.

mod clients;

use std::convert::Infallible;
use std::num::NonZeroUsize;
use std::os::unix::net::UnixListener;
use std::process::exit;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::{self, SendError, Sender};
use std::time::Instant;
use std::{env, io, thread};

use compositor_cursor::arrow::{Arrow, Fill, Outline, VERTEX_COUNT};
use compositor_cursor::pointer::{Pointer, PointerChange};
use compositor_protocol::SOCKET_PATH;
use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxQueue, PipelineDesc, Rect,
};
use gfx::backend::virtio::tgsi::{
    GOURAUD_ATTRIBUTES, GOURAUD_FRAGMENT, GOURAUD_STRIDE, GOURAUD_VERTEX,
};
use gfx::backend::virtio::{
    VirtioBackend, VirtioBuffer, VirtioDevice, VirtioPipeline, VirtioQueue, VirtioTexture,
    clip_blit,
};
use gfx::error::GfxError;
use kernel_abi::gfx::{BufferDesc, TextureDesc, TextureFormat};
use libinput::{DeviceEvent, InputBuffer, InputDevices};
use muffin_sys::Errno;

use crate::clients::{ClientEvent, Clients, SocketReader, Window};

const CURSOR_VERTEX_BYTES: usize = VERTEX_COUNT * GOURAUD_STRIDE;
/// The input ring buffer holds this many events. When the main thread falls
/// behind, the buffer drops the oldest events.
const INPUT_CAPACITY: NonZeroUsize = NonZeroUsize::new(1024).unwrap();

// Both probes assume the 800x600 test resolution and the apex at `y = 0.75`.
/// A pixel inside the triangle, near the red apex.
const PROBE_IN_TRIANGLE: (u32, u32) = (400, 100);
/// A pixel below the triangle, where only the clear colour shows.
const PROBE_BELOW_TRIANGLE: (u32, u32) = (400, 560);

fn gfx_error(e: GfxError) -> io::Error {
    io::Error::other(format!("gfx {e:?}"))
}

fn errno_error(what: &str, e: Errno) -> io::Error {
    io::Error::other(format!("{what} {e:?}"))
}

enum Event {
    Client(ClientEvent),
    /// These are the input events in the sequence that the input thread
    /// read them. Each event carries the id of its device.
    Input(Vec<DeviceEvent>),
    /// A worker thread fails with this error. The compositor stops too.
    Fatal(io::Error),
}

fn main_thread_ended(_: SendError<Event>) -> io::Error {
    io::Error::other("the main thread ended")
}

/// This function runs `work` on a new thread. The main thread receives the error of `work`
/// as `Event::Fatal`.
fn spawn_worker(
    events: Sender<Event>,
    work: impl FnOnce(&Sender<Event>) -> io::Result<Infallible> + Send + 'static,
) -> io::Result<()> {
    thread::Builder::new().spawn(move || {
        let Err(e) = work(&events);
        // The send fails only when the main thread no longer runs. Then the
        // process exits, and no thread can report the error.
        let _ = events.send(Event::Fatal(e));
    })?;
    Ok(())
}

/// Opens every input device and starts the input thread and the forward
/// thread. Without an input device, it starts no thread.
fn start_input(events: &Sender<Event>) -> io::Result<()> {
    let mut devices = match InputDevices::open_all() {
        Ok(devices) => devices,
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            println!("compositor: no input devices");
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    for info in devices.devices() {
        let name = info.name.as_deref().unwrap_or("<name is not UTF-8>");
        println!("compositor: input {} id={} {name:?}", info.path, info.id);
    }
    let buffer = Arc::new(InputBuffer::new(INPUT_CAPACITY));
    let filled = Arc::clone(&buffer);
    spawn_worker(events.clone(), move |_| devices.fill(&filled))?;
    spawn_worker(events.clone(), move |events| forward_input(&buffer, events))
}

/// This function runs on the forward thread. It sends all the events in
/// `buffer` as one batch each time the buffer is not empty.
fn forward_input(buffer: &InputBuffer, events: &Sender<Event>) -> io::Result<Infallible> {
    loop {
        let mut batch = vec![buffer.pop()];
        buffer.drain(&mut batch);
        events
            .send(Event::Input(batch))
            .map_err(main_thread_ended)?;
    }
}

/// Prints the cursor after its first change and after each button change.
/// Only `--probe` uses it.
struct CursorReporter {
    has_reported: bool,
}

impl CursorReporter {
    fn report(&mut self, frame: &Frame, changes: &[PointerChange]) -> io::Result<()> {
        let has_button_change = changes.iter().any(|change| change.is_button());
        if !changes.is_empty() && (!self.has_reported || has_button_change) {
            self.has_reported = true;
            frame.print_cursor()?;
        }
        Ok(())
    }
}

/// The main thread owns the display, the windows and the write side of each
/// client.
struct Compositor {
    frame: Frame,
    clients: Clients,
    reporter: Option<CursorReporter>,
}

impl Compositor {
    fn handle(&mut self, event: Event) -> io::Result<()> {
        match event {
            Event::Client(event) => self.clients.handle(event, &mut self.frame),
            Event::Input(batch) => {
                let changes = self
                    .frame
                    .move_cursor(batch.into_iter().map(|input| input.event))?;
                if let Some(reporter) = self.reporter.as_mut() {
                    reporter.report(&self.frame, &changes)?;
                }
            }
            Event::Fatal(e) => return Err(e),
        }
        Ok(())
    }
}

fn run() -> io::Result<()> {
    let is_probing = env::args().skip(1).any(|arg| arg == "--probe");
    let mut frame = Frame::new(is_probing)?;
    let start = Instant::now();
    frame.draw()?;
    println!(
        "compositor: frame drawn {}x{} in {}us",
        frame.width,
        frame.height,
        start.elapsed().as_micros()
    );
    if frame.is_probing {
        frame.print_probes()?;
    }
    let (events, received) = mpsc::channel();
    start_input(&events)?;
    let listener = UnixListener::bind(SOCKET_PATH)?;
    println!("compositor: listening on {SOCKET_PATH}");
    spawn_worker(events, move |events| {
        SocketReader::new(listener)
            .forward_events(|event| events.send(Event::Client(event)).map_err(main_thread_ended))
    })?;

    let mut compositor = Compositor {
        frame,
        clients: Clients::default(),
        reporter: is_probing.then_some(CursorReporter {
            has_reported: false,
        }),
    };
    for event in received {
        compositor.handle(event)?;
    }
    Err(io::Error::other("every worker thread ended"))
}

fn main() {
    if let Err(e) = run() {
        println!("compositor: FAIL {e}");
        exit(1);
    }
}
