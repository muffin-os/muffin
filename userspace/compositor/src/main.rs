//! The compositor owns the display. It serves window clients on
//! `SOCKET_PATH`, reads the input devices and draws the cursor. The worker
//! threads send events through one channel. The socket thread accepts the
//! clients and reads their requests. The input thread reads all input
//! devices through `libinput` into a ring buffer, and the forward thread
//! sends the buffered events to the channel. The main thread owns the
//! display and the surfaces of the clients. It draws, writes the responses and
//! sends each input event to the client that gets it.
//!
//! With `--probe`, the compositor reads pixels back from the display and
//! prints them. The end-to-end test checks these lines. No other user needs
//! them.

mod clients;

use std::convert::Infallible;
use std::os::unix::net::UnixListener;
use std::process::exit;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SendError, Sender};
use std::time::{Duration, Instant};
use std::{env, io, thread};

use compositor_cursor::Cursor;
use compositor_cursor::pointer::Buttons;
use compositor_cursor::sprite::CursorColors;
use compositor_protocol::SOCKET_PATH;
use compositor_protocol::seat::CursorShape;
use compositor_scene::Screen;
use compositor_seat::open_input;
use gfx::error::GfxError;
use libinput::DeviceEvent;
use muffin_sys::Errno;
use muffin_theme::{Base, Focus, Rgb, Role, Scale, Theme};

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

fn start_input(events: &Sender<Event>) -> io::Result<()> {
    let Some((reader, forwarder)) = open_input()? else {
        println!("compositor: no input devices");
        return Ok(());
    };
    for info in reader.devices().devices() {
        let name = info.name.as_deref().unwrap_or("<name is not UTF-8>");
        println!("compositor: input {} id={} {name:?}", info.path, info.id);
    }
    spawn_worker(events.clone(), move |_| reader.fill())?;
    spawn_worker(events.clone(), move |events| {
        forwarder.forward(|batch| events.send(Event::Input(batch)).map_err(main_thread_ended))
    })
}

#[derive(PartialEq)]
struct ReportedCursor {
    buttons: Buttons,
    shape: Option<CursorShape>,
}

struct CursorReporter {
    reported: Option<ReportedCursor>,
}

impl CursorReporter {
    fn report_change(&mut self, buttons: Buttons, screen: &Screen) -> io::Result<()> {
        let current = Some(ReportedCursor {
            buttons,
            shape: screen.cursor().shape,
        });
        if self.reported != current {
            self.reported = current;
            print_cursor(buttons, screen)?;
        }
        Ok(())
    }
}

fn print_cursor(buttons: Buttons, screen: &Screen) -> io::Result<()> {
    let Cursor {
        position: (x, y),
        shape,
    } = screen.cursor();
    let Some(shape) = shape else {
        println!("compositor: cursor ({x},{y}) {buttons} hidden");
        return Ok(());
    };
    let CursorColors { fill, outline, .. } = cursor_colors();
    let mut pixels = "ok".to_owned();
    for color in [fill_argb, outline_argb] {
        let shown = match screen.find_in_cursor(color) {
            Some(point) => screen.probe(point).map_err(gfx_error)?,
            None => None,
        };
        match shown {
            Some(shown) if shown == color => {}
            Some(shown) => pixels = format!("0x{shown:08x} and not 0x{color:08x}"),
            None => pixels = "offscreen".to_owned(),
        }
    }
    println!(
        "compositor: cursor ({x},{y}) {buttons} shape={} pixels={pixels}",
        shape.name(),
    );
    Ok(())
}

/// The cursor has the same colors in each built-in theme.
fn cursor_colors() -> CursorColors {
    let theme = Theme::built_in(Base::default());
    let color = |role| {
        let Rgb { red, green, blue } = theme.color(role, Focus::Focused);
        u32::from_be_bytes([u8::MAX, red, green, blue])
    };
    CursorColors {
        fill: color(Role::CursorFill),
        outline: color(Role::CursorOutline),
        accent: color(Role::Accent),
    }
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
            self.show_cursor()?;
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
            self.clients.flush(&mut self.screen)?;
        }
    }

    /// This function returns `None` when it is time to write the unsent
    /// messages again, to examine the answers of the clients, or to draw the next
    /// step of a fade.
    fn next_event(&self, events: &Receiver<Event>) -> io::Result<Option<Event>> {
        let until_write_retry = self
            .clients
            .has_unsent_messages()
            .then_some(WRITE_RETRY_INTERVAL);
        let until_deadline = self
            .clients
            .next_deadline()
            .map(|at| at.saturating_duration_since(Instant::now()));
        let received = match until_write_retry.into_iter().chain(until_deadline).min() {
            Some(timeout) => events.recv_timeout(timeout),
            None => events.recv().map_err(RecvTimeoutError::from),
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
                for input in batch {
                    self.clients.route_input(input.event, &mut self.screen)?;
                }
                Ok(())
            }
            Event::Fatal(e) => Err(e),
        }
    }

    fn show_cursor(&mut self) -> io::Result<()> {
        self.screen
            .show_cursor(self.clients.cursor())
            .map_err(gfx_error)?;
        if let Some(reporter) = self.reporter.as_mut() {
            reporter.report_change(self.clients.pointer().buttons(), &self.screen)?;
        }
        Ok(())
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
        clients: Clients::new(&screen, is_probing),
        screen,
        reporter: is_probing.then_some(CursorReporter { reported: None }),
    };
    compositor.run(&received)
}

fn main() {
    let Err(e) = run();
    println!("compositor: FAIL {e}");
    exit(1);
}
