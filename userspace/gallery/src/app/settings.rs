use egui::{Ui, vec2};
use muffin_theme::Length;
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::{probe, style};

use crate::{Gallery, focused_id, page_widgets};

const RESET_WIDTH_POINTS: f32 = 64.0;
const MIN_TOGGLE_WIDTH_BESIDE_RESET_POINTS: f32 = 160.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub shows_completed_part: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            shows_completed_part: true,
        }
    }
}

impl Settings {
    pub const COMPLETED_PART_LABEL: &str = "Completed part of the work";

    fn is_default(self) -> bool {
        self == Self::default()
    }
}

fn toggle_width(ui: &Ui) -> f32 {
    let appearance = style::appearance(ui.ctx());
    let scale = appearance.scale();
    let form_width = page_widgets::form_width(ui);
    let gap = appearance.length(Length::Space8);
    let width_beside_reset = form_width - scale.round(RESET_WIDTH_POINTS) - gap;
    if width_beside_reset < scale.round(MIN_TOGGLE_WIDTH_BESIDE_RESET_POINTS) {
        // `Reset` then goes below the toggle, so the toggle can have the full width of the form.
        form_width
    } else {
        width_beside_reset
    }
}

impl Gallery {
    pub(crate) fn show_settings(&mut self, ui: &mut Ui) {
        self.show_with_visible_focus(ui, Self::show_settings_form);
    }

    fn show_settings_form(&mut self, ui: &mut Ui) {
        let focused_at_start = focused_id(ui);
        let row_height = style::appearance(ui.ctx()).length(Length::SizeRow);
        let toggle_size = vec2(toggle_width(ui), row_height);
        ui.horizontal_wrapped(|ui| {
            let toggle = ui
                .allocate_ui(toggle_size, |ui| {
                    Toggle::new(Settings::COMPLETED_PART_LABEL)
                        .full_width()
                        .show(ui, &mut self.settings.shows_completed_part)
                })
                .inner;
            probe::widget(ui.ctx(), "setting-completed-part", toggle.rect);
            let reason = DisabledReason::InTooltip("This setting already has its default.");
            let reset = Button::standard("Reset")
                .disabled_reason(self.settings.is_default().then_some(reason))
                .show(ui);
            probe::widget(ui.ctx(), "reset-completed-part", reset.response.rect);
            if reset.is_activated {
                self.settings = Settings::default();
                ui.ctx().request_repaint();
            }
            // A disabled button cannot keep the focus.
            if focused_at_start == Some(reset.response.id) && self.settings.is_default() {
                toggle.request_focus();
                ui.ctx().request_repaint();
            }
        });
        page_widgets::hint(
            ui,
            "A progress bar shows the completed part, or only that the work runs. The gallery \
             keeps this setting until you quit it.",
        );
    }
}
