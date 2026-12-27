//! The commands and the menus of an application.
//!
//! A [`Command`] is the smallest part of the model. An item of a [`Menu`] is a
//! command, or it opens a [`Submenu`]. Each item of a submenu is a command.

#[cfg(test)]
mod tests;

use std::borrow::Cow;

use muffin_settings::Shortcut;

use crate::audit::{MenuEntry, MenuOutline};
use crate::writing::TextKind;

/// The id of a command. Two different commands of a window have different ids. A
/// context menu can show a command of the menu row, and the command then has the
/// same id. An id contains no white space.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct CommandId(Cow<'static, str>);

impl CommandId {
    pub fn new(id: impl Into<Cow<'static, str>>) -> Self {
        Self(id.into())
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// The writing rules for the label of a command depend on its kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommandKind {
    /// The label starts with a verb, for example `Rename`.
    Action,
    /// The command opens a view. Its label can be the name of the view, for
    /// example `Settings`.
    View,
    /// The command changes a function that is on or off, or selects one of
    /// several values. Its label is the name of the function, for example
    /// `Sidebar`.
    Switch { is_on: bool },
}

impl CommandKind {
    #[must_use]
    pub const fn is_on(self) -> Option<bool> {
        match self {
            Self::Switch { is_on } => Some(is_on),
            Self::Action | Self::View => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Command {
    pub id: CommandId,
    pub label: String,
    pub kind: CommandKind,
    pub shortcut: Option<Shortcut>,
    pub disabled_reason: Option<String>,
    /// The command search also finds the command by these names, for example
    /// `Settings` by `preferences`.
    pub other_names: Vec<String>,
}

impl Command {
    /// The command is a [`CommandKind::Action`], unless [`Self::view`] or
    /// [`Self::switch`] changes its kind.
    pub fn new(id: impl Into<Cow<'static, str>>, label: impl Into<String>) -> Self {
        Self {
            id: CommandId::new(id),
            label: label.into(),
            kind: CommandKind::Action,
            shortcut: None,
            disabled_reason: None,
            other_names: Vec::new(),
        }
    }

    #[must_use]
    pub fn view(mut self) -> Self {
        self.kind = CommandKind::View;
        self
    }

    #[must_use]
    pub fn switch(mut self, is_on: bool) -> Self {
        self.kind = CommandKind::Switch { is_on };
        self
    }

    #[must_use]
    pub fn shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }

    #[must_use]
    pub fn disabled(mut self, reason_sentence: impl Into<String>) -> Self {
        self.disabled_reason = Some(reason_sentence.into());
        self
    }

    #[must_use]
    pub fn other_names(mut self, names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        self.other_names = names.into_iter().map(Into::into).collect();
        self
    }

    const fn text_kind(&self) -> TextKind {
        match self.kind {
            CommandKind::Action => TextKind::MenuCommand,
            CommandKind::View => TextKind::MenuView,
            CommandKind::Switch { .. } => TextKind::MenuSwitch,
        }
    }

    fn outline(&self) -> MenuEntry {
        MenuEntry::Item {
            command_id: self.id.as_str().to_owned(),
            kind: self.text_kind(parent),
            label: self.label.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Command(Command),
    Submenu(Submenu),
    Separator,
}

impl From<Command> for Entry {
    fn from(command: Command) -> Self {
        Self::Command(command)
    }
}

impl From<Submenu> for Entry {
    fn from(submenu: Submenu) -> Self {
        Self::Submenu(submenu)
    }
}

impl Entry {
    fn line(&self) -> Line<'_> {
        match self {
            Self::Command(command) => Line::Item(command.item()),
            Self::Submenu(submenu) => Line::Item(Item {
                probe_name: None,
                label: &submenu.label,
                disabled_reason: submenu.disabled_reason.as_deref(),
                kind: ItemKind::Submenu(&submenu.entries),
            }),
            Self::Separator => Line::Separator,
        }
    }

    fn outline(&self) -> Option<MenuEntry> {
        match self {
            Self::Command(command) => Some(command.outline(Parent::Menu)),
            Self::Submenu(submenu) => Some(MenuEntry::Submenu(submenu.outline())),
            Self::Separator => None,
        }
    }

    fn record(&self, ctx: &Context) {
        match self {
            Self::Command(command) => command.record(ctx, Parent::Menu),
            Self::Submenu(submenu) => submenu.record(ctx),
            Self::Separator => {}
        }
    }
}

fn lines(entries: &[Entry]) -> Vec<Line<'_>> {
    entries.iter().map(Entry::line).collect()
}

/// A submenu contains no submenu, because the design permits only one level of
/// submenus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submenu {
    pub label: String,
    pub disabled_reason: Option<String>,
    pub entries: Vec<SubmenuEntry>,
}

impl Submenu {
    pub fn new(label: impl Into<String>, entries: impl IntoIterator<Item = SubmenuEntry>) -> Self {
        Self {
            label: label.into(),
            disabled_reason: None,
            entries: entries.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn disabled(mut self, reason_sentence: impl Into<String>) -> Self {
        self.disabled_reason = Some(reason_sentence.into());
        self
    }

    fn outline(&self) -> MenuOutline {
        MenuOutline {
            title: self.label.clone(),
            entries: self
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    SubmenuEntry::Command(command) => Some(command.outline()),
                    SubmenuEntry::Separator => None,
                })
                .collect(),
        }
    }

    fn record(&self, ctx: &Context) {
        record_labeled_control(
            ctx,
            TextKind::MenuCommand,
            &self.label,
            self.disabled_reason.as_deref(),
            None,
        );
        for command in self.commands() {
            command.record(ctx, Parent::Submenu);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmenuEntry {
    Command(Command),
    Separator,
}

impl From<Command> for SubmenuEntry {
    fn from(command: Command) -> Self {
        Self::Command(command)
    }
}

impl SubmenuEntry {
    const fn command(&self) -> Option<&Command> {
        match self {
            Self::Command(command) => Some(command),
            Self::Separator => None,
        }
    }

    fn line(&self) -> Line<'_> {
        self.command()
            .map_or(Line::Separator, |command| Line::Item(command.item()))
    }
}

fn submenu_lines(entries: &[SubmenuEntry]) -> Vec<Line<'_>> {
    entries.iter().map(SubmenuEntry::line).collect()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Menu {
    pub title: String,
    pub disabled_reason: Option<String>,
    pub entries: Vec<Entry>,
}

impl Menu {
    pub fn new(title: impl Into<String>, entries: impl IntoIterator<Item = Entry>) -> Self {
        Self {
            title: title.into(),
            disabled_reason: None,
            entries: entries.into_iter().collect(),
        }
    }

    #[must_use]
    pub fn disabled(mut self, reason_sentence: impl Into<String>) -> Self {
        self.disabled_reason = Some(reason_sentence.into());
        self
    }

    const fn is_enabled(&self) -> bool {
        self.disabled_reason.is_none()
    }

    #[must_use]
    pub fn outline(&self) -> MenuOutline {
        MenuOutline {
            title: self.title.clone(),
            entries: self
                .entries
                .iter()
                .filter_map(|entry| match entry {
                    Entry::Command(command) => Some(command.outline()),
                    Entry::Submenu(submenu) => Some(MenuEntry::Submenu(submenu.outline())),
                    Entry::Separator => None,
                })
                .collect(),
        }
    }

fn lines(entries: &[Entry]) -> Vec<Line<'_>> {
    entries
        .iter()
        .map(|entry| match entry {
            Entry::Command(command) => Line::Item(command.item()),
            Entry::Submenu(submenu) => Line::Item(Item {
                name: None,
                label: &submenu.label,
                is_on: None,
                disabled_reason: submenu.disabled_reason.as_deref(),
                end: ItemEnd::Submenu,
            }),
            Entry::Separator => Line::Separator,
        })
        .collect()
}

/// The lines of the submenu that opens from the entry with this index. There are
/// none if that entry is not a submenu.
fn submenu_lines(entries: &[Entry], index: usize) -> Vec<Line<'_>> {
    match entries.get(index) {
        Some(Entry::Submenu(submenu)) => submenu.lines(),
        _ => Vec::new(),
    }
}

/// The command that the user selected in a menu with these entries.
fn command_at(entries: &[Entry], choice: open_menu::Choice) -> Option<&Command> {
    match (entries.get(choice.item)?, choice.submenu_item) {
        (Entry::Command(command), None) => Some(command),
        (Entry::Submenu(submenu), Some(index)) => match submenu.entries.get(index)? {
            SubmenuEntry::Command(command) => Some(command),
            SubmenuEntry::Separator => None,
        },
        _ => None,
    }
}

/// Gives the items of an open menu to the audit. The items of a submenu are a
/// part of it, also while the submenu is not open.
fn record_entries(ctx: &Context, entries: &[Entry]) {
    for entry in entries {
        match entry {
            Entry::Command(command) => command.record(ctx, Parent::Menu),
            Entry::Submenu(submenu) => {
                audit::record(ctx, || Record::Label {
                    kind: TextKind::MenuCommand,
                    text: submenu.label.clone(),
                });
                audit::record(ctx, || {
                    Record::Control(labeled_control(
                        &submenu.label,
                        submenu.disabled_reason.as_deref(),
                    ))
                });
                for entry in &submenu.entries {
                    if let SubmenuEntry::Command(command) = entry {
                        command.record(ctx, Parent::Submenu);
                    }
                }
            }
            Entry::Separator => {}
        }
    }
}

/// The distance from the corner of the screen to the corner of the surface that
/// `ctx` draws. A menu can have its own surface, and its positions then start at
/// a different corner than the positions of the window. The distance is zero if
/// egui does not know the place of the surface.
fn surface_origin(ctx: &Context) -> Vec2 {
    ctx.input(|input| {
        let place_px = input.viewport().inner_rect;
        place_px.map_or(Vec2::ZERO, |place| {
            place.min.to_vec2() / input.pixels_per_point()
        })
    })
}

/// The place of the cursor on the screen. This is `None` while the cursor is not
/// on the surface that `ctx` draws, and no mouse button went down on that surface.
fn cursor_on_screen(ctx: &Context) -> Option<Pos2> {
    let position = ctx.input(|input| input.pointer.latest_pos());
    position.map(|position| position + surface_origin(ctx))
}

/// Paints the part `edge` of an element, for example the bar at the left of the
/// current item. The part has the round corners of the element.
fn paint_edge(painter: &Painter, element: Rect, edge: Rect, color: Color32) {
    let corner_radius = style::appearance(painter.ctx()).corner_radius();
    painter
        .with_clip_rect(edge)
        .rect_filled(element, corner_radius, color);
}

/// The record of a title or an item without a shortcut. The tooltip of a
/// disabled one shows the reason.
fn labeled_control(label: &str, disabled_reason: Option<&str>) -> ControlRecord {
    let reason = disabled_reason.map(ToOwned::to_owned);
    ControlRecord {
        name: ControlName::VisibleLabel(label.to_owned()),
        availability: match &reason {
            Some(_) => Availability::Disabled {
                reason: reason.clone(),
            },
            None => Availability::Enabled,
        },
        shortcut: None,
        tooltip: reason,
    }
}
