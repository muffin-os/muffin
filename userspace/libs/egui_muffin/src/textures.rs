use std::mem;

use egui::{Context, FullOutput, Plugin, TexturesDelta};

// All passes change the same font atlas. A frame can have two passes of a window, and a popup
// can add a glyph in the second pass. If we apply the changes of the popup before the changes
// of the window, a full atlas from the first pass replaces that glyph. Thus we collect the
// changes at the end of each pass.
#[derive(Default)]
pub(crate) struct TextureChangesOfAllPasses {
    changes: TexturesDelta,
}

impl TextureChangesOfAllPasses {
    pub(crate) fn take(ctx: &Context) -> TexturesDelta {
        mem::take(&mut ctx.plugin::<Self>().lock().changes)
    }
}

impl Plugin for TextureChangesOfAllPasses {
    fn debug_name(&self) -> &'static str {
        "egui_muffin textures"
    }

    fn output_hook(&mut self, _ctx: &Context, output: &mut FullOutput) {
        self.changes.append(mem::take(&mut output.textures_delta));
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use egui::epaint::ImageDelta;
    use egui::{RawInput, RichText, TextureId, ViewportBuilder, ViewportId, ViewportInfo};

    use super::*;

    #[test]
    fn a_new_glyph_of_a_popup_comes_after_the_full_atlas_of_an_earlier_pass() {
        Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
            let input = RawInput {
                viewport_id: viewport.ids.this,
                viewports: iter::once((viewport.ids.this, ViewportInfo::default())).collect(),
                ..RawInput::default()
            };
            let _ = ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui));
        });
        let ctx = Context::default();
        ctx.set_embed_viewports(false);
        ctx.add_plugin(TextureChangesOfAllPasses::default());
        let mut pass_count = 0;
        let _ = ctx.run_ui(RawInput::default(), |ui| {
            pass_count += 1;
            ui.label("window");
            if pass_count == 1 {
                ui.request_discard("the test needs a second pass");
                return;
            }
            let id = ViewportId::from_hash_of("popup");
            ui.ctx()
                .show_viewport_immediate(id, ViewportBuilder::default(), |ui, _class| {
                    ui.label(RichText::new("M").size(40.0));
                });
        });
        assert_eq!(pass_count, 2);

        let mut changes = TextureChangesOfAllPasses::take(&ctx);
        let is_full_atlas: Vec<_> = changes.set[&TextureId::default()]
            .iter()
            .map(ImageDelta::is_whole)
            .collect();
        // In a debug build, egui panics when it drops a value that still has changes.
        changes.clear();
        assert!(is_full_atlas[0], "the first change is the full atlas");
        assert_eq!(
            is_full_atlas.last(),
            Some(&false),
            "the glyph of the popup is lost"
        );
        assert!(TextureChangesOfAllPasses::take(&ctx).is_empty());
    }
}
