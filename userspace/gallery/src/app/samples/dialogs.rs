use egui::{Rect, Ui};
use muffin_ui::controls::button::Button;
use muffin_ui::controls::checkbox::Checkbox;
use muffin_ui::controls::dialog::{self, Answer, Dialog, ShownDialog, form_row};
use muffin_ui::controls::text_input::TextInput;
use muffin_ui::probe;

use super::{ExportOptions, controls, name_error};
use crate::action::Action;
use crate::notes::note_count_text;
use crate::work::SampleWork;
use crate::{Gallery, page_widgets};

const EXPORT: &str = "Export";
const DELETE: &str = "Delete";
const CANCEL: &str = "Cancel";

#[derive(Default)]
pub struct Dialogs {
    open: Option<OpenDialog>,
    last_answer: Option<&'static str>,
}

enum OpenDialog {
    Export(ExportForm),
    DeleteAll,
}

struct ExportForm {
    file_name: String,
    running_export: Option<SampleWork>,
}

impl Dialogs {
    pub fn open_export(&mut self) {
        self.open = Some(OpenDialog::Export(ExportForm {
            file_name: "Notes".to_owned(),
            running_export: None,
        }));
    }

    pub fn open_delete_all(&mut self) {
        self.open = Some(OpenDialog::DeleteAll);
    }
}

impl ExportForm {
    fn file_name_error(&self) -> Option<&'static str> {
        if self.file_name.trim().is_empty() {
            Some("Write a name.")
        } else {
            name_error(&self.file_name)
        }
    }
}

impl Gallery {
    pub(super) fn show_dialog_buttons(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            self.show_command_button(ui, Action::Export, Button::standard);
            self.show_command_button(ui, Action::DeleteAll, Button::danger);
        });
        let answer = match self.dialogs.last_answer {
            Some(answer) => format!("The last answer is \"{answer}\"."),
            None => "Open a dialog and give an answer.".to_owned(),
        };
        page_widgets::status_message(ui, "last-answer", &answer);
    }

    pub(crate) fn show_open_dialog(&mut self, ui: &Ui, area: Rect) {
        let Some(mut dialog) = self.dialogs.open.take() else {
            return;
        };
        let answer = match &mut dialog {
            OpenDialog::Export(form) => self.show_export(ui, area, form),
            OpenDialog::DeleteAll => self.show_delete_all(ui, area),
        };
        if answer.is_some() {
            self.dialogs.last_answer = answer;
        } else {
            self.dialogs.open = Some(dialog);
        }
    }

    fn show_export(&mut self, ui: &Ui, area: Rect, form: &mut ExportForm) -> Option<&'static str> {
        if let Some(export) = form.running_export {
            if export.is_complete(ui.ctx()) {
                dialog::close(ui.ctx());
                ui.ctx().request_repaint();
                return Some(EXPORT);
            }
            export.request_next_step(ui.ctx());
        }
        let error = form.file_name_error();
        let message = format!("The export takes {}.", SampleWork::duration_text());
        let running_command = form.running_export.map(|export| {
            let shows_completed_part = self.settings.shows_completed_part;
            export.dialog_command(ui.ctx(), shows_completed_part, &message)
        });
        let output = Dialog::primary("Export the notes", EXPORT)
            .text("This is a sample. The gallery writes nothing to the disk.")
            .action_disabled_reason(error)
            .running(running_command)
            .show(ui, area, |ui| {
                let input = TextInput::new("Name", &mut form.file_name)
                    .error(error)
                    .show(ui);
                probe::widget(ui.ctx(), "export-name", input.rect);
                form_row(ui, controls::FORMAT_LABEL, |ui| {
                    let place = controls::show_format_select(ui, &mut self.samples.export_format);
                    probe::widget(ui.ctx(), "export-format", place);
                });
                let includes_pictures = &mut self.samples.export_options.includes_pictures;
                let pictures =
                    Checkbox::new(ExportOptions::PICTURES_LABEL).show(ui, includes_pictures);
                probe::widget(ui.ctx(), "export-pictures", pictures.rect);
            });
        if let Some(shown) = output.shown() {
            probe_dialog(ui, shown);
        }
        match output.answer()? {
            Answer::Confirm => {
                form.running_export = Some(SampleWork::start(ui.ctx()));
                ui.ctx().request_repaint();
                None
            }
            Answer::Cancel => Some(CANCEL),
        }
    }

    fn show_delete_all(&mut self, ui: &Ui, area: Rect) -> Option<&'static str> {
        let count = note_count_text(self.notes.count_with_bin());
        let title = format!("Delete {count} permanently?");
        let output = Dialog::danger(&title, DELETE)
            .text("This number includes the notes in the bin. You cannot undo this.")
            .show(ui, area, |_| {});
        if let Some(shown) = output.shown() {
            probe_dialog(ui, shown);
        }
        match output.answer()? {
            Answer::Confirm => {
                dialog::close(ui.ctx());
                self.notes.delete_all_permanently();
                ui.ctx().request_repaint();
                Some(DELETE)
            }
            Answer::Cancel => Some(CANCEL),
        }
    }
}

fn probe_dialog<R>(ui: &Ui, dialog: &ShownDialog<R>) {
    probe::widget(ui.ctx(), "dialog", dialog.rect);
    probe::widget(
        ui.ctx(),
        "dialog-action",
        dialog.buttons.action.response.rect,
    );
    probe::widget(
        ui.ctx(),
        "dialog-cancel",
        dialog.buttons.cancel.response.rect,
    );
}
