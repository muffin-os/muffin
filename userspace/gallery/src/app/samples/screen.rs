use egui::{CursorIcon, Ui};
use muffin_settings::Action as SystemAction;
use muffin_theme::Length;
use muffin_ui::controls::button::Button;
use muffin_ui::{format, style};

use crate::action::Action;
use crate::undo::UNDO_LABEL;
use crate::{Gallery, page_widgets};

const CURSOR_SHAPES: [(&str, CursorIcon); 8] = [
    ("arrow", CursorIcon::Default),
    ("link", CursorIcon::PointingHand),
    ("text", CursorIcon::Text),
    ("resize-horizontal", CursorIcon::ResizeHorizontal),
    ("resize-vertical", CursorIcon::ResizeVertical),
    ("move", CursorIcon::Move),
    ("not-allowed", CursorIcon::NotAllowed),
    ("progress", CursorIcon::Progress),
];

impl Gallery {
    pub(super) fn show_notifications(&mut self, ui: &mut Ui) {
        self.show_selection_text(ui);
        ui.horizontal_wrapped(|ui| {
            for action in [Action::Delete, Action::Restore] {
                self.show_command_button(ui, action, Button::standard);
            }
        });
        if self.notes.must_restore_without_notification() {
            page_widgets::error_message(
                ui,
                "offer-refused",
                "The system did not show the notification. Restore the deleted notes here.",
            );
        }
        let shortcuts = &style::appearance(ui.ctx()).settings.shortcuts;
        let shortcut = format::shortcut(shortcuts.get(SystemAction::FocusNewestNotification));
        let hint = format!(
            "After you delete the selected notes, a notification offers \"{UNDO_LABEL}\". Press \
             {shortcut} to go to it."
        );
        page_widgets::hint(ui, &hint);
    }
}

pub(super) fn show_cursor(ui: &mut Ui) {
    page_widgets::hint(ui, "Move the cursor to an area to see the shape.");
    for (name, icon) in CURSOR_SHAPES {
        let probe_name = format!("shape-{name}");
        page_widgets::labeled_area(ui, &probe_name, Length::SizeRow, name).on_hover_cursor(icon);
    }
}
