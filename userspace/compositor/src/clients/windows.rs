use std::io;
use std::time::Duration;

use compositor_protocol::window::{
    CloseRequestedEvent, OpenWindowRequest, OpenWindowResponse, WindowCause, WindowEvent,
    WindowResponse,
};
use compositor_protocol::{Event, Response};
use compositor_scene::Screen;
use compositor_wm::screen_rect;
use muffin_wm::controller::Effect;
use muffin_wm::layout::{Tile, WindowId};
use muffin_wm::workspace::{ApplicationId, NewWindow, OpenedBy, WindowDescription};

use super::opened_surface::OpenedSurface;
use super::window::Window;
use super::{ClientId, Clients};

// A client has one window at most, so the window has the id of its client.
impl From<ClientId> for WindowId {
    fn from(ClientId(id): ClientId) -> Self {
        Self(id)
    }
}

impl From<WindowId> for ClientId {
    fn from(WindowId(id): WindowId) -> Self {
        Self(id)
    }
}

impl Clients {
    pub(super) fn open_window(
        &mut self,
        id: ClientId,
        request: OpenWindowRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        self.respond_window(id, WindowResponse::OpenWindow(OpenWindowResponse {}));
        self.close_surface(id, screen)?;
        let opened_by = self.opened_by(id, request.cause);
        let new_window = NewWindow {
            id: id.into(),
            description: WindowDescription {
                application: ApplicationId(request.app_id.clone()),
                title: request.title.clone(),
            },
            opened_by,
        };
        let place = self
            .windows
            .open_window(new_window)
            .map_err(io::Error::other)?;
        let window = match Window::open(request, place, self.frames.sizes(), screen) {
            Ok(window) => window,
            Err(e) => {
                // The window management must not know a window that does not exist.
                self.windows.close_window(id.into());
                self.update_screen(screen);
                return Err(e);
            }
        };
        let client = self.client_mut(id);
        client.had_window = true;
        client.push_configure(Some(window.surface().configure_event()));
        client.top_level = Some(TopLevel::Window(window));
        if opened_by == OpenedBy::User {
            // The keyboard goes from an activated layer surface to the new window.
            self.seat.end_all_activations();
            self.waiting_keys.end_wait_for(Awaited::NewWindow);
        }
        self.update_screen_and_seat(screen);
        Ok(())
    }

    fn opened_by(&self, id: ClientId, cause: WindowCause) -> OpenedBy {
        let is_by_user = match cause {
            WindowCause::ProgramStart => self
                .clients
                .get(&id)
                .is_some_and(|client| !client.has_opened_window),
            WindowCause::Input(serial) => self.seat.is_input_serial(serial),
            WindowCause::Program => false,
        };
        if is_by_user {
            OpenedBy::User
        } else {
            OpenedBy::Application
        }
    }

    pub(super) fn apply_effects(&mut self, screen: &mut Screen) {
        for effect in self.windows.take_effects() {
            self.apply_effect(effect, screen);
        }
    }

    fn apply_effect(&mut self, effect: Effect, screen: &mut Screen) {
        match effect {
            Effect::RequestClose(window) => self.request_close(window.into()),
            Effect::Hide(window) => {
                let id = ClientId::from(window);
                if let Some(window) = self.window_mut(id) {
                    window.hide(screen.scene_mut().surfaces_mut());
                }
                self.close_popup_tree(id, screen);
            }
            Effect::Place(Tile { window, bounds }) => {
                if let Some(client) = self.clients.get_mut(&client_of(window))
                    && let Some(top_level) = &mut client.top_level
                {
                    let configure = top_level
                        .surface_mut()
                        .set_rect(screen_rect(bounds), screen.scene_mut().surfaces_mut());
                    client.push_configure(configure);
                }
            }
            Effect::Show(window) => self.show_window(window, Duration::ZERO, screen),
            Effect::FadeIn(window) => {
                self.show_window(window, self.windows.config().window_fade_time(), screen);
            }
            Effect::Focus(window) => {
                let focused = window.map(ClientId::from);
                self.seat.focus_window(focused);
                // An open menu has the keyboard, so the menu of a different surface closes.
                if let Some(menu) = self.popups.first_menu()
                    && Some(self.popups.root(menu)) != focused
                {
                    self.close_popup_tree(menu, screen);
                }
            }
            Effect::FullScreen(window) => {
                self.full_screen = window.map(client_of);
                self.layers.set_full_screen_window(window.is_some());
                let covered: Vec<_> = self.layers.covered().collect();
                for &id in &covered {
                    self.close_popup_tree(id, screen);
                }
            }
            Effect::Snapshot(_) => self.shell.mark_snapshot_old(),
            // `WindowManager::cursor` gives the shape of the cursor. No part of the
            // compositor asks the controller for the drag of a window.
            Effect::Cursor(_) | Effect::DropOutline(_) => {}
        }
    }

    /// This function tells the client `id` that the user wants to close its window. It has no
    /// effect when the client has no window or no longer exists.
    pub(super) fn request_close(&mut self, id: ClientId) {
        if let Some(client) = self.clients.get_mut(&id)
            && client.window().is_some()
        {
            let event = WindowEvent::CloseRequested(CloseRequestedEvent {});
            self.push_event(id, Event::Window(event));
        }
    }

    fn show_window(&mut self, window: WindowId, fade_time: Duration, screen: &mut Screen) {
        let Some(window) = self.window_mut(window.into()) else {
            return;
        };
        if !fade_time.is_zero() {
            println!(
                "compositor: window {:?} fades in for {}ms",
                window.title(),
                fade_time.as_millis()
            );
        }
        window.show(fade_time, screen.scene_mut().surfaces_mut());
    }

    pub(super) fn respond_window(&mut self, id: ClientId, response: WindowResponse) {
        self.respond(id, Response::Window(response));
    }
}
