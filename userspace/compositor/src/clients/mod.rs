mod frame;
mod layer;
mod opened_surface;
mod outbox;
mod popup;
mod shell;
mod socket;
mod surface;
mod window;
mod windows;

use std::collections::BTreeMap;
use std::io;
use std::os::unix::net::UnixStream;
use std::sync::Arc;
use std::time::Instant;

use compositor_cursor::Cursor;
use compositor_cursor::pointer::Pointer;
use compositor_layers::Layers;
use compositor_popups::Popups;
use compositor_protocol::layer::{HiddenEvent, Layer, LayerEvent};
use compositor_protocol::seat::{
    ConfigChangedEvent, CursorShape, GetClipboardRequest, GetClipboardResponse,
    MAX_CLIPBOARD_BYTES, NotifyConfigChangedRequest, NotifyConfigChangedResponse, SeatEvent,
    SeatRequest, SeatResponse, SetClipboardRequest, SetClipboardResponse, SetCursorRequest,
    SetCursorResponse,
};
use compositor_protocol::window::{ConfigureEvent, WindowEvent};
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
    opened_surface: Option<OpenedSurface>,
    has_opened_window: bool,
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

    fn window_mut(&mut self) -> Option<&mut Window> {
        self.opened_surface.as_mut()?.window_mut()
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

    /// This function returns `true` also for a window that has no finished buffer.
    fn has_window_at(&self, position: (u32, u32)) -> bool {
        self.clients
            .values()
            .filter_map(Client::window)
            .any(|window| window.surface().is_at(position))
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

    fn is_visible_layer(&self, id: ClientId) -> bool {
        self.layers.is_on_screen(id)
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
        let clients = BTreeMap::new();
        let frames = Frames::new(screen, &config)?;
        let windows = WindowManager::new(screen.bounds(), layers.work_area(), config);
        Ok(Self {
            shell: Shell::new(shell::snapshot(&windows, &clients)),
            clients,
            windows,
            full_screen: None,
            frames,
            layers,
            popups: Popups::new(width, height),
            seat,
            clipboard: String::new(),
            is_probing,
        }
    }

    pub fn pointer(&self) -> Pointer {
        self.seat.pointer()
    }

    pub fn cursor(&self) -> Cursor {
        let client = self
            .seat
            .pointer_surface()
            .and_then(|id| self.clients.get(&id));
        let shape = self
            .windows
            .cursor_override()
            .or(client.map(|client| client.cursor_shape))
            .unwrap_or_default();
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
            self.close_popup_tree(popup, screen);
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
        self.update_screen_and_seat(screen);
    }

    fn dismiss_layer(&mut self, id: ClientId, screen: &mut Screen) {
        self.hide_layer(id, screen);
        self.push_event(id, Event::Layer(LayerEvent::Hidden(HiddenEvent {})));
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

    fn close_overlays(&mut self, screen: &mut Screen) {
        self.close_menus(screen);
        while let Some(id) = self.layers.exclusive_keyboard() {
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
                self.clients.insert(client, Client::new(stream));
                Ok(())
            }
            ClientEvent::Request { client, request } => match self.serve(client, request, screen) {
                Ok(()) => Ok(()),
                Err(e) => self.disconnect(client, &e, screen),
            },
            ClientEvent::ReadingEnded(client) => self.remove(client, screen),
        }
    }

    fn client_mut(&mut self, id: ClientId) -> io::Result<&mut Client> {
        self.clients
            .get_mut(&id)
            .ok_or_else(|| io::Error::other("the client is not connected"))
    }

    fn window_mut(&mut self, id: ClientId) -> Option<&mut Window> {
        self.clients.get_mut(&id)?.window_mut()
    }

    fn surface_mut(&mut self, id: ClientId) -> Option<&mut ClientSurface> {
        let opened = self.clients.get_mut(&id)?.opened_surface.as_mut()?;
        Some(opened.surface_mut())
    }

    fn respond(&mut self, id: ClientId, response: Response) {
        if let Some(client) = self.clients.get_mut(&id) {
            client.outbox.push_response(response);
        }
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
        self.update_screen_and_seat(screen);
        Ok(())
    }

    fn send_config_changed(&mut self) {
        for client in self.clients.values_mut() {
            client
                .outbox
                .push_event(Event::Seat(SeatEvent::ConfigChanged(ConfigChangedEvent {})));
        }
    }

    fn update_screen_and_seat(&mut self, screen: &mut Screen) {
        loop {
            self.apply_effects(screen);
            self.arrange(screen);
            // A new work area gives the windows new places.
            if !self.windows.has_effects() {
                break;
            }
        }
        self.update_seat(screen, |seat, surfaces| seat.surfaces_changed(surfaces));
        if !self.seat.focused_window_has_keyboard() {
            self.windows.end_size_change();
        }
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
            .set_background(config.desktop_color())
            .map_err(gfx_error)?;
        screen
            .set_cursor_look(cursor_look(&config))
            .map_err(gfx_error)?;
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

    fn update_seat(
        &mut self,
        screen: &Screen,
        update: impl FnOnce(&mut Seat<ClientId>, &ClientSurfaces<'_>) -> Vec<(ClientId, SeatEvent)>,
    ) {
        let surfaces = ClientSurfaces::new(&self.clients, &self.layers, &self.popups, screen);
        let events = update(&mut self.seat, &surfaces);
        self.send_seat_events(events);
    }

    fn surfaces<'a>(&'a self, screen: &'a Screen) -> ClientSurfaces<'a> {
        ClientSurfaces::new(&self.clients, &self.layers, &self.popups, screen)
    }

    fn track_pointer(&mut self, has_moved: bool, screen: &Screen) {
        // Until the release, the place of the press gets the button and gives the cursor its
        // shape. The place below the pointer has no effect.
        if self.seat.pointer().buttons().is_any_down() && !self.windows.holds_pointer() {
            return;
        }
        let place = self.pointer_place(screen);
        let position = self.seat.pointer().position();
        self.windows.track_pointer(position, place, has_moved);
    }

    fn pointer_place(&self, screen: &Screen) -> PointerPlace {
        let pointer = self.seat.pointer();
        let surfaces = self.surfaces(screen);
        if surfaces.popup_with_keyboard().is_some()
            || surfaces.visible_layer_with_exclusive_keyboard().is_some()
        {
            return PointerPlace::BlockedByOverlay;
        }
        match surfaces.at(pointer.position()) {
            Some(PointerTarget::Surface(id)) if surfaces.is_window(id) => {
                PointerPlace::WindowContent
            }
            Some(PointerTarget::Surface(id))
                if self
                    .layers
                    .options(id)
                    .is_some_and(|options| options.layer == Layer::Background) =>
            {
                PointerPlace::Desktop
            }
            Some(PointerTarget::Surface(_)) => PointerPlace::OtherSurface,
            Some(PointerTarget::Frame { window, part }) => PointerPlace::Frame(window.into(), part),
            None => PointerPlace::Desktop,
        }
    }

    fn close_surface(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        let opened = self
            .clients
            .get_mut(&id)
            .and_then(|client| client.opened_surface.take());
        match opened {
            Some(opened) => self.remove_surface(id, opened, screen),
            None => Ok(()),
        }
    }

    fn remove_surface(
        &mut self,
        id: ClientId,
        opened: OpenedSurface,
        screen: &mut Screen,
    ) -> io::Result<()> {
        if opened.window().is_some() {
            self.windows
                .close_window(id.into())
                .map_err(io::Error::other)?;
        }
        opened.close(screen, self.is_probing)?;
        self.layers.remove(id);
        let mut popups = self.popups.close(id);
        if popups.contains(&id) {
            println!("compositor: popup closed");
        }
        popups.retain(|&popup| popup != id);
        self.tell_seat_closed([id]);
        self.finish_popup_close(popups, screen);
        self.update_screen_and_seat(screen);
        Ok(())
    }

    fn tell_seat_closed(&mut self, closed: impl IntoIterator<Item = ClientId>) {
        for id in closed {
            let events = self.seat.surface_closed(id);
            self.send_seat_events(events);
        }
    }

    /// This function gives each layer surface and each popup its place, and the window
    /// management the current work area. A layer surface is in its bounds, and a popup is
    /// next to its parent. A client gets a `Configure` when the place of its surface changes.
    fn arrange(&mut self, screen: &mut Screen) {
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
            if let Some(TopLevel::Layer(surface)) = &mut client.top_level {
                surface.set_covered(self.layers.is_covered(id), stack);
                let configure = surface.set_rect(self.layers.rect(id), stack);
                client.push_configure(configure);
            }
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

    pub fn advance_fades(&mut self, now: Instant, screen: &mut Screen) {
        let stack = screen.scene_mut().surfaces_mut();
        for (&id, client) in &mut self.clients {
            let Some(opened) = &mut client.opened_surface else {
                continue;
            };
            let Some(step) = opened.advance_fade(now, stack) else {
                continue;
            };
            if !step.opacity.is_opaque() {
                continue;
            }
            let elapsed_ms = step.elapsed.as_millis();
            match opened {
                OpenedSurface::Window(window) => println!(
                    "compositor: window {:?} fade ends after {elapsed_ms}ms",
                    window.title()
                ),
                OpenedSurface::Layer(_) => {
                    if let Some(options) = self.layers.options(id) {
                        println!(
                            "compositor: layer {} fade ends after {elapsed_ms}ms",
                            options.role.name()
                        );
                    }
                }
                OpenedSurface::Popup(_) => {}
            }
        }
    }

    pub fn publish_snapshot_and_flush(&mut self, screen: &mut Screen) -> io::Result<()> {
        loop {
            if self.shell.has_subscribers() {
                self.publish_snapshot();
            }
            let failed = self
                .clients
                .iter_mut()
                .find_map(|(&id, client)| Some((id, client.outbox.flush().err()?)));
            let Some((id, e)) = failed else {
                return Ok(());
            };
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

    fn remove(&mut self, id: ClientId, screen: &mut Screen) -> io::Result<()> {
        // The socket thread also reports the end of a client that we disconnected.
        let Some(client) = self.clients.remove(&id) else {
            return Ok(());
        };
        for event in self.shell.remove_client(id) {
            self.send_to_subscribers(&event);
        }
        match client.opened_surface {
            Some(opened) => self.remove_surface(id, opened, screen),
            None => Ok(()),
        }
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
