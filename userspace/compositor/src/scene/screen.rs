use std::collections::BTreeMap;
use std::rc::Rc;

use compositor_cursor::arrow::{Arrow, VERTEX_COUNT};
use compositor_cursor::pointer::{Pointer, PointerChange};
use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxQueue, PipelineDesc, Rect,
};
use gfx::backend::virtio::tgsi::{
    GOURAUD_ATTRIBUTES, GOURAUD_FRAGMENT, GOURAUD_STRIDE, GOURAUD_VERTEX,
};
use gfx::backend::virtio::{
    VirtioBackend, VirtioBuffer, VirtioDevice, VirtioPipeline, VirtioQueue, VirtioTexture,
};
use gfx::error::Result;
use kernel_abi::gfx::{BufferDesc, TextureDesc, TextureFormat};

use crate::Scene;

const CURSOR_VERTEX_BYTES: usize = VERTEX_COUNT * GOURAUD_STRIDE;

pub struct Screen {
    device: Rc<VirtioDevice>,
    scene: Scene,
    scanout: VirtioTexture,
    scanout_queue: VirtioQueue,
    cursor_pipeline: VirtioPipeline,
    cursor_vertices: VirtioBuffer,
    pointer: Pointer,
    arrow: Arrow,
}

impl Screen {
    /// Opens the display. The first [`Screen::refresh`] draws the picture.
    pub fn open() -> Result<Self> {
        let device = VirtioDevice::open_display()?;
        let info = device.info();
        let (width, height) = (info.width, info.height);
        let mut backend = VirtioBackend::new(device.clone());
        let scanout = alloc_texture(&mut backend, width, height)?;
        device.set_scanout(&scanout)?;

        let vertex_shader = backend.compile_shader(GOURAUD_VERTEX)?;
        let pixel_shader = backend.compile_shader(GOURAUD_FRAGMENT)?;
        let cursor_pipeline = backend.compile_pipeline(&PipelineDesc {
            vertex_shader: &vertex_shader,
            pixel_shader: &pixel_shader,
            vertex_stride: GOURAUD_STRIDE,
            vertex_attributes: &GOURAUD_ATTRIBUTES,
            blend: BlendMode::Replace,
            scissor: false,
        })?;
        let cursor_vertices = backend.alloc_buffer(&BufferDesc {
            size: CURSOR_VERTEX_BYTES,
            is_dynamic: true,
        })?;
        Ok(Self {
            scene: Scene::new(device.clone(), width, height)?,
            scanout_queue: VirtioQueue::new(device.clone(), &scanout)?,
            device,
            scanout,
            cursor_pipeline,
            cursor_vertices,
            pointer: Pointer::new(width, height),
            arrow: Arrow::new(width, height),
        })
    }

    #[must_use]
    pub fn width(&self) -> u32 {
        self.scanout.texture().width()
    }

    #[must_use]
    pub fn height(&self) -> u32 {
        self.scanout.texture().height()
    }

    #[must_use]
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// A change of the scene is on the display after [`Screen::refresh`].
    pub fn scene_mut(&mut self) -> &mut Scene {
        &mut self.scene
    }

    #[must_use]
    pub fn pointer(&self) -> &Pointer {
        &self.pointer
    }

    #[must_use]
    pub fn arrow(&self) -> &Arrow {
        &self.arrow
    }

    pub fn wait_fence(&self, fence: u64) -> Result<()> {
        self.device.wait_fence(fence)
    }

    pub fn refresh(&mut self) -> Result<()> {
        let changed_rects = self.scene.redraw()?;
        self.present(&changed_rects)
    }

    /// Applies one batch of input events. When the batch moves the cursor or
    /// changes a button, it draws the old and the new area of the cursor again.
    /// Returns the changes of the batch in sequence.
    pub fn move_cursor(
        &mut self,
        events: impl IntoIterator<Item = libinput::Event>,
    ) -> Result<Vec<PointerChange>> {
        let before = self.cursor_bounds();
        let changes: Vec<PointerChange> = events
            .into_iter()
            .filter_map(|event| self.pointer.apply(event))
            .collect();
        if !changes.is_empty() {
            self.show(&[before.union(self.cursor_bounds())])?;
        }
        Ok(changes)
    }

    /// Reads one pixel of the display back from the device. Returns `None` for
    /// a pixel outside the display.
    pub fn probe(&self, (x, y): (u32, u32)) -> Result<Option<u32>> {
        if x >= self.width() || y >= self.height() {
            return Ok(None);
        }
        let rect = Rect {
            x,
            y,
            width: 1,
            height: 1,
        };
        self.device.read_back(self.scanout.texture(), rect)?;
        let index = y as usize * self.width() as usize + x as usize;
        Ok(Some(self.scanout.texture().pixels()[index]))
    }

    fn cursor_bounds(&self) -> Rect {
        self.arrow.bounds(self.pointer.position())
    }

    fn cursor_rect(&self) -> Option<Rect> {
        self.cursor_images
            .visible_part(self.cursor, self.size())
            .map(|part| part.visible.screen_rect())
    }

    fn present(&mut self, changed_rects: &[Rect]) -> Result<()> {
        if changed_rects.is_empty() {
            return Ok(());
        }
        let cursor = self
            .cursor_placement()
            .filter(|cursor| rects.iter().any(|rect| rect.intersects(cursor.on_screen())));
        // The blend uses the pixels below the cursor. Thus the full area of the
        // cursor gets the pixels of the scene first.
        let below_cursor = cursor.map(Placement::on_screen);
        let _fence = self.scanout_queue.submit(|rec| {
            for &rect in rects {
                rec.blit(self.scene.picture(), rect, rect.x, rect.y)?;
            }
            if touches_cursor {
                rec.bind_pipeline(&self.cursor_pipeline);
                rec.bind_vertex_buffer(&self.cursor_vertices);
                rec.draw(VERTEX_COUNT as u32)?;
            }
            Ok(())
        })?;
        if let (Some(Placement { source, x, y }), Some(shape)) = (cursor, self.cursor.shape) {
            let part = SurfacePart {
                texture: &self.cursor_images[&shape].texture,
                source,
                x,
                y,
                opacity: Opacity::OPAQUE,
            };
            self.blender
                .draw(&mut self.backend, &mut self.scanout_queue, &part)?;
        }
        self.scanout.queue().present()
    }

    /// Writes the cursor as gouraud vertices. Each vertex is `(x, y, r, g, b)` as `f32`.
    fn pack_cursor_vertices(&mut self) {
        let vertices = self
            .arrow
            .vertices(self.pointer.position(), self.pointer.buttons());
        let mut floats = self
            .cursor_vertices
            .data_mut()
            .as_chunks_mut::<{ size_of::<f32>() }>()
            .0
            .iter_mut();
        for vertex in vertices {
            for value in vertex.clip.into_iter().chain(vertex.rgb.0) {
                floats
                    .next()
                    .expect("the buffer holds CURSOR_VERTEX_BYTES")
                    .copy_from_slice(&value.to_ne_bytes());
            }
        }
    }
}
