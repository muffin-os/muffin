use std::io;

use compositor_protocol::window::{ConfigureEvent, DamageRequest, ScreenRect};
use compositor_scene::Screen;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use crate::gfx_error;

/// This is the part of the screen that belongs to one client.
pub struct ClientSurface {
    /// This is the place that the compositor gives to the surface.
    rect: Rect,
    layer: Layer,
    rank: Rank,
    /// The user sees this buffer.
    shown: Option<SurfaceId>,
    /// The client draws into this buffer. It is hidden until the next `Finish`
    /// that has damage.
    next: Option<SurfaceId>,
    /// The client changed this part of its last buffer since its last `Finish`.
    damage: Option<Rect>,
}

pub struct ClientSurface {
    place: Rect,
    layer: Layer,
    rank: Rank,
    visibility: Visibility,
    is_covered: bool,
    finished: Option<Buffer>,
    next: Option<Buffer>,
}

impl ClientSurface {
    /// The new surface is above all older surfaces of `layer`. It has no buffer.
    pub fn new(rect: Rect, layer: Layer, screen: &mut Screen) -> Self {
        Self {
            place,
            layer,
            rank: screen.scene_mut().surfaces_mut().next_rank(),
            shown: None,
            next: None,
        }
    }

    pub fn add_buffer<'a>(&mut self, screen: &'a mut Screen) -> io::Result<&'a VirtioTexture> {
        if let Some(unused) = self.next.take() {
            screen.scene_mut().surfaces_mut().remove(unused.id);
        }
        self.damage = None;
        let buffer = screen
            .scene_mut()
            .add_at(self.rank, self.rect, self.layer, Opacity::OPAQUE)
            .map_err(gfx_error)?;
        let buffer = self.next.insert(buffer);
        Ok(screen.scene().surfaces().get(buffer).texture())
    }

    pub fn is_finished_buffer(&self, id: &SurfaceId) -> bool {
        self.shown.as_ref() == Some(id)
    }

    /// The surface with the highest rank is above all other surfaces of its layer.
    pub fn rank(&self) -> Rank {
        self.rank
    }

    /// This function returns the position of the top-left corner on the screen.
    pub fn origin(&self) -> (u32, u32) {
        (self.place.x, self.place.y)
    }

    pub fn configure_event(&self) -> ConfigureEvent {
        let Rect {
            x,
            y,
            width,
            height,
        } = self.rect;
        ConfigureEvent {
            content: ScreenRect {
                x,
                y,
                width,
                height,
            },
        }
    }

    pub fn rect_on_screen(&self, screen: &Screen) -> Option<Rect> {
        screen
            .scene()
            .surfaces()
            .rect_on_screen(self.shown.as_ref()?)
    }

    pub fn add_damage(&mut self, request: &DamageRequest, screen: &Screen) -> io::Result<()> {
        let &DamageRequest {
            x,
            y,
            width,
            height,
        } = request;
        let rect = Rect {
            x,
            y,
            width,
            height,
        };
        let buffer = self
            .next
            .as_ref()
            .or(self.shown.as_ref())
            .ok_or_else(|| io::Error::other("the client has no buffer"))?;
        if let Some(rect) = screen.scene().surfaces().get(&buffer.id).clip(rect) {
            buffer.damage = Some(buffer.damage.map_or(rect, |damage| damage.union(rect)));
        }
        Ok(())
    }

    /// This function shows the damage of the last buffer. The first damage makes
    /// the full buffer visible in place of the old one. The function returns
    /// `true` for this first damage.
    pub fn finish(&mut self, screen: &mut Screen) -> io::Result<bool> {
        let Some(damage) = self.damage.take() else {
            return Ok(false);
        };
        let surfaces = screen.scene_mut().surfaces_mut();
        let is_new_buffer = if let Some(next) = self.next.take() {
            if let Appearance::WaitsForFade(time) = self.appearance {
                self.appearance = Appearance::FadesIn(Fade::new(Instant::now(), time));
            }
            self.show_picture(&next, surfaces);
            if let Some(old) = self.finished.replace(next) {
                surfaces.remove(old.id);
            }
            FinishedBuffer::Replaced
        } else {
            if let Some(shown) = &self.shown {
                surfaces.mark_changed(shown, damage);
            }
            FinishedBuffer::Kept
        };
        // The client gets the response to `Finish` only after its frame is on the screen.
        screen.refresh().map_err(gfx_error)?;
        Ok(finished_buffer)
    }

    /// This function removes the buffers from the screen.
    pub fn close(self, screen: &mut Screen) -> io::Result<()> {
        for buffer in self.shown.into_iter().chain(self.next) {
            screen.scene_mut().surfaces_mut().remove(buffer);
        }
        screen.refresh().map_err(gfx_error)
    }
}

pub fn texture_size(place: Rect) -> (u32, u32) {
    // A window without space on the screen has an empty place, but a texture has one pixel or
    // more on each side.
    (place.width.max(1), place.height.max(1))
}

pub fn add_hidden_picture(
    place: Rect,
    layer: Layer,
    rank: Rank,
    screen: &mut Screen,
) -> io::Result<SurfaceId> {
    let (width, height) = texture_size(place);
    let texture_rect = Rect {
        width,
        height,
        ..place
    };
    let scene = screen.scene_mut();
    let picture = scene
        .add_at(rank, texture_rect, layer, Opacity::OPAQUE)
        .map_err(gfx_error)?;
    scene.surfaces_mut().set_place(&picture, place);
    Ok(picture)
}
