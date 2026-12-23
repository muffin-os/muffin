//! This module holds TGSI pipelines. The gouraud pair, which the demo and the
//! compositor share, takes a clip-space position in `IN[0]` and an RGB color
//! in `IN[1]`.
//! The egui pair takes the vertex of an egui mesh and samples one texture.

use crate::api::{AttributeFormat, VertexAttribute};

/// Vertex shader: `OUT[0] = (x, y, 0, 1)`, `OUT[1] = color`.
pub const GOURAUD_VERTEX: &str = "VERT\n\
DCL IN[0]\n\
DCL IN[1]\n\
DCL OUT[0], POSITION\n\
DCL OUT[1], COLOR\n\
IMM[0] FLT32 {0.0, 1.0, 0.0, 0.0}\n\
MOV OUT[0].xy, IN[0].xyxx\n\
MOV OUT[0].zw, IMM[0].xxxy\n\
MOV OUT[1], IN[1]\n\
END\n";

/// Fragment shader: writes the interpolated color.
pub const GOURAUD_FRAGMENT: &str = "FRAG\n\
DCL IN[0], COLOR, PERSPECTIVE\n\
DCL OUT[0], COLOR\n\
MOV OUT[0], IN[0]\n\
END\n";

/// Vertex layout `(x, y, r, g, b)` as `f32`.
pub const GOURAUD_ATTRIBUTES: [VertexAttribute; 2] = [
    VertexAttribute {
        offset: 0,
        format: AttributeFormat::F32x2,
    },
    VertexAttribute {
        offset: 8,
        format: AttributeFormat::F32x3,
    },
];

/// Bytes between the start of consecutive gouraud vertices.
pub const GOURAUD_STRIDE: usize = 5 * size_of::<f32>();

/// The vertex shader maps a position in points to clip space. The
/// top-left corner of the screen is at row 0. `CONST[0].xy` is the screen size
/// in points. The shader writes `OUT[1] = uv` and `OUT[2] = color`.
pub const EGUI_VERTEX: &str = "VERT\n\
DCL IN[0]\n\
DCL IN[1]\n\
DCL IN[2]\n\
DCL OUT[0], POSITION\n\
DCL OUT[1], GENERIC[0]\n\
DCL OUT[2], GENERIC[1]\n\
DCL CONST[0]\n\
DCL TEMP[0]\n\
DCL TEMP[1]\n\
IMM[0] FLT32 {2.0, -2.0, -1.0, 1.0}\n\
IMM[1] FLT32 {0.0, 1.0, 0.0, 0.0}\n\
RCP TEMP[1].x, CONST[0].xxxx\n\
RCP TEMP[1].y, CONST[0].yyyy\n\
MUL TEMP[0].xy, IN[0].xyxx, TEMP[1].xyxx\n\
MAD OUT[0].xy, TEMP[0].xyxx, IMM[0].xyxx, IMM[0].zwxx\n\
MOV OUT[0].zw, IMM[1].xxxy\n\
MOV OUT[1], IN[1]\n\
MOV OUT[2], IN[2]\n\
END\n";

/// The fragment shader writes `OUT[0] = texel * color`. Both values have
/// the premultiplied gamma format, as in egui_glow. As a result, the target gets gamma
/// values without an sRGB step. The color uses `GENERIC`, because the `COLOR`
/// semantic can clamp or flat-shade it.
pub const EGUI_FRAGMENT: &str = "FRAG\n\
DCL IN[0], GENERIC[0], PERSPECTIVE\n\
DCL IN[1], GENERIC[1], PERSPECTIVE\n\
DCL OUT[0], COLOR\n\
DCL SAMP[0]\n\
DCL SVIEW[0], 2D, FLOAT\n\
DCL TEMP[0]\n\
TEX TEMP[0], IN[0], SAMP[0], 2D\n\
MUL OUT[0], TEMP[0], IN[1]\n\
END\n";

/// This is the `epaint::Vertex` layout. It has the position `(x, y)` in points
/// and `(u, v)` as `f32`, then the premultiplied color as `[r, g, b, a]` bytes.
pub const EGUI_ATTRIBUTES: [VertexAttribute; 3] = [
    VertexAttribute {
        offset: 0,
        format: AttributeFormat::F32x2,
    },
    VertexAttribute {
        offset: 8,
        format: AttributeFormat::F32x2,
    },
    VertexAttribute {
        offset: 16,
        format: AttributeFormat::Unorm8x4,
    },
];

/// This is the number of bytes from the start of one egui vertex to the start of the next.
pub const EGUI_STRIDE: usize = 4 * size_of::<f32>() + 4;

/// `write_egui_vertex` writes one egui vertex at the offsets of
/// [`EGUI_ATTRIBUTES`]. `pos` is in points, and `rgba` is the premultiplied
/// color.
pub fn write_egui_vertex(
    target: &mut [u8; EGUI_STRIDE],
    pos: [f32; 2],
    uv: [f32; 2],
    rgba: [u8; 4],
) {
    let [pos_offset, uv_offset, color_offset] = EGUI_ATTRIBUTES.map(|attribute| attribute.offset);
    for (offset, pair) in [(pos_offset, pos), (uv_offset, uv)] {
        for (index, value) in pair.into_iter().enumerate() {
            let begin = offset + index * size_of::<f32>();
            target[begin..begin + size_of::<f32>()].copy_from_slice(&value.to_ne_bytes());
        }
    }
    target[color_offset..color_offset + rgba.len()].copy_from_slice(&rgba);
}
