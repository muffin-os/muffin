use std::mem;

use egui::{Event, Id, LayerId, PointerButton, Pos2, Rect, Response, Ui, Vec2, ViewportId};
use muffin_theme::Length;

use super::open_menu::{Exit, OpenMenu, Outcome, Placement};
use super::{CommandId, Entry, lines};
use crate::controls::pass_state;
use crate::overlay::{OverlayHost, OverlayPlace};
use crate::states::{Interaction, State};
use crate::style;

/// Call the function in each frame that has `element`. It returns the command that
/// the user starts in this frame.
///
/// `entries` runs only while the menu is open. It gives only commands for this
/// element. If elements with a context menu overlap, for example a list and its
/// rows, a press opens the menu of the one with the last call.
pub fn context_menu(
    ui: &Ui,
    element: &Response,
    entries: impl FnOnce() -> Vec<Entry>,
) -> Option<CommandId> {
    let ctx = ui.ctx();
    let press = secondary_press(ui);
    let menus = ctx.plugin_or_default::<ContextMenus>();
    let mut open = {
        let mut menus = menus.lock();
        menus.this_pass.elements.push(Element::new(element));
        let opening = press.filter(|&position| {
            ctx.layer_id_at(position) == Some(element.layer_id)
                && menus.last_pass.top_element_at(position, element.layer_id) == Some(element.id)
        });
        match opening {
            Some(position) => OpenContextMenu::new(ui, element.id, position),
            None => menus
                .last_pass
                .open
                .take_if(|open| open.element == element.id)?,
        }
    };
    let placement = Placement {
        id: element.id.with("context menu"),
        probe_name: "context-menu",
        place: OverlayPlace::TopLeftAt(open.position),
    };
    match show_entries(ui, &mut open.menu, placement, &entries()) {
        MenuOutput::Closed => None,
        MenuOutput::Open => {
            menus.lock().this_pass.open = Some(open);
            None
        }
        MenuOutput::Selected(command) => Some(command),
    }
}

fn secondary_press(ui: &Ui) -> Option<Pos2> {
    ui.input(|input| {
        input.events.iter().find_map(|event| match *event {
            Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed: true,
                ..
            } => Some(pos),
            _ => None,
        })
    })
}

#[derive(Default)]
struct ContextMenus {
    // The user presses the button on an element that the last pass showed.
    last_pass: PassRecord,
    this_pass: PassRecord,
}

#[derive(Default)]
struct PassRecord {
    elements: Vec<Element>,
    open: Option<OpenContextMenu>,
}

// A `Response` contains the `Context`, which contains this plugin. We keep only the
// parts of the response that we need, because the full one makes a reference cycle.
struct Element {
    id: Id,
    layer: LayerId,
    rect: Rect,
}

struct OpenContextMenu {
    element: Id,
    position: Pos2,
    menu: OpenMenu,
}

impl egui::Plugin for ContextMenus {
    fn debug_name(&self) -> &'static str {
        "muffin_ui context menus"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        // A popup runs its pass inside the pass of the window.
        if ui.ctx().viewport_id() == ViewportId::ROOT {
            self.last_pass = mem::take(&mut self.this_pass);
        }
    }
}

impl PassRecord {
    fn top_element_at(&self, position: Pos2, layer: LayerId) -> Option<Id> {
        self.elements
            .iter()
            .rfind(|element| element.layer == layer && element.rect.contains(position))
            .map(|element| element.id)
    }
}

impl Element {
    fn new(response: &Response) -> Self {
        Self {
            id: response.id,
            layer: response.layer_id,
            rect: response.interact_rect,
        }
    }
}

impl OpenContextMenu {
    fn new(ui: &Ui, element: Id, position: Pos2) -> Self {
        // The mouse can move a little during a click, and the menu can cover the
        // cursor at the edge of the window or of the screen.
        let side = 2.0 * style::appearance(ui.ctx()).length(Length::Space8);
        let opener = Rect::from_center_size(position, Vec2::splat(side));
        Self {
            element,
            position,
            menu: OpenMenu::opened_by_button(ui, PointerButton::Secondary, opener),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuOutput {
    Closed,
    Open,
    /// The user starts this command in this frame, and the menu closes.
    Selected(CommandId),
}

impl MenuOutput {
    #[must_use]
    pub const fn is_open(&self) -> bool {
        matches!(self, Self::Open)
    }

    #[must_use]
    pub const fn selected_command(&self) -> Option<&CommandId> {
        match self {
            Self::Selected(command) => Some(command),
            Self::Closed | Self::Open => None,
        }
    }
}

/// Opens a menu directly below `control` when the control does its action. Call
/// the function in each frame that has the control. `entries` runs only while the
/// menu is open.
pub fn menu_below(
    ui: &Ui,
    control: &Interaction,
    probe_name: &'static str,
    entries: impl FnOnce() -> Vec<Entry>,
) -> MenuOutput {
    let ctx = ui.ctx();
    let id = control.response.id.with("menu");
    let open = pass_state::take_from_last_pass::<OpenMenu>(ctx, id)
        .filter(|_| control.state != State::Disabled);
    if open.is_none() && !control.is_activated {
        return MenuOutput::Closed;
    }
    let entries = entries();
    let mut menu =
        open.unwrap_or_else(|| OpenMenu::opened_by_control(ui, control, &lines(&entries)));
    let placement = Placement {
        id,
        probe_name,
        place: OverlayPlace::Below {
            control: control.response.rect,
            gap: 0.0,
        },
    };
    let output = show_entries(ui, &mut menu, placement, &entries);
    if output.is_open() {
        pass_state::keep(ctx, id, menu);
    }
    output
}

fn show_entries(
    ui: &Ui,
    menu: &mut OpenMenu,
    placement: Placement,
    entries: &[Entry],
) -> MenuOutput {
    match menu.show(ui, placement, &lines(entries)) {
        Outcome::Closed => MenuOutput::Closed,
        Outcome::Leaves(Exit::Selected(choice)) => {
            OverlayHost::close(ui.ctx(), placement.id);
            choice
                .command_in(entries)
                .map_or(MenuOutput::Closed, |command| {
                    MenuOutput::Selected(command.id.clone())
                })
        }
        // This menu has no neighbor.
        Outcome::StaysOpen | Outcome::Leaves(Exit::MovesTo(_)) => {
            for entry in entries {
                entry.record(ui.ctx());
            }
            MenuOutput::Open
        }
    }
}
