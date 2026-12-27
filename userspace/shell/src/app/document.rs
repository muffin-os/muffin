use std::collections::VecDeque;
use std::mem;
use std::ops::Range;

use egui::text::{CCursor, CharIndex, CharRange};
use egui::text_selection::text_cursor_state::{
    byte_index_from_char_index, ccursor_next_word, ccursor_previous_word,
};
use shell_core::session::{Line, Prompt};

pub const MAX_OUTPUT_LINES: usize = 1000;

// The derived order puts the command line below each line of the output, as on the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LineId {
    // A line keeps its number when the document removes older lines, so a selection stays on
    // the same text.
    Output(u64),
    Command,
}

impl LineId {
    const fn positions(self, columns: Range<usize>) -> Range<Position> {
        let start = Position {
            line: self,
            column: columns.start,
        };
        let end = Position {
            line: self,
            column: columns.end,
        };
        start..end
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Position {
    pub line: LineId,
    // The characters of the prompt count too, so a column of the command line is not an index
    // into its input.
    pub column: usize,
}

/// The selected text is between the two positions, in each order. It is empty after a
/// press without `Shift` that did not move.
#[derive(Debug, Clone, Copy)]
struct Selection {
    anchor: Position,
    /// The end that moves.
    head: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    PreviousCharacter,
    NextCharacter,
    PreviousWord,
    NextWord,
    LineStart,
    LineEnd,
}

impl Motion {
    fn destination_in(self, text: &str, from: CharIndex) -> CharIndex {
        let end = CharIndex(text.chars().count());
        match self {
            Self::PreviousCharacter => from.saturating_sub(1),
            Self::NextCharacter => (from + 1).min(end),
            Self::PreviousWord => ccursor_previous_word(text, CCursor::new(from)).index,
            Self::NextWord => ccursor_next_word(text, CCursor::new(from)).index,
            Self::LineStart => CharIndex::ZERO,
            Self::LineEnd => end,
        }
    }
}

pub struct Document {
    output: VecDeque<Line>,
    first_output_number: u64,
    command_line: Line,
    caret_in_input: CharIndex,
    selection: Option<Selection>,
}

impl Document {
    pub const fn new(prompt: Prompt) -> Self {
        Self {
            output: VecDeque::new(),
            first_output_number: 0,
            command_line: Line::command(prompt, String::new()),
            caret_in_input: CharIndex::ZERO,
            selection: None,
        }
    }

    pub const fn first_output_number(&self) -> u64 {
        self.first_output_number
    }

    pub const fn output(&self) -> &VecDeque<Line> {
        &self.output
    }

    pub const fn command_line(&self) -> &Line {
        &self.command_line
    }

    /// The caret is always in the command line.
    pub fn caret(&self) -> Position {
        Position {
            line: LineId::Command,
            column: self.prompt_char_count() + self.caret_in_text,
        }
    }

    /// The limits of the selected text, if it is not empty.
    pub fn selected_range(&self) -> Option<Range<Position>> {
        let Selection { anchor, head } = self.selection?;
        (anchor != head).then(|| anchor.min(head)..anchor.max(head))
    }

    /// The selected text, with a line break between two lines.
    pub fn selected_text(&self) -> Option<String> {
        let range = self.selected_range()?;
        let mut text = String::new();
        for (id, line) in self.lines() {
            let Some(columns) = selected_columns(&range, id, line) else {
                continue;
            };
            if id != range.start.line {
                text.push('\n');
            }
            text.extend(line.chars().skip(columns.start).take(columns.len()));
        }
        Some(text)
    }

    /// Tells if the selected text is a part of the command line that the user typed.
    pub fn can_cut(&self) -> bool {
        self.selected_input().is_some()
    }

    pub fn push_output(&mut self, line: Line) {
        if self.output.len() == MAX_OUTPUT_LINES {
            self.output.pop_front();
            self.first += 1;
            let first = Position {
                line: LineId::Output(self.first),
                column: 0,
            };
            if let Some(selection) = &mut self.selection {
                selection.anchor = selection.anchor.max(first);
                selection.head = selection.head.max(first);
            }
        }
        self.output.push_back(line);
    }

    pub fn clear_output(&mut self) {
        self.first += self.output.len() as u64;
        self.output.clear();
        self.selection = None;
    }

    pub fn set_prompt(&mut self, prompt: String) {
        if self.command_line.prompt != prompt {
            self.command_line.prompt = prompt;
            self.drop_selection_in_command_line();
        }
    }

    pub fn lines(&self) -> impl Iterator<Item = (LineId, &Line)> {
        let output = (self.first_output_number..)
            .map(LineId::Output)
            .zip(&self.output);
        output.chain([(LineId::Command, &self.command_line)])
    }

    pub fn start(&self) -> Position {
        let line = if self.output.is_empty() {
            LineId::Command
        } else {
            LineId::Output(self.first_output_number)
        };
        Position { line, column: 0 }
    }

    pub fn end(&self) -> Position {
        Position {
            line: LineId::Command,
            column: self.command_line.char_count(),
        }
    }

    #[cfg(test)]
    pub const fn caret_in_input(&self) -> CharIndex {
        self.caret_in_input
    }

    pub fn caret(&self) -> Position {
        Position {
            line: LineId::Command,
            column: self.command_line.prompt_char_count() + self.caret_in_input.0,
        }
    }

    pub fn selected_range(&self) -> Option<Range<Position>> {
        match self.selection? {
            // The selection keys can move the head back to the anchor.
            Selection::Text { anchor, head } if anchor != head => {
                Some(anchor.min(head)..anchor.max(head))
            }
            Selection::Text { .. } | Selection::MouseAnchor(_) => None,
        }
    }

    pub fn selected_text(&self) -> Option<String> {
        let range = self.selected_range()?;
        let text = self.lines().flat_map(|(id, line)| {
            LineSelection::of_line(id, line, &range)
                .into_iter()
                .flat_map(move |selection| selection.selected_chars(line))
        });
        Some(text.collect())
    }

    pub fn has_selected_input(&self) -> bool {
        self.selected_input().is_some()
    }

    pub fn push_output(&mut self, line: Line) {
        self.output.push_back(line);
        if self.output.len() > MAX_OUTPUT_LINES {
            self.output.pop_front();
            self.first_output_number += 1;
            let start = self.start();
            self.selection = self
                .selection
                .map(|selection| selection.without_text_before(start));
        }
    }

    pub fn clear_output(&mut self) {
        self.first_output_number += self.output.len() as u64;
        self.output.clear();
        self.selection = None;
    }

    pub fn set_prompt(&mut self, prompt: Prompt) {
        let prompt = Some(prompt);
        if self.command_line.prompt != prompt {
            self.command_line.prompt = prompt;
            self.drop_selection_in_command_line();
        }
    }

    pub fn take_input(&mut self) -> String {
        self.drop_selection_in_command_line();
        self.caret_in_input = CharIndex::ZERO;
        mem::take(&mut self.command_line.text)
    }

    pub fn insert(&mut self, text: &str) {
        let text = to_single_line(text);
        if text.is_empty() {
            return;
        }
        if let Some(selected) = self.selected_input() {
            self.delete_input(selected);
        }
        self.selection = None;
        let input = &mut self.command_line.text;
        let caret = byte_index_from_char_index(input, self.caret_in_input);
        input.insert_str(caret.0, &text);
        self.caret_in_input += text.chars().count();
    }

    pub fn delete_selected_input_or(&mut self, motion: Motion) {
        let deleted = self.selected_input().unwrap_or_else(|| {
            let caret = self.caret_in_input;
            let destination = motion.destination_in(&self.command_line.text, caret);
            caret.min(destination)..caret.max(destination)
        });
        self.delete_input(deleted);
        self.selection = None;
    }

    pub fn cut(&mut self) -> Option<String> {
        let selected = self.selected_input()?;
        let text = self.selected_text()?;
        self.delete_input(selected);
        self.selection = None;
        Some(text)
    }

    pub fn move_caret(&mut self, motion: Motion) {
        self.caret_in_input = match (self.selected_input(), motion) {
            (Some(selected), Motion::PreviousCharacter) => selected.start,
            (Some(selected), Motion::NextCharacter) => selected.end,
            _ => motion.destination_in(&self.command_line.text, self.caret_in_input),
        };
        self.selection = None;
    }

    pub fn move_caret_to_column(&mut self, column: usize) {
        self.caret_in_input = self.char_index_in_input(column);
        self.selection = None;
    }

    pub fn selection_head_or_caret(&self) -> Position {
        match self.selection {
            Some(Selection::Text { head, .. }) => head,
            Some(Selection::Press(_)) | None => self.caret(),
        }
    }

    pub fn extend_selection_to(&mut self, head: Position) {
        let anchor = match self.selection {
            Some(Selection::Text { anchor, .. }) => anchor,
            Some(Selection::Press(_)) | None => self.caret(),
        };
        self.select(Selection::Text { anchor, head });
    }

    pub fn extend_selection(&mut self, motion: Motion) {
        let head = self.selection_head_or_caret();
        if let Some(head) = self.destination(motion, head) {
            self.extend_selection_to(head);
        }
    }

    pub fn select_all(&mut self) {
        self.selection = Some(Selection {
            anchor: self.start(),
            head: self.end(),
        });
    }

    /// The user pressed the mouse button at `position`. If `is_extending`, the selection
    /// goes from its old start, or from the caret, to this place.
    pub fn press(&mut self, position: Position, is_extending: bool) {
        if is_extending {
            self.extend_selection_to(position);
        } else {
            self.select(position, position);
        }
    }

    pub fn drag(&mut self, position: Position) {
        let anchor = self
            .selection
            .map_or(position, |selection| selection.anchor);
        self.select(anchor, position);
    }

    /// Selects the columns of [`Self::word_at`].
    pub fn select_word(&mut self, position: Position) {
        let columns = self.word_at(position);
        self.select_columns(position.line, columns);
    }

    /// Selects the columns of [`Self::line_columns`].
    pub fn select_line(&mut self, id: LineId) {
        let columns = self.line_columns(id);
        self.select_columns(id, columns);
    }

    /// All columns of the line `id`.
    pub fn line_columns(&self, id: LineId) -> Range<usize> {
        0..self.line(id).map_or(0, Line::char_count)
    }

    /// The columns of the text around `position` up to the next blanks. If `position` is
    /// between two blanks, the range is empty.
    pub fn word_at(&self, position: Position) -> Range<usize> {
        let mut word = 0..0;
        let characters = self.line(position.line).into_iter().flat_map(Line::chars);
        for (index, character) in characters.enumerate() {
            if !character.is_whitespace() {
                columns.end = index + 1;
            } else if index < position.column {
                columns = index + 1..index + 1;
            } else {
                break;
            }
        }
        position.line.positions(columns)
    }

    fn select_columns(&mut self, line: LineId, columns: Range<usize>) {
        let at = |column| Position { line, column };
        self.select(at(columns.start), at(columns.end));
    }

    /// Selects the text between the two places. The caret goes to `head` if that is in the
    /// command line.
    fn select(&mut self, anchor: Position, head: Position) {
        self.selection = Some(Selection { anchor, head });
        if head.line == LineId::Command {
            self.caret_in_text = head.column.saturating_sub(self.prompt_char_count());
        }
    }

    pub fn line(&self, id: LineId) -> Option<&Line> {
        match id {
            LineId::Output(number) => {
                let index = number.checked_sub(self.first)?;
                self.output.get(usize::try_from(index).ok()?)
            }
            Motion::NextCharacter | Motion::NextWord if from.column == line.char_count() => {
                let (id, _) = self.lines().find(|(id, _)| *id > from.line)?;
                return Some(Position {
                    line: id,
                    column: 0,
                });
            }
            Motion::LineStart
                if from.line == LineId::Command && from.column > prompt_char_count =>
            {
                prompt_char_count
            }
            _ => {
                let from = CharIndex(from.column);
                motion.destination_in(&line.to_string(), from).0
            }
        };
        Some(Position { column, ..from })
    }

    fn select_with_mouse(&mut self, anchor: Position, head: Position) {
        self.select(Selection::from_mouse(anchor, head));
    }

    fn select(&mut self, selection: Selection) {
        self.selection = Some(selection);
        let head = selection.head();
        if head.line == LineId::Command {
            self.caret_in_input = self.char_index_in_input(head.column);
        }
    }

    fn drop_selection_in_command_line(&mut self) {
        self.selection
            .take_if(|selection| selection.has_end_in(LineId::Command));
    }

    fn char_index_in_input(&self, column: usize) -> CharIndex {
        CharIndex(self.command_line.text_char_index_at(column))
    }

    fn selected_input(&self) -> Option<CharRange> {
        let Range { start, end } = self.selected_range()?;
        let prompt = self.prompt_char_count();
        let is_input = start.line == LineId::Command && start.column >= prompt;
        is_input.then(|| start.column - prompt..end.column - prompt)
    }

    fn drop_selection_in_command_line(&mut self) {
        self.selection.take_if(|Selection { anchor, head }| {
            anchor.line == LineId::Command || head.line == LineId::Command
        });
    }

    fn delete_selected_input(&mut self) -> bool {
        let selected = self.selected_input();
        if let Some(range) = selected.clone() {
            self.delete_input(range);
        }
        selected.is_some()
    }

    fn delete_input(&mut self, range: CharRange) {
        let input = &mut self.command_line.text;
        let begin = byte_index_from_char_index(input, range.start);
        let end = byte_index_from_char_index(input, range.end);
        input.replace_range(begin.0..end.0, "");
        self.caret_in_input = range.start;
    }
}

fn to_single_line(text: &str) -> String {
    let mut line = text.replace("\r\n", " ").replace(['\n', '\r', '\t'], " ");
    line.retain(|character| !character.is_control());
    line
}
