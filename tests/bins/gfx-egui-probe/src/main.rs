//! This program draws with the egui pipeline of `gfx` on `/dev/render0` and reads the
//! target back. A virgl error does not fail the submit, so only the pixels
//! prove that the device runs each command.
//!
//! The scene is one textured quad from (8, 8) to (56, 56) on a 64x64 target.
//! The 2x2 texture has one color in each quadrant, the vertices multiply it
//! by one color, and the quad blends over the clear color. The scissor
//! rectangle cuts the right and the bottom part of the quad. The draw uses
//! an index offset and a base vertex. At the end, the probe
//! releases a texture, draws with its view and destroys the view.

use std::process::ExitCode;
use std::rc::Rc;

use gfx::api::{
    BlendMode, CommandRecorder, GfxAllocator, GfxCompiler, GfxQueue, PipelineDesc, Rect,
};
use gfx::backend::virtio::tgsi::{
    EGUI_ATTRIBUTES, EGUI_FRAGMENT, EGUI_STRIDE, EGUI_VERTEX, write_egui_vertex,
};
use gfx::backend::virtio::{
    IndexFormat, ShaderKind, TextureFilter, TextureWrap, VirtioBackend, VirtioBuffer, VirtioDevice,
    VirtioPipeline, VirtioQueue, VirtioSampler, VirtioTexture, VirtioTextureView,
};
use gfx::error::GfxError;
use kernel_abi::gfx::{BufferDesc, TextureDesc, TextureFormat};
use kernel_abi::{EINVAL, GpuTransfer, GpuTransferDirection};

const TARGET_SIDE_PIXELS: u32 = 64;
const TEXTURE_SIDE_PIXELS: u32 = 2;
const QUAD_MIN: f32 = 8.0;
const QUAD_MAX: f32 = 56.0;
const CLEAR: u32 = 0xFF20_4060;
/// This is the vertex color in egui order `[r, g, b, a]`. Each channel has a
/// different value, so a swap of two channels changes the result.
const VERTEX_COLOR: [u8; 4] = [255, 128, 64, 255];
/// The texture uses egui order and starts with row 0. The last texel has premultiplied
/// alpha 128, so it blends with the clear color.
const TEXELS: [[u8; 4]; 4] = [
    [255, 0, 0, 255],
    [0, 255, 0, 255],
    [0, 0, 255, 255],
    [128, 128, 128, 128],
];
/// This texel replaces texel (1, 0) in the second frame.
const UPDATED_TEXEL: [u8; 4] = [0, 0, 255, 255];
/// The probe releases this texture before it draws with the view of it.
const RELEASED_TEXELS: [[u8; 4]; 4] = [
    [0, 255, 255, 255],
    [255, 255, 0, 255],
    [255, 0, 255, 255],
    [0, 0, 0, 0],
];
const SCISSOR: Rect = Rect {
    x: 0,
    y: 0,
    width: 40,
    height: 44,
};
/// These vertices come before the quad. Only a draw that adds `BASE_VERTEX` reaches the quad.
const BASE_VERTEX: i32 = 2;
/// These indices come before the quad. Only a draw that starts at `FIRST_INDEX` reaches the quad.
const FIRST_INDEX: u32 = 3;
const INDICES: [u32; 9] = [3, 3, 3, 0, 1, 2, 0, 2, 3];

/// Each frame checks these pixels: inside each quadrant, at the quad edges,
/// and in the parts that the scissor cuts.
const CHECKS: [(&str, u32, u32); 11] = [
    ("texel00", 20, 20),
    ("texel10", 36, 20),
    ("texel01", 20, 38),
    ("texel11-blend", 36, 38),
    ("left-edge-in", 9, 20),
    ("left-edge-out", 6, 20),
    ("top-edge-in", 20, 9),
    ("top-edge-out", 20, 6),
    ("scissor-right", 50, 20),
    ("scissor-bottom", 20, 50),
    ("linear-mid", 32, 20),
];

/// `argb` converts egui `[r, g, b, a]` to the `0xAARRGGBB` pixel of a `VirtioTexture`.
fn argb(rgba: [u8; 4]) -> u32 {
    let [r, g, b, a] = rgba.map(u32::from);
    (a << 24) | (r << 16) | (g << 8) | b
}

fn channels(argb: u32) -> [f32; 4] {
    [16, 8, 0, 24].map(|shift| ((argb >> shift) & 0xFF) as f32 / 255.0)
}

/// `expected` models one frame on the CPU at the center of pixel (`x`, `y`).
/// The model samples with clamp to edge, multiplies by the vertex color and
/// blends the premultiplied result over the clear color. The function returns
/// `[r, g, b, a]` from 0 to 255.
fn expected(texels: &[[u8; 4]; 4], filter: TextureFilter, x: u32, y: u32) -> [f32; 4] {
    let clear = channels(CLEAR);
    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
    let in_quad = (QUAD_MIN..QUAD_MAX).contains(&px) && (QUAD_MIN..QUAD_MAX).contains(&py);
    let in_scissor = x < SCISSOR.x + SCISSOR.width && y < SCISSOR.y + SCISSOR.height;
    if !in_quad || !in_scissor {
        return clear.map(|c| c * 255.0);
    }
    let u = (px - QUAD_MIN) / (QUAD_MAX - QUAD_MIN);
    let v = (py - QUAD_MIN) / (QUAD_MAX - QUAD_MIN);
    let texel = |tx: usize, ty: usize| texels[ty * 2 + tx].map(|c| f32::from(c) / 255.0);
    let sample = match filter {
        TextureFilter::Nearest => texel(usize::from(u >= 0.5), usize::from(v >= 0.5)),
        TextureFilter::Linear => {
            let fx = (u * 2.0 - 0.5).clamp(0.0, 1.0);
            let fy = (v * 2.0 - 0.5).clamp(0.0, 1.0);
            let mut out = [0.0; 4];
            for (i, c) in out.iter_mut().enumerate() {
                let top = texel(0, 0)[i] * (1.0 - fx) + texel(1, 0)[i] * fx;
                let bottom = texel(0, 1)[i] * (1.0 - fx) + texel(1, 1)[i] * fx;
                *c = top * (1.0 - fy) + bottom * fy;
            }
            out
        }
    };
    let color = VERTEX_COLOR.map(|c| f32::from(c) / 255.0);
    let src: [f32; 4] = core::array::from_fn(|i| sample[i] * color[i]);
    let rgb = |i: usize| src[i] + clear[i] * (1.0 - src[3]);
    let alpha = src[3] * (1.0 - clear[3]) + clear[3];
    [rgb(0), rgb(1), rgb(2), alpha].map(|c| c * 255.0)
}

fn vertex(x: f32, y: f32, u: f32, v: f32) -> [u8; EGUI_STRIDE] {
    let mut out = [0u8; EGUI_STRIDE];
    write_egui_vertex(&mut out, [x, y], [u, v], VERTEX_COLOR);
    out
}

/// `upload_texels` writes `texels` into `texture` and uploads the full texture.
fn upload_texels(
    device: &VirtioDevice,
    texture: &mut VirtioTexture,
    texels: &[[u8; 4]; 4],
) -> Result<(), GfxError> {
    for (pixel, texel) in texture.pixels_mut().iter_mut().zip(texels) {
        *pixel = argb(*texel);
    }
    device.upload(texture, full(TEXTURE_SIDE_PIXELS))
}

struct Probe {
    device: Rc<VirtioDevice>,
    pipeline: VirtioPipeline,
    queue: VirtioQueue,
    target: VirtioTexture,
    texture: VirtioTexture,
    vertices: VirtioBuffer,
    indices: VirtioBuffer,
    failures: u32,
}

impl Probe {
    fn new() -> Result<Self, GfxError> {
        let device = VirtioDevice::open_render()?;
        let mut backend = VirtioBackend::new(device.clone());
        let vertex_shader = backend.compile_shader(EGUI_VERTEX)?;
        let pixel_shader = backend.compile_shader(EGUI_FRAGMENT)?;
        let pipeline = backend.compile_pipeline(&PipelineDesc {
            vertex_shader: &vertex_shader,
            pixel_shader: &pixel_shader,
            vertex_stride: EGUI_STRIDE,
            vertex_attributes: &EGUI_ATTRIBUTES,
            blend: BlendMode::PremultipliedAlpha,
            scissor: true,
        })?;
        let texture_desc = |side| TextureDesc {
            width: side,
            height: side,
            format: TextureFormat::Rgba8Unorm,
        };
        let target = backend.alloc_texture(&texture_desc(TARGET_SIDE_PIXELS))?;
        let queue = VirtioQueue::new(device.clone(), &target)?;
        let mut texture = backend.alloc_texture(&texture_desc(TEXTURE_SIDE_PIXELS))?;
        upload_texels(&device, &mut texture, &TEXELS)?;

        let mut vertices = backend.alloc_buffer(&BufferDesc {
            size: 6 * EGUI_STRIDE,
            is_dynamic: false,
        })?;
        let quad = [
            vertex(0.0, 64.0, 1.0, 1.0),
            vertex(64.0, 0.0, 0.0, 0.0),
            vertex(QUAD_MIN, QUAD_MIN, 0.0, 0.0),
            vertex(QUAD_MAX, QUAD_MIN, 1.0, 0.0),
            vertex(QUAD_MAX, QUAD_MAX, 1.0, 1.0),
            vertex(QUAD_MIN, QUAD_MAX, 0.0, 1.0),
        ];
        vertices.data_mut().copy_from_slice(quad.as_flattened());
        let mut indices = backend.alloc_buffer(&BufferDesc {
            size: INDICES.len() * size_of::<u32>(),
            is_dynamic: false,
        })?;
        for (slot, index) in indices
            .data_mut()
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(INDICES)
        {
            *slot = index.to_ne_bytes();
        }
        Ok(Self {
            device,
            pipeline,
            queue,
            target,
            texture,
            vertices,
            indices,
            failures: 0,
        })
    }

    fn draw(&mut self, view: &VirtioTextureView, sampler: VirtioSampler) -> Result<(), GfxError> {
        self.queue.submit(|rec| {
            rec.clear(CLEAR);
            rec.bind_pipeline(&self.pipeline);
            rec.set_constants(
                ShaderKind::Vertex,
                &[
                    TARGET_SIDE_PIXELS as f32,
                    TARGET_SIDE_PIXELS as f32,
                    0.0,
                    0.0,
                ],
            );
            rec.set_scissor(SCISSOR);
            rec.bind_vertex_buffer(&self.vertices);
            rec.bind_index_buffer(&self.indices, IndexFormat::U32);
            rec.bind_texture(view, sampler);
            rec.draw_indexed(FIRST_INDEX, 6, BASE_VERTEX)
        })?;
        self.device
            .read_back(&self.target, full(TARGET_SIDE_PIXELS))
    }

    fn check(&mut self, frame: &str, texels: &[[u8; 4]; 4], filter: TextureFilter) {
        let tolerance = match filter {
            TextureFilter::Nearest => 2.0,
            TextureFilter::Linear => 4.0,
        };
        for (name, x, y) in CHECKS {
            let got = self.target.pixels()[(y * TARGET_SIDE_PIXELS + x) as usize];
            let want = expected(texels, filter, x, y);
            let matches = channels(got)
                .iter()
                .zip(want)
                .all(|(g, w)| (g * 255.0 - w).abs() <= tolerance);
            let want_argb = argb(want.map(|c| c.round() as u8));
            let verdict = if matches { "ok" } else { "FAIL" };
            println!(
                "gfx-egui-probe: {frame} {name} ({x},{y})=0x{got:08x} want 0x{want_argb:08x} {verdict}"
            );
            if !matches {
                self.failures += 1;
            }
        }
    }

    /// This function replaces texel `index` of the texture, in the order of
    /// `TEXELS`, and uploads only that texel.
    fn update_texel(&mut self, index: usize, texel: [u8; 4]) -> Result<(), GfxError> {
        self.texture.pixels_mut()[index] = argb(texel);
        let side = TEXTURE_SIDE_PIXELS as usize;
        let rect = Rect {
            x: (index % side) as u32,
            y: (index / side) as u32,
            width: 1,
            height: 1,
        };
        self.device.upload(&self.texture, rect)
    }

    /// This function checks that `result` is `EINVAL`, the answer for a resource that this
    /// device no longer imports.
    fn check_released(&mut self, name: &str, result: Result<(), GfxError>) {
        let verdict = if result == Err(GfxError::Device(EINVAL)) {
            "ok"
        } else {
            self.failures += 1;
            "FAIL"
        };
        println!("gfx-egui-probe: release {name} {result:?} {verdict}");
    }
}

fn full(side: u32) -> Rect {
    Rect {
        x: 0,
        y: 0,
        width: side,
        height: side,
    }
}

fn run() -> Result<u32, GfxError> {
    let mut probe = Probe::new()?;
    let mut backend = VirtioBackend::new(probe.device.clone());
    let nearest = backend.create_sampler(TextureFilter::Nearest, TextureWrap::ClampToEdge)?;
    let linear = backend.create_sampler(TextureFilter::Linear, TextureWrap::ClampToEdge)?;
    let view = backend.create_texture_view(&probe.texture)?;

    probe.draw(&view, nearest)?;
    probe.check("frame1-nearest", &TEXELS, TextureFilter::Nearest);

    let mut texels = TEXELS;
    texels[1] = UPDATED_TEXEL;
    probe.update_texel(1, UPDATED_TEXEL)?;
    probe.draw(&view, nearest)?;
    probe.check("frame2-update", &texels, TextureFilter::Nearest);

    probe.draw(&view, linear)?;
    probe.check("frame3-linear", &texels, TextureFilter::Linear);

    // The drop of a texture releases the resource while its view still
    // exists. The view must keep the host copy for the draw.
    let mut released = backend.alloc_texture(&TextureDesc {
        width: TEXTURE_SIDE_PIXELS,
        height: TEXTURE_SIDE_PIXELS,
        format: TextureFormat::Rgba8Unorm,
    })?;
    upload_texels(&probe.device, &mut released, &RELEASED_TEXELS)?;
    let released_view = backend.create_texture_view(&released)?;
    let resource = released.resource();
    drop(released);
    probe.draw(&released_view, nearest)?;
    probe.check("frame4-released", &RELEASED_TEXELS, TextureFilter::Nearest);
    // The drop of the view sends `DESTROY_OBJECT`.
    drop(released_view);
    let again = probe.device.release(resource);
    probe.check_released("again", again);
    let transfer = probe.device.transfer(GpuTransfer {
        resource,
        direction: GpuTransferDirection::ToHost,
        x: 0,
        y: 0,
        width: TEXTURE_SIDE_PIXELS,
        height: TEXTURE_SIDE_PIXELS,
    });
    probe.check_released("transfer", transfer);
    // A context error after the destroy stops this draw.
    probe.draw(&view, nearest)?;
    probe.check("frame5-after-destroy", &texels, TextureFilter::Nearest);
    Ok(probe.failures)
}

fn main() -> ExitCode {
    match run() {
        Ok(0) => {
            println!("gfx-egui-probe: ok");
            ExitCode::SUCCESS
        }
        Ok(failures) => {
            println!("gfx-egui-probe: FAIL {failures} checks");
            ExitCode::FAILURE
        }
        Err(e) => {
            println!("gfx-egui-probe: FAIL gfx {e:?}");
            ExitCode::FAILURE
        }
    }
}
