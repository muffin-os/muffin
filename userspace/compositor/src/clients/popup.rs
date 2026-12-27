use std::io;

use compositor_popups::Popup;
use compositor_protocol::popup::{
    ClosedEvent, GetSurfaceIdRequest, GetSurfaceIdResponse, OpenPopupRequest, OpenPopupResponse,
    PopupEvent, PopupKind, PopupRequest, PopupResponse, SetPopupPlacementRequest,
    SetPopupPlacementResponse, SurfaceId,
};
use compositor_protocol::{Event, Response};
use compositor_scene::{Screen, stack};
use egui_muffin::WindowRect;

use super::opened_surface::OpenedSurface;
use super::surface::{ClientSurface, Visibility};
use super::{ClientId, Clients};

impl From<ClientId> for SurfaceId {
    fn from(ClientId(id): ClientId) -> Self {
        Self(id)
    }
}

impl From<SurfaceId> for ClientId {
    fn from(SurfaceId(id): SurfaceId) -> Self {
        Self(id)
    }
}

impl Clients {
    pub(super) fn serve_popup(
        &mut self,
        id: ClientId,
        request: PopupRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        // The response is in the outbox before each event that the request causes.
        match request {
            PopupRequest::GetSurfaceId(GetSurfaceIdRequest {}) => {
                self.require_opened_surface(id)?;
                let response = GetSurfaceIdResponse { id: id.into() };
                self.respond_popup(id, PopupResponse::GetSurfaceId(response));
                Ok(())
            }
            PopupRequest::OpenPopup(request) => self.open_popup(id, request, screen),
            PopupRequest::SetPopupPlacement(SetPopupPlacementRequest { placement }) => {
                let Some(OpenedSurface::Popup(_)) = self.opened_surface(id) else {
                    return Err(io::Error::other("the client has no popup"));
                };
                let response = SetPopupPlacementResponse {};
                self.respond_popup(id, PopupResponse::SetPopupPlacement(response));
                self.popups.set_placement(id, placement);
                self.update_screen(screen)
            }
        }
    }

    fn open_popup(
        &mut self,
        id: ClientId,
        request: OpenPopupRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        let OpenPopupRequest {
            parent,
            kind,
            placement,
        } = request;
        let parent = ClientId::from(parent);
        self.popups
            .check_parent(parent, kind)
            .map_err(io::Error::other)?;
        self.respond_popup(id, PopupResponse::OpenPopup(OpenPopupResponse {}));
        self.close_surface(id, screen)?;

        // The parent can close or hide before the request arrives.
        let can_have_popup = match self.top_level(parent) {
            Some(TopLevel::Window(_)) => true,
            Some(TopLevel::Layer(_)) => self.layers.is_visible(parent),
            Some(TopLevel::Popup(_)) => self.popups.is_open(parent),
            None => false,
        };
        let parent_origin = self
            .opened_surface(parent)
            .map_or((0, 0), |parent| parent.surface().origin());
        let place = self.popups.place(&placement, parent_origin);
        let layer = match kind {
            PopupKind::Menu => stack::Layer::Menu,
            PopupKind::Tooltip => stack::Layer::Tooltip,
        };
        let surface = ClientSurface::new(place, layer, Visibility::Opaque, screen);
        self.client_mut(id)?
            .open_surface(OpenedSurface::Popup(surface));
        println!(
            "compositor: popup {} {}",
            kind.name(),
            WindowRect::from(place)
        );
        if is_parent_on_screen {
            let popup = Popup {
                id,
                parent,
                kind,
                placement,
            };
            let replaced = self.popups.open(popup).map_err(io::Error::other)?;
            self.finish_popup_close(replaced, screen);
        } else {
            self.hide_popups_and_tell_clients(&[id], screen);
        }
        self.update_screen(screen)
    }

    /// This function closes the popups on the surface `id`, and the popup `id` itself
    /// when it is an open popup. The change is on the screen after
    /// [`Clients::update_screen`].
    pub(super) fn close_popups(&mut self, id: ClientId, screen: &mut Screen) {
        let closed = self.popups.close(id);
        self.finish_close(closed, screen);
    }

    pub(super) fn finish_popup_close(&mut self, closed: Vec<ClientId>, screen: &mut Screen) {
        self.hide_popups_and_tell_clients(&closed, screen);
        self.tell_seat_closed(closed);
    }

    fn hide_popups_and_tell_clients(&mut self, closed: &[ClientId], screen: &mut Screen) {
        for id in closed {
            if let Some(client) = self.clients.get_mut(id)
                && let Some(opened) = &mut client.opened_surface
            {
                opened.hide(screen.scene_mut().surfaces_mut());
                client
                    .outbox
                    .push_event(Event::Popup(PopupEvent::Closed(ClosedEvent {})));
                println!("compositor: popup closed");
            }
        }
    }

    fn opened_surface(&self, id: ClientId) -> Option<&OpenedSurface> {
        self.clients.get(&id)?.opened_surface.as_ref()
    }

    fn respond_popup(&mut self, id: ClientId, response: PopupResponse) {
        self.respond(id, Response::Popup(response));
    }
}
