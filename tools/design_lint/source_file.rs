use std::iter;
use std::ops::Range;

use crate::file_scope::FileScope;
use crate::lexer::Token::{self, Identifier, Number, Punctuation};
use crate::lexer::{self, LocatedToken};

pub struct SourceFile<'a> {
    tokens: Vec<LocatedToken<'a>>,
    scope: FileScope<'a>,
}

impl<'a> SourceFile<'a> {
    pub fn new(source: &'a str) -> Self {
        let tokens = lexer::tokenize(source);
        let scope = FileScope::new(&tokens);
        Self { tokens, scope }
    }

    pub fn begin(&self) -> Cursor<'_, 'a> {
        Cursor {
            file: self,
            index: 0,
        }
    }

    fn cursors(&self, indices: Range<usize>) -> impl DoubleEndedIterator<Item = Cursor<'_, 'a>> {
        indices.map(move |index| Cursor { file: self, index })
    }
}

/// The place of a token in the file, or the end of the file. At the end of the
/// file, a cursor has no token and no line number.
#[derive(Clone, Copy)]
pub struct Cursor<'f, 'a> {
    file: &'f SourceFile<'a>,
    index: usize,
}

impl<'f, 'a> Cursor<'f, 'a> {
    fn located_token(self) -> Option<LocatedToken<'a>> {
        self.file.tokens.get(self.index).copied()
    }

    pub fn token(self) -> Option<Token<'a>> {
        self.located_token().map(|located| located.token)
    }

    pub fn line_number(self) -> Option<usize> {
        self.located_token().map(|located| located.line_number)
    }

    pub fn identifier(self) -> Option<&'a str> {
        match self.token()? {
            Identifier(name) => Some(name),
            _ => None,
        }
    }

    /// The result is the end of the file when fewer than `token_count` tokens
    /// follow.
    pub fn ahead(self, token_count: usize) -> Self {
        Self {
            index: self.file.tokens.len().min(self.index + token_count),
            ..self
        }
    }

    fn behind(self, token_count: usize) -> Option<Self> {
        let index = self.index.checked_sub(token_count)?;
        Some(Self { index, ..self })
    }

    fn is_followed_by(self, token: Token<'_>) -> bool {
        self.ahead(1).token() == Some(token)
    }

    fn is_preceded_by(self, token: Token<'_>) -> bool {
        self.behind(1).and_then(Cursor::token) == Some(token)
    }

    fn place_after(self, mark: &str) -> Option<Self> {
        self.is_followed_by(Punctuation(mark))
            .then(|| self.ahead(2))
    }

    fn place_before(self, mark: &str) -> Option<Self> {
        if self.is_preceded_by(Punctuation(mark)) {
            self.behind(2)
        } else {
            None
        }
    }

    pub fn is_number(self) -> bool {
        matches!(self.token(), Some(Number(_)))
    }

    pub fn end_of_use_declaration(self) -> Option<Self> {
        // The bound `use<'a>` of a type starts with the same keyword.
        let is_use_declaration =
            self.token() == Some(Identifier("use")) && !self.is_followed_by(Punctuation("<"));
        is_use_declaration.then(|| self.tokens_until(&[";"]).end())
    }

    pub fn is_function_definition(self) -> bool {
        self.is_preceded_by(Identifier("fn"))
    }

    pub fn is_field_or_method(self) -> bool {
        self.is_preceded_by(Punctuation("."))
    }

    pub fn is_method_call(self) -> bool {
        // The arguments of `parse::<T>()` come after its types.
        let has_arguments_or_types =
            self.is_followed_by(Punctuation("(")) || self.is_followed_by(Punctuation("::"));
        self.is_field_or_method() && has_arguments_or_types
    }

    pub fn receiver_name(self) -> Option<&'a str> {
        self.place_before(".")?.identifier()
    }

    pub fn is_call_through_path(self) -> bool {
        self.is_preceded_by(Punctuation("::")) && self.is_followed_by(Punctuation("("))
    }

    pub fn is_first_argument_of_function(self, function_name: &str) -> bool {
        self.place_before("(")
            .is_some_and(|name| name.token() == Some(Identifier(function_name)))
    }

    pub fn is_first_argument_of_macro(self, macro_name: &str) -> bool {
        self.opening_bracket_before()
            .and_then(|bracket| bracket.place_before("!"))
            .is_some_and(|name| name.token() == Some(Identifier(macro_name)))
    }

    fn opening_bracket_before(self) -> Option<Self> {
        self.behind(1)
            .filter(|previous| matches!(previous.token(), Some(Punctuation("(" | "[" | "{"))))
    }

    pub fn egui_name(self) -> Option<&'a str> {
        let name = self.identifier()?;
        let scope = &self.file.scope;
        match self.path_root() {
            Some(root) => scope.is_egui_path_root(root).then_some(name),
            None => scope.egui_name(name),
        }
    }

    fn path_root(self) -> Option<&'a str> {
        iter::successors(self.path_parent(), |segment| segment.path_parent())
            .last()?
            .identifier()
    }

    pub fn path_parent(self) -> Option<Self> {
        self.place_before("::")
            .filter(|parent| parent.identifier().is_some())
    }

    pub fn is_path_parent(self) -> bool {
        self.is_followed_by(Punctuation("::"))
    }

    /// For example, the item of `Color32` in `Color32::RED` is `RED`.
    pub fn associated_item(self) -> Option<&'a str> {
        self.place_after("::")?.identifier()
    }

    /// For example, the result for `Shadow` in `Shadow { blur: 8, color }` is
    /// `blur`.
    pub fn first_field_unless_shorthand(self) -> Option<Self> {
        // The pattern `Rgb { red, green, blue }` has the tokens of a struct literal
        // with shorthand fields.
        self.place_after("{")
            .filter(|field| field.is_followed_by(Punctuation(":")))
    }

    /// For example, the result for `shadow` in `frame.shadow.blur = 8` is `blur`.
    pub fn assigned_field(self) -> Option<&'a str> {
        self.place_after(".")
            .filter(|field| field.is_followed_by(Punctuation("=")))?
            .identifier()
    }

    /// The value in `name: value` or `name = value`. When a type follows the
    /// colon, as in `name: Type = value`, the result starts with the type.
    pub fn assigned_value(self) -> Option<TokenSpan<'f, 'a>> {
        self.place_after(":")
            .or_else(|| self.place_after("="))
            .map(|value| value.tokens_until(&[",", ";"]))
    }

    /// The value in the declaration `let name = value`, `const name = value`, or
    /// `static name = value` of the name at this place. A `let` counts only
    /// between this place and the nearest `fn` before it. A `const` or a `static`
    /// counts in the full file. The result is `None` without such a declaration,
    /// for example for a parameter of a function, and for a declaration without a
    /// value.
    pub fn declared_value(self) -> Option<TokenSpan<'f, 'a>> {
        let name = self.identifier()?;
        let is_declaration_of_name = |cursor: &Cursor<'f, 'a>, keywords: &[&str]| {
            cursor.identifier() == Some(name) && cursor.is_declared_with(keywords)
        };
        let declaration = self
            .file
            .cursors(0..self.index)
            .rev()
            .take_while(|cursor| cursor.token() != Some(Identifier("fn")))
            .find(|cursor| is_declaration_of_name(cursor, &["let"]))
            .or_else(|| {
                self.file
                    .cursors(0..self.file.tokens.len())
                    .find(|cursor| is_declaration_of_name(cursor, &["const", "static"]))
            })?;
        let after_name = declaration.tokens_until(&["=", ";"]).end();
        (after_name.token() == Some(Punctuation("=")))
            .then(|| after_name.ahead(1).tokens_until(&[";"]))
    }

    fn is_declared_with(self, keywords: &[&str]) -> bool {
        let after_keyword = if self.is_preceded_by(Identifier("mut")) {
            self.behind(1)
        } else {
            Some(self)
        };
        after_keyword
            .and_then(|place| place.behind(1))
            .and_then(Cursor::identifier)
            .is_some_and(|keyword| keywords.contains(&keyword))
    }

    /// The result is `None` when no `(` follows this place directly.
    pub fn call_arguments(self) -> Option<Vec<TokenSpan<'f, 'a>>> {
        let mut argument = self.place_after("(")?.tokens_until(&[","]);
        let mut arguments = Vec::new();
        loop {
            if !argument.is_empty() {
                arguments.push(argument);
            }
            if argument.end().token() != Some(Punctuation(",")) {
                return Some(arguments);
            }
            argument = argument.end().ahead(1).tokens_until(&[","]);
        }
    }

    fn tokens_until(self, end_marks: &[&str]) -> TokenSpan<'f, 'a> {
        let mut end = self;
        let mut open_bracket_count = 0;
        while let Some(token) = end.token() {
            match token {
                Punctuation("(" | "[" | "{") => open_bracket_count += 1,
                Punctuation(")" | "]" | "}") if open_bracket_count == 0 => break,
                Punctuation(")" | "]" | "}") => open_bracket_count -= 1,
                Punctuation(mark) if open_bracket_count == 0 && end_marks.contains(&mark) => break,
                _ => {}
            }
            end = end.ahead(1);
        }
        TokenSpan {
            file: self.file,
            begin_index: self.index,
            end_index: end.index,
        }
    }
}

#[derive(Clone, Copy)]
pub struct TokenSpan<'f, 'a> {
    file: &'f SourceFile<'a>,
    begin_index: usize,
    end_index: usize,
}

impl<'f, 'a> TokenSpan<'f, 'a> {
    pub fn begin(self) -> Cursor<'f, 'a> {
        Cursor {
            file: self.file,
            index: self.begin_index,
        }
    }

    fn end(self) -> Cursor<'f, 'a> {
        Cursor {
            file: self.file,
            index: self.end_index,
        }
    }

    fn is_empty(self) -> bool {
        self.begin_index == self.end_index
    }

    pub fn cursors(self) -> impl Iterator<Item = Cursor<'f, 'a>> {
        self.file.cursors(self.begin_index..self.end_index)
    }

    pub fn single_token(self) -> Option<Cursor<'f, 'a>> {
        let mut cursors = self.cursors();
        let only = cursors.next()?;
        cursors.next().is_none().then_some(only)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn egui_name_of_last_name(source: &str) -> Option<&str> {
        let file = SourceFile::new(source);
        file.begin()
            .ahead(file.tokens.len())
            .behind(1)
            .and_then(Cursor::egui_name)
    }

    #[test]
    fn given_names_of_two_crates_when_resolved_then_only_the_items_of_egui() {
        for (source, expected) in [
            ("egui::Button", Some("Button")),
            ("::egui::widgets::Button", Some("Button")),
            ("use egui::Button; Button", Some("Button")),
            (
                "use egui::{Ui, widgets::{self, Button as B}}; B",
                Some("Button"),
            ),
            (
                "use egui::{Ui, widgets::{self}}; widgets::Button",
                Some("Button"),
            ),
            ("use egui as gui; gui::Button", Some("Button")),
            ("use egui::*; Button", Some("Button")),
            ("use egui::{widgets::*, Ui}; Button", Some("Button")),
            ("use epaint::Shadow; Shadow", Some("Shadow")),
            ("Button", None),
            ("use egui::Ui; Button", None),
            ("use muffin_ui::controls::button::Button; Button", None),
            ("use egui::*; use muffin_ui::button::Button; Button", None),
            ("use egui::*; struct Button; Button", None),
            ("use egui::*; muffin_ui::Button", None),
            ("use muffin_ui::controls::button; button::Button", None),
            ("impl Iterator + use<'a>; Button", None),
        ] {
            assert_eq!(egui_name_of_last_name(source), expected, "{source}");
        }
    }

    #[test]
    fn given_uses_of_a_name_when_examined_then_only_calls_on_a_receiver_are_method_calls() {
        for (source, expected) in [
            ("ui.spinner()", true),
            ("ui.spinner::<T>()", true),
            ("ui.spinner", false),
            ("spinner()", false),
            ("Ui::spinner(ui)", false),
            ("0..spinner()", false),
            ("0..=spinner()", false),
        ] {
            let file = SourceFile::new(source);
            let name = file
                .cursors(0..file.tokens.len())
                .find(|cursor| cursor.identifier() == Some("spinner"))
                .unwrap();
            assert_eq!(name.is_method_call(), expected, "{source}");
        }
    }
}
