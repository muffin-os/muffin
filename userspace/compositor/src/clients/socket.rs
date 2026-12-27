use std::convert::Infallible;
use std::io;
use std::os::unix::io::AsRawFd;
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::Arc;

use compositor_protocol::read_message;
use kernel_abi::{PollEvents, PollFd};
use muffin_sys::EINTR;

use super::{ClientEvent, ClientId};
use crate::errno_error;

struct ClientReader {
    id: ClientId,
    stream: Arc<UnixStream>,
}

impl ClientReader {
    fn poll_fd(&self) -> PollFd {
        PollFd::new(self.stream.as_raw_fd(), PollEvents::IN)
    }

    fn read_event(&self) -> ClientEvent {
        match read_message(&mut &*self.stream) {
            Ok(Some(request)) => ClientEvent::Request {
                client: self.id,
                request,
            },
            Ok(None) => ClientEvent::ReadingEnded(self.id),
            Err(e) => {
                println!("compositor: client error {e}");
                ClientEvent::ReadingEnded(self.id)
            }
        }
    }
}

pub struct SocketReader {
    listener: UnixListener,
    clients: Vec<ClientReader>,
    next_client_id: u64,
}

impl SocketReader {
    pub fn new(listener: UnixListener) -> Self {
        Self {
            listener,
            clients: Vec::new(),
            next_client_id: 0,
        }
    }

    pub fn forward_events(
        mut self,
        send: impl Fn(ClientEvent) -> io::Result<()>,
    ) -> io::Result<Infallible> {
        let mut fds = Vec::new();
        loop {
            fds.clear();
            fds.push(PollFd::new(self.listener.as_raw_fd(), PollEvents::IN));
            fds.extend(self.clients.iter().map(ClientReader::poll_fd));
            match muffin_sys::poll(&mut fds, None) {
                Ok(_) => {}
                Err(EINTR) => continue,
                Err(e) => return Err(errno_error("poll", e)),
            }
            let (polled_listener, polled_clients) = (fds[0], &fds[1..]);

            if !polled_listener.revents.is_empty()
                && let Some(event) = self.accept()
            {
                send(event)?;
            }
            // We read from the back. `swap_remove` puts the last client at an
            // index that we already passed, so each lower index still agrees
            // with `polled_clients`.
            for (index, polled) in polled_clients.iter().enumerate().rev() {
                if polled.revents.is_empty() {
                    continue;
                }
                let event = self.clients[index].read_event();
                if let ClientEvent::ReadingEnded(_) = event {
                    self.clients.swap_remove(index);
                }
                send(event)?;
            }
        }
    }

    fn accept(&mut self) -> Option<ClientEvent> {
        let stream = match self.listener.accept() {
            Ok((stream, _)) => Arc::new(stream),
            Err(e) => {
                println!("compositor: accept error {e}");
                return None;
            }
        };
        let client = ClientId(self.next_client_id);
        self.next_client_id += 1;
        self.clients.push(ClientReader {
            id: client,
            stream: Arc::clone(&stream),
        });
        Some(ClientEvent::Connected { client, stream })
    }
}
