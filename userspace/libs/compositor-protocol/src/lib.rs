//! Messages between the compositor and its clients. Each message is one frame on an
//! AF_UNIX stream socket: a `u32` little-endian byte length, then a JSON body.
//!
//! A client sends a [`Request`] and gets one [`Response`] of the same area. The compositor
//! can send an [`Event`] at any time, also between a request and its response. Each frame of
//! the compositor has one [`ServerMessage`]. The compositor ends the connection of a client that
//! does not read its messages.
//!
//! One connection has one surface at most: a window, a layer surface, or a popup. A request that
//! opens a surface replaces the surface that the client has. The compositor ends the connection
//! when a client sends a request about a surface that it does not have.
//!
//! The positions and the sizes of surfaces are in pixels.

pub mod layer;
pub mod popup;
pub mod seat;
pub mod shell;
pub mod window;

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::thread::sleep;
use std::time::Duration;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::layer::{LayerEvent, LayerRequest, LayerResponse};
use crate::popup::{PopupEvent, PopupRequest, PopupResponse};
use crate::seat::{SeatEvent, SeatRequest, SeatResponse};
use crate::shell::{ShellEvent, ShellRequest, ShellResponse};
use crate::window::{ConfigureEvent, WindowEvent, WindowRequest, WindowResponse};

pub const SOCKET_PATH: &str = "/var/run/compositor.sock";

/// [`connect`] tries this many times before it gives up.
const CONNECT_ATTEMPTS: u32 = 50;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(100);

/// Upper bound for one frame body. The reader allocates this many bytes at most.
pub const MAX_MESSAGE_BYTES: u32 = 1024 * 1024;

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Window(WindowRequest),
    Layer(LayerRequest),
    Popup(PopupRequest),
    Seat(SeatRequest),
    Shell(ShellRequest),
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    Window(WindowResponse),
    Layer(LayerResponse),
    Popup(PopupResponse),
    Seat(SeatResponse),
    Shell(ShellResponse),
}

fn unexpected_response(response: &impl fmt::Debug) -> io::Error {
    io::Error::other(format!("unexpected response {response:?}"))
}

macro_rules! impl_try_from_response {
    ($($area:ident($response:ty)),* $(,)?) => {$(
        impl TryFrom<Response> for $response {
            type Error = io::Error;

            fn try_from(response: Response) -> io::Result<Self> {
                match response {
                    Response::$area(response) => Ok(response),
                    other => Err(unexpected_response(&other)),
                }
            }
        }
    )*};
}

impl_try_from_response!(
    Window(WindowResponse),
    Layer(LayerResponse),
    Popup(PopupResponse),
    Seat(SeatResponse),
    Shell(ShellResponse),
);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    Window(WindowEvent),
    Layer(LayerEvent),
    Popup(PopupEvent),
    Seat(SeatEvent),
    Shell(ShellEvent),
}

impl Event {
    /// Tells whether a client needs only `self` when it gets `self` directly after `earlier`. An
    /// event between the two can depend on `earlier`. For example, a button changes at the
    /// position of the last pointer motion.
    #[must_use]
    pub fn replaces(&self, earlier: &Self) -> bool {
        matches!(
            (earlier, self),
            (
                Self::Seat(SeatEvent::PointerMotion(_)),
                Self::Seat(SeatEvent::PointerMotion(_)),
            ) | (
                Self::Seat(SeatEvent::ConfigChanged(_)),
                Self::Seat(SeatEvent::ConfigChanged(_)),
            ) | (
                Self::Window(WindowEvent::Configure(_)),
                Self::Window(WindowEvent::Configure(_)),
            ) | (
                Self::Shell(ShellEvent::Snapshot(_)),
                Self::Shell(ShellEvent::Snapshot(_)),
            )
        )
    }
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    Response(Response),
    Event(Event),
}

/// Connects to `SOCKET_PATH`. Tries again for about five seconds, because
/// `services` starts the compositor first but does not wait for its socket.
pub fn connect() -> io::Result<UnixStream> {
    let mut attempt = 1;
    loop {
        match UnixStream::connect(SOCKET_PATH) {
            Ok(stream) => return Ok(stream),
            Err(e) if attempt == CONNECT_ATTEMPTS => return Err(e),
            Err(_) => {
                attempt += 1;
                sleep(CONNECT_RETRY_DELAY);
            }
        }
    }
}

/// Sends `request` and reads the response. The end of the stream before the
/// response is an error. The events that arrive before the response are lost, but
/// [`Connection::call`] keeps them.
pub fn call(stream: &UnixStream, request: &Request) -> io::Result<Response> {
    call_with_events(stream, request, drop)
}

fn call_with_events(
    stream: &UnixStream,
    request: &Request,
    mut on_event: impl FnMut(Event),
) -> io::Result<Response> {
    write_message(&mut &*stream, request)?;
    loop {
        match read_server_message(stream)? {
            ServerMessage::Response(response) => return Ok(response),
            ServerMessage::Event(event) => on_event(event),
        }
    }
}

fn read_server_message(stream: &UnixStream) -> io::Result<ServerMessage> {
    read_message(&mut &*stream)?.ok_or_else(|| io::Error::other("compositor closed the connection"))
}

/// The compositor removes the surface of the client when the `Connection` drops.
pub struct Connection {
    stream: UnixStream,
    queued_events: VecDeque<Event>,
}

impl Connection {
    /// Waits for the compositor as [`connect`] does.
    pub fn open() -> io::Result<Self> {
        connect().map(Self::new)
    }

    fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            queued_events: VecDeque::new(),
        }
    }

    /// The stream does not become readable for an event that is already in the queue. Before you
    /// wait for the stream, empty the queue with [`Connection::take_queued_event`].
    pub fn stream(&self) -> &UnixStream {
        &self.stream
    }

    /// Queues each event that arrives before the response.
    pub fn call(&mut self, request: &Request) -> io::Result<Response> {
        call_with_events(&self.stream, request, |event| {
            self.queued_events.push_back(event);
        })
    }

    /// Returns `None` when the queue is empty, also when an event waits in the stream.
    pub fn take_queued_event(&mut self) -> Option<Event> {
        self.queued_events.pop_front()
    }

    pub fn retain_queued_events(&mut self, should_keep: impl FnMut(&Event) -> bool) {
        self.queued_events.retain(should_keep);
    }

    /// Blocks until an event arrives, if the queue is empty.
    pub fn next_event(&mut self) -> io::Result<Event> {
        match self.take_queued_event() {
            Some(event) => Ok(event),
            None => self.read_event(),
        }
    }

    /// Blocks until a [`ConfigureEvent`] arrives. The other events stay in the queue.
    pub fn next_configure(&mut self) -> io::Result<ConfigureEvent> {
        let mut index = 0;
        loop {
            if index == self.queued_events.len() {
                let event = self.read_event()?;
                self.queued_events.push_back(event);
            }
            if let Event::Window(WindowEvent::Configure(configure)) = self.queued_events[index] {
                self.queued_events.remove(index);
                return Ok(configure);
            }
            index += 1;
        }
    }

    fn read_event(&self) -> io::Result<Event> {
        match read_server_message(&self.stream)? {
            ServerMessage::Event(event) => Ok(event),
            ServerMessage::Response(response) => Err(io::Error::other(format!(
                "response without a request {response:?}"
            ))),
        }
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // A program that the client started has a copy of the descriptor, because the kernel
        // does not implement close-on-exec. Without the shutdown, the compositor keeps the
        // surface until that program ends. The shutdown fails only when the stream has no
        // peer, and then there is nothing to end.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

/// Writes one frame: a `u32` little-endian byte length, then the JSON body.
/// A body longer than `MAX_MESSAGE_BYTES` returns `io::ErrorKind::InvalidData`.
pub fn write_message<T: Serialize>(writer: &mut impl Write, message: &T) -> io::Result<()> {
    let body = serde_json::to_vec(message)?;
    let len = u32::try_from(body.len())
        .ok()
        .filter(|&len| len <= MAX_MESSAGE_BYTES)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "message too large"))?;
    writer.write_all(&len.to_le_bytes())?;
    writer.write_all(&body)
}

/// Reads one frame. Returns `Ok(None)` when the stream ends before the length prefix.
/// A length above `MAX_MESSAGE_BYTES` or a body that is not a valid `T` returns
/// `io::ErrorKind::InvalidData`. A stream that ends inside the frame returns
/// `io::ErrorKind::UnexpectedEof`.
pub fn read_message<T: DeserializeOwned>(reader: &mut impl Read) -> io::Result<Option<T>> {
    let mut prefix = [0; 4];
    match reader.read_exact(&mut prefix) {
        Ok(()) => {}
        Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Ok(None),
        Err(e) => return Err(e),
    }
    let len = u32::from_le_bytes(prefix);
    if len > MAX_MESSAGE_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mut body = vec![0; len as usize];
    reader.read_exact(&mut body)?;
    Ok(Some(serde_json::from_slice(&body)?))
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use libinput::{KeyCode, Modifiers};

    use super::*;
    use crate::layer::{HiddenEvent, ShowRequest, ShowResponse};
    use crate::seat::{
        ConfigChangedEvent, FocusEvent, GetClipboardResponse, InputSerial, KeyChange, KeyEvent,
        MAX_CLIPBOARD_BYTES, PointerMotionEvent,
    };
    use crate::shell::StatusChangedEvent;
    use crate::shell::tests::snapshot;
    use crate::window::{
        DamageRequest, DisplayInfoRequest, DisplayInfoResponse, FinishRequest, FinishResponse,
        ScreenRect,
    };

    #[test]
    fn given_two_events_when_in_sequence_then_only_the_same_kind_of_state_replaces() {
        let states = [
            Event::Seat(SeatEvent::PointerMotion(PointerMotionEvent { x: 1, y: 2 })),
            Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})),
            Event::Window(WindowEvent::Configure(configure(3))),
            Event::Shell(ShellEvent::Snapshot(snapshot(1))),
        ];
        let irreplaceable = [
            focus(true),
            Event::Shell(ShellEvent::StatusChanged(StatusChangedEvent {
                key: "count".to_owned(),
                value: None,
            })),
        ];

        for (index, earlier) in states.iter().chain(&irreplaceable).enumerate() {
            for (other_index, later) in states.iter().chain(&irreplaceable).enumerate() {
                let is_same_state = index == other_index && index < states.len();
                assert_eq!(
                    later.replaces(earlier),
                    is_same_state,
                    "{later:?} after {earlier:?}"
                );
            }
        }
    }

    fn configure(width: u32) -> ConfigureEvent {
        ConfigureEvent {
            content: ScreenRect {
                x: 1,
                y: 2,
                width,
                height: 4,
            },
        }
    }

    fn frame(len: u32, body: &[u8]) -> Cursor<Vec<u8>> {
        let mut bytes = len.to_le_bytes().to_vec();
        bytes.extend_from_slice(body);
        Cursor::new(bytes)
    }

    #[test]
    fn given_damage_request_when_written_and_read_then_equal() {
        let request = Request::Window(WindowRequest::Damage(DamageRequest {
            x: 160,
            y: 120,
            width: 256,
            height: 128,
        }));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &request).unwrap();

        let read = read_message::<Request>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(request));
    }

    #[test]
    fn given_finish_response_when_written_and_read_then_equal() {
        let response = Response::Window(WindowResponse::Finish(FinishResponse {}));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &response).unwrap();

        let read = read_message::<Response>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(response));
    }

    #[test]
    fn given_display_info_request_when_written_and_read_then_equal() {
        let request = Request::Window(WindowRequest::DisplayInfo(DisplayInfoRequest {}));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &request).unwrap();

        let read = read_message::<Request>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(request));
    }

    #[test]
    fn given_display_info_response_when_written_and_read_then_equal() {
        let response = Response::Window(WindowResponse::DisplayInfo(DisplayInfoResponse {
            width: 800,
            height: 600,
        }));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &response).unwrap();

        let read = read_message::<Response>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(response));
    }

    #[test]
    fn given_finish_request_when_written_and_read_then_equal() {
        let request = Request::Window(WindowRequest::Finish(FinishRequest { fence: 7 }));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &request).unwrap();

        let read = read_message::<Request>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(request));
    }

    #[test]
    fn given_empty_stream_when_read_then_none() {
        let read = read_message::<Request>(&mut Cursor::new(Vec::new())).unwrap();

        assert_eq!(read, None);
    }

    #[test]
    fn given_length_above_max_when_read_then_invalid_data() {
        let err = read_message::<Request>(&mut frame(MAX_MESSAGE_BYTES + 1, b"")).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    #[test]
    fn given_body_shorter_than_length_when_read_then_unexpected_eof() {
        let err = read_message::<Request>(&mut frame(10, b"abc")).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::UnexpectedEof);
    }

    #[test]
    fn given_unknown_variant_when_read_then_invalid_data() {
        let body = br#"{"Unknown":{}}"#;

        let err = read_message::<Request>(&mut frame(body.len() as u32, body)).unwrap_err();

        assert_eq!(err.kind(), io::ErrorKind::InvalidData);
    }

    fn focus(has_focus: bool) -> Event {
        Event::Seat(SeatEvent::Focus(FocusEvent { has_focus }))
    }

    #[test]
    fn given_key_event_when_written_and_read_then_equal() {
        let message = ServerMessage::Event(Event::Seat(SeatEvent::Key(KeyEvent {
            code: KeyCode(30),
            change: KeyChange::Repeated { typed: Some('A') },
            unmodified_character: Some('a'),
            modifiers: Modifiers {
                is_shift_down: true,
                ..Modifiers::default()
            },
            serial: InputSerial(1),
        })));
        let mut bytes = Vec::new();
        write_message(&mut bytes, &message).unwrap();

        let read = read_message::<ServerMessage>(&mut Cursor::new(bytes)).unwrap();

        assert_eq!(read, Some(message));
    }

    #[test]
    fn given_events_around_response_when_called_then_events_stay_in_sequence() {
        let (client, server) = UnixStream::pair().unwrap();
        let finished = || Response::Window(WindowResponse::Finish(FinishResponse {}));
        for message in [
            ServerMessage::Event(focus(true)),
            ServerMessage::Event(focus(false)),
            ServerMessage::Response(finished()),
            ServerMessage::Event(focus(true)),
        ] {
            write_message(&mut &server, &message).unwrap();
        }
        let mut connection = Connection::new(client);
        let request = Request::Window(WindowRequest::Finish(FinishRequest { fence: 0 }));

        let response = connection.call(&request).unwrap();

        assert_eq!(response, finished());
        assert_eq!(connection.next_event().unwrap(), focus(true));
        assert_eq!(connection.next_event().unwrap(), focus(false));
        assert_eq!(connection.take_queued_event(), None);
        assert_eq!(connection.next_event().unwrap(), focus(true));
    }

    #[test]
    fn given_copy_of_descriptor_when_connection_dropped_then_stream_ends() {
        let (client, server) = UnixStream::pair().unwrap();
        let _copy_of_child = client.try_clone().unwrap();
        // Without the timeout, a stream that stays open would block the test forever.
        server
            .set_read_timeout(Some(Duration::from_millis(100)))
            .unwrap();

        drop(Connection::new(client));

        assert_eq!(read_message::<Request>(&mut &server).unwrap(), None);
    }

    #[test]
    fn given_hidden_around_response_when_other_events_retained_then_only_later_hidden_stays() {
        let (client, server) = UnixStream::pair().unwrap();
        let hidden = || Event::Layer(LayerEvent::Hidden(HiddenEvent {}));
        for message in [
            ServerMessage::Event(focus(true)),
            ServerMessage::Event(hidden()),
            ServerMessage::Event(focus(false)),
            ServerMessage::Response(Response::Layer(LayerResponse::Show(ShowResponse {}))),
            ServerMessage::Event(hidden()),
        ] {
            write_message(&mut &server, &message).unwrap();
        }
        let mut connection = Connection::new(client);
        let request = Request::Layer(LayerRequest::Show(ShowRequest {}));
        connection.call(&request).unwrap();

        connection.retain_queued_events(|event| *event != hidden());

        assert_eq!(connection.take_queued_event(), Some(focus(true)));
        assert_eq!(connection.take_queued_event(), Some(focus(false)));
        assert_eq!(connection.take_queued_event(), None);
        assert_eq!(connection.next_event().unwrap(), hidden());
    }

    #[test]
    fn given_events_around_configure_when_next_configure_then_events_stay_in_sequence() {
        let (client, server) = UnixStream::pair().unwrap();
        let configured = |width| Event::Window(WindowEvent::Configure(configure(width)));
        let finished = Response::Window(WindowResponse::Finish(FinishResponse {}));
        for message in [
            ServerMessage::Event(focus(true)),
            ServerMessage::Event(configured(3)),
            ServerMessage::Response(finished),
            ServerMessage::Event(focus(false)),
            ServerMessage::Event(configured(5)),
        ] {
            write_message(&mut &server, &message).unwrap();
        }
        let mut connection = Connection::new(client);
        let request = Request::Window(WindowRequest::Finish(FinishRequest { fence: 0 }));
        connection.call(&request).unwrap();

        assert_eq!(connection.next_configure().unwrap(), configure(3));
        assert_eq!(connection.next_configure().unwrap(), configure(5));
        assert_eq!(connection.next_event().unwrap(), focus(true));
        assert_eq!(connection.next_event().unwrap(), focus(false));
        assert_eq!(connection.take_queued_event(), None);
    }

    #[test]
    fn given_longest_clipboard_when_written_then_fits_into_message() {
        // JSON writes this character as `\u0001`, which is the longest form.
        let text = "\u{1}".repeat(MAX_CLIPBOARD_BYTES);
        let message = ServerMessage::Response(Response::Seat(SeatResponse::GetClipboard(
            GetClipboardResponse { text },
        )));

        write_message(&mut io::sink(), &message).unwrap();
    }

    #[test]
    fn given_event_before_response_when_called_on_stream_then_response() {
        let (client, server) = UnixStream::pair().unwrap();
        let finished = || Response::Window(WindowResponse::Finish(FinishResponse {}));
        for message in [
            ServerMessage::Event(focus(true)),
            ServerMessage::Response(finished()),
        ] {
            write_message(&mut &server, &message).unwrap();
        }
        let request = Request::Window(WindowRequest::Finish(FinishRequest { fence: 0 }));

        assert_eq!(call(&client, &request).unwrap(), finished());
    }
}
