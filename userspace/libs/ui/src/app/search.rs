use std::cmp::Reverse;
use std::mem;
use std::sync::Arc;

use egui::{
    Context, Event, Galley, Id, Key, Modifiers, Pos2, Rect, Ui, UiBuilder, Vec2, pos2, vec2,
};
use muffin_settings::Shortcut;
use muffin_theme::{Length, Role, TextStyle};

use super::areas::vertically_centered;
use super::menus::ListedCommand;
use crate::audit::{self, Availability, ControlName, ControlRecord, Record};
use crate::controls::menu::CommandId;
use crate::controls::menu::list::{self, Line, List, ListState};
use crate::controls::text_input::{LabelPlace, TextInput};
use crate::icons::{self, Icon};
use crate::keys::OwnKeys;
use crate::menu_structure::MAX_ITEMS;
use crate::overlay::{Overlay, OverlayHost, OverlayKind, OverlayPlace};
use crate::states::{Control, Element, Interaction, State};
use crate::style::Appearance;
use crate::tooltip::{self, Tooltip};
use crate::writing::TextKind;
use crate::{focus_ring, format, probe, style, text};

pub(super) const LABEL: &str = "Search commands";
pub(super) const NO_COMMAND: &str = "No command has this name. Type a different word.";

// The focus ring of the input needs a part of this space.
const INPUT_PADDING: Length = Length::Space8;
const TITLE_PADDING: Length = Length::Space12;
const TITLE_ICON_GAP: Length = Length::Space8;
const MESSAGE_PADDING: Length = Length::Space12;

pub(super) struct SearchTitle {
    label: Arc<Galley>,
}

impl SearchTitle {
    pub fn id() -> Id {
        Id::unique("command search title")
    }

    pub fn new(ctx: &Context) -> Self {
        Self {
            label: text::cut_end(ctx, LABEL, TextStyle::Body, Role::Text, f32::INFINITY),
        }
    }

    pub fn width(&self, appearance: &Appearance) -> f32 {
        let factor = appearance.scale().factor();
        let label_width = (self.label.size().x * factor).ceil() / factor;
        2.0 * appearance.length(TITLE_PADDING)
            + appearance.length(Length::SizeIcon)
            + appearance.length(TITLE_ICON_GAP)
            + label_width
    }

    pub fn show(self, ui: &Ui, row_end: Rect, shortcut: Shortcut) -> Interaction {
        let ctx = ui.ctx();
        let shortcut = format::shortcut(shortcut);
        let width = self.width(&style::appearance(ctx));
        // The window cuts off the right end of a title that is too wide.
        let left = (row_end.right() - width).max(row_end.left());
        let rect = Rect::from_min_size(pos2(left, row_end.top()), vec2(width, row_end.height()));
        let title = Control::new(Self::id(), rect).act_on_press(ui);
        self.paint(ui, rect, &title);
        probe::widget(ctx, "command-search", rect);

        let tooltip = tooltip::join_parts(&[LABEL, &shortcut]);
        Tooltip::new(&tooltip).show(ui, &title.response);
        audit::record(ctx, || Record::Label {
            kind: TextKind::Button,
            text: LABEL.to_owned(),
        });
        audit::record(ctx, || {
            Record::Control(ControlRecord {
                name: ControlName::VisibleLabel(LABEL.to_owned()),
                availability: Availability::Enabled,
                shortcut: Some(shortcut.clone()),
                tooltip: Some(tooltip.clone()),
            })
        });
        title
    }

    fn paint(self, ui: &Ui, rect: Rect, title: &Interaction) {
        let ctx = ui.ctx();
        let painter = ui.painter();
        let appearance = style::appearance(ctx);
        if let Some(fill) = Element::NoFill.fill(ctx, title.state) {
            painter.rect_filled(rect, appearance.corner_radius(), fill);
        }
        let role = if title.state == State::Default {
            Role::TextMuted
        } else {
            Element::NoFill.text_role(title.state)
        };
        let color = style::color(ctx, role);
        let icon = vertically_centered(
            appearance.scale(),
            rect,
            rect.left() + appearance.length(TITLE_PADDING),
            Vec2::splat(appearance.length(Length::SizeIcon)),
        );
        icons::paint(painter, icon, Icon::Search, color);
        let label = vertically_centered(
            appearance.scale(),
            rect,
            icon.right() + appearance.length(TITLE_ICON_GAP),
            self.label.size(),
        );
        painter.galley_with_override_text_color(label.min, self.label, color);
        if title.has_focus {
            focus_ring::inside(painter, rect, Element::NoFill);
        }
    }
}

#[derive(Clone, Default)]
pub(super) struct CommandSearch {
    query: String,
    list: ListState,
    last_shown_ids: Vec<CommandId>,
    early_text: Vec<Event>,
}

pub(super) enum SearchOutcome {
    StaysOpen,
    ClosedWithoutCommand,
    Selected(CommandId),
}

impl CommandSearch {
    pub fn show(&mut self, ui: &Ui, top_right: Pos2, commands: &[ListedCommand]) -> SearchOutcome {
        let ctx = ui.ctx();
        let id = Id::unique("command search");
        let size = Results::new(ctx, commands, &self.query).panel_size(ctx);
        let overlay = Overlay {
            id,
            name: "command-search-panel",
            kind: OverlayKind::Menu,
            place: OverlayPlace::TopLeftAt(top_right - vec2(size.x, 0.0)),
            size,
        };
        let shown = OverlayHost::show(ui, overlay, |ui| self.show_panel(ui, id, commands));
        match shown {
            None => SearchOutcome::ClosedWithoutCommand,
            Some(None) => {
                // The panel gets the keyboard only after its first frame, and the user can
                // type before that.
                self.early_text = take_events(ui, |event| matches!(event, Event::Text(_)));
                SearchOutcome::StaysOpen
            }
            Some(Some(command)) => {
                // Without this call, the panel still has the keyboard in the next frame, and
                // a key of that frame is lost.
                OverlayHost::close(ctx, id);
                SearchOutcome::Selected(command)
            }
        }
    }

    fn show_panel(&mut self, ui: &mut Ui, id: Id, commands: &[ListedCommand]) -> Option<CommandId> {
        let ctx = ui.ctx().clone();
        let panel = ui.max_rect();
        list::paint_surface(ui.painter(), panel);

        let early_text = mem::take(&mut self.early_text);
        ui.input_mut(|input| input.events.splice(0..0, early_text).for_each(drop));
        // The text input would move its caret with these keys, but here they move the current
        // command.
        let arrow_keys = take_events(ui, is_press_of(&[Key::ArrowUp, Key::ArrowDown]));
        let input_rect = input_rect(&style::appearance(&ctx), panel);
        let mut input_ui = ui.new_child(UiBuilder::new().max_rect(input_rect));
        let input = TextInput::new(LABEL, &mut self.query)
            .id(id.with("input"))
            .label_place(LabelPlace::Hidden)
            .placeholder(LABEL)
            .search()
            .own_keys(OwnKeys {
                uses_enter: true,
                uses_tab: false,
            })
            .show(&mut input_ui);
        probe::widget(&ctx, "command-search-input", input.rect);
        if !input.has_focus() {
            input.response.request_focus();
        }
        // The list would start a command with this key, but here it types a space.
        take_events(ui, is_press_of(&[Key::Space]));
        ui.input_mut(|input| input.events.extend(arrow_keys));

        let results = Results::new(&ctx, commands, &self.query);
        let is_new_query = input.response.changed();
        if is_new_query {
            // The panel gets the size for the new results in the next frame.
            ctx.request_repaint_of(ctx.parent_viewport_id());
        }
        self.update_current_command(ui, results.commands(), is_new_query);
        results.show(ui, id, &mut self.list)
    }

    fn update_current_command(&mut self, ui: &Ui, commands: &[&ListedCommand], is_new_query: bool) {
        let ids = || commands.iter().map(|command| command.id());
        if !is_new_query && ids().eq(&self.last_shown_ids) {
            return;
        }
        let last_current = self
            .list
            .current_index()
            .and_then(|index| self.last_shown_ids.get(index));
        // The program can change its commands while the user looks at the results.
        let kept_index = last_current
            .filter(|_| !is_new_query)
            .and_then(|current| ids().position(|id| id == current));
        self.list = ListState::new(ui, Rect::NOTHING, None);
        if !commands.is_empty() {
            self.list.move_to_by_key(kept_index.unwrap_or(0));
        }
        self.last_shown_ids = ids().cloned().collect();
    }
}

fn panel_width(appearance: &Appearance) -> f32 {
    appearance.scale().round(list::MAX_MENU_WIDTH)
}

fn height_of_input_and_padding(appearance: &Appearance) -> f32 {
    2.0 * appearance.length(INPUT_PADDING) + appearance.length(Length::SizeRow)
}

fn input_rect(appearance: &Appearance, panel: Rect) -> Rect {
    let padding = appearance.length(INPUT_PADDING);
    Rect::from_min_size(
        panel.min + Vec2::splat(padding),
        vec2(
            (panel.width() - 2.0 * padding).max(0.0),
            appearance.length(Length::SizeRow),
        ),
    )
}

enum Results<'a> {
    NoQuery,
    NoMatch { message: Arc<Galley> },
    Commands(Vec<&'a ListedCommand<'a>>),
}

impl<'a> Results<'a> {
    fn new(ctx: &Context, commands: &'a [ListedCommand<'a>], query: &str) -> Self {
        let Some(term) = SearchTerm::new(query) else {
            return Self::NoQuery;
        };
        let found = term.best_matches(commands);
        if !found.is_empty() {
            return Self::Commands(found);
        }
        let appearance = style::appearance(ctx);
        let mut job = text::job(ctx, NO_COMMAND, TextStyle::Body, Role::TextMuted);
        job.wrap.max_width = panel_width(&appearance) - 2.0 * appearance.length(MESSAGE_PADDING);
        Self::NoMatch {
            message: ctx.fonts_mut(|fonts| fonts.layout_job(job)),
        }
    }

    fn commands(&self) -> &[&'a ListedCommand<'a>] {
        match self {
            Self::NoQuery | Self::NoMatch { .. } => &[],
            Self::Commands(commands) => commands,
        }
    }

    fn lines(&self) -> Vec<Line<'_>> {
        let commands = self.commands().iter();
        commands.map(|command| Line::Item(command.item())).collect()
    }

    fn list_top(appearance: &Appearance) -> f32 {
        height_of_input_and_padding(appearance) - appearance.length(List::VERTICAL_PADDING)
    }

    fn panel_size(&self, ctx: &Context) -> Vec2 {
        let appearance = &style::appearance(ctx);
        let width = panel_width(appearance);
        let height = match self {
            Self::NoQuery => height_of_input_and_padding(appearance),
            Self::NoMatch { message } => {
                height_of_input_and_padding(appearance)
                    + message.size().y
                    + appearance.length(Length::Space8)
            }
            Self::Commands(_) => {
                let list_height = List::new(ctx, &self.lines(), width).size().y;
                Self::list_top(appearance) + list_height
            }
        };
        vec2(width, height)
    }

    fn show(&self, ui: &Ui, id: Id, state: &mut ListState) -> Option<CommandId> {
        let ctx = ui.ctx();
        let appearance = &style::appearance(ctx);
        let panel = ui.max_rect();
        if let Self::NoMatch { message } = self {
            let distance = vec2(
                appearance.length(MESSAGE_PADDING),
                height_of_input_and_padding(appearance),
            );
            let color = style::color(ctx, Role::TextMuted);
            ui.painter()
                .galley(panel.min + distance, Arc::clone(message), color);
            audit::record(ctx, || Record::Label {
                kind: TextKind::Message,
                text: NO_COMMAND.to_owned(),
            });
        }
        // An empty list also takes the keys, so that no other control gets them.
        let origin = panel.min + vec2(0.0, Self::list_top(appearance));
        let selected =
            List::new(ctx, &self.lines(), panel_width(appearance)).show(ui, id, origin, state)?;
        self.commands()
            .get(selected)
            .map(|command| command.id().clone())
    }
}

fn take_events(ui: &Ui, should_take: impl Fn(&Event) -> bool) -> Vec<Event> {
    ui.input_mut(|input| {
        let events = &mut input.events;
        events.extract_if(.., |event| should_take(event)).collect()
    })
}

fn is_press_of(keys: &[Key]) -> impl Fn(&Event) -> bool {
    move |event| {
        matches!(
            event,
            Event::Key {
                key,
                pressed: true,
                modifiers: Modifiers::NONE,
                ..
            } if keys.contains(key)
        )
    }
}

pub(super) struct SearchTerm {
    lowercase: String,
}

impl SearchTerm {
    pub fn new(query: &str) -> Option<Self> {
        let query = query.trim();
        (!query.is_empty()).then(|| Self {
            lowercase: query.to_lowercase(),
        })
    }

    pub fn best_matches<'a>(
        &self,
        commands: &'a [ListedCommand<'a>],
    ) -> Vec<&'a ListedCommand<'a>> {
        let mut found: Vec<(MatchQuality, &ListedCommand)> = commands
            .iter()
            .filter_map(|command| Some((command.match_quality(self)?, command)))
            .collect();
        // Commands with an equal quality keep the order of the menus.
        found.sort_by_key(|(quality, _)| Reverse(*quality));
        found
            .into_iter()
            .take(MAX_ITEMS)
            .map(|(_, command)| command)
            .collect()
    }

    fn match_quality(&self, name: &str) -> Option<MatchQuality> {
        let term = self.lowercase.as_str();
        let name = name.to_lowercase();
        let is_start_of_word = |(index, _): (usize, &str)| {
            let before = name[..index].chars().next_back();
            before.is_none_or(|letter| !letter.is_alphanumeric())
        };
        if name == term {
            Some(MatchQuality::FullName)
        } else if name.starts_with(term) {
            Some(MatchQuality::StartOfName)
        } else if name.match_indices(term).any(is_start_of_word) {
            Some(MatchQuality::StartOfWord)
        } else {
            name.contains(term).then_some(MatchQuality::InsideWord)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum MatchQuality {
    InsideWord,
    OtherName,
    StartOfWord,
    StartOfName,
    FullName,
}

impl ListedCommand<'_> {
    fn match_quality(&self, term: &SearchTerm) -> Option<MatchQuality> {
        let labels = [self.command.label.as_str(), &self.label]
            .into_iter()
            .filter_map(|label| term.match_quality(label));
        let other_names = self.command.other_names.iter();
        let other_names = other_names
            .filter_map(|name| term.match_quality(name))
            .map(|quality| quality.min(MatchQuality::OtherName));
        labels.chain(other_names).max()
    }
}
