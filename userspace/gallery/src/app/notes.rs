use std::borrow::Cow;

use egui::{Context, Id, Pos2};
use muffin_notify::{Cause, Notification, NotificationKind, Source};
use muffin_ui::controls::list::{Cell, ListState, Row};
use muffin_ui::icons::Icon;

use crate::undo::{Reply, SendOffer, UNDO_LABEL, UndoOffer};
use crate::view::View;

pub const BIN_IS_EMPTY: &str = "The bin is empty.";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct NoteId(u32);

#[derive(Debug, Clone)]
pub struct Note {
    pub id: NoteId,
    pub name: String,
    word_count: u32,
    folder: &'static str,
    pub is_locked: bool,
}

struct DeletedNote {
    list_index: usize,
    note: Note,
}

struct Deletion {
    /// The notes with their indexes in the list, from the first one to the last one.
    notes: Vec<(usize, Note)>,
    /// `None` after the system refused the notification.
    offer: Option<Box<dyn UndoOffer>>,
}

pub struct Notes {
    notes: Vec<Note>,
    bin: Vec<Deletion>,
    pub table: ListState<NoteId>,
    pub bin_list: ListState<NoteId>,
    next_id: u32,
    was_offer_refused_after_last_deletion: bool,
}

pub fn table_id() -> Id {
    Id::unique("notes")
}

pub fn bin_list_id() -> Id {
    Id::unique("bin")
}

pub fn note_count_text(count: usize) -> String {
    match count {
        1 => "1 note".to_owned(),
        count => format!("{count} notes"),
    }
}

impl Note {
    pub fn row(&self) -> Row<'_, NoteId> {
        let word_count = Cell::value(f64::from(self.word_count), self.word_count.to_string());
        let row = Row::new(self.id, self.name.as_str())
            .icon(Icon::Note)
            .cell(Cell::text(self.folder))
            .cell(word_count);
        if self.is_locked {
            row.disabled("This note is locked.")
        } else {
            row
        }
    }

    pub fn bin_row(&self) -> Row<'static, NoteId> {
        Row::new(self.id, self.name.clone()).icon(Icon::Note)
    }
}

impl Notes {
    pub fn with_samples() -> Self {
        let mut notes = Self {
            notes: Vec::new(),
            bin: Vec::new(),
            table: ListState::new(),
            bin_list: ListState::new(),
            next_id: 1,
            was_offer_refused_after_last_deletion: false,
        };
        let first = notes.push("Garden".to_owned(), 320, "Home").id;
        notes.push("Recipes".to_owned(), 1250, "Home");
        notes.push("Travel plan".to_owned(), 480, "Travel");
        notes.push("Books".to_owned(), 95, "Home");
        notes.push("Template".to_owned(), 40, "Work").is_locked = true;
        notes.table.select(first);
        notes
    }

    fn push(&mut self, name: String, word_count: u32, folder: &'static str) -> &mut Note {
        let id = NoteId(self.next_id);
        self.next_id += 1;
        self.notes.push_mut(Note {
            id,
            name,
            word_count,
            folder,
            is_locked: false,
        })
    }

    pub fn all(&self) -> &[Note] {
        &self.notes
    }

    pub fn find(&self, id: NoteId) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    pub fn has_selectable_note(&self) -> bool {
        self.notes.iter().any(|note| !note.is_locked)
    }

    pub const fn notes_and_table(&mut self) -> (&[Note], &mut ListState<NoteId>) {
        (self.notes.as_slice(), &mut self.table)
    }

    pub fn total_word_count(&self) -> u32 {
        self.notes.iter().map(|note| note.word_count).sum()
    }

    pub fn selected(&self) -> impl Iterator<Item = &Note> {
        self.notes
            .iter()
            .filter(|note| self.table.is_selected(&note.id))
    }

    pub fn selection_text(&self) -> String {
        let mut selected = self.selected();
        let first = selected.next();
        let other_count = selected.count();
        match (first, other_count) {
            (None, _) => "No note is selected.".to_owned(),
            (Some(note), 0) => format!("The note \"{}\" is selected.", note.name),
            (Some(_), other_count) => format!("{} notes are selected.", other_count + 1),
        }
    }

    pub fn missing_selection_reason(&self) -> Option<Cow<'static, str>> {
        if self.selected().next().is_some() {
            None
        } else if self.has_selectable_note() {
            let list = View::Lists.label();
            Some(format!("Select a note in the view \"{list}\" first.").into())
        } else {
            Some("There is no note that you can select. Add a note first.".into())
        }
    }

    pub fn search_result_text(&self, query: &str) -> String {
        if self.notes.is_empty() {
            return "There is no note.".to_owned();
        }
        let query = query.trim().to_lowercase();
        let names: Vec<_> = self
            .notes
            .iter()
            .filter(|note| note.name.to_lowercase().contains(&query))
            .map(|note| format!("\"{}\"", note.name))
            .collect();
        if names.is_empty() {
            "No note has these letters in its name.".to_owned()
        } else {
            format!("The search finds {}.", names.join(", "))
        }
    }

    pub fn note_at(&self, ctx: &Context, position: Pos2) -> Option<&Note> {
        let (id, _) = self.table.visible_row_at(ctx, position)?;
        self.find(*id)
    }

    pub fn deleted(&self) -> impl Iterator<Item = &Note> {
        self.bin
            .iter()
            .flat_map(|deletion| deletion.notes.iter().map(|deleted| &deleted.note))
    }

    pub const fn is_bin_empty(&self) -> bool {
        self.bin.is_empty()
    }

    pub fn count_with_bin(&self) -> usize {
        self.notes.len() + self.deleted().count()
    }

    pub fn add(&mut self, name: &str, word_count: u32) {
        let name = match name.trim() {
            "" => format!("Note {}", self.next_id),
            name => name.to_owned(),
        };
        let id = self.push(name, word_count, "Home").id;
        self.table.select(id);
    }

    pub fn duplicate_selected(&mut self) {
        let originals: Vec<_> = self.selected().cloned().collect();
        for note in originals {
            let name = format!("Copy of {}", note.name);
            self.push(name, note.word_count, note.folder);
        }
        // In a sorted table, a copy can come above the current row and move it.
        self.table.keep_current_visible();
    }

    pub fn delete_selected(&mut self, send_offer: &mut SendOffer) {
        let mut deleted = Vec::new();
        let mut kept = Vec::new();
        for (list_index, note) in self.notes.drain(..).enumerate() {
            if self.table.is_selected(&note.id) {
                deleted.push(DeletedNote { list_index, note });
            } else {
                kept.push(note);
            }
        }
        self.notes = kept;
        let Some(first) = deleted.first() else {
            return;
        };
        self.select_nearest_unlocked_note(first.list_index);
        let offer = send_offer(deletion_notification(&deleted));
        self.bin.push(Deletion {
            notes: deleted,
            pending_offer: Some(offer),
        });
        self.was_offer_refused_after_last_deletion = false;
    }

    fn select_nearest_unlocked_note(&mut self, list_index: usize) {
        let after = self.notes.iter().skip(list_index);
        let before = self.notes.iter().take(list_index).rev();
        let nearest = after.chain(before).find(|note| !note.is_locked);
        if let Some(note) = nearest {
            self.table.select(note.id);
        } else {
            self.table.clear_selection();
            // Without a current row, the focus ring is around all rows, or around the message of
            // an empty table, and it can be out of the view.
            self.table.show_current();
        }
    }

    pub fn restore_all(&mut self) {
        // The indexes of a deletion are the ones of the list immediately before it, so we put
        // back the newest deletion first.
        while let Some(deletion) = self.bin.pop() {
            self.put_back(deletion);
        }
    }

    fn put_back(&mut self, deletion: Deletion) {
        let had_current_row = self.has_selectable_note();
        for DeletedNote { list_index, note } in deletion.notes {
            // `Undo` of an older deletion can find a list that newer deletions made shorter.
            self.notes.insert(list_index.min(self.notes.len()), note);
        }
        self.keep_current_rows_visible();
        if !had_current_row {
            // The row that gets the focus ring can be out of the view.
            self.table.show_current();
        }
    }

    pub const fn keep_current_rows_visible(&mut self) {
        self.table.keep_current_visible();
        self.bin_list.keep_current_visible();
    }

    pub fn delete_all_permanently(&mut self) {
        self.notes.clear();
        self.bin.clear();
        self.table.clear_selection();
    }

    pub fn apply_replies(&mut self) {
        for index in (0..self.bin.len()).rev() {
            let pending_offer = &mut self.bin[index].pending_offer;
            match pending_offer.as_mut().and_then(|offer| offer.take_reply()) {
                Some(Reply::Undo) => {
                    let deletion = self.bin.remove(index);
                    self.put_back(deletion);
                }
                Some(Reply::NotificationRefused) => {
                    *pending_offer = None;
                    self.was_offer_refused_after_last_deletion = true;
                }
                None => {}
            }
        }
    }

    pub fn has_pending_offer(&self) -> bool {
        self.bin
            .iter()
            .any(|deletion| deletion.pending_offer.is_some())
    }

    pub const fn must_restore_without_notification(&self) -> bool {
        self.was_offer_refused_after_last_deletion && !self.is_bin_empty()
    }
}

fn deletion_notification(deleted: &[DeletedNote]) -> Notification {
    let (title, text) = match deleted {
        [deleted] => (
            "The note is in the bin".to_owned(),
            format!("\"{}\"", deleted.note.name),
        ),
        _ => (
            format!("{} are in the bin", note_count_text(deleted.len())),
            format!("The view \"{}\" shows their names.", View::Bin.label()),
        ),
    };
    Notification {
        title,
        text,
        source: Source {
            app_id: "gallery".to_owned(),
            name: "Gallery".to_owned(),
        },
        kind: NotificationKind::Success,
        is_critical: false,
        action_label: Some(UNDO_LABEL.to_owned()),
        cause: Cause::UserCommand,
    }
}
