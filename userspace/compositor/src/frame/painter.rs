use std::rc::Rc;
use std::time::Instant;
use std::{io, mem};

use egui::epaint::ClippedShape;
use egui::{Context, Pos2, RawInput, Rect, TexturesDelta, Ui, Vec2};
use egui_muffin::{MAX_TEXTURE_SIDE, Painter};
use gfx::backend::virtio::{VirtioDevice, VirtioTexture};
use muffin_theme::{Length, Role};
use muffin_ui::style::{self, Appearance};
use muffin_ui::tooltip::Caption as TooltipCaption;

use crate::picture::{self, Caption, Look, Parts};

pub struct FramePainter {
    ctx: Context,
    painter: Painter,
    pending_texture_changes: TexturesDelta,
    start: Instant,
}

impl FramePainter {
    /// `target` can be each texture of `device`. This function does not change its pixels.
    pub fn new(
        device: Rc<VirtioDevice>,
        target: &VirtioTexture,
        appearance: Appearance,
    ) -> io::Result<Self> {
        let ctx = Context::default();
        style::apply(&ctx, appearance);
        let mut painter = Self {
            ctx,
            painter: Painter::new(device, target)?,
            pending_texture_changes: TexturesDelta::default(),
            start: Instant::now(),
        };
        // The first pass loads the typefaces. We run it here, so that the first frame does not
        // wait for them.
        painter.run((1, 1), false, |_| ());
        Ok(painter)
    }

    pub fn set_appearance(&self, appearance: Appearance) {
        style::apply(&self.ctx, appearance);
    }

    pub fn draw_frame(
        &mut self,
        texture: &VirtioTexture,
        caption: Caption<'_>,
        look: Look,
    ) -> io::Result<Parts> {
        let parts = self.draw(texture, look.has_focus, |ui| {
            picture::show(ui, caption, look.close_button)
        })?;
        Ok(parts.in_pixels(self.ctx.pixels_per_point()))
    }

    pub fn draw_empty_content(&mut self, texture: &VirtioTexture) -> io::Result<()> {
        self.draw(texture, false, |ui| picture::show_empty_content(ui))
    }

    pub fn tooltip_size(&mut self, text: &str, screen_size: (u32, u32)) -> (u32, u32) {
        let Pass {
            result: size,
            pixels_per_point,
            ..
        } = self.run(screen_size, true, |ui| tooltip_caption(ui, text).size());
        let pixels = size * pixels_per_point;
        (pixels.x.round() as u32, pixels.y.round() as u32)
    }

    /// `texture` has the size that [`FramePainter::tooltip_size`] returns for `text`.
    pub fn draw_tooltip(&mut self, texture: &VirtioTexture, text: &str) -> io::Result<()> {
        self.draw(texture, true, |ui| {
            tooltip_caption(ui, text).paint(ui.painter(), ui.max_rect().min);
        })
    }

    fn draw<T>(
        &mut self,
        texture: &VirtioTexture,
        has_focus: bool,
        show: impl FnMut(&mut Ui) -> T,
    ) -> io::Result<T> {
        let size = (texture.width(), texture.height());
        let Pass {
            result,
            shapes,
            pixels_per_point,
        } = self.run(size, has_focus, show);
        let primitives = self.ctx.tessellate(shapes, pixels_per_point);
        self.painter.set_target(texture)?;
        self.painter.paint(
            pixels_per_point,
            &primitives,
            &mut self.pending_texture_changes,
            style::color(&self.ctx, Role::Surface),
        )?;
        Ok(result)
    }

    fn run<T>(
        &mut self,
        (width, height): (u32, u32),
        has_focus: bool,
        mut show: impl FnMut(&mut Ui) -> T,
    ) -> Pass<T> {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                Vec2::new(width as f32, height as f32),
            )),
            max_texture_side: Some(MAX_TEXTURE_SIDE),
            time: Some(self.start.elapsed().as_secs_f64()),
            focused: has_focus,
            ..RawInput::default()
        };
        let mut result = None;
        let mut output = self.ctx.run_ui(input, |ui| result = Some(show(ui)));
        self.pending_texture_changes
            .append(mem::take(&mut output.textures_delta));
        Pass {
            result: result.expect("`run_ui` calls its closure in each pass"),
            shapes: output.shapes,
            pixels_per_point: output.pixels_per_point,
        }
    }
}

struct Pass<T> {
    result: T,
    shapes: Vec<ClippedShape>,
    pixels_per_point: f32,
}

fn tooltip_caption(ui: &Ui, text: &str) -> TooltipCaption {
    TooltipCaption::new(ui.ctx(), text, Length::SizeTooltip)
}
