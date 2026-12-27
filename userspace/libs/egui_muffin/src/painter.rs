//! This module draws egui meshes into the window texture through virgl.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::rc::Rc;
use std::{io, mem};

use egui::epaint::{ImageDelta, Primitive};
use egui::{
    ClippedPrimitive, Color32, ColorImage, ImageData, TextureId, TextureOptions, TexturesDelta,
};
use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxFence, GfxQueue, PipelineDesc, Rect,
};
use gfx::backend::virtio::tgsi::{EGUI_ATTRIBUTES, EGUI_FRAGMENT, EGUI_STRIDE, EGUI_VERTEX};
use gfx::backend::virtio::{
    IndexFormat, ShaderKind, TextureFilter, TextureWrap, VirtioBackend, VirtioBuffer, VirtioDevice,
    VirtioPipeline, VirtioQueue, VirtioSampler, VirtioTexture, VirtioTextureView,
};
use kernel_abi::gfx::{BufferDesc, TextureDesc, TextureFormat};

use crate::gfx_error;
use crate::mesh::{argb, opaque_argb, scissor_rect, write_vertex};

/// This is the largest texture side that egui can ask for. The host does not
/// report its limit. Each texture needs physically contiguous shm frames, so
/// the value stays small.
pub const MAX_TEXTURE_SIDE: usize = 2048;

const INDEX_BYTES: usize = size_of::<u32>();
/// The first buffers hold this number of vertices and indices. A frame with
/// more grows the buffer to the next power of two.
const INITIAL_VERTICES: usize = 4096;
const INITIAL_INDICES: usize = 3 * INITIAL_VERTICES;

struct Texture {
    texture: VirtioTexture,
    view: VirtioTextureView,
    sampler: VirtioSampler,
}

impl Texture {
    fn has_size(&self, width: usize, height: usize) -> bool {
        (self.texture.width(), self.texture.height()) == (width as u32, height as u32)
    }

    /// This function copies `image` to the pixels at `(x, y)` and uploads
    /// them. It returns an error when `image` does not fit into the texture at
    /// that position.
    fn write(
        &mut self,
        device: &VirtioDevice,
        (x, y): (usize, usize),
        image: &ColorImage,
    ) -> io::Result<()> {
        let [width, height] = image.size;
        let stride = self.texture.width() as usize;
        if x + width > stride || y + height > self.texture.height() as usize {
            return Err(io::Error::other(format!(
                "update {width}x{height} at ({x},{y}) is outside the {stride}x{} texture",
                self.texture.height()
            )));
        }
        let pixels = self.texture.pixels_mut();
        for (row, source) in image.pixels.chunks_exact(width).enumerate() {
            let begin = (y + row) * stride + x;
            for (target, color) in pixels[begin..begin + width].iter_mut().zip(source) {
                *target = argb(*color);
            }
        }
        let rect = Rect {
            x: x as u32,
            y: y as u32,
            width: width as u32,
            height: height as u32,
        };
        device.upload(&self.texture, rect).map_err(gfx_error)
    }
}

/// `Painter` draws the egui meshes into one target texture.
pub struct Painter {
    device: Rc<VirtioDevice>,
    backend: VirtioBackend,
    queue: VirtioQueue,
    pipeline: VirtioPipeline,
    vertices: VirtioBuffer,
    indices: VirtioBuffer,
    textures: HashMap<TextureId, Texture>,
    /// The map holds one sampler for each magnification filter and wrap mode that egui uses.
    samplers: HashMap<(egui::TextureFilter, egui::TextureWrapMode), VirtioSampler>,
}

impl Painter {
    /// `Painter::new` prepares the egui pipeline for draws into `target`.
    pub fn new(device: Rc<VirtioDevice>, target: &VirtioTexture) -> io::Result<Self> {
        let mut backend = VirtioBackend::new(device.clone());
        let vertex_shader = backend.compile_shader(EGUI_VERTEX).map_err(gfx_error)?;
        let pixel_shader = backend.compile_shader(EGUI_FRAGMENT).map_err(gfx_error)?;
        let pipeline = backend
            .compile_pipeline(&PipelineDesc {
                vertex_shader: &vertex_shader,
                pixel_shader: &pixel_shader,
                vertex_stride: EGUI_STRIDE,
                vertex_attributes: &EGUI_ATTRIBUTES,
                blend: BlendMode::PremultipliedAlpha,
                scissor: true,
            })
            .map_err(gfx_error)?;
        let vertices = alloc_buffer(&mut backend, INITIAL_VERTICES * EGUI_STRIDE)?;
        let indices = alloc_buffer(&mut backend, INITIAL_INDICES * INDEX_BYTES)?;
        let queue = VirtioQueue::new(device.clone(), target).map_err(gfx_error)?;
        Ok(Self {
            device,
            backend,
            queue,
            pipeline,
            vertices,
            indices,
            textures: HashMap::new(),
            samplers: HashMap::new(),
        })
    }

    /// The egui textures stay valid.
    pub fn set_target(&mut self, target: &VirtioTexture) -> io::Result<()> {
        self.queue = VirtioQueue::new(self.device.clone(), target).map_err(gfx_error)?;
        Ok(())
    }

    /// `Painter::paint` applies the texture changes of `textures`, fills the
    /// target with `clear` and draws the meshes of `primitives` on it. It
    /// returns the fence id of the draws. The fill ignores the alpha of
    /// `clear`, because the compositor copies the window without a blend.
    pub fn paint(
        &mut self,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        textures: &mut TexturesDelta,
        clear: Color32,
    ) -> io::Result<u64> {
        self.set_textures(textures)?;
        let fence = self.draw(pixels_per_point, primitives, clear)?;
        self.free_textures(textures);
        Ok(fence)
    }

    pub(crate) fn set_textures(&mut self, textures: &mut TexturesDelta) -> io::Result<()> {
        for (id, deltas) in textures.set.drain() {
            for delta in deltas {
                self.set_texture(id, &delta)?;
            }
        }
        Ok(())
    }

    pub(crate) fn free_textures(&mut self, textures: &mut TexturesDelta) {
        // Each earlier submit is complete when it returns, so the drop can release the
        // view and the texture of a released id immediately.
        for id in textures.free.drain() {
            self.textures.remove(&id);
        }
    }

    pub(crate) fn draw_with_queue(
        &mut self,
        queue: &mut VirtioQueue,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        clear: Color32,
    ) -> io::Result<u64> {
        mem::swap(&mut self.queue, queue);
        let fence = self.draw(pixels_per_point, primitives, clear);
        mem::swap(&mut self.queue, queue);
        fence
    }

    pub(crate) fn draw(
        &mut self,
        pixels_per_point: f32,
        primitives: &[ClippedPrimitive],
        clear: Color32,
    ) -> io::Result<u64> {
        let clear = opaque_argb(clear);
        let meshes = self.pack(primitives)?;
        let (width, height) = (self.queue.width(), self.queue.height());
        let screen_points = [
            width as f32 / pixels_per_point,
            height as f32 / pixels_per_point,
            0.0,
            0.0,
        ];
        let Self {
            queue,
            pipeline,
            vertices,
            indices,
            textures: gpu_textures,
            ..
        } = self;
        let fence = queue
            .submit(|rec| {
                rec.clear(clear);
                rec.bind_pipeline(pipeline);
                rec.set_constants(ShaderKind::Vertex, &screen_points);
                rec.bind_vertex_buffer(vertices);
                rec.bind_index_buffer(indices, IndexFormat::U32);
                for mesh in &meshes {
                    // The painter skips a mesh with an unknown texture, as
                    // egui_glow does.
                    let Some(texture) = gpu_textures.get(&mesh.texture) else {
                        continue;
                    };
                    let Some(scissor) = scissor_rect(mesh.clip, pixels_per_point, width, height)
                    else {
                        continue;
                    };
                    rec.set_scissor(scissor);
                    rec.bind_texture(&texture.view, texture.sampler);
                    rec.draw_indexed(mesh.first_index, mesh.index_count, mesh.base_vertex)?;
                }
                Ok(())
            })
            .map_err(gfx_error)?;
        Ok(fence.id())
    }

    fn set_texture(&mut self, id: TextureId, delta: &ImageDelta) -> io::Result<()> {
        let ImageData::Color(image) = &delta.image;
        let [width, height] = image.size;
        let sampler = self.sampler(delta.options)?;
        let origin = match delta.pos {
            None => {
                let can_reuse = self
                    .textures
                    .get(&id)
                    .is_some_and(|texture| texture.has_size(width, height));
                if !can_reuse {
                    let texture = self
                        .backend
                        .alloc_texture(&TextureDesc {
                            width: width as u32,
                            height: height as u32,
                            format: TextureFormat::Rgba8Unorm,
                        })
                        .map_err(gfx_error)?;
                    let view = self
                        .backend
                        .create_texture_view(&texture)
                        .map_err(gfx_error)?;
                    self.textures.insert(
                        id,
                        Texture {
                            texture,
                            view,
                            sampler,
                        },
                    );
                }
                (0, 0)
            }
            Some([x, y]) => (x, y),
        };
        let Some(texture) = self.textures.get_mut(&id) else {
            return Err(io::Error::other(format!(
                "partial update of the unknown texture {id:?}"
            )));
        };
        texture.sampler = sampler;
        texture.write(&self.device, origin, image)
    }

    /// This function returns the sampler for `options`. The virgl sampler has
    /// one filter for both directions, so the painter uses the magnification
    /// filter.
    fn sampler(&mut self, options: TextureOptions) -> io::Result<VirtioSampler> {
        match self
            .samplers
            .entry((options.magnification, options.wrap_mode))
        {
            Entry::Occupied(entry) => Ok(*entry.get()),
            Entry::Vacant(entry) => {
                let filter = match options.magnification {
                    egui::TextureFilter::Nearest => TextureFilter::Nearest,
                    egui::TextureFilter::Linear => TextureFilter::Linear,
                };
                let wrap = match options.wrap_mode {
                    egui::TextureWrapMode::ClampToEdge => TextureWrap::ClampToEdge,
                    egui::TextureWrapMode::Repeat => TextureWrap::Repeat,
                    egui::TextureWrapMode::MirroredRepeat => TextureWrap::MirrorRepeat,
                };
                let sampler = self
                    .backend
                    .create_sampler(filter, wrap)
                    .map_err(gfx_error)?;
                Ok(*entry.insert(sampler))
            }
        }
    }

    /// This function writes the vertices and indices of all meshes into the
    /// buffers, one mesh after the other. It returns the draw of each mesh.
    fn pack(&mut self, primitives: &[ClippedPrimitive]) -> io::Result<Vec<MeshDraw>> {
        let meshes = primitives
            .iter()
            .filter_map(|primitive| match &primitive.primitive {
                Primitive::Mesh(mesh) if !mesh.indices.is_empty() => {
                    Some((primitive.clip_rect, mesh))
                }
                // This painter has no paint callbacks.
                Primitive::Mesh(_) | Primitive::Callback(_) => None,
            });
        let (vertex_count, index_count) = meshes.clone().fold((0, 0), |(v, i), (_, mesh)| {
            (v + mesh.vertices.len(), i + mesh.indices.len())
        });
        grow(
            &mut self.backend,
            &mut self.vertices,
            vertex_count * EGUI_STRIDE,
        )?;
        grow(
            &mut self.backend,
            &mut self.indices,
            index_count * INDEX_BYTES,
        )?;

        let mut draws = Vec::new();
        let vertex_bytes = self.vertices.data_mut();
        let index_bytes = self.indices.data_mut();
        let (mut first_vertex, mut first_index) = (0, 0);
        for (clip, mesh) in meshes {
            let vertex_slots = vertex_bytes[first_vertex * EGUI_STRIDE..]
                .as_chunks_mut::<EGUI_STRIDE>()
                .0;
            for (target, vertex) in vertex_slots.iter_mut().zip(&mesh.vertices) {
                write_vertex(target, vertex);
            }
            let index_slots = index_bytes[first_index * INDEX_BYTES..]
                .as_chunks_mut::<INDEX_BYTES>()
                .0;
            for (target, index) in index_slots.iter_mut().zip(&mesh.indices) {
                *target = index.to_ne_bytes();
            }
            draws.push(MeshDraw {
                clip,
                texture: mesh.texture_id,
                first_index: first_index as u32,
                index_count: mesh.indices.len() as u32,
                base_vertex: first_vertex as i32,
            });
            first_vertex += mesh.vertices.len();
            first_index += mesh.indices.len();
        }
        Ok(draws)
    }
}

struct MeshDraw {
    clip: egui::Rect,
    texture: TextureId,
    first_index: u32,
    index_count: u32,
    base_vertex: i32,
}

fn alloc_buffer(backend: &mut VirtioBackend, size_bytes: usize) -> io::Result<VirtioBuffer> {
    backend
        .alloc_buffer(&BufferDesc {
            size: size_bytes,
            is_dynamic: true,
        })
        .map_err(gfx_error)
}

/// `grow` replaces `buffer` with a larger one when it holds less than `min_bytes`.
fn grow(
    backend: &mut VirtioBackend,
    buffer: &mut VirtioBuffer,
    min_bytes: usize,
) -> io::Result<()> {
    if buffer.data().len() < min_bytes {
        *buffer = alloc_buffer(backend, min_bytes.next_power_of_two())?;
    }
    Ok(())
}
