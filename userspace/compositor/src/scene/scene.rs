use std::rc::Rc;

use gfx::api::{CommandRecorder, GfxAllocator, GfxQueue, Rect};
use gfx::backend::virtio::{VirtioBackend, VirtioDevice, VirtioQueue, VirtioTexture};
use gfx::error::Result;
use kernel_abi::gfx::{TextureDesc, TextureFormat};

use crate::canvas::Canvas;
use crate::outline;
use crate::stack::{Layer, Opacity, Rank, Surface, SurfaceId, SurfaceStack, Texture};

impl Texture for VirtioTexture {
    fn size_px(&self) -> (u32, u32) {
        (self.width(), self.height())
    }
}

/// This is the outline of the place that a dragged window gets.
struct DropOutline {
    /// Each line has a texture as long as one side of the screen, so we can move the outline
    /// to each place without a new texture. The place of a line cuts off its texture.
    lines: [SurfaceId; 4],
    line_width: u32,
    color: u32,
}

impl DropOutline {
    fn has_look(&self, line_width: u32, color: u32) -> bool {
        (self.line_width, self.color) == (line_width, color)
    }
}

pub struct Scene {
    backend: VirtioBackend,
    surfaces: SurfaceStack<VirtioTexture>,
    /// This surface is below all other surfaces and covers the full screen.
    background: SurfaceId,
    background_queue: VirtioQueue,
    drop_outline: Option<DropOutline>,
    picture: Canvas,
}

impl Scene {
    /// The new scene has only the background. The first [`Scene::redraw`]
    /// draws the full picture.
    pub fn new(device: Rc<VirtioDevice>, width: u32, height: u32) -> Result<Self> {
        let mut backend = VirtioBackend::new(device.clone());
        let picture = alloc_texture(&mut backend, width, height)?;
        let picture = Canvas::new(device.clone(), &mut backend, picture)?;

        let background = alloc_texture(&mut backend, width, height)?;
        let _fence = VirtioQueue::new(device, &background)?.submit(|rec| {
            rec.clear(BACKGROUND);
            Ok(())
        })?;
        let mut surfaces = SurfaceStack::new(width, height);
        let background = surfaces.add(Surface::new(
            background_texture,
            (0, 0),
            Layer::Background,
            Opacity::OPAQUE,
        ));
        surfaces.show(&background);
        let mut scene = Self {
            device,
            backend,
            surfaces,
            picture,
        };
        scene.set_background(background)?;
        Ok(scene)
    }

    /// Changes the color of each pixel that no other surface covers.
    pub fn set_background(&mut self, color: u32) -> Result<()> {
        let _fence = self.background_queue.submit(|rec| {
            rec.clear(color);
            Ok(())
        })?;
        let texture = self.surfaces.get(&self.background).texture();
        let full = Rect {
            x: 0,
            y: 0,
            width: texture.width(),
            height: texture.height(),
        };
        self.surfaces.mark_changed(&self.background, full);
        Ok(())
    }

    /// Shows an outline with this color and this line width inside `place`, above all
    /// windows. `color` is an opaque `0xAARRGGBB` pixel. It replaces the outline of the last
    /// call.
    pub fn show_drop_outline(&mut self, place: Rect, line_width: u32, color: u32) -> Result<()> {
        let is_same_look = self
            .drop_outline
            .as_ref()
            .is_some_and(|outline| outline.has_look(line_width, color));
        if !is_same_look {
            self.hide_drop_outline();
            self.drop_outline = Some(self.new_drop_outline(line_width, color)?);
        }
        if let Some(DropOutline { lines, .. }) = &self.drop_outline {
            for (line, place) in lines.iter().zip(outline::lines(place, line_width)) {
                self.surfaces.set_place(line, place);
            }
        }
        Ok(())
    }

    pub fn hide_drop_outline(&mut self) {
        if let Some(DropOutline { lines, .. }) = self.drop_outline.take() {
            for line in lines {
                self.surfaces.remove(line);
            }
        }
    }

    /// Makes the visible lines of an outline around the full screen.
    fn new_drop_outline(&mut self, line_width: u32, color: u32) -> Result<DropOutline> {
        let screen = Rect {
            x: 0,
            y: 0,
            width: self.picture.width(),
            height: self.picture.height(),
        };
        let [top, bottom, left, right] = outline::lines(screen, line_width);
        let mut add_line = |rect| self.add_filled(rect, Layer::DropOutline, color);
        Ok(DropOutline {
            lines: [
                add_line(top)?,
                add_line(bottom)?,
                add_line(left)?,
                add_line(right)?,
            ],
            line_width,
            color,
        })
    }

    /// Adds a visible surface above the other surfaces of `layer`, and fills its texture with
    /// `color`, an `0xAARRGGBB` pixel.
    fn add_filled(&mut self, rect: Rect, layer: Layer, color: u32) -> Result<SurfaceId> {
        let id = self.add(rect, layer, Opacity::OPAQUE)?;
        let texture = self.surfaces.get(&id).texture();
        let _fence = VirtioQueue::new(self.device.clone(), texture)?.submit(|rec| {
            rec.clear(color);
            Ok(())
        })?;
        self.surfaces.show(&id);
        Ok(id)
    }

    /// The new surface is hidden. It has a new texture, and it is above the other surfaces of
    /// `layer`.
    pub fn add(&mut self, rect: Rect, layer: Layer, opacity: Opacity) -> Result<SurfaceId> {
        let rank = self.surfaces.next_rank();
        self.add_at(rank, rect, layer, opacity)
    }

    /// The new surface is hidden, and it has a new texture.
    pub fn add_at(
        &mut self,
        rank: Rank,
        rect: Rect,
        layer: Layer,
        opacity: Opacity,
    ) -> Result<SurfaceId> {
        let texture = alloc_texture(&mut self.backend, rect.width, rect.height)?;
        let surface = Surface::new(texture, (rect.x, rect.y), layer, opacity);
        Ok(self.surfaces.add_at(rank, surface))
    }

    #[must_use]
    pub fn surfaces(&self) -> &SurfaceStack<VirtioTexture> {
        &self.surfaces
    }

    /// A change of the surfaces is in the picture after [`Scene::redraw`].
    pub fn surfaces_mut(&mut self) -> &mut SurfaceStack<VirtioTexture> {
        &mut self.surfaces
    }

    #[must_use]
    pub fn picture(&self) -> &VirtioTexture {
        self.picture.texture()
    }

    /// Returns the rectangles of the picture that changed.
    pub fn redraw(&mut self) -> Result<Vec<Rect>> {
        let changed_rects = self.surfaces.take_changed_rects();
        for &rect in &changed_rects {
            for part in self.surfaces.parts_in(rect) {
                self.picture.draw(&mut self.backend, &part)?;
            }
        }
        Ok(changed_rects)
    }
}

fn fill(queue: &mut VirtioQueue, argb: u32) -> Result<()> {
    let _fence = queue.submit(|rec| {
        rec.clear(argb);
        Ok(())
    })?;
    Ok(())
}

pub(crate) fn alloc_texture(
    backend: &mut VirtioBackend,
    width: u32,
    height: u32,
) -> Result<VirtioTexture> {
    backend.alloc_texture(&TextureDesc {
        width,
        height,
        format: TextureFormat::Rgba8Unorm,
    })
}
