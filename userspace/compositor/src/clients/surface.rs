use std::io;
use std::time::{Duration, Instant};

use compositor_protocol::window::{ConfigureEvent, DamageRequest, ScreenRect};
use compositor_scene::Screen;
use compositor_scene::fade::Fade;
use compositor_scene::stack::{Layer, Opacity, Rank, SurfaceId, SurfaceStack, Texture};
use gfx::api::Rect;
use gfx::backend::virtio::VirtioTexture;

use crate::gfx_error;

pub enum Visibility {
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

pub struct FadeStep {
    pub opacity: Opacity,
    pub elapsed: Duration,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FinishedBuffer {
    Replaced,
    Kept,
}

struct Buffer {
    id: SurfaceId,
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

    pub fn show<T>(&mut self, fade_time: Duration, stack: &mut SurfaceStack<T>) {
        self.visibility = if fade_time.is_zero() {
            Visibility::Opaque
        } else {
            Visibility::FadesIn(Fade::new(Instant::now(), fade_time))
        };
        self.show_finished_buffer(stack);
    }

    pub fn set_covered<T>(&mut self, is_covered: bool, stack: &mut SurfaceStack<T>) {
        if self.is_covered == is_covered {
            return;
        }
        self.is_covered = is_covered;
        if is_covered {
            self.hide_finished_buffer(stack);
        } else {
            self.show_finished_buffer(stack);
        }
    }

    fn show_finished_buffer<T>(&self, stack: &mut SurfaceStack<T>) {
        if let Some(buffer) = &self.finished {
            self.show_like_surface(&buffer.id, stack);
        }
    }

    fn hide_finished_buffer<T>(&self, stack: &mut SurfaceStack<T>) {
        if let Some(buffer) = &self.finished {
            stack.hide(&buffer.id);
        }
    }

    /// Has no effect while this surface is hidden or covered.
    pub fn show_like_surface<T>(&self, picture: &SurfaceId, stack: &mut SurfaceStack<T>) {
        if let Some(opacity) = self.visibility.opacity()
            && !self.is_covered
        {
            stack.set_opacity(picture, opacity);
            stack.show(picture);
        }
    }

    pub fn is_hidden(&self) -> bool {
        matches!(self.visibility, Visibility::Hidden)
    }

    pub fn hide<T>(&mut self, stack: &mut SurfaceStack<T>) {
        self.visibility = Visibility::Hidden;
        self.hide_finished_buffer(stack);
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
        let elapsed = fade.elapsed(now);
        if let Some(buffer) = &self.finished {
            stack.set_opacity(&buffer.id, opacity);
        }
        if opacity.is_opaque() {
            self.visibility = Visibility::Opaque;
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
        let finished_buffer = if let Some(next) = self.next.take() {
            self.show_like_surface(&next.id, surfaces);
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

    pub fn close<T>(self, stack: &mut SurfaceStack<T>) {
        for buffer in self.finished.into_iter().chain(self.next) {
            stack.remove(buffer.id);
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
