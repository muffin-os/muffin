use std::io;

use compositor_protocol::layer::{
    HideRequest, HideResponse, LayerEvent, LayerOptions, LayerRequest, LayerResponse,
    OpenLayerSurfaceRequest, OpenLayerSurfaceResponse, Placement, ReleaseKeyboardRequest,
    ReleaseKeyboardResponse, SetPlacementRequest, SetPlacementResponse, ShowRequest, ShowResponse,
};
use compositor_protocol::{Connection, Event};

use crate::surface::{Surface, call_layer, surface_id, unexpected};

pub(crate) struct LayerSurface {
    surface: Surface,
    placement: Placement,
}

impl LayerSurface {
    pub(crate) fn open(options: LayerOptions) -> io::Result<Self> {
        let mut connection = Connection::open()?;
        let request = LayerRequest::OpenLayerSurface(OpenLayerSurfaceRequest { options });
        match call_layer(&mut connection, request)? {
            LayerResponse::OpenLayerSurface(OpenLayerSurfaceResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        Ok(Self {
            surface: Surface::new(connection)?,
            placement: options.placement,
        })
    }

    pub(crate) fn placement(&self) -> Placement {
        self.placement
    }

    pub(crate) fn show(&mut self) -> io::Result<()> {
        let mut connection = self.surface.connection_mut();
        match call_layer(&mut connection, LayerRequest::Show(ShowRequest {}))? {
            LayerResponse::Show(ShowResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        // A `Hidden` event that arrived before the response to `Show` is about an earlier time
        // that the surface was visible. If we keep it, the app hides the new surface.
        connection
            .retain_queued_events(|event| !matches!(event, Event::Layer(LayerEvent::Hidden(_))));
        Ok(())
    }

    pub(crate) fn hide(&mut self) -> io::Result<()> {
        let mut connection = self.surface.connection_mut();
        match call_layer(&mut connection, LayerRequest::Hide(HideRequest {}))? {
            LayerResponse::Hide(HideResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }

    pub(crate) fn set_placement(&mut self, placement: Placement) -> io::Result<()> {
        let mut connection = self.surface.connection_mut();
        let request = LayerRequest::SetPlacement(SetPlacementRequest { placement });
        match call_layer(&mut connection, request)? {
            LayerResponse::SetPlacement(SetPlacementResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        wait_for_configure_after_set_placement(&mut connection)?;
        self.placement = placement;
        Ok(())
    }

    pub(crate) fn release_keyboard(&mut self) -> io::Result<()> {
        let mut connection = self.surface.connection_mut();
        let request = LayerRequest::ReleaseKeyboard(ReleaseKeyboardRequest {});
        match call_layer(&mut connection, request)? {
            LayerResponse::ReleaseKeyboard(ReleaseKeyboardResponse {}) => Ok(()),
            other => Err(unexpected(other)),
        }
    }
}

impl AsRef<Surface> for LayerSurface {
    fn as_ref(&self) -> &Surface {
        &self.surface
    }
}

impl AsMut<Surface> for LayerSurface {
    fn as_mut(&mut self) -> &mut Surface {
        &mut self.surface
    }
}

fn wait_for_configure_after_set_placement(connection: &mut Connection) -> io::Result<()> {
    // The compositor sends `Configure` after the response to `SetPlacement` and before the
    // response to a later request, but it sends no event when the place stays the same. A wait
    // for the event can thus last forever. The response to a second request always arrives.
    surface_id(connection).map(drop)
}
