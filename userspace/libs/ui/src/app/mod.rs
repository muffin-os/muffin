//! The frame of an application: its areas, its standard menus, and its shortcuts.
//! `docs/design/guidelines/app-layout.md` and
//! `docs/design/guidelines/menu-structure.md` have the rules.
//!
//! An [`AppFrame`] fills the window. The application gives it the menus, the texts of
//! the status line, and one function for each other area. Each function gets the state
//! of the application.
//!
//! ```ignore
//! impl Notes {
//!     fn show(&mut self, ui: &mut Ui) {
//!         let output = AppFrame::new(self.menus(), Content::text(Self::show_note).scrollable())
//!             .title(&self.open_note, false)
//!             .toolbar(Self::show_toolbar)
//!             .sidebar(Self::show_notes)
//!             .status_line(format!("{} notes", self.notes.len()), "Saved")
//!             .settings(Self::show_settings)
//!             .show(ui, self);
//!         if let Some(command) = output.command {
//!             self.run(command.as_str());
//!         }
//!     }
//! }
//!
//! runtime::run_application("notes", Icon::Note, |ui| notes.show(ui))?;
//! ```

mod areas;
mod content;
mod focus;
mod menus;
mod page;
mod requested_commands;
mod search;
mod shortcuts;
#[cfg(test)]
mod tests;
mod toolbar;
mod window;

pub use areas::WidthClass;
use areas::{
    FreeSpace, LineEdge, area_ui, paint_and_probe_area, show_top_bar, vertically_centered,
};
pub use content::{Content, empty_view, paragraph};
use egui::text::TextWrapping;
use egui::{Align, Context, Id, Layout, Rect, Ui, UiKind, vec2};
use focus::{FocusKeeper, ShownParts};
pub use menus::Menus;
use menus::{FrameCommand, FrameCommandStates, SIDEBAR_LABEL, SidebarCommandState};
use muffin_settings::Action;
use muffin_theme::{Length, Role, TextStyle};
use page::{Page, View};
pub use requested_commands::request_command;
use search::{CommandSearch, SearchOutcome, SearchTitle};
pub use shortcuts::take_shortcut;
pub use toolbar::{Toolbar, ToolbarButton};
pub use window::{WindowRequests, WindowTitle, take_window_requests};

use crate::audit::MenuOutline;
use crate::controls::menu::{CommandId, Menu, MenuRow};
use crate::icons::Icon;
use crate::overlay::OverlayHost;
use crate::style::Appearance;
use crate::{format, menu_structure, style, text};

const SIDEBAR_LABEL: &str = "Sidebar";

/// `S` is the state of the application. A window has one frame.
#[must_use = "`show` adds the frame to the window"]
pub struct AppFrame<S> {
    menus: Menus,
    title: WindowTitle,
    document: DocumentView<S>,
    settings: SettingsPage<S>,
}

struct DocumentView<S> {
    toolbar: Option<fn(&mut S, Toolbar<'_>)>,
    tab_strip: Option<fn(&mut S, &mut Ui)>,
    sidebar: Option<fn(&mut S, &mut Ui) -> SidebarOutcome>,
    content: Content<S>,
    status_line: Option<StatusLine>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarOutcome {
    NothingOpened,
    /// The user opened a place or a document. In a narrow window, the content then takes
    /// the place of the sidebar.
    ItemOpened,
}

struct StatusLine {
    left_text: String,
    right_text: String,
}

enum SettingsPage<S> {
    Present { show: fn(&mut S, &mut Ui) },
    Absent { reason: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct FrameOutput {
    /// The command of the application that the user started from a menu, from the command
    /// search, or in a system client, for example in the launcher.
    pub command: Option<CommandId>,
    /// The place for a dialog. The program shows the dialog after [`AppFrame::show`].
    pub area_below_menu_row: Rect,
}

/// Goes back from the settings or from the page about the application to the document, as
/// the button `Back` does.
///
/// Use this function for a command that the user started with its shortcut. The frame itself
/// goes back after each command of [`FrameOutput::command`].
pub fn go_back_to_document(ctx: &Context) {
    ctx.data_mut(|data| data.insert_temp(Id::NULL, GoBackRequest));
    ctx.request_repaint();
}

#[derive(Clone, Default)]
struct GoBackRequest;

impl<S> AppFrame<S> {
    pub fn new(menus: Menus, content: Content<S>) -> Self {
        let title = WindowTitle {
            text: menus.application().to_owned(),
            has_unsaved_changes: false,
        };
        Self {
            menus,
            title,
            document: DocumentView {
                toolbar: None,
                tab_strip: None,
                sidebar: None,
                content,
                status_line: None,
            },
            settings: SettingsPage::Absent {
                reason: "This application has no settings.".to_owned(),
            },
        }
    }

    /// Sets the name of the document or the place as the title of the window. The default is
    /// the name of the application.
    pub fn title(mut self, title: impl Into<String>, has_unsaved_changes: bool) -> Self {
        self.title = WindowTitle {
            text: title.into(),
            has_unsaved_changes,
        };
        self
    }

    pub fn toolbar(mut self, show: fn(&mut S, Toolbar<'_>)) -> Self {
        self.document.toolbar = Some(show);
        self
    }

    /// Adds a place for a tab strip, which is as high as a row.
    pub fn tab_strip(mut self, show: fn(&mut S, &mut Ui)) -> Self {
        self.document.tab_strip = Some(show);
        self
    }

    /// Adds a sidebar with a list of the places or the documents. A narrow window hides it
    /// until the user presses its button in the toolbar or starts the item `Sidebar` of the
    /// menu `Window`. A window without a toolbar has no button.
    pub fn sidebar(mut self, show: fn(&mut S, &mut Ui) -> SidebarOutcome) -> Self {
        self.document.sidebar = Some(show);
        self
    }

    /// Adds a line with short facts, for example a count at the left and `Saved` at the
    /// right.
    pub fn status_line(
        mut self,
        left_text: impl Into<String>,
        right_text: impl Into<String>,
    ) -> Self {
        self.document.status_line = Some(StatusLine {
            left_text: left_text.into(),
            right_text: right_text.into(),
        });
        self
    }

    /// Adds the settings of the application as a page in the same window. The page has a
    /// heading, the button `Back`, and a scroll view.
    pub fn settings(mut self, show: fn(&mut S, &mut Ui)) -> Self {
        self.settings = SettingsPage::Present { show };
        self
    }

    /// Disables the item `Settings` with a different reason than the default one. `reason` is
    /// a full sentence.
    pub fn settings_disabled_reason(mut self, reason: impl Into<String>) -> Self {
        self.settings = SettingsPage::Absent {
            reason: reason.into(),
        };
        self
    }

    /// Shows the frame in the full window. `ui` is the `Ui` of the window.
    pub fn show(self, ui: &mut Ui, app: &mut S) -> FrameOutput {
        let id = Id::unique("application frame");
        let ctx = ui.ctx().clone();
        let mut state: FrameState = ctx
            .data_mut(|data| data.remove_temp(id))
            .unwrap_or_default();
        let output = self.show_with(ui, app, &mut state);
        ctx.data_mut(|data| data.insert_temp(id, state));
        output
    }

    fn show_with(self, ui: &mut Ui, app: &mut S, state: &mut FrameState) -> FrameOutput {
        let ctx = &ui.ctx().clone();
        let window = ui.max_rect();
        state.begin_frame(ctx, &self.settings);

        let application = self.menus.application().to_owned();
        let menus = self.build_menus(&appearance, state, is_narrow);
        let (row, command) = show_menu_row(ui, &appearance, &menus, state);
        // A menu closes in the frame of its command.
        let is_covered = command.is_none() && OverlayHost::keyboard_layer(ctx).is_some();
        // After a command from the window, the requested ones wait for the next frame. egui
        // draws that frame, because the user started the command with an input event.
        let command = command.or_else(|| requested_commands::take(ctx, &menus));
        let frame_command = command.as_ref().and_then(FrameCommand::from_id);
        let application_command = match frame_command {
            Some(frame_command) => {
                state.run(ctx, frame_command, &self.settings);
                None
            }
            None => command,
        };
        if application_command.is_some() {
            state.go_back_to_document();
        }
        window::change_requests(ctx, |requests| requests.title = Some(self.title));
        if state.last_menus != menus {
            print_menu_errors(&application, &menus);
            state.publish_menus(ctx, menus);
        }

        let area_below_menu_row = window.with_min_y(menu_row.bottom());
        let view = state.view;
        let shown_parts = ShownParts {
            is_window_narrow: WidthClass::of(ctx) == WidthClass::Narrow,
            has_sidebar: view == View::Document
                && self.document.shown_sidebar(state.sidebar, ctx).is_some(),
            has_menu_row: menu_row.height() > 0.0,
        };
        let main_area = match view {
            View::Document => self
                .document
                .show(ui, app, &mut state.sidebar, area_below_menu_row),
            View::Page(page) => {
                let output = page.show(ui, area_below_menu_row, &application, |ui| match page {
                    Page::Settings => self.settings.show(ui, app),
                    Page::About => page::show_about(ui, &application),
                });
                if output.is_back_activated {
                    state.go_back_to_document();
                }
                area_below_menu_row
            }
        };
        state.keep_focus(ui, shown, new_area, space);
        FrameOutput {
            command: application_command,
            area_below_menu_row,
        }
    }
}

impl<S> SettingsPage<S> {
    fn disabled_reason(&self) -> Option<&str> {
        match self {
            Self::Present { .. } => None,
            Self::Absent { reason } => Some(reason),
        }
    }

    fn show(&self, ui: &mut Ui, app: &mut S) {
        if let Self::Present { show } = self {
            show(app, ui);
        }
    }
}

impl<S> DocumentView<S> {
    fn shown_sidebar(
        &self,
        visibility: SidebarVisibility,
        ctx: &Context,
    ) -> Option<fn(&mut S, &mut Ui) -> SidebarOutcome> {
        self.sidebar.filter(|_| visibility.is_shown(ctx))
    }

    fn show(&self, ui: &mut Ui, app: &mut S, sidebar: &mut SidebarVisibility, area: Rect) -> Rect {
        let ctx = &ui.ctx().clone();
        let appearance = style::appearance(ctx);
        let is_window_narrow = WidthClass::of(ctx) == WidthClass::Narrow;
        // The button of the toolbar can change the visibility for the next frame.
        let shown_sidebar = self.shown_sidebar(*sidebar, ctx);
        let mut free = FreeSpace::new(area, &appearance);

        if let Some(show) = self.toolbar {
            let area = free.take_row_at_top(Length::SizeRowLarge);
            let sidebar_of_document = self.sidebar.is_some().then_some(&mut *sidebar);
            show_toolbar(ui, app, area, sidebar_of_document, show);
        }
        if let Some(show) = self.tab_strip {
            let area = free.take_row_at_top(Length::SizeRow);
            show_tab_strip(ui, app, area, show);
        }
        let status_line = self
            .status_line
            .as_ref()
            .map(|status_line| (status_line, free.take_row_at_bottom(Length::SizeStatusLine)));
        let has_content = !(is_window_narrow && shown_sidebar.is_some());
        if let Some(show) = shown_sidebar {
            let area = if has_content {
                free.take_sidebar()
            } else {
                free.rect()
            };
            let outcome = show_sidebar(ui, app, area, has_content, show);
            if outcome == SidebarOutcome::ItemOpened && !has_content {
                sidebar.hide_in_place_of_content();
                // This frame still has the sidebar in the place of the content. The program
                // can open an item in a frame without an event, and then egui does not draw
                // the next frame itself.
                ctx.request_repaint();
            }
        }
        let main_area = free.rect();
        if has_content {
            paint_and_probe_area(ui, "content", main_area, Role::Surface, None);
            let kind = UiKind::CentralPanel;
            let column = Layout::top_down(Align::Min);
            let mut content_ui = area_ui(ui, "content", kind, main_area, main_area, column);
            self.content.show(&mut content_ui, app);
        }
        if let Some((status_line, area)) = status_line {
            status_line.show(ui, area);
        }
        main_area
    }
}

fn show_toolbar<S>(
    ui: &mut Ui,
    app: &mut S,
    area: Rect,
    sidebar: Option<&mut SidebarVisibility>,
    show: fn(&mut S, Toolbar<'_>),
) {
    let ctx = &ui.ctx().clone();
    show_top_bar(ui, "toolbar", area, |ui| {
        let mut toolbar = Toolbar::new(ui);
        let is_window_narrow = WidthClass::of(ctx) == WidthClass::Narrow;
        if let Some(sidebar) = sidebar.filter(|_| is_window_narrow) {
            let button = ToolbarButton::new(Icon::Folder, SIDEBAR_LABEL);
            if toolbar.button(button).is_activated {
                sidebar.toggle(ctx);
            }
        }
        show(app, toolbar);
    });
}

fn show_tab_strip<S>(ui: &mut Ui, app: &mut S, area: Rect, show: fn(&mut S, &mut Ui)) {
    let line = Some(LineEdge::Bottom);
    paint_and_probe_area(ui, "tab-strip", area, Role::SurfaceRaised, line);
    // The contents also cover the line, because a tab strip has its own line at that place.
    let column = Layout::top_down(Align::Min);
    let mut strip_ui = area_ui(ui, "tab-strip", UiKind::TopPanel, area, area, column);
    show(app, &mut strip_ui);
}

fn show_sidebar<S>(
    ui: &mut Ui,
    app: &mut S,
    area: Rect,
    is_beside_content: bool,
    show: fn(&mut S, &mut Ui) -> SidebarOutcome,
) -> SidebarOutcome {
    let appearance = style::appearance(ui.ctx());
    let line = is_beside_content.then_some(LineEdge::Right);
    paint_and_probe_area(ui, "sidebar", area, Role::SurfaceRaised, line);
    let mut contents = area;
    contents.min.y += appearance.length(Length::Space4);
    if is_beside_content {
        contents.max.x -= appearance.length(Length::LineWidth);
    }
    let column = Layout::top_down(Align::Min);
    let mut sidebar_ui = area_ui(ui, "sidebar", UiKind::LeftPanel, area, contents, column);
    show(app, &mut sidebar_ui)
}

fn show_menu_row_and_command_search(
    ui: &mut Ui,
    menus: &[Menu],
    search: &mut Option<CommandSearch>,
) -> (Rect, Option<CommandId>) {
    let ctx = &ui.ctx().clone();
    let appearance = style::appearance(ctx);
    let shortcuts = &appearance.settings.shortcuts;
    let search_title = SearchTitle::new(ctx);
    let row = MenuRow::new(menus)
        .min_width_after_titles(search_title.width(&appearance))
        .show(ui);
    let is_row_visible = row.is_visible();
    let mut command = row.selected_command;

    let search_shortcut = shortcuts.get(Action::SearchCommands);
    let is_title_activated = is_row_visible
        && search_title
            .show(ui, row.rect_after_titles, search_shortcut)
            .is_activated;
    if is_title_activated || take_shortcut(ui, search_shortcut) {
        *search = Some(CommandSearch::default());
    }
    if let Some(open_search) = search {
        let commands = menus::listed_commands(menus);
        match open_search.show(ui, row.rect.right_top(), &commands) {
            SearchOutcome::StaysOpen => {}
            SearchOutcome::ClosedWithoutCommand => *search = None,
            SearchOutcome::Selected(selected) => {
                *search = None;
                command = Some(selected);
            }
        }
    }
    (row.rect, command)
}

fn take_frame_shortcut(ui: &Ui) -> Option<CommandId> {
    let appearance = style::appearance(ui.ctx());
    let mut command = None;
    for (action, frame_command) in [
        (Action::OpenApplicationSettings, FrameCommand::OpenSettings),
        (Action::QuitApplication, FrameCommand::Quit),
    ] {
        if take_shortcut(ui, appearance.settings.shortcuts.get(action)) {
            command = Some(CommandId::new(frame_command.id()));
        }
    }
    command
}

impl StatusLine {
    fn show(&self, ui: &Ui, area: Rect) {
        let ctx = ui.ctx();
        let appearance = style::appearance(ctx);
        paint_and_probe_area(
            ui,
            "status-line",
            area,
            Role::SurfaceRaised,
            Some(LineEdge::Top),
        );
        let padding = appearance.length(Length::Space12);
        let contents = area.shrink2(vec2(padding, 0.0));
        let color = style::color(ctx, Role::TextMuted);
        let painter = ui.painter_at(area);
        let lay_out = |text: &str, width: f32| {
            let mut job = text::tabular_numbers(ctx, text, TextStyle::Caption, Role::TextMuted);
            job.wrap = TextWrapping::truncate_at_width(width.max(0.0));
            painter.layout_job(job)
        };
        let centered = |left, size| vertically_centered(appearance.scale(), area, left, size);

        let right_text = lay_out(&self.right_text, contents.width());
        let right_text_left = appearance
            .scale()
            .round(contents.right() - right_text.size().x);
        let place = centered(right_text_left, right_text.size());
        painter.galley(place.min, right_text, color);

        let gap = appearance.length(Length::Space16);
        let left_text = lay_out(&self.left_text, right_text_left - gap - contents.left());
        let place = centered(contents.left(), left_text.size());
        painter.galley(place.min, left_text, color);
    }
}

// The user decides separately for the two places, so a window that was narrow for some time
// has the same sidebar as before.
#[derive(Debug, Clone, Copy)]
struct SidebarVisibility {
    is_shown_beside_content: bool,
    is_shown_in_place_of_content: bool,
}

impl Default for SidebarVisibility {
    fn default() -> Self {
        Self {
            is_shown_beside_content: true,
            is_shown_in_place_of_content: false,
        }
    }
}

impl SidebarVisibility {
    fn begin_frame(&mut self, ctx: &Context) {
        if WidthClass::of(ctx) != WidthClass::Narrow {
            self.is_shown_in_place_of_content = false;
        }
    }

    const fn hide_in_place_of_content(&mut self) {
        self.is_shown_in_place_of_content = false;
    }

    fn is_shown(self, ctx: &Context) -> bool {
        match WidthClass::of(ctx) {
            WidthClass::Narrow => self.is_shown_in_place_of_content,
            WidthClass::Medium | WidthClass::Wide => self.is_shown_beside_content,
        }
    }

    fn toggle(&mut self, ctx: &Context) {
        let is_shown = match WidthClass::of(ctx) {
            WidthClass::Narrow => &mut self.is_shown_in_place_of_content,
            WidthClass::Medium | WidthClass::Wide => &mut self.is_shown_beside_content,
        };
        *is_shown = !*is_shown;
    }
}

fn print_menu_errors(application: &str, menus: &[Menu]) {
    let outlines: Vec<MenuOutline> = menus.iter().map(Menu::outline).collect();
    for violation in menu_structure::violations(&outlines) {
        eprintln!("{application}: menu error: {violation}");
    }
}

#[derive(Clone, Default)]
struct FrameState {
    view: View,
    sidebar: SidebarVisibility,
    search: Option<CommandSearch>,
    /// The menus of the last frame.
    menus: Vec<Menu>,
    shown: Option<Shown>,
    /// The control that has the focus when no menu and no dialog is open.
    last_focus: Option<Id>,
    /// The areas changed in the last pass, which egui discarded. The next pass moves the
    /// focus if it is necessary, and it needs the value of `last_focus` from before.
    waits_for_next_pass: bool,
    /// The last control that was gone, so that the frame searched for a different one.
    /// The frame does not keep the title of the command search here.
    hidden_focus: Option<Id>,
    /// The first control that was gone since a page took the place of the document.
    document_focus: Option<Id>,
    /// A page opened, and none of its controls had the focus since then.
    needs_page_focus: bool,
}

impl FrameState {
    fn begin_frame<S>(&mut self, ctx: &Context, settings: &SettingsPage<S>) {
        self.focus.begin_frame(ctx);
        self.sidebar.begin_frame(ctx);
        let request: Option<GoBackRequest> = ctx.data_mut(|data| data.remove_temp(Id::NULL));
        // The application can remove its settings while the user sees them.
        let are_shown_settings_removed =
            self.view == View::Page(Page::Settings) && settings.disabled_reason().is_some();
        if request.is_some() || are_shown_settings_removed {
            self.go_back_to_document();
        }
        let request: Option<GoBackRequest> = ctx.data_mut(|data| data.remove_temp(Id::NULL));
        if request.is_some() {
            self.view = View::Document;
        }
    }

    fn sidebar_command(&self, ctx: &Context) -> SidebarCommandState {
        SidebarCommandState {
            is_on: self.sidebar.is_shown(ctx),
            disabled_reason: (self.view != View::Document)
                .then_some("This page has no sidebar. Press Back first."),
        }
    }

    fn run<S>(&mut self, ctx: &Context, command: FrameCommand, settings: &SettingsPage<S>) {
        match command {
            FrameCommand::OpenSettings => {
                // The shortcut also arrives when the item is disabled.
                if settings.disabled_reason().is_none() {
                    self.view = View::Page(Page::Settings);
                }
            }
            FrameCommand::OpenAbout => self.view = View::Page(Page::About),
            FrameCommand::ShowKeyboardShortcuts => {
                window::change_requests(ctx, |requests| requests.should_show_shortcut_sheet = true);
            }
            FrameCommand::Quit => {
                window::change_requests(ctx, |requests| requests.should_quit = true);
            }
            FrameCommand::ToggleSidebar => self.sidebar.toggle(ctx),
        }
    }

    fn publish_menus(&mut self, ctx: &Context, menus: Vec<Menu>) {
        window::change_requests(ctx, |requests| {
            requests.changed_commands = Some(menus::window_commands(&menus));
        });
        self.menus = menus;
    }

    /// Moves the focus if its control is gone, for example together with an area or with
    /// the menu row. The first of these controls that the window shows and that can get the
    /// focus gets it:
    ///
    /// 1. The control that was gone the last time.
    /// 2. After a page, the first control that was gone since the page took the place of
    ///    the document.
    /// 3. The first control of `new_area`.
    /// 4. The first control of `space`, which is the window without the menu row.
    ///
    /// If the control that is gone is the title of the command search, only the fourth one
    /// applies.
    ///
    /// The comment in the body gives the cases of a control that the program removes or
    /// adds itself, in which the function does not act.
    ///
    /// The first control of a page also gets the focus if no control has it and no control
    /// of the page had it since the page opened. If no control has the focus when the
    /// document takes the place of a page, the cases 2, 3, and 4 apply. Call this function
    /// after all areas of the frame.
    fn keep_focus(&mut self, ui: &Ui, shown: Shown, new_area: Rect, space: Rect) {
        let ctx = ui.ctx();
        let is_changed = self.shown.is_some_and(|last| last != shown);
        if is_changed && ctx.will_discard() {
            // The controls do not always have their final places in this pass. For example,
            // the user opens a different document from the sidebar of a narrow window. The
            // scroll view of the content then still has the offset of the old document, and
            // the first control can be outside the view.
            self.waits_for_next_pass = true;
            return;
        }
        let last_shown = self.shown.replace(shown);
        let last_page = last_shown.map_or(Page::Document, |last| last.page);
        if last_page != shown.page {
            self.needs_page_focus = shown.page != Page::Document;
            if last_page == Page::Document {
                self.document_focus = None;
            }
        }
        let widget_of =
            |control: Id| ctx.viewport(|viewport| viewport.this_pass.widgets.get(control).copied());
        let focused = ctx
            .memory(|memory| memory.focused())
            // A dialog can have the focus. The command search still has it in the frame in
            // which it closes.
            .filter(|control| {
                widget_of(*control).is_none_or(|widget| widget.layer_id == ui.layer_id())
            })
            .or(self.last_focus);
        if let Some(widget) = focused.and_then(widget_of) {
            // The menu row does not belong to the page.
            if widget.rect.top() >= space.top() {
                self.needs_page_focus = false;
            }
            return;
        }
        let is_shown_and_focusable =
            |control: &Id| widget_of(*control).is_some_and(|widget| can_have_focus(&widget));
        let target = match focused {
            Some(control) => {
                // When a menu, a dialog, or a visit to the menu row ends, the control from
                // before gets the focus back, but its area can be gone. If the areas did not
                // change, the frame does not act for a control that the program removes
                // itself in this frame, or for a new control that the program adds in the
                // next frame.
                let was_shown =
                    ctx.viewport(|viewport| viewport.prev_pass.widgets.get(control).is_some());
                let is_new = self.last_focus != Some(control);
                if !is_changed && (was_shown || is_new) {
                    return;
                }
                let document_focus = if shown.page == Page::Document {
                    self.document_focus.take()
                } else {
                    self.document_focus.get_or_insert(control);
                    None
                };
                if control == SearchTitle::id() {
                    // `Tab` moved the focus from the menu titles to the title of the command
                    // search, and the row disappeared. The first control below the row is
                    // the next one.
                    None
                } else {
                    [self.hidden_focus.replace(control), document_focus]
                        .into_iter()
                        .flatten()
                        .find(is_shown_and_focusable)
                        .or_else(|| first_control(ui, new_area))
                }
            }
            // The program can disable the control of the page with the focus. Then no
            // control has the focus when the document comes back.
            None if last_page != Page::Document && shown.page == Page::Document => self
                .document_focus
                .take()
                .filter(is_shown_and_focusable)
                .or_else(|| first_control(ui, new_area)),
            None if !self.needs_page_focus => return,
            None => first_control(ui, new_area),
        }
        .or_else(|| first_control(ui, space));
        // `begin_frame` does not read the focus while a menu or a dialog is open. Without
        // this value, each frame would move the focus again.
        self.last_focus = target;
        if let Some(target) = target {
            ctx.memory_mut(|memory| memory.request_focus(target));
            // The control is already on the screen without its focus ring. The change that
            // removed the old control can come without an event, for example a new size of
            // the window, and then egui does not draw the next frame itself.
            ctx.request_repaint();
        }
    }
}
