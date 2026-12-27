use std::io::{self, Read};
use std::net::Shutdown;
use std::os::fd::{AsFd, AsRawFd, BorrowedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;
use std::{iter, slice};

use compositor_protocol::write_message;
use kernel_abi::{IoVec, MsgHdr, PollEvents, PollFd};
use muffin_notify::{
    Event, Notification, NotificationId, Request, Response, SOCKET_PATH, ServerMessage,
};
use muffin_sys::EINTR;
use notifications_core::center::ConnectionId;
use notifications_core::inbox::Inbox;

use crate::NAME;

const READ_BUFFER_BYTES: usize = 4096;

pub enum ConnectionEvent {
    NotificationArrived(ConnectionId, Notification),
    Ended(ConnectionId),
}

pub struct Server {
    listener: UnixListener,
    connections: Vec<Connection>,
    last_id: u64,
}

impl Server {
    pub fn bind() -> io::Result<Self> {
        Ok(Self {
            listener: UnixListener::bind(SOCKET_PATH)?,
            connections: Vec::new(),
            last_id: 0,
        })
    }

    /// One of the streams is readable when [`Self::receive_pending_events`] has work.
    pub fn streams(&self) -> Vec<BorrowedFd<'_>> {
        let connections = self.connections.iter().map(|connection| &connection.stream);
        iter::once(self.listener.as_fd())
            .chain(connections.map(AsFd::as_fd))
            .collect()
    }

    pub fn receive_pending_events(&mut self) -> io::Result<Vec<ConnectionEvent>> {
        let mut fds: Vec<_> = self
            .streams()
            .iter()
            .map(|stream| PollFd::new(stream.as_raw_fd(), PollEvents::IN))
            .collect();
        poll_without_wait(&mut fds)?;
        fds.retain(|fd| !fd.revents.is_empty());
        let is_ready = |stream: &dyn AsRawFd| fds.iter().any(|fd| fd.fd == stream.as_raw_fd());

        let mut events = Vec::new();
        self.connections.retain_mut(|connection| {
            if !is_ready(&connection.stream) {
                return true;
            }
            let state = connection.receive(&mut events);
            if state == StreamState::Ended {
                events.push(ConnectionEvent::Ended(connection.id));
            }
            state == StreamState::Open
        });
        if is_ready(&self.listener) {
            self.accept();
        }
        Ok(events)
    }

    fn accept(&mut self) {
        match self.listener.accept() {
            Ok((stream, _)) => {
                self.last_id += 1;
                self.connections.push(Connection {
                    id: ConnectionId(self.last_id),
                    stream,
                    inbox: Inbox::default(),
                });
            }
            // The application can end before we accept its connection. The other applications still
            // need the client.
            Err(e) => println!("{NAME}: accept error {e}"),
        }
    }

    pub fn respond(&self, connection: ConnectionId, id: NotificationId) {
        self.send(connection, ServerMessage::Response(Response::Show(id)));
    }

    pub fn send_action(&self, connection: ConnectionId, id: NotificationId) {
        self.send(connection, ServerMessage::Event(Event::ActionActivated(id)));
    }

    fn send(&self, connection_id: ConnectionId, message: ServerMessage) {
        let mut connections = self.connections.iter();
        let Some(connection) = connections.find(|connection| connection.id == connection_id) else {
            return;
        };
        if let Err(e) = connection.send(message) {
            println!("{NAME}: client error {e}");
            // The next `receive_pending_events` sees the end of the stream and removes the
            // connection.
            connection.shut_down();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StreamState {
    Open,
    Ended,
}

struct Connection {
    id: ConnectionId,
    stream: UnixStream,
    inbox: Inbox,
}

impl Drop for Connection {
    fn drop(&mut self) {
        // An application that this client started during the connection has a copy of the
        // descriptor, because the kernel does not implement close-on-exec. The shutdown ends the
        // stream for each copy.
        self.shut_down();
    }
}

impl Connection {
    fn receive(&mut self, events: &mut Vec<ConnectionEvent>) -> StreamState {
        self.read_ready_stream(events).unwrap_or_else(|e| {
            println!("{NAME}: client error {e}");
            StreamState::Ended
        })
    }

    fn read_ready_stream(&mut self, events: &mut Vec<ConnectionEvent>) -> io::Result<StreamState> {
        let mut buffer = [0; READ_BUFFER_BYTES];
        let byte_count = self.stream.read(&mut buffer)?;
        self.inbox.push(&buffer[..byte_count]);
        while let Some(Request::Show(notification)) = self.inbox.next_request()? {
            events.push(ConnectionEvent::NotificationArrived(self.id, notification));
        }
        Ok(if byte_count == 0 {
            StreamState::Ended
        } else {
            StreamState::Open
        })
    }

    fn send(&self, message: ServerMessage) -> io::Result<()> {
        let mut bytes = Vec::new();
        write_message(&mut bytes, &message)?;
        // An application that does not read its messages must not stop the client, so a message for
        // which the stream has no space is an error.
        if self.send_bytes_that_fit(&bytes)? == bytes.len() {
            Ok(())
        } else {
            Err(io::Error::other(
                "the application does not read its messages",
            ))
        }
    }

    fn send_bytes_that_fit(&self, bytes: &[u8]) -> io::Result<usize> {
        let mut fd = PollFd::new(self.stream.as_raw_fd(), PollEvents::OUT);
        poll_without_wait(slice::from_mut(&mut fd))?;
        if fd.revents.is_empty() {
            return Ok(0);
        }
        // On a stream with some space, `sendmsg` returns when the stream is full, but `write` waits
        // until the application reads the first bytes.
        let iov = IoVec {
            base: bytes.as_ptr() as usize,
            len: bytes.len(),
        };
        let msg = MsgHdr::new(&iov, &mut []);
        // SAFETY: `msg` names `iov`, and `iov` names all of `bytes`. The two live until the end of
        // this function. The control buffer of `msg` has the length zero.
        unsafe { muffin_sys::sendmsg_raw(fd.fd, &msg, 0) }
            .map_err(|e| io::Error::other(format!("sendmsg {e:?}")))
    }

    fn shut_down(&self) {
        // This fails only for a stream that was never connected.
        let _ = self.stream.shutdown(Shutdown::Both);
    }
}

fn poll_without_wait(fds: &mut [PollFd]) -> io::Result<()> {
    loop {
        match muffin_sys::poll(fds, Some(Duration::ZERO)) {
            Ok(_) => return Ok(()),
            Err(EINTR) => {}
            Err(e) => return Err(io::Error::other(format!("poll {e:?}"))),
        }
    }
}
