//! The compositor owns the display. It serves window clients on
//! `SOCKET_PATH`, reads the input devices and draws the cursor. The worker
//! threads send events through one channel. The socket thread accepts the
//! clients and reads their requests. The input thread reads all input
//! devices through `libinput` into a ring buffer, and the forward thread
//! sends the buffered events to the channel. The main thread owns the
//! display and the windows. It draws and writes the responses.
//!
//! With `--probe`, the compositor reads pixels back from the display and
//! prints them. The end-to-end test checks these lines. No other user needs
//! them.

mod clients;

use std::convert::Infallible;
use std::num::NonZeroUsize;
use std::os::unix::net::UnixListener;
use std::process::exit;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SendError, Sender};
use std::time::{Duration, Instant};
use std::{env, io, thread};

use compositor_cursor::arrow::{Fill, Outline};
use compositor_cursor::pointer::PointerChange;
use compositor_protocol::SOCKET_PATH;
use compositor_scene::Screen;
use gfx::error::GfxError;
use libinput::{DeviceEvent, InputBuffer, InputDevices};
use muffin_sys::Errno;

use crate::clients::{ClientEvent, Clients, SocketReader};

const WRITE_RETRY_INTERVAL: Duration = Duration::from_millis(10);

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
    fn report(&mut self, screen: &Screen, changes: &[PointerChange]) -> io::Result<()> {
        let has_button_change = changes.iter().any(|change| change.is_button());
        if !changes.is_empty() && (!self.has_reported || has_button_change) {
            self.has_reported = true;
            print_cursor(screen)?;
        }
        Ok(())
    }
}

/// Prints the cursor state and whether the display shows its paints.
fn print_cursor(screen: &Screen) -> io::Result<()> {
    let hotspot = screen.pointer().position();
    let buttons = screen.pointer().buttons();
    let (fill, outline) = (Fill::of(buttons), Outline::of(buttons));
    let arrow = screen.arrow();
    let pixels = match (
        screen.probe(arrow.fill_probe(hotspot)).map_err(gfx_error)?,
        screen
            .probe(arrow.outline_probe(hotspot))
            .map_err(gfx_error)?,
    ) {
        (Some(fill_pixel), Some(outline_pixel))
            if fill.rgb().matches(fill_pixel) && outline.rgb().matches(outline_pixel) =>
        {
            "ok".to_owned()
        }
        (Some(fill_pixel), Some(outline_pixel)) => {
            format!("0x{fill_pixel:08x},0x{outline_pixel:08x}")
        }
        _ => "offscreen".to_owned(),
    };
    let (x, y) = hotspot;
    println!(
        "compositor: cursor ({x},{y}) {buttons} fill={} outline={} pixels={pixels}",
        fill.name(),
        outline.name(),
    );
    Ok(())
}

/// The main thread owns the display, the windows and the write side of each
/// client.
struct Compositor {
    screen: Screen,
    clients: Clients,
    reporter: Option<CursorReporter>,
}

impl Compositor {
    fn run(mut self, events: &Receiver<Event>) -> io::Result<Infallible> {
        loop {
            if let Some(event) = self.next_event(events)? {
                self.handle(event)?;
            }
            let now = Instant::now();
            self.clients.beat(now);
            self.clients.route_waiting_keys(now, &mut self.screen);
            self.clients.remove_abandoned_windows(&mut self.screen)?;
            self.clients.draw_frames(now, &mut self.screen)?;
            self.clients.advance_fades(now, &mut self.screen);
            self.screen.refresh().map_err(gfx_error)?;
            self.clients.publish_snapshot_and_flush(&mut self.screen)?;
        }
    }

    /// This function returns `None` when it is time to write the unsent
    /// messages again.
    fn next_event(&self, events: &Receiver<Event>) -> io::Result<Option<Event>> {
        let received = if self.clients.has_unsent_messages() {
            events.recv_timeout(WRITE_RETRY_INTERVAL)
        } else {
            events.recv().map_err(RecvTimeoutError::from)
        };
        match received {
            Ok(event) => Ok(Some(event)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err(io::Error::other("every worker thread ended"))
            }
        }
    }

    fn handle(&mut self, event: Event) -> io::Result<()> {
        match event {
            Event::Client(event) => self.clients.handle(event, &mut self.screen),
            Event::Input(batch) => {
                let changes = self
                    .screen
                    .move_cursor(batch.into_iter().map(|input| input.event))
                    .map_err(gfx_error)?;
                if let Some(reporter) = self.reporter.as_mut() {
                    reporter.report(&self.screen, &changes)?;
                }
                Ok(())
            }
            Event::Fatal(e) => Err(e),
        }
    }
}

fn run() -> io::Result<Infallible> {
    let is_probing = env::args().skip(1).any(|arg| arg == "--probe");
    let config = Config::load();
    let mut screen =
        Screen::open(config.desktop_argb(), clients::cursor_look(&config)).map_err(gfx_error)?;
    let (width, height) = screen.size();
    println!("compositor: gpu scanout {width}x{height}");
    let start = Instant::now();
    screen.refresh().map_err(gfx_error)?;
    println!(
        "compositor: frame drawn {width}x{height} in {}us",
        start.elapsed().as_micros()
    );
    if is_probing && let Some(pixel) = screen.probe((0, 0)).map_err(gfx_error)? {
        println!("compositor: background 0x{pixel:08x}");
    }
    let (events, received) = mpsc::channel();
    start_input(&events)?;
    let listener = UnixListener::bind(SOCKET_PATH)?;
    println!("compositor: listening on {SOCKET_PATH}");
    spawn_worker(events, move |events| {
        SocketReader::new(listener)
            .forward_events(|event| events.send(Event::Client(event)).map_err(main_thread_ended))
    })?;

    let compositor = Compositor {
        screen,
        clients: Clients::new(is_probing),
        reporter: is_probing.then_some(CursorReporter {
            has_reported: false,
        }),
    };
    compositor.run(&received)
}

fn main() {
    let Err(e) = run();
    println!("compositor: FAIL {e}");
    exit(1);
}
