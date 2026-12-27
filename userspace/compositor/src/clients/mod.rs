mod frame;
mod layer;
mod opened_surface;
mod outbox;
mod popup;
mod socket;
mod surface;
mod window;

use std::collections::BTreeMap;
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Instant;

use compositor_cursor::Cursor;
use compositor_cursor::pointer::Pointer;
use compositor_layers::Layers;
use compositor_popups::Popups;
use compositor_protocol::layer::{HiddenEvent, LayerEvent};
use compositor_protocol::seat::{
    ConfigChangedEvent, CursorShape, GetClipboardRequest, GetClipboardResponse,
    MAX_CLIPBOARD_BYTES, NotifyConfigChangedRequest, NotifyConfigChangedResponse, SeatEvent,
    SeatRequest, SeatResponse, SetClipboardRequest, SetClipboardResponse, SetCursorRequest,
    SetCursorResponse,
};
use compositor_protocol::window::{ConfigureEvent, WindowEvent, WindowRequest};
use compositor_protocol::{Event, Request, Response};
use compositor_scene::stack::{SurfaceId, SurfaceStack};
use compositor_scene::{CursorLook, Screen};
use compositor_seat::{
    Awaited, Dismissed, FramePart, PointerTarget, Routing, Seat, Surfaces, WaitingKeys,
};
use compositor_shell::Shell;
use compositor_wm::{Config, PointerPlace, ShortcutUse, WindowManager};
use egui_muffin::WindowRect;
use gfx::backend::virtio::VirtioTexture;

use self::outbox::Outbox;
pub use self::socket::SocketReader;
use self::surface::ClientSurface;
use self::window::Window;
use crate::gfx_error;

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
    top_level: Option<TopLevel>,
    /// The cursor has this shape while the pointer is on the surface.
    cursor_shape: CursorShape,
}

impl Client {
    fn new(stream: Arc<UnixStream>) -> Self {
        Self {
            outbox: Outbox::new(stream),
            opened_surface: None,
            has_opened_window: false,
            cursor_shape: CursorShape::default(),
        }
    }

    fn open_surface(&mut self, opened: OpenedSurface) {
        self.has_opened_window |= opened.window().is_some();
        self.push_configure(opened.surface().configure_event());
        self.opened_surface = Some(opened);
    }

    fn surface(&self) -> Option<&ClientSurface> {
        self.opened_surface.as_ref().map(OpenedSurface::surface)
    }

    fn push_configure(&mut self, configure: ConfigureEvent) {
        self.outbox
            .push_event(Event::Window(WindowEvent::Configure(configure)));
    }

    fn window(&self) -> Option<&Window> {
        self.opened_surface.as_ref()?.window()
    }

    fn serve_window(
        &mut self,
        request: WindowRequest,
        work_area: Rect,
        screen: &mut Screen,
        is_probing: bool,
    ) -> io::Result<Option<SurfaceChange>> {
        let Answer {
            response,
            fd,
            event,
            change,
        } = window::answer(&mut self.top_level, request, work_area, screen, is_probing)?;
        self.outbox.push_response(response);
        if let Some(fd) = fd {
            self.outbox.push_fd(fd)?;
        }
        if let Some(event) = event {
            self.outbox.push_event(event);
        }
        Ok(change)
    }

    fn serve_seat(
        &mut self,
        request: SeatRequest,
        clipboard: &mut String,
    ) -> io::Result<SeatResponse> {
        Ok(match request {
            SeatRequest::SetCursor(SetCursorRequest { shape }) => {
                self.cursor_shape = shape;
                SeatResponse::SetCursor(SetCursorResponse {})
            }
            SeatRequest::SetClipboard(SetClipboardRequest { text }) => {
                if text.len() > MAX_CLIPBOARD_BYTES {
                    return Err(io::Error::other("the clipboard text is too long"));
                }
                *clipboard = text;
                SeatResponse::SetClipboard(SetClipboardResponse {})
            }
            SeatRequest::GetClipboard(GetClipboardRequest {}) => {
                SeatResponse::GetClipboard(GetClipboardResponse {
                    text: clipboard.clone(),
                })
            }
            SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {}) => {
                SeatResponse::NotifyConfigChanged(NotifyConfigChangedResponse {})
            }
        })
    }
}

struct ClientSurfaces<'a> {
    clients: &'a BTreeMap<ClientId, Client>,
    layers: &'a Layers<ClientId>,
    popups: &'a Popups<ClientId>,
    stack: &'a SurfaceStack<VirtioTexture>,
}

impl<'a> ClientSurfaces<'a> {
    fn new(
        clients: &'a BTreeMap<ClientId, Client>,
        layers: &'a Layers<ClientId>,
        popups: &'a Popups<ClientId>,
        screen: &'a Screen,
    ) -> Self {
        Self {
            clients,
            layers,
            popups,
            stack: screen.scene().surfaces(),
        }
    }

    fn owner_of_buffer(&self, buffer: &SurfaceId) -> Option<ClientId> {
        let owns = |client: &Client| {
            client
                .surface()
                .is_some_and(|surface| surface.is_finished_buffer(buffer))
        };
        self.clients
            .iter()
            .find_map(|(&id, client)| owns(client).then_some(id))
    }
}

impl Surfaces for ClientSurfaces<'_> {
    type Id = ClientId;

    fn at(&self, screen_position: (u32, u32)) -> Option<PointerTarget<ClientId>> {
        if let Some(client) = self.owner(self.stack.input_at(screen_position)?) {
            return Some(PointerTarget::Surface(client));
        }
        // The last buffer of a client can be smaller than its new content area.
        match self.window_with_frame_at(position)? {
            (client, window, FramePart::EmptyContent) if window.surface().has_finished_buffer() => {
                Some(client)
            }
            _ => None,
        }
    }

    fn origin_on_screen(&self, id: ClientId) -> (u32, u32) {
        self.clients[&id]
            .surface()
            .expect("the seat knows only a client with a surface")
            .origin()
    }

    fn is_window(&self, id: ClientId) -> bool {
        window_of(self.clients, id).is_some()
    }

    fn top_window(&self) -> Option<ClientId> {
        self.clients
            .iter()
            .filter_map(|(&id, client)| Some((client.window()?.surface().rank(), id)))
            .max()
            .map(|(_, id)| id)
    }

    fn is_visible_layer(&self, id: ClientId) -> bool {
        self.layers.is_visible(id)
    }

    fn visible_layer_with_exclusive_keyboard(&self) -> Option<ClientId> {
        self.layers.surface_with_exclusive_keyboard()
    }

    fn popup_with_keyboard(&self) -> Option<ClientId> {
        self.popups.menu_with_keyboard()
    }

    fn popup_root(&self, id: ClientId) -> Option<ClientId> {
        self.popups.is_open(id).then(|| self.popups.root(id))
    }

    fn dismissed_by_press(&self, pressed: Option<ClientId>) -> Dismissed<ClientId> {
        // A popup on the launcher is a part of the launcher.
        let pressed_root = pressed.map(|surface| self.popups.root(surface));
        Dismissed {
            popup: self.popups.menu_to_close_on_press(pressed),
            layer: self
                .layers
                .surface_to_hide_on_press_outside()
                .filter(|&launcher| pressed_root != Some(launcher)),
        }
    }
}

pub struct Clients {
    clients: BTreeMap<ClientId, Client>,
    layers: Layers<ClientId>,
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
    clipboard: String,
    is_probing: bool,
}

impl Clients {
    pub fn new(screen: &Screen, config: Config, is_probing: bool) -> io::Result<Self> {
        let (width, height) = screen.size();
        let layers = Layers::new(width, height);
        let mut seat = Seat::new(Pointer::new(width, height));
        select_keyboard_layout(&mut seat, &config);
        Self {
            clients: BTreeMap::new(),
            work_area: layers.work_area(),
            layers,
            popups: Popups::new(width, height),
            seat,
            clipboard: String::new(),
            config,
            is_probing,
        }
    }

    pub fn pointer(&self) -> Pointer {
        self.seat.pointer()
    }

    pub fn cursor(&self) -> Cursor {
        let shape = self
            .seat
            .pointer_surface()
            .and_then(|id| self.clients.get(&id))
            .map_or_else(CursorShape::default, |client| client.cursor_shape);
        Cursor {
            position: self.seat.pointer().position(),
            shape: self.seat.is_cursor_visible().then_some(shape),
        }
    }

    /// This function puts the seat events of one input event into the outboxes
    /// of their clients. [`Clients::flush`] writes them. A press can close a popup and
    /// hide a layer surface. A key can wait for [`Clients::route_waiting_keys`].
    pub fn route_input(&mut self, event: libinput::Event, screen: &mut Screen) {
        if let libinput::Event::Key {
            state: KeyState::Pressed,
            ..
        } = event
        {
            self.frames.press_key();
        }
        if self.waiting_keys.end_at_super_or_button_press(event) {
            while let Some(key) = self.waiting_keys.pop_ready_key() {
                self.route_event(key, screen);
            }
        }
        if let Some(event) = self.waiting_keys.hold(event) {
            self.route_event(event, screen);
        }
    }

    /// This function routes the keys that waited for a surface, if the wait is over.
    pub fn route_waiting_keys(&mut self, now: Instant, screen: &mut Screen) {
        loop {
            let is_too_late = self.waiting_keys.deadline().is_some_and(|at| at <= now);
            match self.waiting_keys.awaited() {
                Some(Awaited::HiddenLayer(id)) if !self.can_take_keyboard_later(id, screen) => {
                    self.waiting_keys.end();
                }
                Some(Awaited::HiddenLayer(id)) if is_too_late => {
                    if let Some(options) = self.layers.options(id) {
                        println!(
                            "compositor: layer {} does not appear for the keys",
                            options.role.name()
                        );
                    }
                    self.waiting_keys.end();
                }
                Some(Awaited::NewWindow) if is_too_late => {
                    println!("compositor: no new window opens for the keys");
                    self.waiting_keys.end();
                }
                Some(_) | None => {}
            }
            let Some(key) = self.waiting_keys.pop_ready_key() else {
                return;
            };
            self.route_event(key, screen);
        }
    }

    /// This function returns `true` when the layer surface `id` is hidden and gets the
    /// keyboard at its next `Show`.
    fn can_take_keyboard_later(&self, id: ClientId, screen: &Screen) -> bool {
        let Some(options) = self.layers.options(id) else {
            return false;
        };
        if self.layers.is_visible(id) || self.layers.is_covered(id) {
            return false;
        }
        match options.keyboard_mode {
            KeyboardMode::Never => false,
            KeyboardMode::OnActivation => self.is_last_activated_when_visible(id, screen),
            KeyboardMode::Exclusive => true,
        }
    }

    fn route_event(&mut self, event: libinput::Event, screen: &mut Screen) {
        let has_moved = matches!(
            event,
            libinput::Event::Motion { .. } | libinput::Event::Position { .. }
        );
        let surfaces = ClientSurfaces::new(&self.clients, &self.layers, &self.popups, screen);
        let Routing { events, dismissed } =
            self.seat.route_input(event, &surfaces, &mut self.windows);
        self.send_seat_events(events);
        self.track_pointer(has_moved, screen);
        let used_shortcut = self.windows.take_used_shortcut();
        if dismissed.is_empty() && used_shortcut.is_none() && !self.windows.has_effects() {
            return;
        }
        if let Some(popup) = dismissed.popup {
            self.close_popups(popup, screen);
        }
        if let Some(layer) = dismissed.layer {
            self.dismiss_layer(layer, screen);
        }
        match used_shortcut {
            Some(ShortcutUse::WindowAction) => {
                // We apply the effects first, so that the seat knows the new focused window
                // when the keyboard goes back to the windows.
                self.apply_effects(screen);
                self.give_keyboard_to_windows(screen);
            }
            Some(ShortcutUse::Role(role)) => self.press_role_shortcut(role, screen),
            None => {}
        }
        self.update_screen(screen);
    }

    fn dismiss_layer(&mut self, id: ClientId, screen: &mut Screen) {
        self.hide_layer(id, screen);
        self.push_layer_event(id, LayerEvent::Hidden(HiddenEvent {}));
    }

    /// The user did an action with the windows. This function closes the overlays and ends
    /// the activation of each layer surface. Thus the windows have the keyboard again. It also
    /// ends the wait of the keys for a new window.
    fn give_keyboard_to_windows(&mut self, screen: &mut Screen) {
        // The activation ends first, so that no layer surface gets the keyboard for a short
        // time when an overlay closes.
        self.seat.end_all_activations();
        self.waiting_keys.end_wait_for(Awaited::NewWindow);
        self.close_overlays(screen);
    }

    /// This function closes the open menus and hides each surface with the exclusive
    /// keyboard.
    fn close_overlays(&mut self, screen: &mut Screen) {
        self.close_menus(screen);
        while let Some(id) = self.layers.surface_with_exclusive_keyboard() {
            self.dismiss_layer(id, screen);
        }
    }

    fn close_menus(&mut self, screen: &mut Screen) {
        while let Some(id) = self.popups.first_menu() {
            self.close_popups(id, screen);
        }
    }

    /// Fails only on an error of the screen while it closes the surface of a client that ends.
    /// Each other error ends only its client.
    pub fn handle(&mut self, event: ClientEvent, screen: &mut Screen) -> io::Result<()> {
        match event {
            ClientEvent::Connected { client, stream } => {
                self.clients.insert(
                    client,
                    Client {
                        outbox: Outbox::new(stream),
                        top_level: None,
                        cursor_shape: CursorShape::default(),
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
            Request::Seat(request) => self.serve_seat(id, request, screen),
        }
    }

    fn serve_seat(
        &mut self,
        id: ClientId,
        request: SeatRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        match request {
            SeatRequest::SetCursor(SetCursorRequest { shape }) => {
                self.client_mut(id)?.cursor_shape = shape;
                self.respond_seat(id, SeatResponse::SetCursor(SetCursorResponse {}));
            }
            SeatRequest::SetClipboard(SetClipboardRequest { text }) => {
                if text.len() > MAX_CLIPBOARD_BYTES {
                    return Err(io::Error::other("the clipboard text is too long"));
                }
                self.clipboard = text;
                self.respond_seat(id, SeatResponse::SetClipboard(SetClipboardResponse {}));
            }
            SeatRequest::GetClipboard(GetClipboardRequest {}) => {
                let response = GetClipboardResponse {
                    text: self.clipboard.clone(),
                };
                self.respond_seat(id, SeatResponse::GetClipboard(response));
            }
            SeatRequest::NotifyConfigChanged(NotifyConfigChangedRequest {}) => {
                let response = NotifyConfigChangedResponse {};
                self.respond_seat(id, SeatResponse::NotifyConfigChanged(response));
                self.reload_config(screen)?;
                self.send_config_changed();
            }
        }
        Ok(())
    }

    fn respond_seat(&mut self, id: ClientId, response: SeatResponse) {
        self.respond(id, Response::Seat(response));
    }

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
        match request {
            Request::Window(request) => {
                match client.serve_window(request, self.work_area, screen, self.is_probing)? {
                    Some(SurfaceChange::Updated) => self.update_screen(screen),
                    Some(SurfaceChange::Closed) => self.finish_close(id, screen),
                    None => Ok(()),
                }
            }
            Request::Layer(request) => self.serve_layer(id, request, screen),
            Request::Popup(request) => self.serve_popup(id, request, screen),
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
        if config == self.config {
            return Ok(());
        }
        select_keyboard_layout(&mut self.seat, &config);
        screen
            .scene_mut()
            .set_background(config.desktop_color())
            .map_err(gfx_error)?;
        screen
            .set_cursor_look(cursor_look(&config))
            .map_err(gfx_error)?;
        self.config = config;
        self.update_screen(screen)
    }

    fn send_config_changed(&mut self) {
        for client in self.clients.values_mut() {
            client
                .outbox
                .push_event(Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})));
        }
    }

    /// This function obeys a change of the surfaces: it moves the surfaces to their
    /// places, draws the changed parts of the screen, and tells the seat.
    fn update_screen(&mut self, screen: &mut Screen) -> io::Result<()> {
        self.arrange(screen)?;
        let surfaces = ClientSurfaces::new(&self.clients, &self.layers, &self.popups, screen);
        let events = self.seat.surfaces_changed(&surfaces);
        self.send(events);
        Ok(())
    }

    /// This function closes the surface that the client `id` has.
    fn close_surface(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        let opened = self
            .clients
            .get_mut(&id)
            .and_then(|client| client.top_level.take());
        match surface {
            Some(surface) => {
                surface.close(screen, self.is_probing)?;
                self.finish_close(id, screen)
            }
            None => Ok(()),
        }
    }

    /// The surface of the client `id` is closed. The client can have a new one in its
    /// place. This function closes the popups on the old surface and does the work of
    /// [`Clients::update_screen`] for this change.
    fn finish_close(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        self.layers.remove(id);
        let mut popups = self.popups.close(id);
        popups.retain(|&popup| popup != id);
        self.hide_popups(&popups, screen);
        self.arrange(screen)?;
        // The seat can ask for the place of its other surfaces when one closes. The
        // surface of `id` has no place now, so it is the first one that the seat forgets.
        self.tell_seat_closed(iter::once(id).chain(popups), screen);
        Ok(())
    }

    fn tell_seat_closed(&mut self, closed: impl IntoIterator<Item = ClientId>, screen: &Screen) {
        for id in closed {
            let events = self.seat.surface_closed(id);
            self.send_seat_events(events);
        }
    }

    /// This function gives each surface its place for the current work area and draws
    /// the changed parts of the screen. A window of `OpenWindow` is in the center of
    /// the work area, a layer surface is in its bounds, and a popup is next to its parent.
    /// A client gets a `Configure` when the place of its surface changes.
    fn arrange(&mut self, screen: &mut Screen) -> io::Result<()> {
        let stack = screen.scene_mut().surfaces_mut();
        let work_area = self.layers.work_area();
        if work_area != self.windows.work_area() {
            self.windows.set_work_area(work_area);
            println!("compositor: work area {}", WindowRect::from(work_area));
        }
    }

    fn arrange_windows_and_layers(&mut self, screen: &mut Screen) {
        let bounds = screen.bounds();
        let stack = screen.scene_mut().surfaces_mut();
        for (&id, client) in &mut self.clients {
            let configure = match &mut client.top_level {
                Some(TopLevel::Window(window)) => window.set_work_area(work_area, stack),
                Some(TopLevel::Layer(surface)) => surface.set_rect(self.layers.rect(id), stack),
                // The popups get their places after their parents.
                Some(TopLevel::Popup(_)) | None => None,
            };
            client.push_configure(configure);
        }
        for open_popup in self.popups.iter_parents_first() {
            let parent_origin = self.clients[&open_popup.parent]
                .surface()
                .expect("a popup closes before its parent")
                .origin();
            let rect = self.popups.place(&open_popup.placement, parent_origin);
            if let Some(client) = self.clients.get_mut(&open_popup.id)
                && let Some(TopLevel::Popup(popup)) = &mut client.top_level
            {
                let configure = popup.set_rect(rect, stack);
                client.push_configure(configure);
            }
        }
        screen.refresh().map_err(gfx_error)
    }

    fn arrange_popups(&mut self, screen: &mut Screen) {
        let stack = screen.scene_mut().surfaces_mut();
        for open_popup in self.popups.iter_parents_first() {
            let parent_origin = self.clients[&open_popup.parent]
                .surface()
                .expect("a popup closes before its parent")
                .origin();
            let place = self.popups.place(&open_popup.placement, parent_origin);
            if let Some(client) = self.clients.get_mut(&open_popup.id)
                && let Some(OpenedSurface::Popup(popup)) = &mut client.opened_surface
                && let Some(configure) = popup.set_place(place, stack)
            {
                client.push_configure(configure);
            }
        }
    }

    /// This function returns the time at which [`Clients::beat`] or
    /// [`Clients::advance_fades`] has work.
    pub fn next_deadline(&self) -> Option<Instant> {
        let clients = || self.clients.values();
        let beats = clients().filter_map(|client| client.window()?.next_beat());
        let fade_steps = clients().filter_map(|client| client.surface()?.next_fade_step());
        beats
            .chain(fade_steps)
            .chain(self.waiting_keys.deadline())
            .chain(self.frames.next_deadline(self.windows.config()))
            .min()
    }

    pub fn beat(&mut self, now: Instant) {
        for client in self.clients.values_mut() {
            if let Some(ping) = client.window_mut().and_then(|window| window.beat(now)) {
                client
                    .outbox
                    .push_event(Event::Window(WindowEvent::Ping(ping)));
            }
        }
    }

    /// This function shows each step of a fade that is due.
    pub fn advance_fades(&mut self, now: Instant, screen: &mut Screen) -> io::Result<()> {
        let stack = screen.scene_mut().surfaces_mut();
        for (&id, client) in &mut self.clients {
            if let Some(TopLevel::Layer(surface)) = &mut client.top_level
                && let Some(time) = surface.advance_fade(now, stack)
            {
                println!(
                    "compositor: layer {} fade ends after {}ms",
                    self.layers.options(id).role.name(),
                    time.as_millis()
                );
            }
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

    /// This function removes a client and its surface. It has no effect after
    /// the first call for `id`.
    fn remove(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        let Some(client) = self.clients.remove(&id) else {
            return Ok(());
        };
        if let Some(top_level) = client.top_level {
            top_level.close(screen, self.is_probing)?;
        }
        self.finish_close(id, screen)
    }
}

fn window_of(clients: &BTreeMap<ClientId, Client>, id: ClientId) -> Option<&Window> {
    clients.get(&id)?.window()
}

pub fn cursor_look(config: &Config) -> CursorLook {
    CursorLook {
        scale: config.cursor_scale(),
        colors: config.cursor_colors(),
    }
}

fn select_keyboard_layout(seat: &mut Seat<ClientId>, config: &Config) {
    seat.set_keyboard_layout(config.keyboard_layout_name())
        .expect("the keyboard has each layout of the settings");
}
