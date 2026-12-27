use std::mem;
use std::time::SystemTime;

use egui::{
    Context, Event, Frame, Id, Key, Modifiers, Rangef, RawInput, Rect, Response, Ui, UiBuilder,
    ViewportId,
};
use egui_muffin::{LayerRole, NOTIFICATION_LIST_ACTION, ShellState};
use muffin_settings::{Action, KeyboardLayout, MenuBarItem, MenuBarItems, WorkspaceNumber};
use muffin_theme::{Length, Role};
use muffin_ui::audit::{self, Availability, ControlName, ControlRecord, Record};
use muffin_ui::icons::{self, Icon};
use muffin_ui::states::{Control, Element, Interaction};
use muffin_ui::style::Appearance;
use muffin_ui::tooltip::{self, Tooltip};
use muffin_ui::{focus_ring, probe, style};

use crate::status_item::{
    Clock, KeyboardLayoutMenu, SoundMenu, StatusItem, StatusKind, UnsupportedDevice,
    time_to_next_minute,
};
use crate::window_title::WindowTitle;
use crate::workspace_cell::{MAX_ICONS_PER_CELL, WorkspaceCell};
use crate::zones::{Zone, Zones};
use crate::{ApplicationNames, paint, shortcut_text};

#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    ActivateRole {
        role: LayerRole,
        action: Option<&'static str>,
        /// In egui points from the top left corner of the bar.
        pressed_item: Rect,
    },
    SetKeyboardLayout(KeyboardLayout),
    ReleaseKeyboard,
}

pub struct Bar {
    application_names: ApplicationNames,
    keyboard: Keyboard,
    should_focus_first_cell: bool,
    last_focused_cell_index: usize,
    cell_with_open_menu: Option<Id>,
    cell_with_hidden_tooltip: Option<Id>,
    requests: Vec<Request>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Keyboard {
    Absent,
    JustArrived,
    Held,
    JustLost,
}

impl Keyboard {
    const fn after_frame(self, has_keyboard: bool) -> Self {
        let had_keyboard = matches!(self, Self::JustArrived | Self::Held);
        match (had_keyboard, has_keyboard) {
            (false, false) => Self::Absent,
            (false, true) => Self::JustArrived,
            (true, true) => Self::Held,
            (true, false) => Self::JustLost,
        }
    }
}

enum Part {
    Launcher,
    Workspace(WorkspaceCell),
    Title(WindowTitle),
    Status(StatusItem),
    Clock(Clock),
}

struct Contents {
    parts: Zones<Vec<Part>>,
    max_title_width: f32,
}

impl Bar {
    /// Adds a plugin to `ctx`, so one context can have only one bar.
    #[must_use]
    pub fn new(ctx: &Context, application_names: ApplicationNames) -> Self {
        ctx.add_plugin(FirstCellFocus::default());
        Self {
            application_names,
            keyboard: Keyboard::Absent,
            should_focus_first_cell: false,
            last_focused_cell_index: 0,
            cell_with_open_menu: None,
            cell_with_hidden_tooltip: None,
            requests: Vec::new(),
        }
    }

    #[must_use]
    pub fn height(appearance: &Appearance) -> f32 {
        appearance.length(Length::SizeRow)
    }

    /// Calls `go_to_workspace` before the frame ends, so the workspace does not wait until the
    /// frame is on the screen. [`Self::finish_frame`] returns all other requests of the user.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        state: &ShellState,
        now: SystemTime,
        go_to_workspace: &mut dyn FnMut(WorkspaceNumber),
    ) {
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        self.keyboard = self.keyboard.after_frame(ui.input(|input| input.focused));
        if self.keyboard == Keyboard::JustArrived {
            // The focus ring waits for the next frame. We do not know yet if the user called the
            // bar. If they did, the focus still moves to the first cell.
            ctx.request_repaint();
        }
        if self.cell_with_open_menu.is_none() && is_escape_newly_pressed(ui) {
            self.requests.push(Request::ReleaseKeyboard);
        }

        let height = Self::height(&appearance);
        let bar = ui.max_rect().with_max_y(ui.max_rect().top() + height);
        let surface = Frame::NONE.fill(paint::color(&ctx, Role::SurfaceRaised));
        ui.painter().add(surface.paint(bar));
        paint::line_inside_bottom_edge(ui.painter(), bar, Length::LineWidth, Role::Border);
        probe::widget(&ctx, "bar", bar);

        let contents = self.contents(&ctx, state, now, bar.width());
        let widths = contents.widths(&ctx);
        let places = widths.places(bar.width(), appearance.scale());
        let Contents {
            parts,
            max_title_width,
        } = contents;
        let mut pass = Pass {
            bar: self,
            go_to_workspace,
            cells: Vec::new(),
        };
        for (zone, (parts, place)) in parts.zip(places).into_entries() {
            let columns = Rangef::new(bar.left() + place.min, bar.left() + place.max);
            let place = Rect::from_x_y_ranges(columns, bar.y_range());
            pass.show_zone(ui, zone, parts, max_title_width, place);
        }
        let cells = pass.cells;
        self.cell_with_open_menu
            .take_if(|cell| !cells.contains(cell));
        self.cell_with_hidden_tooltip
            .take_if(|cell| !cells.contains(cell));
        self.keep_focus(&ctx, &cells);
        if self.should_focus_first_cell && self.cell_with_open_menu.is_none() {
            // The menu closed in this frame, and only the next frame can move the focus.
            ctx.request_repaint();
        }
        ctx.request_repaint_after(time_to_next_minute(now));
    }

    fn contents(
        &self,
        ctx: &Context,
        state: &ShellState,
        now: SystemTime,
        bar_width: f32,
    ) -> Contents {
        let appearance = style::appearance(ctx);
        let settings = &appearance.settings;
        let mut max_icons = MAX_ICONS_PER_CELL;
        let (without_titles, width_without_titles) = loop {
            let parts_of_zone = |items: &MenuBarItems| {
                let items = items.as_slice().iter();
                items
                    .flat_map(|item| self.parts_of_item(ctx, *item, state, now, max_icons))
                    .collect()
            };
            let contents = Contents {
                parts: Zones {
                    start: parts_of_zone(&settings.menu_bar_start),
                    center: parts_of_zone(&settings.menu_bar_center),
                    end: parts_of_zone(&settings.menu_bar_end),
                },
                max_title_width: 0.0,
            };
            let total_width = contents.widths(ctx).total_width();
            if max_icons == 0 || total_width <= bar_width {
                break (contents, total_width);
            }
            max_icons -= 1;
        };

        let free_width = (bar_width - width_without_titles).max(0.0);
        let width_per_title = free_width / without_titles.title_count().max(1) as f32;
        Contents {
            // The part after a title then also starts at a full display pixel.
            max_title_width: paint::round_down_to_pixel(appearance.scale(), width_per_title),
            ..without_titles
        }
    }

    fn parts_of_item(
        &self,
        ctx: &Context,
        item: MenuBarItem,
        state: &ShellState,
        now: SystemTime,
        max_icons: usize,
    ) -> Vec<Part> {
        let snapshot = &state.snapshot;
        let names = &self.application_names;
        let unsupported = |device| vec![Part::Status(StatusItem::unsupported_device(ctx, device))];
        match item {
            MenuBarItem::Launcher => vec![Part::Launcher],
            MenuBarItem::Workspaces => {
                let cells = snapshot.workspaces.iter().map(|workspace| {
                    let is_active = workspace.number == snapshot.active_workspace;
                    WorkspaceCell::new(ctx, workspace, is_active, names, max_icons)
                });
                cells.map(Part::Workspace).collect()
            }
            MenuBarItem::WindowTitle => WindowTitle::of_focused_window(ctx, snapshot, names)
                .map(Part::Title)
                .into_iter()
                .collect(),
            MenuBarItem::KeyboardLayout => vec![Part::Status(StatusItem::keyboard_layout(ctx))],
            MenuBarItem::Network => unsupported(UnsupportedDevice::Network),
            MenuBarItem::Sound => unsupported(UnsupportedDevice::Sound),
            MenuBarItem::Battery => unsupported(UnsupportedDevice::Battery),
            MenuBarItem::Notifications => vec![Part::Status(StatusItem::notifications(ctx, state))],
            MenuBarItem::Clock => vec![Part::Clock(Clock::new(ctx, now))],
        }
    }

    fn keep_focus(&mut self, ctx: &Context, cells: &[Id]) {
        let focus = ctx.memory(|memory| memory.focused());
        if let Some(index) = cells.iter().position(|cell| Some(*cell) == focus) {
            self.last_focused_cell_index = index;
            return;
        }
        if self.keyboard != Keyboard::Held
            || self.cell_with_open_menu.is_some()
            || self.should_focus_first_cell
        {
            return;
        }
        let nearest_cell = cells.get(self.last_focused_cell_index).or(cells.last());
        let Some(cell) = nearest_cell else {
            self.requests.push(Request::ReleaseKeyboard);
            return;
        };
        ctx.memory_mut(|memory| memory.request_focus(*cell));
        ctx.request_repaint();
    }

    /// Call this function after each frame, and do the requests that it returns. When the user
    /// called the bar, for example with its shortcut, the first cell gets the focus. If the bar
    /// had the keyboard before the call, the focus stays.
    pub fn finish_frame(
        &mut self,
        ctx: &Context,
        was_called_since_last_frame: bool,
    ) -> Vec<Request> {
        if was_called_since_last_frame {
            self.should_focus_first_cell =
                matches!(self.keyboard, Keyboard::Absent | Keyboard::JustArrived);
        }
        // An open menu takes the keys. The compositor closes it when the user calls the bar, and
        // the bar then draws a frame without the menu.
        if self.cell_with_open_menu.is_none() && mem::take(&mut self.should_focus_first_cell) {
            FirstCellFocus::request(ctx);
        }
        mem::take(&mut self.requests)
    }
}

impl Contents {
    fn widths(&self, ctx: &Context) -> Zones<f32> {
        self.parts.as_ref().map(|parts| {
            let widths = parts
                .iter()
                .map(|part| part.width(ctx, self.max_title_width));
            widths.sum::<f32>()
        })
    }

    fn title_count(&self) -> usize {
        self.parts
            .as_ref()
            .into_entries()
            .into_iter()
            .flat_map(|(_, parts)| parts)
            .filter(|part| matches!(part, Part::Title(_)))
            .count()
    }
}

impl Part {
    fn width(&self, ctx: &Context, max_title_width: f32) -> f32 {
        match self {
            Self::Launcher => Bar::height(&style::appearance(ctx)),
            Self::Workspace(cell) => cell.width(),
            Self::Title(title) => title.full_width(ctx).min(max_title_width),
            Self::Status(item) => item.width(),
            Self::Clock(clock) => clock.width(),
        }
    }
}

// The user can put one item into two zones, so the id of a cell contains its zone.
pub(crate) fn item_id(zone: Zone, item: MenuBarItem) -> Id {
    Id::unique((zone, item))
}

pub(crate) fn workspace_id(zone: Zone, number: WorkspaceNumber) -> Id {
    Id::unique((zone, "workspace", number))
}

struct Pass<'a> {
    bar: &'a mut Bar,
    go_to_workspace: &'a mut dyn FnMut(WorkspaceNumber),
    cells: Vec<Id>,
}

impl Pass<'_> {
    fn show_zone(
        &mut self,
        ui: &mut Ui,
        zone: Zone,
        parts: Vec<Part>,
        max_title_width: f32,
        place: Rect,
    ) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(place));
        ui.shrink_clip_rect(place);
        let mut left = place.left();
        for part in parts {
            let right = left + part.width(ui.ctx(), max_title_width);
            let rect = place.with_min_x(left).with_max_x(right);
            left = right;
            match part {
                Part::Launcher => {
                    self.show_launcher(&ui, item_id(zone, MenuBarItem::Launcher), rect);
                }
                Part::Workspace(cell) => {
                    self.show_workspace(&ui, workspace_id(zone, cell.number), rect, &cell);
                }
                Part::Status(item) => {
                    self.show_status(&ui, item_id(zone, item.menu_bar_item()), rect, &item);
                }
                Part::Title(title) => title.paint(ui.painter(), rect),
                Part::Clock(clock) => clock.paint(ui.painter(), rect),
            }
        }
    }

    fn add_cell(&mut self, ui: &Ui, id: Id, rect: Rect) -> Interaction {
        // `FirstCellFocus` presses `Tab`, which moves the focus to the current member of a group.
        let is_first = self.cells.is_empty();
        self.cells.push(id);
        Control::new(id, rect)
            .in_group(Id::unique("cells of the menu bar"), is_first)
            .act_on_press(ui)
    }

    fn paint_focus(&self, ui: &Ui, cell: &Interaction, element: Element) {
        if cell.has_focus && self.bar.keyboard == Keyboard::Held {
            focus_ring::inside(ui.painter(), cell.response.rect, element);
        }
    }

    fn call_role(&mut self, cell: &Response, role: LayerRole, action: Option<&'static str>) {
        self.bar.cell_with_hidden_tooltip = Some(cell.id);
        self.bar.requests.push(Request::ActivateRole {
            role,
            action,
            pressed_item: cell.rect,
        });
    }

    fn show_tooltip(&mut self, ui: &Ui, cell: &Interaction, tooltip: &str) {
        // A tooltip is above each layer surface. After a press on the bell, the cursor usually
        // stays there, and the tooltip would cover the header of the notification list. Thus the
        // tooltip comes back only after the cursor leaves the cell, or when a key moves the focus
        // to the cell.
        let Response { id, rect, .. } = cell.response;
        let cursor = ui.input(|input| input.pointer.hover_pos());
        let has_cursor = cursor.is_some_and(|cursor| rect.contains(cursor));
        self.bar
            .cell_with_hidden_tooltip
            .take_if(|cell_id| *cell_id == id && (cell.arrival.is_some() || !has_cursor));
        if self.bar.cell_with_hidden_tooltip != Some(id) {
            Tooltip::new(tooltip).show(ui, &cell.response);
        }
    }

    fn show_launcher(&mut self, ui: &Ui, id: Id, rect: Rect) {
        let ctx = ui.ctx();
        let button = self.add_cell(ui, id, rect);
        if button.is_activated {
            self.call_role(&button.response, LayerRole::Launcher, None);
        }

        let appearance = style::appearance(ctx);
        let element = Element::NoFill;
        paint::fill(ui.painter(), rect, element, button.state);
        let icon_width = appearance.length(Length::SizeIcon);
        let icon_left = rect.left() + appearance.scale().round((rect.width() - icon_width) / 2.0);
        let square = paint::icon_square(&appearance, rect, icon_left);
        let color = paint::color(ctx, element.text_role(button.state));
        icons::paint(ui.painter(), square, Icon::Search, color);
        self.paint_focus(ui, &button, element);
        probe::widget(ctx, "launcher", rect);

        let shortcut = shortcut_text(ctx, Action::OpenLauncher);
        let tooltip = tooltip::join_parts(&["Launcher", &shortcut]);
        self.show_tooltip(ui, &button, &tooltip);
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::ActionIcon(Icon::Search),
                availability: Availability::Enabled,
                shortcut: Some(shortcut),
                tooltip: Some(tooltip),
            })
        });
    }

    fn show_workspace(&mut self, ui: &Ui, id: Id, rect: Rect, cell: &WorkspaceCell) {
        let ctx = ui.ctx();
        let control = self.add_cell(ui, id, rect);
        if control.is_activated {
            (self.go_to_workspace)(cell.number);
        }
        cell.paint(ui.painter(), rect, control.state);
        self.paint_focus(ui, &control, cell.element());
        let cursor = ui.input(|input| input.pointer.hover_pos());
        let tooltip = cell.tooltip(ctx, rect, cursor);
        self.show_tooltip(ui, &control, &tooltip);
        cell.record_for_audit(ctx);
    }

    fn show_status(&mut self, ui: &Ui, id: Id, rect: Rect, item: &StatusItem) {
        let ctx = ui.ctx();
        let control = self.add_cell(ui, id, rect);
        let is_menu_open = match &item.kind {
            StatusKind::KeyboardLayout { .. } => match KeyboardLayoutMenu::show(ui, &control) {
                KeyboardLayoutMenu::Closed => false,
                KeyboardLayoutMenu::Open => true,
                KeyboardLayoutMenu::Selected(layout) => {
                    self.bar.requests.push(Request::SetKeyboardLayout(layout));
                    false
                }
            },
            StatusKind::UnsupportedDevice {
                device: UnsupportedDevice::Sound,
                ..
            } => {
                let was_open = self.bar.cell_with_open_menu == Some(id);
                (was_open || control.is_activated) && SoundMenu::show(ui, &control.response).is_open
            }
            StatusKind::UnsupportedDevice {
                device: UnsupportedDevice::Network | UnsupportedDevice::Battery,
                ..
            } => false,
            StatusKind::Notifications { .. } => {
                if control.is_activated {
                    let action = Some(NOTIFICATION_LIST_ACTION);
                    self.call_role(&control.response, LayerRole::Notification, action);
                }
                false
            }
        };
        if is_menu_open {
            self.bar.cell_with_open_menu = Some(id);
        } else {
            self.bar.cell_with_open_menu.take_if(|cell| *cell == id);
        }

        item.paint(ui.painter(), rect, control.state, is_menu_open);
        self.paint_focus(ui, &control, Element::NoFill);
        if let Some(tooltip) = item.tooltip(ctx) {
            self.show_tooltip(ui, &control, &tooltip);
        }
        item.record_for_audit(ctx);
    }
}

#[derive(Default)]
struct FirstCellFocus {
    is_requested: bool,
}

impl FirstCellFocus {
    fn request(ctx: &Context) {
        ctx.memory_mut(|memory| {
            if let Some(focus) = memory.focused() {
                memory.surrender_focus(focus);
            }
        });
        ctx.with_plugin(|first_cell_focus: &mut Self| first_cell_focus.is_requested = true);
    }
}

impl egui::Plugin for FirstCellFocus {
    fn debug_name(&self) -> &'static str {
        "focus on the first cell of the menu bar"
    }

    fn input_hook(&mut self, _ctx: &Context, input: &mut RawInput) {
        if input.viewport_id != ViewportId::ROOT || !mem::take(&mut self.is_requested) {
            return;
        }
        // The toolkit shows the tooltip of a control immediately only when `Tab` or an arrow key
        // moves the focus there. Thus the frame starts with a press of `Tab`. The keys that the
        // user pressed after the shortcut stay behind it.
        let tab = [true, false].map(|pressed| Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        });
        input.events.splice(0..0, tab);
    }
}

fn is_escape_newly_pressed(ui: &Ui) -> bool {
    ui.input(|input| {
        input.events.iter().any(|event| {
            matches!(
                event,
                Event::Key {
                    key: Key::Escape,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                    ..
                }
            )
        })
    })
}
