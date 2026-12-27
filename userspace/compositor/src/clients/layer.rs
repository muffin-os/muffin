use std::io;
use std::time::Instant;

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
                self.update_screen_and_seat(screen);
                Ok(())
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
                self.update_screen_and_seat(screen);
                Ok(())
            }
            LayerRequest::ReleaseKeyboard(ReleaseKeyboardRequest {}) => {
                self.require_layer_surface(id)?;
                let response = ReleaseKeyboardResponse {};
                self.respond_layer(id, LayerResponse::ReleaseKeyboard(response));
                self.update_seat(screen, |seat, surfaces| seat.release_keyboard(id, surfaces));
                self.waiting_keys.end_wait_for(Awaited::HiddenLayer(id));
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
        self.close_surface(id, screen)?;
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
            if !surface.has_finished_buffer() {
                return Err(io::Error::other("the client has no finished buffer"));
            }
            surface.show(fade_time, screen.scene_mut().surfaces_mut());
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
        match keyboard_mode {
            KeyboardMode::Exclusive => {
                self.waiting_keys.end_wait_for(Awaited::NewWindow);
                // An open menu would keep the keyboard.
                self.close_menus(screen);
            }
            KeyboardMode::OnActivation if self.is_last_activated_when_visible(id, screen) => {
                self.waiting_keys.end_wait_for(Awaited::NewWindow);
                self.close_overlays(screen);
            }
            KeyboardMode::OnActivation | KeyboardMode::Never => {}
        }
        self.update_screen_and_seat(screen);
        Ok(())
    }

    pub(super) fn hide_layer(&mut self, id: ClientId, screen: &mut Screen) {
        if self.layers.is_visible(id) {
            self.layers.hide(id);
            self.finish_layer_hide(id, screen);
        }
    }

    fn finish_hide(&mut self, id: ClientId, screen: &mut Screen) {
        if let Some(options) = self.layers.options(id) {
            println!("compositor: layer {} hidden", options.role.name());
        }
        if let Some(surface) = self.surface_mut(id) {
            surface.hide(screen.scene_mut().surfaces_mut());
        }
        self.close_popup_tree(id, screen);
        // The next `Show` must not take the keyboard again.
        self.update_seat(screen, |seat, surfaces| seat.end_activation(id, surfaces));
    }

    pub(super) fn is_last_activated_when_visible(&self, id: ClientId, screen: &Screen) -> bool {
        self.seat
            .is_last_activated_when_visible(id, &self.surfaces(screen))
    }

    pub(super) fn press_role_shortcut(&mut self, role: LayerRole, screen: &mut Screen) {
        // A shortcut of the system works in each application, also in the full screen.
        let target = self.layers.activation_target(role);
        if target.is_some_and(|id| self.layers.is_covered(id)) {
            self.windows.end_full_screen();
            self.update_screen_and_seat(screen);
        }
        let activation = ActivateEvent {
            action: None,
            anchor: None,
        };
        self.activate_role(role, activation, screen);
    }

    fn activate_role(&mut self, role: LayerRole, activation: ActivateEvent, screen: &mut Screen) {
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
        if self.layers.options(id).keyboard_mode == KeyboardMode::OnActivation {
            self.update_seat(screen, |seat, surfaces| seat.activate(id, surfaces));
            // A hidden surface does this at its `Show`, because its client can decide not to
            // show it.
            if self.layers.is_visible(id) {
                self.close_overlays(screen);
            }
            self.update_screen_and_seat(screen);
        }
        if self.takes_keyboard_at_next_show(id, screen) {
            self.waiting_keys
                .start(Awaited::HiddenLayer(id), Instant::now());
        }
        if self.takes_keyboard_at_next_show(id, screen) {
            self.waiting_keys.start(Awaited::Layer(id), Instant::now());
        }
    }

    fn respond_layer(&mut self, id: ClientId, response: LayerResponse) {
        self.respond(id, Response::Layer(response));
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
