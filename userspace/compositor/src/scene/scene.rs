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

struct DropOutline {
    // Each line has a texture as long as one side of the screen. Thus we can move the outline to
    // each place without a new texture, because the place of a line cuts off its texture.
    lines: [SurfaceId; 4],
    line_width: u32,
    argb: u32,
}

impl DropOutline {
    fn has_look(&self, line_width: u32, argb: u32) -> bool {
        (self.line_width, self.argb) == (line_width, argb)
    }
}

pub struct Scene {
    device: Rc<VirtioDevice>,
    backend: VirtioBackend,
    surfaces: SurfaceStack<VirtioTexture>,
    background: SurfaceId,
    background_queue: VirtioQueue,
    drop_outline: Option<DropOutline>,
    picture: Canvas,
}

impl Scene {
    pub fn new(
        device: Rc<VirtioDevice>,
        width: u32,
        height: u32,
        background_argb: u32,
    ) -> Result<Self> {
        let mut backend = VirtioBackend::new(device.clone());
        let picture = alloc_texture(&mut backend, width, height)?;
        let picture = Canvas::new(device.clone(), &mut backend, picture)?;

        let background_texture = alloc_texture(&mut backend, width, height)?;
        let background_queue = VirtioQueue::new(device.clone(), &background_texture)?;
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
            background,
            background_queue,
            drop_outline: None,
            picture,
        };
        scene.set_background_color(background_argb)?;
        Ok(scene)
    }

    pub fn set_background_color(&mut self, argb: u32) -> Result<()> {
        fill(&mut self.background_queue, argb)?;
        self.surfaces.mark_fully_changed(&self.background);
        Ok(())
    }

    /// Shows an outline inside `place`, above all windows. It replaces the outline of the last
    /// call.
    pub fn show_drop_outline(
        &mut self,
        place: Rect,
        line_width: u32,
        opaque_argb: u32,
    ) -> Result<()> {
        let outline = match self.drop_outline.take() {
            Some(outline) if outline.has_look(line_width, opaque_argb) => outline,
            old => {
                if let Some(old) = old {
                    self.remove_drop_outline(old);
                }
                self.show_full_screen_outline(line_width, opaque_argb)?
            }
        };
        for (line, place) in outline.lines.iter().zip(outline::lines(place, line_width)) {
            self.surfaces.set_place(line, place);
        }
        self.drop_outline = Some(outline);
        Ok(())
    }

    pub fn hide_drop_outline(&mut self) {
        if let Some(outline) = self.drop_outline.take() {
            self.remove_drop_outline(outline);
        }
    }

    fn remove_drop_outline(&mut self, outline: DropOutline) {
        for line in outline.lines {
            self.surfaces.remove(line);
        }
    }

    fn show_full_screen_outline(&mut self, line_width: u32, argb: u32) -> Result<DropOutline> {
        let [top, bottom, left, right] = outline::lines(self.surfaces.screen(), line_width);
        let mut show_line = |rect| self.show_filled_surface(rect, Layer::DropOutline, argb);
        Ok(DropOutline {
            lines: [
                show_line(top)?,
                show_line(bottom)?,
                show_line(left)?,
                show_line(right)?,
            ],
            line_width,
            argb,
        })
    }

    fn show_filled_surface(&mut self, rect: Rect, layer: Layer, argb: u32) -> Result<SurfaceId> {
        let id = self.add(rect, layer, Opacity::OPAQUE)?;
        let texture = self.surfaces.get(&id).texture();
        fill(&mut VirtioQueue::new(self.device.clone(), texture)?, argb)?;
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
