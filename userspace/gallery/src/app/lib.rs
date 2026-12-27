mod action;
mod notes;
mod page_scroll;
mod page_widgets;
mod samples;
mod settings;
#[cfg(test)]
mod tests;
mod undo;
mod view;
mod work;

use std::borrow::Cow;
use std::mem;
use std::time::Duration;

use action::Action;
use egui::{Event, Id, Key, PointerState, Pos2, Rect, Ui, Vec2, WidgetRect};
use muffin_notify::Notification;
use muffin_ui::app::{AppFrame, Content, Menus, SidebarOutcome, Toolbar, ToolbarButton, paragraph};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::controls::list::{List, ListState, Row, RowKey};
use muffin_ui::controls::menu::{Command, Entry, Menu, Submenu};
use muffin_ui::controls::scrollbar::ScrollView;
use muffin_ui::controls::tabs::{Tab, TabStrip};
use muffin_ui::icons::Icon;
use muffin_ui::states::Interaction;
use muffin_ui::{format, probe, style};
use notes::Notes;
use page_scroll::PageScroll;
use samples::Samples;
use samples::dialogs::Dialogs;
use settings::Settings;
use undo::SendOffer;
pub use undo::{Reply, SystemOffer, UndoOffer};
use view::{View, ViewGroup};
use work::WordCount;

// The thread of an offer cannot wake the window, so the window polls for the reply.
const REPLY_POLL_INTERVAL: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum PageTab {
    Samples,
    Rules,
}

impl PageTab {
    const fn label(self) -> &'static str {
        match self {
            Self::Samples => "Samples",
            Self::Rules => "Rules",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Page {
    view: View,
    tab: PageTab,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    Toolbar,
    Page,
}

impl Area {
    fn probe_name(self, action: Action) -> String {
        let prefix = match self {
            Self::Toolbar => "toolbar",
            Self::Page => "button",
        };
        format!("{prefix}-{}", action.id())
    }
}

struct CommandButton {
    action: Action,
    id: Id,
    area: Area,
}

pub struct Gallery {
    page: Page,
    view_list: ListState<View>,
    last_view_list_size: Vec2,
    was_view_opened_by_command: bool,
    page_scroll: PageScroll,
    last_focus_below_menu_row: Option<Id>,
    focus_in_discarded_pass: Option<Id>,
    last_examined_focus: Option<Id>,
    visible_page: Option<Rect>,
    last_page_view_size: Vec2,
    notes: Notes,
    send_offer: Box<SendOffer>,
    word_count: WordCount,
    settings: Settings,
    samples: Samples,
    dialogs: Dialogs,
    has_status_line: bool,
    shown_buttons: Vec<CommandButton>,
    activated_action: Option<Action>,
}

impl Gallery {
    /// `send_offer` shows a notification with the action `Undo`. The window does not react while
    /// it runs, so it must not block.
    #[must_use]
    pub fn new(send_offer: impl FnMut(Notification) -> Box<dyn UndoOffer> + 'static) -> Self {
        let page = Page {
            view: View::Buttons,
            tab: PageTab::Samples,
        };
        let mut view_list = ListState::new();
        view_list.select(page.view);
        Self {
            page,
            view_list,
            last_view_list_size: Vec2::ZERO,
            was_view_opened_by_command: false,
            page_scroll: PageScroll::default(),
            last_focus_below_menu_row: None,
            focus_in_discarded_pass: None,
            last_examined_focus: None,
            visible_page: None,
            last_page_view_size: Vec2::ZERO,
            notes: Notes::with_samples(),
            send_offer: Box::new(send_offer),
            word_count: WordCount::default(),
            settings: Settings::default(),
            samples: Samples::default(),
            dialogs: Dialogs::default(),
            has_status_line: true,
            shown_buttons: Vec::new(),
            activated_action: None,
        }
    }

    /// `ui` must be the `Ui` of the full window.
    pub fn show(&mut self, ui: &mut Ui) {
        let focused_at_start = focused_id(ui);
        self.shown_buttons.clear();
        self.visible_page = None;
        self.notes.apply_replies();
        if self.notes.has_pending_offer() {
            ui.ctx().request_repaint_after(REPLY_POLL_INTERVAL);
        }
        self.word_count
            .update(ui.ctx(), self.notes.total_word_count());

        let content = match self.page.tab {
            PageTab::Samples => Content::form(Self::show_samples_page),
            PageTab::Rules => Content::text(Self::show_rules_page),
        };
        let mut frame = AppFrame::new(self.menus(), content.scrollable())
            .title(self.page.view.label(), false)
            .toolbar(Self::show_toolbar)
            .tab_strip(Self::show_page_tabs)
            .sidebar(Self::show_sidebar)
            .settings(Self::show_settings);
        if self.has_status_line {
            let scale_percent = style::appearance(ui.ctx()).scale().factor() * 100.0;
            let scale = format::number_with_unit(scale_percent, "%");
            let note_count = notes::note_count_text(self.notes.all().len());
            frame = frame.status_line(note_count, format!("Scale {scale}"));
        }
        let output = frame.show(ui, self);
        self.was_view_opened_by_command = false;
        let activated_action = self.activated_action.take();
        let frame_action = output
            .command
            .and_then(|command| Action::from_id(command.as_str()));
        if let Some(action) = frame_action.or(activated_action) {
            self.run(ui, action);
        }
        let area_below_menu_row = output.area_below_menu_row;
        self.show_open_dialog(ui, area_below_menu_row);
        self.replace_lost_focus(ui, focused_at_start, area_below_menu_row);
        self.remember_focus_below_menu_row(ui, area_below_menu_row);
        self.scroll_to_new_focus(ui);
    }

    fn disabled_reason(&self, action: Action) -> Option<Cow<'static, str>> {
        let reason = match action {
            Action::New => self.samples.new_note_name_error(),
            Action::Export | Action::CountWords if self.notes.all().is_empty() => {
                Some("There is no note. Add a note first.")
            }
            Action::CountWords => self
                .word_count
                .is_running()
                .then_some("The gallery counts the words now."),
            Action::StopCount => (!self.word_count.is_running())
                .then_some("The gallery does not count the words now."),
            Action::Restore => self.notes.is_bin_empty().then_some(notes::BIN_IS_EMPTY),
            Action::DeleteAll => (self.notes.count_with_bin() == 0).then_some("There is no note."),
            Action::Duplicate | Action::Delete | Action::ClearSelection => {
                return self.notes.missing_selection_reason();
            }
            Action::OpenNextView => {
                let next = self.page.view.next_view();
                next.is_none().then_some("This is the last view.")
            }
            Action::OpenPreviousView => {
                let previous = self.page.view.previous_view();
                previous.is_none().then_some("This is the first view.")
            }
            Action::Export | Action::ToggleStatusLine | Action::OpenView(_) => None,
        };
        reason.map(Cow::Borrowed)
    }

    fn run(&mut self, ui: &Ui, action: Action) {
        // The menus of this frame enabled the command, but after them the sidebar can open the
        // last view, or the user can change the name of the new note. Thus we check it again.
        if self.disabled_reason(action).is_some() {
            return;
        }
        match action {
            Action::New => self.samples.add_new_note_to(&mut self.notes),
            Action::Export => self.dialogs.open_export(),
            Action::CountWords => {
                self.word_count.start(ui.ctx());
                self.open_view(View::ProgressBars);
            }
            Action::StopCount => self.word_count.stop(),
            Action::Restore => self.notes.restore_all(),
            Action::DeleteAll => self.dialogs.open_delete_all(),
            Action::Duplicate => self.notes.duplicate_selected(),
            Action::Delete => self.notes.delete_selected(&mut *self.send_offer),
            Action::ClearSelection => self.notes.table.clear_selection(),
            Action::ToggleStatusLine => self.has_status_line = !self.has_status_line,
            Action::OpenNextView => {
                if let Some(view) = self.page.view.next_view() {
                    self.open_view(view);
                }
            }
            Action::OpenPreviousView => {
                if let Some(view) = self.page.view.previous_view() {
                    self.open_view(view);
                }
            }
            Action::OpenView(view) => self.open_view(view),
        }
        // This frame already drew the areas of the window, so they show the effect in the next
        // frame.
        ui.ctx().request_repaint();
    }

    fn open_view(&mut self, view: View) {
        self.was_view_opened_by_command = true;
        self.view_list.select(view);
        self.go_to(Page {
            view,
            tab: PageTab::Samples,
        });
    }

    fn go_to(&mut self, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_scroll = PageScroll::for_new_page();
        }
    }

    fn replace_lost_focus(
        &mut self,
        ui: &Ui,
        focused_at_start: Option<Id>,
        area_below_menu_row: Rect,
    ) {
        let focus_in_discarded_pass = self.focus_in_discarded_pass.take();
        let current = focused_id(ui);
        let focus_to_restore = if current.is_some() {
            None
        } else if has_key_press(ui, |key| key == Key::Escape) {
            // `Esc` in the menu row gives the focus back to the control from before the menu row.
            // If that control is gone or disabled now, the menu row gives the focus to no
            // control, so we start the search for a replacement at that control.
            self.last_focus_below_menu_row
        } else {
            focus_in_discarded_pass
        };
        // egui already dropped the focus if this pass has a widget with the same id that cannot
        // have the focus, for example a disabled button.
        let Some(focused) = current.or(focus_to_restore).or(focused_at_start) else {
            return;
        };
        if ui.ctx().will_discard() {
            // The contents of the page get new places, for example when a new page starts at its
            // top. The next pass has these places, so it finds the first visible control.
            self.focus_in_discarded_pass = Some(focused);
            return;
        }
        let target = self.replacement_for_disabled_button(focused).or_else(|| {
            if is_focusable(ui, focused) {
                return focus_to_restore;
            }
            // The toolkit moves the focus of a menu or of a dialog that closes.
            let is_in_window = ui
                .ctx()
                .read_response(focused)
                .is_none_or(|control| control.layer_id == ui.layer_id());
            is_in_window
                .then(|| self.first_visible_control(ui, area_below_menu_row))
                .flatten()
        });
        if let Some(target) = target {
            ui.memory_mut(|memory| memory.request_focus(target));
            // The control shows its focus ring in the next frame.
            ui.ctx().request_repaint();
        }
    }

    fn remember_focus_below_menu_row(&mut self, ui: &Ui, area_below_menu_row: Rect) {
        let is_below_menu_row = |control: &Id| {
            let control = ui.ctx().read_response(*control);
            control.is_some_and(|control| {
                let visible = control.rect.intersect(area_below_menu_row);
                control.layer_id == ui.layer_id() && visible.is_positive()
            })
        };
        if let Some(focused) = focused_id(ui).filter(is_below_menu_row) {
            self.last_focus_below_menu_row = Some(focused);
        }
    }

    // A menu, a dialog, or the program can give the focus to a control out of the view.
    fn scroll_to_new_focus(&mut self, ui: &Ui) {
        // egui draws this frame again, and that pass examines the focus.
        if self.focus_in_discarded_pass.is_some() {
            return;
        }
        let focused = focused_id(ui);
        if is_scroll_blocked_by_press(ui) {
            let list = self.focused_list(ui);
            if list.is_some_and(|list| list.is_selected_row_pressed(ui)) {
                // A double press needs the same row below the mouse two times, so a scroll after
                // the first release must not move the row.
                self.last_examined_focus = focused;
            }
            return;
        }
        let is_new = mem::replace(&mut self.last_examined_focus, focused) != focused;
        if !is_new || focused.is_none() {
            return;
        }
        if let Some(list) = self.focused_list(ui) {
            list.show_current();
        }
        self.page_scroll.request_scroll_to_focus();
        ui.ctx().request_repaint();
    }

    fn focused_list(&mut self, ui: &Ui) -> Option<&mut dyn ScrollingList> {
        let focused = focused_id(ui)?;
        if focused == notes::table_id() {
            Some(&mut self.notes.table)
        } else if focused == notes::bin_list_id() {
            Some(&mut self.notes.bin_list)
        } else if focused == view_list_id() {
            Some(&mut self.view_list)
        } else {
            None
        }
    }

    fn replacement_for_disabled_button(&self, button: Id) -> Option<Id> {
        let buttons = &self.shown_buttons;
        let index = buttons.iter().position(|shown| shown.id == button)?;
        let disabled = &buttons[index];
        self.disabled_reason(disabled.action)?;
        let (before, from_button) = buttons.split_at(index);
        let enabled = || {
            let candidates = from_button.iter().chain(before);
            candidates.filter(|button| self.disabled_reason(button.action).is_none())
        };
        let in_same_area = enabled().find(|button| button.area == disabled.area);
        // The next frame can remove this button together with its page. That frame then finds a
        // new control.
        let replacement = in_same_area.or_else(|| enabled().next())?;
        Some(replacement.id)
    }

    fn first_visible_control(&self, ui: &Ui, area_below_menu_row: Rect) -> Option<Id> {
        ui.ctx().viewport(|viewport| {
            let widgets = &viewport.this_pass.widgets;
            let first_in = |area: Rect| {
                let mut controls = widgets.get_layer(ui.layer_id());
                controls.find(|widget| {
                    is_focusable_widget(widget)
                        && widget.interact_rect.intersect(area).is_positive()
                })
            };
            let control = self
                .visible_page
                .and_then(first_in)
                .or_else(|| widgets.get(view_list_id()))
                .or_else(|| first_in(area_below_menu_row))?;
            Some(control.id)
        })
    }

    fn command(&self, action: Action) -> Command {
        let mut command = Command::new(action.id(), action.label());
        command = match action {
            Action::OpenView(_) => command.view(),
            Action::ToggleStatusLine => command.switch(self.has_status_line),
            _ => command,
        };
        match self.disabled_reason(action) {
            Some(reason) => command.disabled(reason),
            None => command,
        }
    }

    fn menus(&self) -> Menus {
        let command = |action| Entry::from(self.command(action));
        let note = Menu::new(
            "Note",
            [
                command(Action::New),
                command(Action::Export),
                Entry::Separator,
                command(Action::CountWords),
                command(Action::StopCount),
                Entry::Separator,
                command(Action::Restore),
                command(Action::DeleteAll),
            ],
        );
        let groups = ViewGroup::ALL.map(|group| {
            let views = View::ALL.into_iter().filter(|view| view.group() == group);
            let commands = views.map(|view| self.command(Action::OpenView(view)).into());
            Submenu::new(group.submenu_label(), commands).into()
        });
        let steps = [Action::OpenNextView, Action::OpenPreviousView].map(command);
        let go = steps.into_iter().chain([Entry::Separator]).chain(groups);
        Menus::new("Gallery")
            .document(note)
            .selection(self.selection_entries())
            .window([], [command(Action::ToggleStatusLine)])
            .other(Menu::new("Go", go))
    }

    fn selection_entries(&self) -> Vec<Entry> {
        let command = |action| Entry::from(self.command(action));
        vec![
            command(Action::Duplicate),
            command(Action::Delete),
            Entry::Separator,
            command(Action::ClearSelection),
        ]
    }

    fn show_toolbar(&mut self, mut toolbar: Toolbar<'_>) {
        for (icon, action) in [
            (Icon::Plus, Action::New),
            (Icon::ArrowRight, Action::Export),
            (Icon::Calculator, Action::CountWords),
        ] {
            self.show_command_control(action, Area::Toolbar, |reason| {
                toolbar.button(ToolbarButton::new(icon, action.label()).disabled_reason(reason))
            });
        }
    }

    fn show_command_button(
        &mut self,
        ui: &mut Ui,
        action: Action,
        button_with_label: impl FnOnce(&'static str) -> Button<'static>,
    ) {
        self.show_command_control(action, Area::Page, |reason| {
            button_with_label(action.label())
                .disabled_reason(reason.map(DisabledReason::InTooltip))
                .show(ui)
        });
    }

    fn show_command_control(
        &mut self,
        action: Action,
        area: Area,
        show_with_disabled_reason: impl FnOnce(Option<&str>) -> Interaction,
    ) {
        let reason = self.disabled_reason(action);
        let control = show_with_disabled_reason(reason.as_deref());
        let response = &control.response;
        probe::widget(&response.ctx, &area.probe_name(action), response.rect);
        self.remember_shown_button(action, &control, area);
        self.start_if_activated(action, &control);
    }

    fn remember_shown_button(&mut self, action: Action, control: &Interaction, area: Area) {
        self.shown_buttons.push(CommandButton {
            action,
            id: control.response.id,
            area,
        });
    }

    fn start_if_activated(&mut self, action: Action, control: &Interaction) {
        // egui can run the code of a page two times in one frame, and the second time has no
        // events. Thus a control that is not activated does not clear the action.
        if control.is_activated {
            self.activated_action = Some(action);
        }
    }

    fn show_page_tabs(&mut self, ui: &mut Ui) {
        let tabs = [PageTab::Samples, PageTab::Rules].map(|tab| Tab::new(tab, tab.label()));
        let mut tab = self.page.tab;
        TabStrip::new("page-tabs", &tabs).show(ui, &mut tab);
        self.go_to(Page { tab, ..self.page });
    }

    fn show_sidebar(&mut self, ui: &mut Ui) -> SidebarOutcome {
        let rows = View::ALL.map(|view| Row::new(view, view.label()));
        // A new size of the window or a new scale can move the row of the open view out of the
        // sidebar. The list scrolls to a row that the program selects.
        let size = ui.available_size();
        if mem::replace(&mut self.last_view_list_size, size) != size {
            self.view_list.select(self.page.view);
        }
        let output = ScrollView::vertical("views")
            .part_of(view_list_id())
            .show(ui, |ui| {
                List::new(view_list_id(), &rows, "There are no views.")
                    .single_selection()
                    .show(ui, &mut self.view_list)
            })
            .inner;
        for (view, place) in self.view_list.visible_rows() {
            probe::widget(ui.ctx(), &format!("view-{}", view.id()), *place);
        }
        let selected = self.view_list.selected(&rows).next().copied();
        if let Some(view) = selected {
            self.go_to(Page { view, ..self.page });
        }
        // In a narrow window, a press shows the page, also a press on the view that is already
        // open. The arrow keys only select a view, so that the user can go to a later one.
        let is_pressed =
            output.response.contains_pointer() && ui.input(|input| input.pointer.primary_pressed());
        if output.opened.is_some() || is_pressed || self.was_view_opened_by_command {
            SidebarOutcome::ItemOpened
        } else {
            SidebarOutcome::NothingOpened
        }
    }

    fn show_samples_page(&mut self, ui: &mut Ui) {
        self.show_page(ui, Self::show_samples);
    }

    fn show_rules_page(&mut self, ui: &mut Ui) {
        self.show_page(ui, |gallery, ui| {
            for (index, rule) in gallery.page.view.design_rules().iter().enumerate() {
                let place = paragraph(ui, rule).rect;
                probe::widget(ui.ctx(), &format!("rule-{index}"), place);
            }
        });
    }

    fn show_page(&mut self, ui: &mut Ui, contents: impl FnOnce(&mut Self, &mut Ui)) {
        self.page_scroll.show_start_of_new_page(ui);
        // The menu row, the sidebar, and the status line can appear or disappear while the window
        // keeps its size. A list cannot see this change of the page itself. In a page with a new
        // width, the message of an empty table can have a different number of lines.
        let size = ui.clip_rect().size();
        if mem::replace(&mut self.last_page_view_size, size) != size {
            self.notes.keep_current_rows_visible();
        }
        let name = format!("page-{}-{}", self.page.view.id(), self.page.tab.label());
        let start = Rect::from_min_size(ui.max_rect().min, Vec2::ZERO);
        probe::widget(ui.ctx(), &name, start);
        self.show_with_visible_focus(ui, contents);
        self.visible_page = Some(ui.clip_rect());
    }
}

fn view_list_id() -> Id {
    Id::unique("views")
}

/// Tells if the user presses on a selected row of the list in this pass.
fn is_selected_row_pressed<K: RowKey>(ui: &Ui, list: &ListState<K>) -> bool {
    let press = ui.input(|input| {
        let position = input.pointer.interact_pos();
        position.filter(|_| input.pointer.any_pressed())
    });
    let is_pressed = |(row, place): &(K, Rect)| {
        press.is_some_and(|press| place.contains(press)) && list.is_selected(row)
    };
    list.visible_rows().iter().any(is_pressed)
}

impl<K: RowKey> ScrollingList for ListState<K> {
    fn show_current(&mut self) {
        ListState::show_current(self);
    }

    fn is_selected_row_pressed(&self, ui: &Ui) -> bool {
        let pressed_row = press_position(ui, PointerState::any_pressed)
            .and_then(|position| self.visible_row_at(ui.ctx(), position));
        pressed_row.is_some_and(|(row, _)| self.is_selected(row))
    }
}

fn focused_id(ui: &Ui) -> Option<Id> {
    ui.memory(|memory| memory.focused())
}

fn press_position(ui: &Ui, is_pressed: impl Fn(&PointerState) -> bool) -> Option<Pos2> {
    ui.input(|input| {
        let position = input.pointer.interact_pos();
        position.filter(|_| is_pressed(&input.pointer))
    })
}

// A scroll during a press moves the page away from the mouse.
fn is_scroll_blocked_by_press(ui: &Ui) -> bool {
    ui.input(|input| input.pointer.any_down())
}

fn has_key_press(ui: &Ui, is_wanted: impl Fn(Key) -> bool) -> bool {
    let is_wanted_press = |event: &Event| match event {
        Event::Key { key, pressed, .. } => *pressed && is_wanted(*key),
        _ => false,
    };
    // The toolkit and the controls take the keys that they use from `InputState::events`.
    ui.input(|input| input.raw.events.iter().any(is_wanted_press))
}

fn is_focusable(ui: &Ui, id: Id) -> bool {
    ui.ctx().viewport(|viewport| {
        let widget = viewport.this_pass.widgets.get(id);
        widget.is_some_and(is_focusable_widget)
    })
}

fn is_focusable_widget(widget: &WidgetRect) -> bool {
    widget.enabled && widget.sense.is_focusable()
}
