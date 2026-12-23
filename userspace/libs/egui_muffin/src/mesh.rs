//! This module converts egui paint data into the gfx formats. The
//! conversions have no device code.

use egui::epaint::Vertex;
use egui::{Color32, Rect as EguiRect};
use gfx::api::Rect;
use gfx::backend::virtio::tgsi::{EGUI_STRIDE, write_egui_vertex};

/// `write_vertex` writes `vertex` in the layout of `EGUI_ATTRIBUTES`.
pub fn write_vertex(target: &mut [u8; EGUI_STRIDE], vertex: &Vertex) {
    write_egui_vertex(
        target,
        [vertex.pos.x, vertex.pos.y],
        [vertex.uv.x, vertex.uv.y],
        vertex.color.to_array(),
    );
}

/// `argb` returns `color` as a texture pixel, `0xAARRGGBB`. The alpha stays
/// premultiplied.
pub fn argb(color: Color32) -> u32 {
    let [r, g, b, a] = color.to_array();
    u32::from_be_bytes([a, r, g, b])
}

/// `opaque_argb` returns `color` as an opaque `0xAARRGGBB` value.
pub fn opaque_argb(color: Color32) -> u32 {
    argb(color) | 0xFF00_0000
}

/// `scissor_rect` returns the clip rectangle `clip` in points as target
/// pixels, and clamps it to the target. It returns `None` for an empty rectangle.
pub fn scissor_rect(
    clip: EguiRect,
    pixels_per_point: f32,
    width: u32,
    height: u32,
) -> Option<Rect> {
    let to_pixels = |points: f32, extent: u32| {
        (points * pixels_per_point)
            .round()
            .clamp(0.0, extent as f32) as u32
    };
    let (begin_x, begin_y) = (to_pixels(clip.min.x, width), to_pixels(clip.min.y, height));
    let (end_x, end_y) = (to_pixels(clip.max.x, width), to_pixels(clip.max.y, height));
    (end_x > begin_x && end_y > begin_y).then(|| Rect {
        x: begin_x,
        y: begin_y,
        width: end_x - begin_x,
        height: end_y - begin_y,
    })
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, pos2};

    use super::*;

    #[test]
    fn scissor_scales_rounds_and_clamps() {
        let clip = EguiRect::from_min_max(pos2(-5.0, 10.4), pos2(100.6, 900.0));
        assert_eq!(
            scissor_rect(clip, 1.0, 640, 480),
            Some(Rect {
                x: 0,
                y: 10,
                width: 101,
                height: 470,
            })
        );
        assert_eq!(
            scissor_rect(clip, 2.0, 640, 480),
            Some(Rect {
                x: 0,
                y: 21,
                width: 201,
                height: 459,
            })
        );
    }

    #[test]
    fn empty_or_outside_scissor_is_none() {
        let outside = EguiRect::from_min_max(pos2(700.0, 0.0), pos2(800.0, 10.0));
        assert_eq!(scissor_rect(outside, 1.0, 640, 480), None);
        assert_eq!(scissor_rect(EguiRect::NOTHING, 1.0, 640, 480), None);
    }

    #[test]
    fn vertex_layout_matches_the_attributes() {
        let vertex = Vertex {
            pos: Pos2::new(1.0, 2.0),
            uv: Pos2::new(0.25, 0.5),
            color: Color32::from_rgba_premultiplied(1, 2, 3, 4),
        };
        let mut bytes = [0u8; EGUI_STRIDE];
        write_vertex(&mut bytes, &vertex);
        assert_eq!(&bytes[0..4], &1.0f32.to_ne_bytes());
        assert_eq!(&bytes[4..8], &2.0f32.to_ne_bytes());
        assert_eq!(&bytes[8..12], &0.25f32.to_ne_bytes());
        assert_eq!(&bytes[12..16], &0.5f32.to_ne_bytes());
        assert_eq!(&bytes[16..20], &[1, 2, 3, 4]);
    }

    #[test]
    fn colors_swap_to_argb() {
        let color = Color32::from_rgba_premultiplied(0x11, 0x22, 0x33, 0x44);
        assert_eq!(argb(color), 0x4411_2233);
        assert_eq!(opaque_argb(color), 0xFF11_2233);
    }
}
