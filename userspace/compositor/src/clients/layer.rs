use std::io;

use compositor_protocol::layer::{
    ActivateEvent, ActivateRoleRequest, ActivateRoleResponse, HiddenEvent, HideRequest,
    HideResponse, KeyboardMode, Layer, LayerEvent, LayerOptions, LayerRequest, LayerResponse,
    LayerRole, OpenLayerSurfaceRequest, OpenLayerSurfaceResponse, ReleaseKeyboardRequest,
    ReleaseKeyboardResponse, SetPlacementRequest, SetPlacementResponse, ShowRequest, ShowResponse,
};
use compositor_protocol::{Event, Response};
use compositor_scene::{Screen, stack};

use super::opened_surface::OpenedSurface;
use super::surface::{ClientSurface, Visibility};
use super::{ClientId, Clients};

impl Clients {
    pub(super) fn serve_layer(
        &mut self,
        id: ClientId,
        request: LayerRequest,
        screen: &mut Screen,
    ) -> io::Result<()> {
        // The response is in the outbox before each event that the request causes.
        match request {
            LayerRequest::OpenLayerSurface(OpenLayerSurfaceRequest { options }) => {
                let response = OpenLayerSurfaceResponse {};
                self.respond_layer(id, LayerResponse::OpenLayerSurface(response));
                self.open_layer(id, options, screen)
            }
            LayerRequest::SetPlacement(SetPlacementRequest { placement }) => {
                self.require_layer_surface(id)?;
                self.respond_layer(id, LayerResponse::SetPlacement(SetPlacementResponse {}));
                self.layers.set_placement(id, placement);
                self.update_screen(screen)
            }
            LayerRequest::Show(ShowRequest {}) => {
                let options = self.require_layer_surface(id)?;
                self.respond_layer(id, LayerResponse::Show(ShowResponse {}));
                self.show_layer(id, options, screen)
            }
            LayerRequest::Hide(HideRequest {}) => {
                self.require_layer_surface(id)?;
                self.respond_layer(id, LayerResponse::Hide(HideResponse {}));
                self.hide_layer(id, screen);
                self.update_screen(screen)
            }
            LayerRequest::ReleaseKeyboard(ReleaseKeyboardRequest {}) => {
                self.check_layer(id)?;
                self.respond(
                    id,
                    LayerResponse::ReleaseKeyboard(ReleaseKeyboardResponse {}),
                );
                self.end_activation(id, screen);
                Ok(())
            }
            LayerRequest::ActivateRole(ActivateRoleRequest { role, activation }) => {
                self.respond_layer(id, LayerResponse::ActivateRole(ActivateRoleResponse {}));
                self.activate_role(role, activation, screen);
                Ok(())
            }
        }
    }

    fn require_layer_surface(&self, id: ClientId) -> io::Result<LayerOptions> {
        self.layers
            .options(id)
            .copied()
            .ok_or_else(|| io::Error::other("the client has no layer surface"))
    }

    fn open_layer(
        &mut self,
        id: ClientId,
        options: LayerOptions,
        screen: &mut Screen,
    ) -> io::Result<()> {
        let old = self
            .clients
            .get_mut(&id)
            .and_then(|client| client.top_level.take());
        if let Some(old) = old {
            old.close(screen, self.is_probing)?;
            self.finish_close(id, screen)?;
        }
        self.layers.add(id, options);
        let surface = ClientSurface::new(
            self.layers.place(&options.placement),
            stack_layer(options.layer),
            Visibility::Hidden,
            screen,
        );
        self.client_mut(id)?
            .open_surface(OpenedSurface::Layer(surface));
        Ok(())
    }

    fn show_layer(
        &mut self,
        id: ClientId,
        options: LayerOptions,
        screen: &mut Screen,
    ) -> io::Result<()> {
        if self.layers.is_visible(id) {
            return Ok(());
        }
        let LayerOptions {
            role,
            keyboard_mode,
            fade_time,
            ..
        } = options;
        if let Some(surface) = self.surface_mut(id) {
            surface.show(fade_time, screen.scene_mut().surfaces_mut())?;
        }
        println!("compositor: layer {} shown", role.name());
        if !fade_time.is_zero() {
            println!(
                "compositor: layer {} fade starts for {}ms",
                role.name(),
                fade_time.as_millis()
            );
        }
        if let Some(replaced) = self.layers.show(id) {
            self.finish_layer_hide(replaced, screen);
            self.push_event(replaced, Event::Layer(LayerEvent::Hidden(HiddenEvent {})));
        }
        self.update_screen(screen)
    }

    /// The change is on the screen after [`Clients::update_screen`].
    pub(super) fn hide_layer(&mut self, id: ClientId, screen: &mut Screen) {
        if self.layers.is_visible(id) {
            self.layers.hide(id);
            self.finish_layer_hide(id, screen);
        }
    }

    fn finish_layer_hide(&mut self, id: ClientId, screen: &mut Screen) {
        if let Some(options) = self.layers.options(id) {
            println!("compositor: layer {} hidden", options.role.name());
        }
        if let Some(surface) = self.surface_mut(id) {
            surface.hide(screen.scene_mut().surfaces_mut());
        }
        // The next `Show` must not take the keyboard again.
        self.update_seat(screen, |seat, surfaces| seat.end_activation(id, surfaces));
    }

    fn end_activation(&mut self, id: ClientId, screen: &Screen) {
        let surfaces = ClientSurfaces::new(&self.clients, &self.layers, screen);
        let events = self.seat.end_activation(id, &surfaces);
        self.send(events);
    }

    /// This function calls the layer surface with the role `role`. It has no effect
    /// when no client has such a surface.
    fn activate_role(&mut self, role: LayerRole, activation: ActivateEvent, screen: &Screen) {
        let Some(id) = self.layers.activation_target(role) else {
            println!("compositor: no layer surface has the role {}", role.name());
            return;
        };
        if self.layers.is_covered(id) {
            println!(
                "compositor: a window covers the layer surface {}",
                role.name()
            );
            return;
        }
        self.waiting_keys.end_wait_for(Awaited::NewWindow);
        self.push_event(id, Event::Layer(LayerEvent::Activate(activation)));
        let options = self.layers.options(id);
        if options.is_some_and(|options| options.keyboard_mode == KeyboardMode::OnActivation) {
            self.update_seat(screen, |seat, surfaces| seat.activate(id, surfaces));
            // A hidden surface does this at its `Show`, because its client can decide not to
            // show it.
            if self.layers.is_visible(id) {
                self.close_overlays(screen);
            }
            self.update_screen_and_seat(screen);
        }
        if self.takes_keyboard_at_next_show(id, screen) {
            self.waiting_keys.start(Awaited::Layer(id), Instant::now());
        }
    }

    fn surface_mut(&mut self, id: ClientId) -> Option<&mut ClientSurface> {
        Some(self.clients.get_mut(&id)?.top_level.as_mut()?.surface_mut())
    }

    fn respond(&mut self, id: ClientId, response: LayerResponse) {
        if let Some(client) = self.clients.get_mut(&id) {
            client.outbox.push_response(Response::Layer(response));
        }
    }

    pub(super) fn push_layer_event(&mut self, id: ClientId, event: LayerEvent) {
        if let Some(client) = self.clients.get_mut(&id) {
            client.outbox.push_event(Event::Layer(event));
        }
    }
}

fn stack_layer(layer: Layer) -> stack::Layer {
    match layer {
        Layer::Background => stack::Layer::Background,
        Layer::Bar => stack::Layer::Bar,
        Layer::Notification => stack::Layer::Notification,
        Layer::Overlay => stack::Layer::Overlay,
    }
}
