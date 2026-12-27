//! The menus of `docs/design/components/menu.md`: the context menu
//! of an element and the menu below a control.
//!
//! A [`Command`] is the smallest part of the model. An item of a [`Menu`] is a
//! command, or it opens a [`Submenu`]. Each item of a submenu is a command. Each
//! function that shows a menu gives the [`CommandId`] of the command that the
//! user starts.
//!
//! # The keyboard
//!
//! In an open menu, `Up` and `Down` move the current item and stop at the two
//! ends. `Right` goes into the submenu of the current item, and `Left` goes back.
//! `Enter` and `Space` start the current command when the key goes up. A move of
//! the current item while the key is down cancels the command.

mod context;
pub mod list;
mod open_menu;
#[cfg(test)]
mod tests;

use std::borrow::Cow;

pub use context::{MenuOutput, context_menu, menu_below};
use egui::{Color32, Context, Painter, Pos2, Rect, Vec2};
use list::{Item, ItemKind, Line};
use muffin_settings::Shortcut;

use crate::audit::{
    self, Availability, ControlName, ControlRecord, MenuEntry, MenuOutline, Record,
};
use crate::writing::TextKind;
use crate::{format, style};

/// Two different commands of a window have different ids. A context menu can show
/// a command of the menu row, which then has the same id in the two places. An id
/// contains no white space, because it is also the name of the item in its probe
/// line.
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

    pub(crate) fn item(&self) -> Item<'_> {
        Item {
            probe_name: Some(self.id.as_str()),
            label: &self.label,
            disabled_reason: self.disabled_reason.as_deref(),
            kind: ItemKind::Selectable {
                is_on: self.kind.is_on(),
                shortcut: self.shortcut,
            },
        }
    }

    fn outline(&self) -> MenuEntry {
        MenuEntry::Item {
            command_id: self.id.as_str().to_owned(),
            kind: self.text_kind(parent),
            label: self.label.clone(),
        }
    }

    fn record(&self, ctx: &Context) {
        audit::record(ctx, || Record::Label {
            kind: self.text_kind(),
            text: self.label.clone(),
        });
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                shortcut: self.shortcut.map(format::shortcut),
                ..labeled_control(&self.label, self.disabled_reason.as_deref())
            })
        });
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

    fn commands(&self) -> impl Iterator<Item = &Command> {
        self.entries.iter().filter_map(SubmenuEntry::command)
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

    fn line_of_hidden_title(&self) -> Line<'_> {
        Line::Item(Item {
            probe_name: None,
            label: &self.title,
            disabled_reason: self.disabled_reason.as_deref(),
            kind: ItemKind::Selectable {
                is_on: None,
                shortcut: None,
            },
        })
    }

    fn record_title(&self, ctx: &Context) {
        record_labeled_control(
            ctx,
            TextKind::MenuTitle,
            &self.title,
            self.disabled_reason.as_deref(),
            None,
        );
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
        } else {
            Availability::Enabled
        };
        Record::Control(ControlRecord {
            name: ControlName::VisibleLabel(label.to_owned()),
            availability,
            shortcut: shortcut.map(format::shortcut),
            tooltip: reason,
        })
    });
}

fn surface_origin_on_screen(ctx: &Context) -> Vec2 {
    ctx.input(|input| {
        // egui does not know this rectangle in a build for the host. All menus are
        // then in the window, so all positions start at the same corner.
        let surface_px = input.viewport().inner_rect;
        surface_px.map_or(Vec2::ZERO, |surface| {
            surface.min.to_vec2() / input.pixels_per_point()
        })
    })
}

// A menu can have its own surface, and its positions then start at a different
// corner than the positions of the window. We compare positions of two surfaces
// only on the screen.
fn position_on_screen(ctx: &Context, position: Pos2) -> Pos2 {
    position + surface_origin_on_screen(ctx)
}

fn rect_on_screen(ctx: &Context, rect: Rect) -> Rect {
    rect.translate(surface_origin_on_screen(ctx))
}

fn cursor_on_screen(ctx: &Context) -> Option<Pos2> {
    let position = ctx.input(|input| input.pointer.latest_pos())?;
    Some(position_on_screen(ctx, position))
}

fn paint_part_of_round_element(painter: &Painter, element: Rect, part: Rect, color: Color32) {
    let corner_radius = style::appearance(painter.ctx()).corner_radius();
    painter
        .with_clip_rect(part)
        .rect_filled(element, corner_radius, color);
}
