use std::io;
use std::time::{Duration, Instant};

use compositor_protocol::window::{ConfigureEvent, DamageRequest, ScreenRect};
use compositor_scene::Screen;
use compositor_scene::fade::Fade;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId, SurfaceStack, Texture};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use crate::gfx_error;

/// This is what the user sees of a surface that has a finished buffer.
pub enum Appearance {
    Hidden,
    FadesIn(Fade),
    Opaque,
}

impl Visibility {
    fn opacity(&self) -> Option<Opacity> {
        match self {
            Self::Hidden => None,
            Self::FadesIn(fade) => Some(fade.opacity()),
            Self::Opaque => Some(Opacity::OPAQUE),
        }
    }
}

/// This is the part of the screen that belongs to one client.
pub struct ClientSurface {
    /// This is the place that the compositor gives to the surface.
    rect: Rect,
    layer: Layer,
    rank: Rank,
    appearance: Appearance,
    /// This is the last buffer that the client finished. It has the look of
    /// `appearance`.
    finished: Option<SurfaceId>,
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
    /// The new surface is above all older surfaces of `layer`.
    pub fn new(place: Rect, layer: Layer, visibility: Visibility, screen: &mut Screen) -> Self {
        Self {
            place,
            layer,
            rank: screen.scene_mut().surfaces_mut().next_rank(),
            visibility,
            is_covered: false,
            backdrop: None,
            finished: None,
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
        self.finished
            .as_ref()
            .is_some_and(|buffer| buffer.id == *id)
    }

    /// The surface with the highest rank is above all other surfaces of its layer.
    pub fn rank(&self) -> Rank {
        self.rank
    }

    /// This function returns the position of the top-left corner on the screen.
    pub fn origin(&self) -> (u32, u32) {
        (self.place.x, self.place.y)
    }

    /// This function moves the buffers to the new place, which cuts them off at its
    /// edges. It returns the event for the client when the place changes. A smaller
    /// buffer keeps its size until the client finishes a new one.
    pub fn set_rect<T: Texture>(
        &mut self,
        place: Rect,
        stack: &mut SurfaceStack<T>,
    ) -> Option<ConfigureEvent> {
        if place == self.place {
            return None;
        }
        self.place = place;
        for buffer in self.finished.iter().chain(&self.next) {
            stack.move_to(buffer, (rect.x, rect.y));
        }
        Some(self.configure_event())
    }

    /// This function makes the last finished buffer visible. A `fade_time` that is not
    /// zero starts a fade. The function returns an error when the client has no
    /// finished buffer.
    pub fn show<T>(&mut self, fade_time: Duration, stack: &mut SurfaceStack<T>) -> io::Result<()> {
        let buffer = self
            .finished
            .as_ref()
            .ok_or_else(|| io::Error::other("the client has no finished buffer"))?;
        self.appearance = if fade_time.is_zero() {
            Appearance::Opaque
        } else {
            Appearance::FadesIn(Fade::new(Instant::now(), fade_time))
        };
        show_buffer(buffer, &self.appearance, stack);
        Ok(())
    }

    pub fn hide<T>(&mut self, stack: &mut SurfaceStack<T>) {
        self.appearance = Appearance::Hidden;
        if let Some(buffer) = &self.finished {
            stack.hide(buffer);
        }
    }

    pub fn next_fade_step(&self) -> Option<Instant> {
        match &self.appearance {
            Appearance::FadesIn(fade) => Some(fade.next_step()),
            Appearance::Hidden | Appearance::Opaque => None,
        }
    }

    pub fn advance_fade<T>(
        &mut self,
        now: Instant,
        stack: &mut SurfaceStack<T>,
    ) -> Option<FadeStep> {
        let Visibility::FadesIn(fade) = &mut self.visibility else {
            return None;
        };
        let opacity = fade.advance(now)?;
        if let Some(buffer) = &self.finished {
            stack.set_opacity(buffer, opacity);
        }
        Some(FadeStep { opacity, elapsed })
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
            .rect_on_screen(&self.finished.as_ref()?.id)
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
            .last_buffer_mut()
            .ok_or_else(|| io::Error::other("the client has no buffer"))?;
        if let Some(rect) = screen.scene().surfaces().get(&buffer.id).clip(rect) {
            buffer.damage = Some(buffer.damage.map_or(rect, |damage| damage.union(rect)));
        }
        Ok(())
    }

    fn last_buffer_mut(&mut self) -> Option<&mut Buffer> {
        self.next.as_mut().or(self.finished.as_mut())
    }

    pub fn finish(&mut self, screen: &mut Screen) -> io::Result<FinishedBuffer> {
        let Some(damage) = self
            .last_buffer_mut()
            .and_then(|buffer| buffer.damage.take())
        else {
            return Ok(FinishedBuffer::Kept);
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
            if let Some(finished) = &self.finished {
                surfaces.mark_changed(&finished.id, damage);
            }
            FinishedBuffer::Kept
        };
        // The client gets the response to `Finish` only after its frame is on the screen.
        screen.refresh().map_err(gfx_error)?;
        Ok(finished_buffer)
    }

    /// This function removes the buffers from the screen.
    pub fn close(self, screen: &mut Screen) -> io::Result<()> {
        for buffer in self.finished.into_iter().chain(self.next) {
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
