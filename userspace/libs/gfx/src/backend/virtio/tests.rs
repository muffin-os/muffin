use crate::api::{AttributeFormat, BlendMode, PipelineDesc, Rect, VertexAttribute};
use crate::backend::virtio::encode::{
    IndexFormat, ObjectType, ShaderKind, Stream, TextureFilter, TextureWrap,
};
use crate::backend::virtio::tgsi::{
    EGUI_ATTRIBUTES, EGUI_FRAGMENT, EGUI_STRIDE, EGUI_VERTEX, GOURAUD_ATTRIBUTES, GOURAUD_FRAGMENT,
    GOURAUD_VERTEX,
};
use crate::backend::virtio::{VirtioPipeline, VirtioShader, clip_blit};
use crate::error::GfxError;

fn desc<'a>(
    vertex: &'a VirtioShader,
    fragment: &'a VirtioShader,
    stride: usize,
    attributes: &'a [VertexAttribute],
) -> PipelineDesc<'a, VirtioShader> {
    PipelineDesc {
        vertex_shader: vertex,
        pixel_shader: fragment,
        vertex_stride: stride,
        vertex_attributes: attributes,
        blend: BlendMode::Replace,
        scissor: false,
    }
}

/// `VIRGL_CMD0(cmd, obj, len)`.
fn cmd0(cmd: u32, obj: u32, len: u32) -> u32 {
    cmd | (obj << 8) | (len << 16)
}

#[test]
fn bind_object_packs_header() {
    let mut stream = Stream::new();
    stream.bind_object(ObjectType::Blend, 7);
    assert_eq!(stream.words(), &[cmd0(2, 1, 1), 7]);
    assert_eq!(stream.as_bytes().len(), 8);
}

#[test]
fn create_shader_pads_text_to_dwords() {
    let mut stream = Stream::new();
    stream
        .create_shader(3, ShaderKind::Fragment, "FRAG\n0")
        .unwrap();
    // Header, five header dwords, and two text dwords for 6 bytes plus NUL.
    assert_eq!(stream.words().len(), 8);
    assert_eq!(stream.words()[0], cmd0(1, 4, 7));
    assert_eq!(&stream.words()[1..6], &[3, 1, 7, 6, 0]);
    assert_eq!(stream.words()[6], u32::from_ne_bytes(*b"FRAG"));
    assert_eq!(stream.words()[7], u32::from_ne_bytes(*b"\n0\0\0"));

    let mut stream = Stream::new();
    stream
        .create_shader(4, ShaderKind::Vertex, "VERT\n01")
        .unwrap();
    // 7 bytes plus NUL fill two dwords exactly.
    assert_eq!(stream.words().len(), 8);
    assert_eq!(stream.words()[0], cmd0(1, 4, 7));
    assert_eq!(&stream.words()[1..6], &[4, 0, 8, 7, 0]);
    assert_eq!(stream.words()[7], u32::from_ne_bytes(*b"\n01\0"));

    let mut stream = Stream::new();
    stream
        .create_shader(5, ShaderKind::Vertex, "VERT\n012")
        .unwrap();
    // 8 bytes need a third dword for the NUL.
    assert_eq!(stream.words().len(), 9);
    assert_eq!(stream.words()[8], 0);
}

#[test]
fn create_shader_rejects_text_over_one_command() {
    let text = "A".repeat(300_000);
    let mut stream = Stream::new();
    assert_eq!(
        stream.create_shader(1, ShaderKind::Vertex, &text),
        Err(GfxError::InvalidShaderSource)
    );
    assert!(stream.is_empty());
}

#[test]
fn blit_places_resources_and_rects() {
    let mut stream = Stream::new();
    let dst = Rect {
        x: 10,
        y: 20,
        width: 30,
        height: 40,
    };
    let src = Rect {
        x: 1,
        y: 2,
        width: 30,
        height: 40,
    };
    stream.blit(9, dst, 8, src);
    let words = stream.words();
    assert_eq!(words.len(), 22);
    assert_eq!(words[0], cmd0(16, 0, 21));
    assert_eq!(words[1], 0xF);
    assert_eq!(words[4], 9);
    assert_eq!(&words[5..13], &[0, 1, 10, 20, 0, 30, 40, 1]);
    assert_eq!(words[13], 8);
    assert_eq!(&words[14..22], &[0, 1, 1, 2, 0, 30, 40, 1]);
}

#[test]
fn clear_encodes_channels_as_floats() {
    let mut stream = Stream::new();
    stream.clear(0xFF20_60C0);
    let words = stream.words();
    assert_eq!(words.len(), 9);
    assert_eq!(words[0], cmd0(7, 0, 8));
    assert_eq!(words[1], 1 << 2);
    assert_eq!(f32::from_bits(words[2]), 0x20 as f32 / 255.0);
    assert_eq!(f32::from_bits(words[3]), 0x60 as f32 / 255.0);
    assert_eq!(f32::from_bits(words[4]), 0xC0 as f32 / 255.0);
    assert_eq!(f32::from_bits(words[5]), 1.0);
    assert_eq!(&words[6..9], &[0, 0, 0]);
}

#[test]
fn draw_triangles_sets_count_and_mode() {
    let mut stream = Stream::new();
    stream.draw_triangles(96);
    let words = stream.words();
    assert_eq!(words.len(), 13);
    assert_eq!(words[0], cmd0(8, 0, 12));
    assert_eq!(words[2], 96);
    assert_eq!(words[3], 4);
    assert_eq!(words[5], 1);
    assert_eq!(words[11], u32::MAX);
}

#[test]
fn create_vertex_elements_uses_float_formats() {
    let mut stream = Stream::new();
    stream.create_vertex_elements(2, &GOURAUD_ATTRIBUTES);
    let words = stream.words();
    assert_eq!(words[0], cmd0(1, 5, 9));
    assert_eq!(&words[1..10], &[2, 0, 0, 0, 29, 8, 0, 0, 30]);
}

#[test]
fn state_objects_have_protocol_sizes() {
    let mut stream = Stream::new();
    stream.create_blend(1, BlendMode::Replace);
    stream.create_rasterizer(2, false);
    stream.create_dsa(3);
    stream.create_surface(4, 5);
    stream.bind_shader(6, ShaderKind::Fragment);
    stream.set_framebuffer_state(4);
    stream.set_viewport(800, 600, 1.0);
    stream.set_vertex_buffers(20, 7);
    let words = stream.words();
    assert_eq!(words[0], cmd0(1, 1, 11));
    assert_eq!(words[4], 0xF << 27);
    assert_eq!(words[12], cmd0(1, 2, 9));
    assert_eq!(words[14], (1 << 1) | (1 << 15) | (1 << 29) | (1 << 30));
    assert_eq!(f32::from_bits(words[15]), 1.0);
    assert_eq!(words[22], cmd0(1, 3, 5));
    assert_eq!(words[28], cmd0(1, 8, 5));
    assert_eq!(&words[29..34], &[4, 5, 1, 0, 0]);
    assert_eq!(words[34], cmd0(31, 0, 2));
    assert_eq!(&words[35..37], &[6, 1]);
    assert_eq!(words[37], cmd0(5, 0, 3));
    assert_eq!(&words[38..41], &[1, 0, 4]);
    assert_eq!(words[41], cmd0(4, 0, 7));
    assert_eq!(words[42], 0);
    assert_eq!(f32::from_bits(words[43]), 400.0);
    assert_eq!(f32::from_bits(words[44]), 300.0);
    assert_eq!(f32::from_bits(words[45]), 0.5);
    assert_eq!(f32::from_bits(words[46]), 400.0);
    assert_eq!(f32::from_bits(words[47]), 300.0);
    assert_eq!(words[49], cmd0(6, 0, 3));
    assert_eq!(&words[50..53], &[20, 0, 7]);
}

#[test]
fn set_viewport_applies_y_sign() {
    let mut stream = Stream::new();
    stream.set_viewport(800, 600, -1.0);
    assert_eq!(f32::from_bits(stream.words()[3]), -300.0);
    assert_eq!(f32::from_bits(stream.words()[6]), 300.0);
}

#[test]
fn shader_parse_reads_stage() {
    assert_eq!(
        VirtioShader::parse(GOURAUD_VERTEX).unwrap().kind(),
        ShaderKind::Vertex
    );
    assert_eq!(
        VirtioShader::parse(GOURAUD_FRAGMENT).unwrap().kind(),
        ShaderKind::Fragment
    );
    assert_eq!(
        VirtioShader::parse("COMP\nEND\n"),
        Err(GfxError::InvalidShaderSource)
    );
    assert_eq!(
        VirtioShader::parse("VERT"),
        Err(GfxError::InvalidShaderSource)
    );
}

#[test]
fn pipeline_encode_validates_and_emits_objects() {
    let vertex = VirtioShader::parse(GOURAUD_VERTEX).unwrap();
    let fragment = VirtioShader::parse(GOURAUD_FRAGMENT).unwrap();
    let handles = [1, 2, 3, 4, 5, 6];

    let mut stream = Stream::new();
    let pipeline = VirtioPipeline::encode(
        &mut stream,
        handles,
        &desc(&vertex, &fragment, 20, &GOURAUD_ATTRIBUTES),
    )
    .unwrap();
    assert_eq!(pipeline.stride(), 20);
    let words = stream.words();
    assert_eq!(words[0] & 0xFFFF, cmd0(1, 4, 0));
    assert_eq!(words[1], 1);
    // The last object is the DSA with handle 6.
    assert_eq!(&words[words.len() - 5..], &[6, 0, 0, 0, 0]);

    let mut bound = Stream::new();
    pipeline.bind(&mut bound);
    assert_eq!(
        bound.words(),
        &[
            cmd0(2, 1, 1),
            4,
            cmd0(2, 2, 1),
            5,
            cmd0(2, 3, 1),
            6,
            cmd0(2, 5, 1),
            3,
            cmd0(31, 0, 2),
            1,
            0,
            cmd0(31, 0, 2),
            2,
            1,
        ]
    );

    let mut stream = Stream::new();
    assert_eq!(
        VirtioPipeline::encode(
            &mut stream,
            handles,
            &desc(&fragment, &vertex, 20, &GOURAUD_ATTRIBUTES)
        ),
        Err(GfxError::WrongShaderKind)
    );
    assert_eq!(
        VirtioPipeline::encode(
            &mut stream,
            handles,
            &desc(&vertex, &fragment, 18, &GOURAUD_ATTRIBUTES)
        ),
        Err(GfxError::InvalidVertexStride)
    );
    let too_wide = [VertexAttribute {
        offset: 8,
        format: AttributeFormat::F32x4,
    }];
    assert_eq!(
        VirtioPipeline::encode(
            &mut stream,
            handles,
            &desc(&vertex, &fragment, 20, &too_wide)
        ),
        Err(GfxError::InvalidVertexAttribute)
    );
    assert!(stream.is_empty());
}

#[test]
fn egui_pipeline_has_blend_scissor_and_unorm_color() {
    let vertex = VirtioShader::parse(EGUI_VERTEX).unwrap();
    let fragment = VirtioShader::parse(EGUI_FRAGMENT).unwrap();
    assert_eq!(vertex.kind(), ShaderKind::Vertex);
    assert_eq!(fragment.kind(), ShaderKind::Fragment);
    let mut egui = desc(&vertex, &fragment, EGUI_STRIDE, &EGUI_ATTRIBUTES);
    egui.blend = BlendMode::PremultipliedAlpha;
    egui.scissor = true;

    let mut stream = Stream::new();
    let pipeline = VirtioPipeline::encode(&mut stream, [1, 2, 3, 4, 5, 6], &egui).unwrap();
    assert_eq!(pipeline.stride(), 20);
    let words = stream.words();
    // The vertex elements, the blend, the rasterizer and the DSA follow the two
    // shaders. With their headers, they have 14 + 12 + 10 + 6 dwords.
    let tail = &words[words.len() - 42..];
    assert_eq!(tail[0], cmd0(1, 5, 13));
    assert_eq!(&tail[1..14], &[3, 0, 0, 0, 29, 8, 0, 0, 29, 16, 0, 0, 67]);
    assert_eq!(tail[14], cmd0(1, 1, 11));
    assert_eq!(tail[18], premultiplied_rt0());
    assert_eq!(tail[26], cmd0(1, 2, 9));
    assert_eq!(tail[28] & (1 << 14), 1 << 14);
}

/// `premultiplied_rt0` returns `VIRGL_OBJ_BLEND_S2` for `ONE, INV_SRC_ALPHA` on color and
/// `INV_DST_ALPHA, ONE` on alpha, with `PIPE_BLEND_ADD` and an RGBA mask.
fn premultiplied_rt0() -> u32 {
    let enable = 1;
    let rgb_src = 0x01 << 4;
    let rgb_dst = 0x13 << 9;
    let alpha_src = 0x14 << 17;
    let alpha_dst = 0x01 << 22;
    let colormask = 0xF << 27;
    enable | rgb_src | rgb_dst | alpha_src | alpha_dst | colormask
}

#[test]
fn blend_and_rasterizer_encode_options() {
    let mut stream = Stream::new();
    stream.create_blend(1, BlendMode::PremultipliedAlpha);
    stream.create_rasterizer(2, true);
    stream.create_rasterizer(3, false);
    let words = stream.words();
    assert_eq!(words[0], cmd0(1, 1, 11));
    assert_eq!(&words[1..4], &[1, 0, 0]);
    assert_eq!(words[4], premultiplied_rt0());
    assert_eq!(&words[5..12], &[0; 7]);
    let base = (1 << 1) | (1 << 15) | (1 << 29) | (1 << 30);
    assert_eq!(words[14], base | (1 << 14));
    assert_eq!(words[24], base);
}

#[test]
fn sampler_objects_match_protocol() {
    let mut stream = Stream::new();
    stream.create_sampler_view(7, 12);
    stream.create_sampler_state(8, TextureFilter::Linear, TextureWrap::ClampToEdge);
    stream.create_sampler_state(9, TextureFilter::Nearest, TextureWrap::Repeat);
    stream.set_sampler_views(ShaderKind::Fragment, &[7]);
    stream.bind_sampler_states(ShaderKind::Fragment, &[8]);
    stream.destroy_object(ObjectType::SamplerView, 7);
    let words = stream.words();
    // `VIRGL_OBJ_SAMPLER_VIEW_SIZE` is 6: handle, resource, format with
    // `PIPE_TEXTURE_2D` in bits 24-31, layer, level and the swizzle.
    assert_eq!(words[0], cmd0(1, 6, 6));
    assert_eq!(&words[1..7], &[7, 12, 1 | (2 << 24), 0, 0, 0x688]);
    // `VIRGL_OBJ_SAMPLER_STATE_SIZE` is 9. The test writes the `S0` fields as
    // literals, so that it checks the shift constants of the encoder.
    assert_eq!(words[7], cmd0(1, 7, 9));
    assert_eq!(words[8], 8);
    assert_eq!(
        words[9],
        2 | (2 << 3) | (2 << 6) | (1 << 9) | (2 << 11) | (1 << 13)
    );
    assert_eq!(&words[10..17], &[0; 7]);
    assert_eq!(words[18], 9);
    assert_eq!(words[19], 2 << 11);
    // `enum virgl_context_cmd` has `RESOURCE_INLINE_WRITE` at 9, so the sampler views are 10.
    assert_eq!(words[27], cmd0(10, 0, 3));
    assert_eq!(&words[28..31], &[1, 0, 7]);
    // `RESOURCE_COPY_REGION` is 17, so the sampler states are 18.
    assert_eq!(words[31], cmd0(18, 0, 3));
    assert_eq!(&words[32..35], &[1, 0, 8]);
    assert_eq!(words[35], cmd0(3, 6, 1));
    assert_eq!(words[36], 7);
    assert_eq!(words.len(), 37);
}

#[test]
fn indexed_draw_uses_index_buffer_offset() {
    let mut stream = Stream::new();
    stream.set_index_buffer(5, IndexFormat::U32, 24);
    stream.draw_indexed(6, -2);
    let words = stream.words();
    assert_eq!(words[0], cmd0(11, 0, 3));
    assert_eq!(&words[1..4], &[5, 4, 24]);
    assert_eq!(words[4], cmd0(8, 0, 12));
    // The dwords are start, count, mode, indexed, instance count, index bias, start
    // instance, primitive restart, restart index, min and max index, count from SO.
    assert_eq!(
        &words[5..17],
        &[0, 6, 4, 1, 1, (-2i32) as u32, 0, 0, 0, 0, u32::MAX, 0]
    );
}

#[test]
fn constants_and_scissor_match_protocol() {
    let mut stream = Stream::new();
    stream.set_constant_buffer(ShaderKind::Vertex, &[800.0, 600.0, 0.0, 0.0]);
    stream.set_scissor(Rect {
        x: 10,
        y: 20,
        width: 30,
        height: 40,
    });
    stream.set_scissor(Rect {
        x: 70_000,
        y: 0,
        width: 5,
        height: u32::MAX,
    });
    let words = stream.words();
    assert_eq!(words[0], cmd0(12, 0, 6));
    assert_eq!(&words[1..3], &[0, 0]);
    assert_eq!(f32::from_bits(words[3]), 800.0);
    assert_eq!(f32::from_bits(words[4]), 600.0);
    assert_eq!(words[7], cmd0(15, 0, 3));
    assert_eq!(&words[8..11], &[0, 10 | (20 << 16), 40 | (60 << 16)]);
    assert_eq!(&words[12..15], &[0, 0xFFFF, 0xFFFF | (0xFFFF << 16)]);
}

#[test]
fn clip_blit_clips_to_both_images() {
    let rect = Rect {
        x: 2,
        y: 3,
        width: 10,
        height: 10,
    };
    let (src, dst) = clip_blit(8, 8, rect, 1, 2, 5, 100).unwrap();
    assert_eq!(src.width, 4);
    assert_eq!(src.height, 5);
    assert_eq!((src.x, src.y), (2, 3));
    assert_eq!((dst.x, dst.y, dst.width, dst.height), (1, 2, 4, 5));
    assert_eq!(clip_blit(8, 8, rect, 5, 0, 5, 5), None);
    assert_eq!(clip_blit(2, 8, rect, 0, 0, 5, 5), None);
}
