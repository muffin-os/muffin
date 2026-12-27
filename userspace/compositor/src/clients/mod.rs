//! This module holds the clients of the compositor. The socket thread reads
//! their requests, and the main thread answers them.

mod outbox;
mod socket;
mod window;

use std::collections::BTreeMap;
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::Arc;

use compositor_protocol::{Request, Response};
use compositor_scene::Screen;

use self::outbox::Outbox;
pub use self::socket::SocketReader;
use self::window::Window;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ClientId(u64);

pub enum ClientEvent {
    Connected {
        client: ClientId,
        stream: Arc<UnixStream>,
    },
    Request {
        client: ClientId,
        request: Request,
    },
    ReadingEnded(ClientId),
}

struct SizeAndPosition(Rect);

impl fmt::Display for SizeAndPosition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.0;
        write!(f, "{width}x{height} at ({x},{y})")
    }
}

struct Client {
    outbox: Outbox,
    window: Option<Window>,
}

impl Client {
    fn serve(&mut self, request: Request, screen: &mut Screen, is_probing: bool) -> io::Result<()> {
        let Answer { response, fd } = match request {
            Request::Window(request) => {
                window::answer(&mut self.window, request, screen, is_probing)?
            }
        };
        self.outbox.push_response(response);
        if let Some(fd) = fd {
            self.outbox.push_fd(fd)?;
        }
        Ok(())
    }
}

/// This is the table of the connected clients.
pub struct Clients {
    clients: BTreeMap<ClientId, Client>,
    /// This has the id of each client whose surface is a layer surface.
    layers: Layers<ClientId>,
    /// This has the id of each client whose surface is an open popup.
    popups: Popups<ClientId>,
    windows: WindowManager,
    /// This window covers the full screen.
    full_screen: Option<ClientId>,
    frames: Frames,
    /// This has the snapshot, the status values, and the subscribers of the `shell` area.
    shell: Shell<ClientId>,
    seat: Seat<ClientId>,
    /// These keys come after the activation of a hidden layer surface, or after the start of a
    /// program.
    waiting_keys: WaitingKeys<ClientId>,
    /// All clients share this text.
    clipboard: String,
    is_probing: bool,
}

impl Clients {
    pub fn new(is_probing: bool) -> Self {
        Self {
            clients: BTreeMap::new(),
            is_probing,
        }
    }

    /// An error in the answer to a request ends only that client, also when
    /// the screen causes the error. This function returns an error when the
    /// screen fails to remove the window of a client that ends.
    pub fn handle(&mut self, event: ClientEvent, screen: &mut Screen) -> io::Result<()> {
        match event {
            ClientEvent::Connected { client, stream } => {
                self.clients.insert(
                    client,
                    Client {
                        outbox: Outbox::new(stream),
                        window: None,
                    },
                );
                Ok(())
            }
            ClientEvent::Request { client, request } => match self.serve(client, request, screen) {
                Ok(()) => Ok(()),
                Err(e) => self.disconnect(client, &e, screen),
            },
            ClientEvent::ReadingEnded(client) => self.remove(client, screen),
        }
    }

    /// This function returns the client `id`, whose request [`Clients::serve`] answers now.
    fn client_mut(&mut self, id: ClientId) -> &mut Client {
        self.clients
            .get_mut(&id)
            .expect("the client stays connected until its request has an answer")
    }

    fn serve(&mut self, id: ClientId, request: Request, screen: &mut Screen) -> io::Result<()> {
        // The socket thread can still send requests of a client that we disconnected.
        if !self.clients.contains_key(&id) {
            return Ok(());
        }
        match request {
            Request::Window(request) => self.serve_window(id, request, screen),
            Request::Layer(request) => self.serve_layer(id, request, screen),
            Request::Popup(request) => self.serve_popup(id, request, screen),
            Request::Shell(request) => {
                self.serve_shell(id, request, screen);
                Ok(())
            }
            Request::Seat(request) => {
                let response = client.serve_seat(request, &mut self.clipboard)?;
                let is_config_changed = matches!(response, SeatResponse::NotifyConfigChanged(_));
                client.outbox.push_response(Response::Seat(response));
                if is_config_changed {
                    self.reload_config(screen)?;
                    self.send_config_changed();
                }
                Ok(())
            }
        }
    }

    /// This function reads the settings and the theme again and obeys each change.
    fn reload_config(&mut self, screen: &mut Screen) -> io::Result<()> {
        let config = Config::load();
        if config == *self.windows.config() {
            return Ok(());
        }
        select_keyboard_layout(&mut self.seat, &config);
        screen
            .scene_mut()
            .set_background_color(config.desktop_argb())
            .map_err(gfx_error)?;
        screen
            .set_cursor_look(cursor_look(&config))
            .map_err(gfx_error)?;
        self.frames.set_config(&config, screen);
        for window in self.clients.values_mut().filter_map(Client::window_mut) {
            window.set_frame_sizes(self.frames.sizes());
        }
        self.windows.set_config(config);
        self.update_screen(screen);
        Ok(())
    }

    fn send_config_changed(&mut self) {
        for client in self.clients.values_mut() {
            client
                .outbox
                .push_event(Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})));
        }
    }

    /// This function obeys a change of the surfaces and the effects of the window
    /// management. It gives each surface its place and tells the seat. The change is on the
    /// screen after the next [`Clients::advance_fades`].
    fn update_screen(&mut self, screen: &mut Screen) {
        loop {
            self.apply_effects(screen);
            self.arrange(screen);
            // A new work area gives the windows new places.
            if !self.windows.has_effects() {
                break;
            }
        }
        let surfaces = ClientSurfaces::new(&self.clients, &self.layers, &self.popups, screen);
        let events = self.seat.surfaces_changed(&surfaces);
        self.send(events);
        self.keyboard_changed();
        self.track_pointer(false, screen);
    }

    /// This function tells the window management what is below the pointer.
    fn track_pointer(&mut self, has_moved: bool, screen: &Screen) {
        // Each button belongs to the place of its press, and a press does not change the
        // cursor.
        if self.seat.pointer().buttons().is_any_down() && !self.windows.holds_pointer() {
            return;
        };
        match client.serve(request, screen, self.is_probing) {
            Ok(()) => Ok(()),
            Err(e) => self.disconnect(id, &e, screen),
        }
    }

    /// This function writes the messages for which the streams of the clients
    /// have space. A client that fails ends.
    pub fn flush(&mut self, screen: &mut Screen) -> io::Result<()> {
        while let Some((id, e)) = self
            .clients
            .iter_mut()
            .find_map(|(&id, client)| Some((id, client.outbox.flush().err()?)))
        {
            self.disconnect(id, &e, screen)?;
        }
    }

    pub fn has_unsent_messages(&self) -> bool {
        self.clients
            .values()
            .any(|client| !client.outbox.is_empty())
    }

    fn disconnect(&mut self, id: ClientId, e: &io::Error, screen: &mut Screen) -> io::Result<()> {
        println!("compositor: client error {e}");
        if let Some(client) = self.clients.get(&id) {
            client.outbox.shut_down();
        }
        self.remove(id, screen)
    }

    /// This function removes a client and its window. It has no effect after
    /// the first call for `id`.
    fn remove(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        match self.clients.remove(&id).and_then(|client| client.window) {
            Some(window) => window.close(screen, self.is_probing),
            None => Ok(()),
        }
    }
}
