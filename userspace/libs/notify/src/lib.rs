//! This crate sends notifications to the user. The system client `notifications` keeps them
//! in its list and decides which of them are on the screen.
//!
//! ```ignore
//! let mut notifier = Notifier::open()?;
//! let id = notifier.show(Notification {
//!     title: "The note is in the bin".to_owned(),
//!     text: "Shopping list".to_owned(),
//!     source: Source {
//!         app_id: "notes".to_owned(),
//!         name: "Notes".to_owned(),
//!     },
//!     kind: NotificationKind::Success,
//!     is_critical: false,
//!     action_label: Some("Undo".to_owned()),
//!     cause: Cause::UserCommand,
//! })?;
//! let Event::ActionActivated(activated) = notifier.next_event()?;
//! if activated == id {
//!     restore_the_note();
//! }
//! ```
//!
//! # Messages
//!
//! Each message is one frame of `compositor_protocol` on the stream socket [`SOCKET_PATH`].
//! An application sends a [`Request`] and gets one [`Response`]. An [`Event`] can arrive at
//! any time, also between a request and its response.

use std::collections::VecDeque;
use std::io;
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::thread::sleep;
use std::time::Duration;

use compositor_protocol::{read_message, write_message};
use serde::{Deserialize, Serialize};

pub const SOCKET_PATH: &str = "/var/run/notifications.sock";

const MAX_CONNECT_ATTEMPTS: u32 = 50;
const CONNECT_RETRY_DELAY: Duration = Duration::from_millis(100);

/// The id is unique while the notifications client runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct NotificationId(pub u64);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Notification {
    /// The design keeps the title shorter than 40 characters.
    pub title: String,
    /// The text is one line. The client cuts a line that is too long.
    pub text: String,
    pub source: Source,
    pub kind: NotificationKind,
    /// The time limit and the quiet mode do not apply to a critical notification. It still waits
    /// for a free position on the screen.
    pub is_critical: bool,
    /// The label is a verb, for example `Undo`. Without a label, the notification has no action
    /// button.
    pub action_label: Option<String>,
    pub cause: Cause,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    /// This is the name of the file in `/usr/share/applications/` without `.yaml`. The windows of
    /// the application have the same id. A click on the notification opens this application.
    pub app_id: String,
    pub name: String,
}

/// The kind selects the icon and its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotificationKind {
    Danger,
    Warning,
    Success,
    Info,
    MessageFromPerson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Cause {
    /// The notification appears without a fade.
    UserCommand,
    /// The notification appears with a fade, if the setting `Reduce motion` is off.
    BackgroundEvent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
    Show(Notification),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Response {
    Show(NotificationId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    /// The notification closed at the same time.
    ActionActivated(NotificationId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ServerMessage {
    Response(Response),
    Event(Event),
}

/// The user can activate the actions of the notifications only while their `Notifier` exists.
/// The notifications stay after it drops.
pub struct Notifier {
    stream: UnixStream,
    events_before_response: VecDeque<Event>,
}

impl Notifier {
    /// Connects to [`SOCKET_PATH`]. Tries again for about five seconds, because the
    /// notifications client can start after the application.
    pub fn open() -> io::Result<Self> {
        let mut attempt = 1;
        loop {
            match UnixStream::connect(SOCKET_PATH) {
                Ok(stream) => return Ok(Self::new(stream)),
                Err(e) if attempt == MAX_CONNECT_ATTEMPTS => return Err(e),
                Err(_) => {
                    attempt += 1;
                    sleep(CONNECT_RETRY_DELAY);
                }
            }
        }
    }

    fn new(stream: UnixStream) -> Self {
        Self {
            stream,
            events_before_response: VecDeque::new(),
        }
    }

    /// Returns before the notification is on the screen.
    pub fn show(&mut self, notification: Notification) -> io::Result<NotificationId> {
        write_message(&mut &self.stream, &Request::Show(notification))?;
        loop {
            match self.read()? {
                ServerMessage::Response(Response::Show(id)) => return Ok(id),
                ServerMessage::Event(event) => self.events_before_response.push_back(event),
            }
        }
    }

    /// Blocks until an event arrives.
    pub fn next_event(&mut self) -> io::Result<Event> {
        if let Some(event) = self.events_before_response.pop_front() {
            return Ok(event);
        }
        match self.read()? {
            ServerMessage::Event(event) => Ok(event),
            ServerMessage::Response(response) => Err(io::Error::other(format!(
                "response without a request {response:?}"
            ))),
        }
    }

    /// A shutdown of a clone of this stream ends a [`Notifier::next_event`] that blocks.
    pub fn stream(&self) -> &UnixStream {
        &self.stream
    }

    fn read(&self) -> io::Result<ServerMessage> {
        read_message(&mut &self.stream)?
            .ok_or_else(|| io::Error::other("the notifications client closed the connection"))
    }
}

impl Drop for Notifier {
    fn drop(&mut self) {
        // A program that the application started during the connection has a copy of the
        // descriptor, because the kernel does not implement close-on-exec. The shutdown ends
        // the stream for each copy. It fails only when the stream has no peer, and then there
        // is nothing to end.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn notification() -> Notification {
        Notification {
            title: "The note is in the bin".to_owned(),
            text: "Shopping list".to_owned(),
            source: Source {
                app_id: "notes".to_owned(),
                name: "Notes".to_owned(),
            },
            kind: NotificationKind::Success,
            is_critical: false,
            action_label: Some("Undo".to_owned()),
            cause: Cause::UserCommand,
        }
    }

    #[test]
    fn given_event_before_response_when_shown_then_id_and_event_in_sequence() {
        let (application, client) = UnixStream::pair().unwrap();
        let events = [1, 2].map(|id| Event::ActionActivated(NotificationId(id)));
        for message in [
            ServerMessage::Event(events[0]),
            ServerMessage::Response(Response::Show(NotificationId(3))),
            ServerMessage::Event(events[1]),
        ] {
            write_message(&mut &client, &message).unwrap();
        }
        let mut notifier = Notifier::new(application);

        let id = notifier.show(notification()).unwrap();

        assert_eq!(id, NotificationId(3));
        assert_eq!(notifier.next_event().unwrap(), events[0]);
        assert_eq!(notifier.next_event().unwrap(), events[1]);
        let request = read_message(&mut &client).unwrap();
        assert_eq!(request, Some(Request::Show(notification())));
    }

    #[test]
    fn given_copy_of_the_descriptor_when_notifier_drops_then_stream_ends() {
        let (application, client) = UnixStream::pair().unwrap();
        let _copy_of_child = application.try_clone().unwrap();

        drop(Notifier::new(application));

        assert_eq!(read_message::<Request>(&mut &client).unwrap(), None);
    }

    #[test]
    fn given_client_that_ends_when_event_awaited_then_error() {
        let (application, client) = UnixStream::pair().unwrap();
        let mut notifier = Notifier::new(application);

        drop(client);

        assert!(notifier.next_event().is_err());
    }
}
