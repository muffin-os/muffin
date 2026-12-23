//! This program runs one egui frame without a display and prints the data
//! that a painter gets.
//!
//! Each line starts with `egui-smoke:`. The program draws nothing.

use egui::epaint::Primitive;
use egui::{CentralPanel, Context, Pos2, RawInput, Rect, Vec2};

fn main() {
    let ctx = Context::default();
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(640.0, 480.0))),
        ..Default::default()
    };

    let mut output = ctx.run_ui(input, |ui| {
        CentralPanel::default().show(ui, |ui| {
            ui.label("Hello from egui on muffin");
            if ui.button("Click me").clicked() {
                println!("egui-smoke: clicked");
            }
        });
    });
    println!("egui-smoke: frame ok, {} shapes", output.shapes.len());

    let primitives = ctx.tessellate(output.shapes, output.pixels_per_point);
    let (mut meshes, mut vertices, mut indices) = (0, 0, 0);
    for clipped in &primitives {
        if let Primitive::Mesh(mesh) = &clipped.primitive {
            meshes += 1;
            vertices += mesh.vertices.len();
            indices += mesh.indices.len();
        }
    }
    println!("egui-smoke: meshes={meshes} vertices={vertices} indices={indices}");

    for (id, deltas) in &output.textures_delta.set {
        for delta in deltas {
            let [w, h] = delta.image.size();
            println!(
                "egui-smoke: texture {id:?} {w}x{h} full={} options={:?}",
                delta.pos.is_none(),
                delta.options
            );
        }
    }
    let textures = &mut output.textures_delta;
    println!(
        "egui-smoke: textures set={} free={}",
        textures.set.len(),
        textures.free.len()
    );
    // On drop, `TexturesDelta` asserts that a painter uses every delta.
    textures.clear();
    println!("egui-smoke: done");
}
