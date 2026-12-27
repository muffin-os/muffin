use std::rc::Rc;

use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxQueue, PipelineDesc, Rect,
};
use gfx::backend::virtio::tgsi::{
    EGUI_ATTRIBUTES, EGUI_FRAGMENT, EGUI_STRIDE, EGUI_VERTEX, write_egui_vertex,
};
use gfx::backend::virtio::{
    ShaderKind, TextureFilter, TextureWrap, VirtioBackend, VirtioBuffer, VirtioDevice,
    VirtioPipeline, VirtioQueue, VirtioSampler, VirtioTexture,
};
use gfx::error::Result;
use kernel_abi::gfx::BufferDesc;

use crate::stack::{Opacity, SurfacePart};

const TRIANGLES_PER_RECT: usize = 2;
const VERTEX_COUNT: usize = 3 * TRIANGLES_PER_RECT;

pub(crate) struct Canvas {
    texture: VirtioTexture,
    queue: VirtioQueue,
    pipeline: VirtioPipeline,
    sampler: VirtioSampler,
    vertices: VirtioBuffer,
}

impl Canvas {
    pub(crate) fn new(
        device: Rc<VirtioDevice>,
        backend: &mut VirtioBackend,
        texture: VirtioTexture,
    ) -> Result<Self> {
        // The shaders of egui multiply a texture by a color with alpha, so they also draw a
        // surface with an opacity.
        let vertex_shader = backend.compile_shader(EGUI_VERTEX)?;
        let pixel_shader = backend.compile_shader(EGUI_FRAGMENT)?;
        let pipeline = backend.compile_pipeline(&PipelineDesc {
            vertex_shader: &vertex_shader,
            pixel_shader: &pixel_shader,
            vertex_stride: EGUI_STRIDE,
            vertex_attributes: &EGUI_ATTRIBUTES,
            blend: BlendMode::PremultipliedAlpha,
            scissor: false,
        })?;
        Ok(Self {
            queue: VirtioQueue::new(device, &texture)?,
            pipeline,
            sampler: backend.create_sampler(TextureFilter::Nearest, TextureWrap::ClampToEdge)?,
            vertices: backend.alloc_buffer(&BufferDesc {
                size: VERTEX_COUNT * EGUI_STRIDE,
                is_dynamic: true,
            })?,
            texture,
        })
    }

    pub(crate) fn texture(&self) -> &VirtioTexture {
        &self.texture
    }

    pub(crate) fn queue(&mut self) -> &mut VirtioQueue {
        &mut self.queue
    }

    pub(crate) fn draw(
        &mut self,
        backend: &mut VirtioBackend,
        part: &SurfacePart<'_, VirtioTexture>,
    ) -> Result<()> {
        if part.opacity.is_opaque() {
            self.copy(part)
        } else {
            self.blend(backend, part)
        }
    }

    fn copy(&mut self, part: &SurfacePart<'_, VirtioTexture>) -> Result<()> {
        let (x, y) = part.visible.screen_position;
        let _fence = self
            .queue
            .submit(|rec| rec.blit(part.texture, part.visible.source, x, y))?;
        Ok(())
    }

    pub(crate) fn blend(
        &mut self,
        backend: &mut VirtioBackend,
        part: &SurfacePart<'_, VirtioTexture>,
    ) -> Result<()> {
        self.pack_vertices(part);
        let view = backend.create_texture_view(part.texture)?;
        let target_size = [
            self.texture.width() as f32,
            self.texture.height() as f32,
            0.0,
            0.0,
        ];
        let _fence = self.queue.submit(|rec| {
            rec.bind_pipeline(&self.pipeline);
            rec.set_constants(ShaderKind::Vertex, &target_size);
            rec.bind_vertex_buffer(&self.vertices);
            rec.bind_texture(&view, self.sampler);
            rec.draw(VERTEX_COUNT as u32)
        })?;
        Ok(())
    }

    fn pack_vertices(&mut self, part: &SurfacePart<'_, VirtioTexture>) {
        let Rect {
            x,
            y,
            width,
            height,
        } = part.visible.source;
        let (screen_x, screen_y) = part.visible.screen_position;
        let Opacity(alpha) = part.opacity;
        let premultiplied_white = [alpha; 4];
        let corners = [(0, 0), (width, 0), (0, height), (width, height)];
        let slots = self.vertices.data_mut().as_chunks_mut::<EGUI_STRIDE>().0;
        for (slot, corner) in slots.iter_mut().zip([0, 1, 2, 2, 1, 3]) {
            let (dx, dy) = corners[corner];
            write_egui_vertex(
                slot,
                [(screen_x + dx) as f32, (screen_y + dy) as f32],
                [
                    (x + dx) as f32 / part.texture.width() as f32,
                    (y + dy) as f32 / part.texture.height() as f32,
                ],
                premultiplied_white,
            );
        }
    }
}
