use std::collections::{HashMap, HashSet};

use crate::lexer::LocatedToken;
use crate::lexer::Token::{self, Identifier, Punctuation};

// egui exports the items of the other three crates again, so a program can get
// one item from two crates.
const EGUI_CRATES: &[&str] = &["egui", "epaint", "ecolor", "emath"];

// The toolkit has controls with the names of egui widgets, for example `Button`.
// Thus the name alone does not show which one a program uses.
#[derive(Default)]
pub struct FileScope<'a> {
    imported_paths: HashMap<&'a str, Vec<&'a str>>,
    has_egui_glob_import: bool,
    defined_names: HashSet<&'a str>,
}

impl<'a> FileScope<'a> {
    pub fn new(tokens: &[LocatedToken<'a>]) -> Self {
        let mut scope = Self::default();
        for (index, located) in tokens.iter().enumerate() {
            let rest = &tokens[index + 1..];
            match located.token {
                Identifier("use") => UseTreeParser { rest }.parse_tree(&[], &mut scope),
                Identifier("struct" | "enum" | "union" | "type" | "trait" | "mod") => {
                    if let Some(Identifier(name)) = rest.first().map(|located| located.token) {
                        scope.defined_names.insert(name);
                    }
                }
                _ => {}
            }
        }
        scope
    }

    pub fn egui_name(&self, local_name: &'a str) -> Option<&'a str> {
        match self.imported_paths.get(local_name) {
            Some(path) if is_egui_path(path) => path.last().copied(),
            Some(_) => None,
            None => (self.has_egui_glob_import && !self.defined_names.contains(local_name))
                .then_some(local_name),
        }
    }

    pub fn is_egui_path_root(&self, name: &str) -> bool {
        self.imported_paths
            .get(name)
            .map_or_else(|| EGUI_CRATES.contains(&name), |path| is_egui_path(path))
    }
}

fn is_egui_path(path: &[&str]) -> bool {
    path.first().is_some_and(|root| EGUI_CRATES.contains(root))
}

struct UseTreeParser<'t, 'a> {
    rest: &'t [LocatedToken<'a>],
}

impl<'a> UseTreeParser<'_, 'a> {
    fn peek(&self) -> Option<Token<'a>> {
        self.rest.first().map(|located| located.token)
    }

    fn take(&mut self) -> Option<Token<'a>> {
        let (first, rest) = self.rest.split_first()?;
        self.rest = rest;
        Some(first.token)
    }

    fn take_if_next(&mut self, expected: Token<'_>) -> bool {
        let is_next = self.peek() == Some(expected);
        if is_next {
            self.take();
        }
        is_next
    }

    fn parse_tree(&mut self, parent: &[&'a str], scope: &mut FileScope<'a>) {
        let mut path = parent.to_vec();
        self.take_if_next(Punctuation("::"));
        loop {
            if self.take_if_next(Punctuation("{")) {
                self.parse_list(&path, scope);
                return;
            }
            if self.take_if_next(Punctuation("*")) {
                scope.has_egui_glob_import |= is_egui_path(&path);
                return;
            }
            let Some(Identifier(segment)) = self.take() else {
                return;
            };
            let is_parent_itself = segment == "self" && !path.is_empty();
            if !is_parent_itself {
                path.push(segment);
            }
            if !self.take_if_next(Punctuation("::")) {
                break;
            }
        }
        let name = if self.take_if_next(Identifier("as")) {
            self.take()
        } else {
            path.last().copied().map(Identifier)
        };
        if let Some(Identifier(name)) = name {
            scope.imported_paths.insert(name, path);
        }
    }

    fn parse_list(&mut self, parent: &[&'a str], scope: &mut FileScope<'a>) {
        while !self.take_if_next(Punctuation("}")) {
            self.parse_tree(parent, scope);
            let has_comma = self.take_if_next(Punctuation(","));
            if !has_comma && self.peek() != Some(Punctuation("}")) {
                return;
            }
        }
    }
}
