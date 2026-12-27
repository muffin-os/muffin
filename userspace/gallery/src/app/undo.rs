use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex, PoisonError};
use std::{mem, thread};

use muffin_notify::{Notification, Notifier};

pub const UNDO_LABEL: &str = "Undo";

pub type SendOffer = dyn FnMut(Notification) -> Box<dyn UndoOffer>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    Undo,
    NotificationRefused,
    Disconnected,
}

/// A notification with the action `Undo`. After the drop, the action has no effect.
pub trait UndoOffer {
    /// Does not wait. `None` means that there is no reply yet.
    fn take_reply(&mut self) -> Option<Reply>;
}

/// An offer that the notifications client of the system shows.
pub struct SystemOffer {
    replies: Receiver<Reply>,
    connection: Arc<Mutex<Connection>>,
}

#[derive(Default)]
enum Connection {
    #[default]
    NotOpen,
    Open(UnixStream),
    OfferDropped,
}

impl SystemOffer {
    /// Does not wait. A thread shows the notification and waits for the reply. The drop of the
    /// offer ends that thread.
    #[must_use]
    pub fn send(notification: Notification) -> Self {
        let (sender, replies) = mpsc::channel();
        let connection = Arc::new(Mutex::new(Connection::default()));
        let thread_connection = Arc::clone(&connection);
        thread::spawn(move || {
            if let Some(reply) = show_and_wait_for_reply(notification, &thread_connection) {
                // This fails only after the drop of the offer, and then nobody needs the reply.
                let _ = sender.send(reply);
            }
        });
        Self {
            replies,
            connection,
        }
    }
}

impl UndoOffer for SystemOffer {
    fn take_reply(&mut self) -> Option<Reply> {
        match self.replies.try_recv() {
            Ok(reply) => Some(reply),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Reply::Disconnected),
        }
    }
}

impl Drop for SystemOffer {
    fn drop(&mut self) {
        let mut connection = self
            .connection
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Connection::Open(stream) = mem::replace(&mut *connection, Connection::OfferDropped) {
            // The thread waits for the user in a read of this stream, and the shutdown ends that
            // read. It fails only for a stream that is already without a connection.
            let _ = stream.shutdown(Shutdown::Both);
        }
    }
}

fn show_and_wait_for_reply(
    notification: Notification,
    connection: &Mutex<Connection>,
) -> Option<Reply> {
    let Ok(mut notifier) = Notifier::open() else {
        return Some(Reply::NotificationRefused);
    };
    let Ok(stream) = notifier.stream().try_clone() else {
        return Some(Reply::NotificationRefused);
    };
    {
        let mut connection = connection.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*connection, Connection::OfferDropped) {
            return None;
        }
        *connection = Connection::Open(stream);
    }
    if notifier.show(notification).is_err() {
        return Some(Reply::NotificationRefused);
    }
    // The connection has one notification, so each event is about it.
    notifier.next_event().ok().map(|_| Reply::Undo)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn given_thread_that_ends_without_a_reply_when_reply_taken_then_disconnected() {
        let (sender, replies) = mpsc::channel();
        let mut offer = SystemOffer {
            replies,
            connection: Arc::default(),
        };
        assert_eq!(offer.take_reply(), None);
        drop(sender);
        assert_eq!(offer.take_reply(), Some(Reply::Disconnected));
    }
}
