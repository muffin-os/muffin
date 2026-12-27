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

#[derive(Debug, Clone, Copy)]
enum Selection {
    // The screen does not show this position. The user expects that the selection keys start at
    // the caret, which the screen shows.
    MouseAnchor(Position),
    Text { anchor: Position, head: Position },
}

impl Selection {
    fn from_mouse(anchor: Position, head: Position) -> Self {
        if anchor == head {
            Self::MouseAnchor(anchor)
        } else {
            Self::Text { anchor, head }
        }
    }

    const fn anchor(self) -> Position {
        match self {
            Self::MouseAnchor(anchor) | Self::Text { anchor, .. } => anchor,
        }
    }

    const fn head(self) -> Position {
        match self {
            Self::MouseAnchor(head) | Self::Text { head, .. } => head,
        }
    }

    fn has_end_in(self, line: LineId) -> bool {
        self.anchor().line == line || self.head().line == line
    }

    fn without_text_before(self, start: Position) -> Self {
        match self {
            Self::MouseAnchor(anchor) => Self::MouseAnchor(anchor.max(start)),
            // The user can still hold the button after all selected text is gone. The drag then
            // continues from the oldest line.
            Self::Text { anchor, head } if anchor.max(head) <= start => Self::MouseAnchor(start),
            Self::Text { anchor, head } => Self::Text {
                anchor: anchor.max(start),
                head: head.max(start),
            },
        }
    }
}

pub struct LineSelection {
    pub columns: Range<usize>,
    pub includes_line_break: bool,
}

impl LineSelection {
    pub fn of_line(id: LineId, line: &Line, selected: &Range<Position>) -> Option<Self> {
        let Range { start, end } = selected;
        if !(start.line..=end.line).contains(&id) {
            return None;
        }
        let includes_line_break = id < end.line;
        let begin_column = if id == start.line { start.column } else { 0 };
        let end_column = if includes_line_break {
            line.char_count()
        } else {
            end.column
        };
        Some(Self {
            columns: begin_column..end_column,
            includes_line_break,
        })
    }

    fn selected_chars(self, line: &Line) -> impl Iterator<Item = char> {
        let Self {
            columns,
            includes_line_break,
        } = self;
        let line_break = includes_line_break.then_some('\n');
        line.chars()
            .skip(columns.start)
            .take(columns.len())
            .chain(line_break)
    }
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

    pub fn line(&self, id: LineId) -> Option<&Line> {
        match id {
            LineId::Output(number) => {
                let index = number.checked_sub(self.first_output_number)?;
                self.output.get(usize::try_from(index).ok()?)
            }
            LineId::Command => Some(&self.command_line),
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
            Some(Selection::MouseAnchor(_)) | None => self.caret(),
        }
    }

    pub fn extend_selection_to(&mut self, head: Position) {
        let anchor = match self.selection {
            Some(Selection::Text { anchor, .. }) => anchor,
            Some(Selection::MouseAnchor(_)) | None => self.caret(),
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
        self.selection = Some(Selection::Text {
            anchor: self.start(),
            head: self.end(),
        });
    }

    pub fn press(&mut self, position: Position) {
        self.select_with_mouse(position, position);
    }

    pub fn press_with_shift(&mut self, position: Position) {
        let anchor = self
            .selection
            .map_or_else(|| self.caret(), Selection::anchor);
        self.select_with_mouse(anchor, position);
    }

    pub fn drag(&mut self, position: Position) {
        let anchor = self.selection.map_or(position, Selection::anchor);
        self.select_with_mouse(anchor, position);
    }

    pub fn select_word_at(&mut self, position: Position) {
        let word = self.word_at(position);
        self.select_with_mouse(word.start, word.end);
    }

    pub fn select_line_at(&mut self, id: LineId) {
        let line = self.selectable_line(id);
        self.select_with_mouse(line.start, line.end);
    }

    pub fn select_word(&mut self) {
        if let Some(word) = self.word_to_select() {
            self.select_with_mouse(word.start, word.end);
        }
    }

    pub fn select_line(&mut self) {
        if let Some(line) = self.line_to_select() {
            self.select_with_mouse(line.start, line.end);
        }
    }

    pub fn word_to_select(&self) -> Option<Range<Position>> {
        self.text_at_mouse_anchor_head_or_caret(|position| self.word_at(position))
    }

    pub fn line_to_select(&self) -> Option<Range<Position>> {
        self.text_at_mouse_anchor_head_or_caret(|position| self.selectable_line(position.line))
    }

    fn text_at_mouse_anchor_head_or_caret(
        &self,
        text_at: impl Fn(Position) -> Range<Position>,
    ) -> Option<Range<Position>> {
        let mouse_anchor = match self.selection {
            Some(Selection::MouseAnchor(anchor)) => Some(anchor),
            Some(Selection::Text { .. }) | None => None,
        };
        mouse_anchor
            .into_iter()
            .chain([self.selection_head_or_caret()])
            .map(text_at)
            .find(|text| !text.is_empty())
    }

    fn selectable_line(&self, id: LineId) -> Range<Position> {
        let begin_column = match id {
            // The user can cut, delete, or replace a selection only if it has no part of the
            // prompt.
            LineId::Command if !self.command_line.text.is_empty() => {
                self.command_line.prompt_char_count()
            }
            LineId::Command | LineId::Output(_) => 0,
        };
        let end_column = self.line(id).map_or(begin_column, Line::char_count);
        id.positions(begin_column..end_column)
    }

    fn word_at(&self, position: Position) -> Range<Position> {
        let mut columns = 0..0;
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

    fn destination(&self, motion: Motion, from: Position) -> Option<Position> {
        let line = self.line(from.line)?;
        let prompt_char_count = self.command_line.prompt_char_count();
        let column = match motion {
            Motion::PreviousCharacter | Motion::PreviousWord if from.column == 0 => {
                let (id, line) = self.lines().take_while(|(id, _)| *id < from.line).last()?;
                return Some(Position {
                    line: id,
                    column: line.char_count(),
                });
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
        let is_input =
            start.line == LineId::Command && start.column >= self.command_line.prompt_char_count();
        let begin = self.char_index_in_input(start.column);
        let end = self.char_index_in_input(end.column);
        is_input.then_some(begin..end)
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
