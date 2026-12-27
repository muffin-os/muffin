use std::io;
use std::time::{Duration, Instant};

use compositor_protocol::window::{ConfigureEvent, DamageRequest, ScreenRect};
use compositor_scene::Screen;
use compositor_scene::fade::Fade;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId, SurfaceStack, Texture};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use crate::gfx_error;

/// This is what the user sees of a surface. The user sees nothing of a surface that has
/// no finished buffer.
pub enum Appearance {
    Hidden,
    /// The surface has no finished buffer yet. The fade of this time starts with the first
    /// one, because the user sees nothing before it.
    WaitsForFade(Duration),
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
    /// A window in the full screen covers this surface, so its buffers are hidden.
    is_covered: bool,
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
        let id = add_hidden_picture(self.place, self.layer, self.rank, screen)?;
        let next = self.next.insert(Buffer { id, damage: None });
        Ok(screen.scene().surfaces().get(&next.id).texture())
    }

    pub fn is_finished_buffer(&self, id: &SurfaceId) -> bool {
        self.finished
            .as_ref()
            .is_some_and(|buffer| buffer.id == *id)
    }

    /// This function returns the position of the top-left corner on the screen.
    pub fn origin(&self) -> (u32, u32) {
        (self.place.x, self.place.y)
    }

    /// Returns the event for the client when the place changes.
    pub fn set_place<T: Texture>(
        &mut self,
        place: Rect,
        stack: &mut SurfaceStack<T>,
    ) -> Option<ConfigureEvent> {
        if place == self.place {
            return None;
        }
        self.place = place;
        for buffer in self.finished.iter().chain(&self.next) {
            stack.set_place(&buffer.id, place);
        }
        Some(self.configure_event())
    }

    pub fn has_finished_buffer(&self) -> bool {
        self.finished.is_some()
    }

    /// This function makes the surface visible. A `fade_time` that is not zero starts a
    /// fade. Without a finished buffer, the surface appears when the client finishes the
    /// first one.
    pub fn show<T>(&mut self, fade_time: Duration, stack: &mut SurfaceStack<T>) {
        self.appearance = match &self.finished {
            _ if fade_time.is_zero() => Appearance::Opaque,
            Some(_) => Appearance::FadesIn(Fade::new(Instant::now(), fade_time)),
            None => Appearance::WaitsForFade(fade_time),
        };
        self.show_finished(stack);
    }

    pub fn set_covered<T>(&mut self, is_covered: bool, stack: &mut SurfaceStack<T>) {
        if self.is_covered == is_covered {
            return;
        }
        self.is_covered = is_covered;
        match &self.finished {
            Some(buffer) if is_covered => stack.hide(buffer),
            _ => self.show_finished(stack),
        }
    }

    /// This function shows the finished buffer with the opacity of the appearance. It has
    /// no effect without a finished buffer, while the appearance shows nothing, or while a
    /// window in the full screen covers the surface.
    fn show_finished<T>(&self, stack: &mut SurfaceStack<T>) {
        if let Some(buffer) = &self.finished
            && let Some(opacity) = self.appearance.opacity()
            && !self.is_covered
        {
            stack.set_opacity(buffer, opacity);
            stack.show(buffer);
        }
    }

    pub fn is_hidden(&self) -> bool {
        matches!(self.visibility, Visibility::Hidden)
    }

    pub fn hide<T>(&mut self, stack: &mut SurfaceStack<T>) {
        self.appearance = Appearance::Hidden;
        if let Some(buffer) = &self.finished {
            stack.hide(buffer);
        }
    }

    pub fn next_fade_step(&self) -> Option<Instant> {
        match &self.visibility {
            Visibility::FadesIn(fade) => Some(fade.next_step()),
            Visibility::Hidden | Visibility::Opaque => None,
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
        let Rect { x, y, .. } = self.place;
        let (width, height) = texture_size(self.place);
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
    pub fn close<T>(self, stack: &mut SurfaceStack<T>) {
        for buffer in self.finished.into_iter().chain(self.next) {
            stack.remove(buffer);
        }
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
