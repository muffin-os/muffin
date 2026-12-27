use std::collections::VecDeque;
use std::ffi::c_int;
use std::io;
use std::net::Shutdown;
use std::os::unix::io::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Duration;

use compositor_protocol::{Event, Response, ServerMessage, write_message};
use kernel_abi::{IoVec, MsgHdr, PollEvents, PollFd};

use crate::errno_error;

const MAX_WAITING_ITEMS: usize = 1024;

enum Item {
    Message(ServerMessage),
    Fd(OwnedFd),
}

pub struct Outbox {
    stream: Arc<UnixStream>,
    waiting: VecDeque<Item>,
    unsent_bytes: VecDeque<u8>,
}

impl Outbox {
    pub fn new(stream: Arc<UnixStream>) -> Self {
        Self {
            stream,
            waiting: VecDeque::new(),
            unsent_bytes: VecDeque::new(),
        }
    }

    /// The caller adds the response before each event that the request causes. A client that
    /// uses `compositor_protocol::call` loses the events that arrive before the response.
    pub fn push_response(&mut self, response: Response) {
        self.waiting
            .push_back(Item::Message(ServerMessage::Response(response)));
    }

    /// The outbox keeps its own duplicate of `fd`, so the caller can close `fd` at once.
    pub fn push_response_with_fd(&mut self, response: Response, fd: c_int) -> io::Result<()> {
        let duplicate = muffin_sys::dupfd(fd, 0).map_err(|e| errno_error("dupfd", e))?;
        // SAFETY: `dupfd` returns a new descriptor that has no other owner.
        let duplicate = unsafe { OwnedFd::from_raw_fd(duplicate) };
        self.push_response(response);
        self.waiting.push_back(Item::Fd(duplicate));
        Ok(())
    }

    pub fn push_event(&mut self, event: Event) {
        // A slow client would otherwise get each old state, for example each old position of the
        // pointer, before the current one.
        if let Some(Item::Message(ServerMessage::Event(last))) = self.waiting.back_mut()
            && event.replaces(last)
        {
            *last = event;
            return;
        }
        self.waiting
            .push_back(Item::Message(ServerMessage::Event(event)));
    }

    pub fn is_empty(&self) -> bool {
        self.waiting.is_empty() && self.unsent_bytes.is_empty()
    }

    /// Does not block. After an error, the caller must disconnect the client.
    pub fn flush(&mut self) -> io::Result<()> {
        // A client that does not read must not stop the other clients, so we write only what
        // fits into the stream.
        while !self.is_empty() && self.has_space()? {
            self.write_next()?;
        }
        if self.waiting.len() > MAX_WAITING_ITEMS {
            return Err(io::Error::other("the client does not read its messages"));
        }
        Ok(())
    }

    pub fn shut_down(&self) {
        // The socket thread also has the stream, so a drop of the outbox does not close it.
        // The shutdown wakes that thread, which then drops its side.
        if let Err(e) = self.stream.shutdown(Shutdown::Both) {
            println!("compositor: shutdown error {e}");
        }
    }

    fn has_space(&self) -> io::Result<bool> {
        let mut fds = [PollFd::new(self.stream.as_raw_fd(), PollEvents::OUT)];
        muffin_sys::poll(&mut fds, Some(Duration::ZERO)).map_err(|e| errno_error("poll", e))?;
        Ok(fds[0].revents.contains(PollEvents::OUT))
    }

    fn write_next(&mut self) -> io::Result<()> {
        // Only this thread writes to the stream. Thus the space that
        // `has_space` saw stays, and the write does not block.
        if self.unsent_bytes.is_empty() {
            match self.waiting.pop_front() {
                Some(Item::Message(message)) => write_message(&mut self.unsent_bytes, &message)?,
                Some(Item::Fd(fd)) => {
                    return muffin_sys::send_fd(self.stream.as_raw_fd(), fd.as_raw_fd())
                        .map_err(|e| errno_error("send_fd", e));
                }
                None => return Ok(()),
            }
        }
        let (contiguous, _) = self.unsent_bytes.as_slices();
        let sent_byte_count = send_part(&self.stream, contiguous)?;
        self.unsent_bytes.drain(..sent_byte_count);
        Ok(())
    }
}

fn send_part(stream: &UnixStream, bytes: &[u8]) -> io::Result<usize> {
    // We use `sendmsg`, because a `write` call blocks until the stream has all
    // bytes. `sendmsg` returns when the stream is full.
    let iov = IoVec {
        base: bytes.as_ptr() as usize,
        len: bytes.len(),
    };
    let msg = MsgHdr::new(&iov, &mut []);
    // SAFETY: `bytes`, `iov` and `msg` live for the whole call, and `msg` has no
    // control buffer.
    unsafe { muffin_sys::sendmsg_raw(stream.as_raw_fd(), &msg, 0) }
        .map_err(|e| errno_error("sendmsg", e))
}
