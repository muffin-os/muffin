use std::borrow::Cow;
use std::path::PathBuf;
use std::time::Duration;

use egui::{Context, Event, Id, Key, PointerButton, Rect, Sense, Ui, UiBuilder};
use egui_muffin::{Anchor, Bounds, Placement, Snapshot, WindowId};
use muffin_theme::Length;
use muffin_ui::audit::{self, Record};
use muffin_ui::controls::menu::{Command, menu_below};
use muffin_ui::controls::progress_bar::{Progress, ProgressBar, Work};
use muffin_ui::controls::text_input::{LabelPlace, Size, TextInput};
use muffin_ui::keys::OwnKeys;
use muffin_ui::probe;
use muffin_ui::states::{Interaction, State};
use muffin_ui::style::{self, Appearance};
use muffin_ui::writing::TextKind;

use self::cursor::{CursorPosition, CursorState};
use self::results::ResultList;
use crate::applications::{Application, SETTINGS_APP_ID};
use crate::files::FileSearch;
use crate::recent::{RecentItem, RecentItems};
use crate::search::{Query, Sources, Target};
use crate::view::{self, Layout, RowState};

mod cursor;
mod results;

pub const PROGRAM_NAME: &str = "launcher";

const NOTHING_FOUND: &str = "Nothing matches the search.";

const FILE_POLL_INTERVAL: Duration = Duration::from_millis(16);

const TOP_MARGIN_PERCENT: u32 = 20;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Close,
    StartProgram {
        program: String,
        arguments: Vec<String>,
    },
    FocusWindow(WindowId),
    CloseWindow(WindowId),
    RunCommand {
        window: WindowId,
        command_id: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MenuEffect {
    OpenCurrentResult,
    FocusWindow(WindowId),
    CloseWindow(WindowId),
    CopyCalculation { text: String },
    RemoveRecentItem(RecentItem),
}

struct MenuAction<'a> {
    id: Cow<'static, str>,
    label: String,
    effect_or_disabled_reason: Result<MenuEffect, &'a str>,
}

impl<'a> MenuAction<'a> {
    fn new(
        id: impl Into<Cow<'static, str>>,
        label: impl Into<String>,
        effect_or_disabled_reason: Result<MenuEffect, &'a str>,
    ) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
            effect_or_disabled_reason,
        }
    }

    fn command(&self) -> Command {
        let command = Command::new(self.id.clone(), self.label.as_str());
        match self.effect_or_disabled_reason {
            Ok(_) => command,
            Err(reason) => command.disabled(reason),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UserCommand {
    OpenCurrentResult,
    ShowActions,
    Close,
}

/// A closed launcher has the results for the next opening, so its surface already has the
/// correct height when the user opens it.
pub struct Launcher {
    screen_size_px: (u32, u32),
    file_search_root: PathBuf,
    sources: Sources,
    results: ResultList,
    needs_search: bool,
    session: Option<Session>,
}

struct Session {
    input: String,
    searched_input: String,
    file_search: FileSearch,
    file_search_work: Work,
    has_had_focus: bool,
    stage: Stage,
}

enum Stage {
    Results(ResultsInteraction),
    ActionsMenu { target: Target },
    Finished(Action),
}

impl Default for Stage {
    fn default() -> Self {
        Self::Results(ResultsInteraction::default())
    }
}

#[derive(Default)]
struct ResultsInteraction {
    cursor: CursorState,
    target_under_mouse_press: Option<Target>,
    target_under_enter_press: Option<Target>,
}

impl ResultsInteraction {
    fn is_pressed(&self, layout: &Layout, row_index: usize, target: &Target) -> bool {
        let cursor_position = self.cursor.position_on_surface();
        let row_index_below_cursor =
            cursor_position.and_then(|position| layout.row_index_at(position));
        // A release of the mouse button outside the result does not open it, so the result is not
        // pressed while the cursor is outside.
        self.target_under_enter_press.as_ref() == Some(target)
            || self.target_under_mouse_press.as_ref() == Some(target)
                && row_index_below_cursor == Some(row_index)
    }
}

/// The place of the cursor in one frame.
#[derive(Debug, Clone, Copy)]
struct Cursor {
    /// The place on the launcher in points.
    in_launcher: Pos2,
    on_screen_px: Pos2,
}

impl Cursor {
    fn new(input: &InputState, in_launcher: Pos2) -> Self {
        let origin = input
            .viewport()
            .inner_rect
            .map_or(Pos2::ZERO, |place| place.min);
        Self {
            input: String::new(),
            searched_input: String::new(),
            file_search,
            file_search_work: Work::start(ctx),
            has_had_focus: false,
            stage: Stage::default(),
        }
    }

    /// Tells if the user moved the mouse after `last`.
    fn is_moved_from(self, last: Self) -> bool {
        // The compositor also sends a position when a surface appears, goes away, or changes
        // its place below a cursor that rests. The place on the screen is then the same. A
        // smaller difference than one half of a display pixel is an error of the rounding.
        self.on_screen_px.distance(last.on_screen_px) > 0.5
    }

    fn searched_query(&self) -> Query<'_> {
        Query::new(&self.searched_input)
    }

    fn has_new_input(&self) -> bool {
        self.searched_input != self.input
    }

    fn mark_input_as_searched(&mut self) {
        self.searched_input.clone_from(&self.input);
    }

    fn is_searching_files(&self) -> bool {
        self.query().includes_files() && !self.file_search.is_complete()
    }

    const fn has_open_actions(&self) -> bool {
        matches!(self.stage, Stage::ActionsMenu { .. })
    }

    fn is_pressed(&self, layout: &Layout, row_index: usize, target: &Target) -> bool {
        match &self.stage {
            Stage::Results(interaction) => interaction.is_pressed(layout, row_index, target),
            Stage::ActionsMenu { .. } | Stage::Finished(_) => false,
        }
    }

    fn look_focused_until_first_focus(&mut self, ctx: &Context) {
        // The compositor gives the keyboard to the launcher only after its first frame is on the
        // screen. If the first frames had the look without the focus, the colors of the launcher
        // would change immediately after it appears.
        ctx.input_mut(|input| {
            self.has_had_focus |= input.focused;
            input.focused |= !self.has_had_focus;
        });
    }
}

impl Launcher {
    #[must_use]
    pub fn new(
        screen_size_px: (u32, u32),
        file_search_root: impl Into<PathBuf>,
        snapshot: Snapshot,
        recent_items: RecentItems,
    ) -> Self {
        Self {
            screen_size_px,
            file_search_root: file_search_root.into(),
            sources: Sources {
                applications: Vec::new(),
                snapshot,
                recent_items,
            },
            results: ResultList::default(),
            needs_search: true,
            session: None,
        }
    }

    pub fn set_applications(&mut self, applications: Vec<Application>) {
        if self.sources.applications != applications {
            self.sources.applications = applications;
            self.needs_search = true;
        }
    }

    pub fn set_snapshot(&mut self, snapshot: &Snapshot) {
        if self.sources.snapshot != *snapshot {
            self.sources.snapshot.clone_from(snapshot);
            self.needs_search = true;
        }
    }

    #[must_use]
    pub const fn is_open(&self) -> bool {
        self.session.is_some()
    }

    /// Opens the launcher with an empty input, and starts a thread that searches for files.
    pub fn open(&mut self, ctx: &Context) {
        self.open_with(FileSearch::start(self.file_search_root.clone()), ctx);
    }

    fn open_with(&mut self, file_search: FileSearch, ctx: &Context) {
        self.session = Some(Session::new(file_search, ctx));
        self.needs_search = true;
    }

    pub fn close(&mut self, appearance: &Appearance) {
        self.session = None;
        self.needs_search = true;
        self.search_for_next_opening(appearance);
    }

    /// Returns the text for the file at [`RECENT_ITEMS_PATH`](crate::recent::RECENT_ITEMS_PATH)
    /// if the items changed after the last call.
    pub fn take_unsaved_recent_items(&mut self) -> Option<String> {
        self.sources.recent_items.take_unsaved_text()
    }

    #[must_use]
    pub fn placement(&self, appearance: &Appearance) -> Placement {
        let (screen_width, screen_height) = self.screen_size_px;
        let margins = appearance.display_pixels(Length::Space32);
        let width = appearance.display_pixels(Length::SizeLauncherWidth);
        let height_points = Layout::surface_height(appearance, self.row_count());
        Placement {
            bounds: Bounds::Screen {
                exclusive_zone: None,
            },
            horizontal: Anchor::Center {
                length: width.min(screen_width.saturating_sub(margins)),
            },
            // The compositor moves the launcher up when it does not fit below this place.
            vertical: Anchor::Start {
                margin: screen_height * TOP_MARGIN_PERCENT / 100,
                length: (height_points * appearance.scale().factor()).round() as u32,
            },
        }
    }

    fn row_count(&self) -> usize {
        // A search without a result needs a row for its message. The row is also there while the
        // file search runs, so the height does not change when that search ends.
        let has_message_row = self
            .session
            .as_ref()
            .is_some_and(|session| !session.searched_query().is_for_recent_items());
        self.results.len().max(usize::from(has_message_row))
    }

    pub fn receive_files(&mut self) {
        if let Some(session) = &mut self.session {
            let has_new_files = !session.file_search.receive_new_paths().is_empty();
            self.needs_search |= has_new_files;
        }
    }

    /// Runs one pass. If the pass changes [`Self::placement`], the program must run a second pass
    /// without events in the new place. A closed launcher shows nothing.
    pub fn ui(&mut self, ui: &mut Ui) -> Option<Action> {
        let appearance = style::appearance(ui.ctx());
        let Some(mut session) = self.session.take() else {
            self.search_for_next_opening(&appearance);
            return None;
        };
        open.look_focused_until_first_focus(&ctx);

        // egui rounds the size of the surface to a part of a point.
        let surface = appearance.scale().round_rect(ctx.content_rect());
        let layout = Layout::new(&appearance, surface);
        view::paint_surface(ui.painter(), &layout);
        // An open menu has the keyboard, and a press closes only the menu.
        let has_menu = self.open.as_ref()?.shows_actions_of.is_some();
        let key = if has_menu { None } else { self.take_keys(ui) };
        // `egui_muffin` makes each key the first event of its frame. A move of the mouse in the
        // same frame comes later, so the key acts on the result that was the current one before
        // it.
        let mut action = match key {
            Some(KeyAction::Close) => Some(Action::Close),
            Some(KeyAction::Open) => self.open_current(&ctx),
            Some(KeyAction::ShowActions) | None => None,
        };
        let opens_menu = key == Some(KeyAction::ShowActions) && self.has_actions();
        let is_released_on_result = if has_menu || opens_menu || action.is_some() {
            // An action closes the launcher. While a menu is open, the launcher does not follow
            // the cursor. Thus the place that it knows is old when the menu closes.
            self.open.as_mut()?.cursor = CursorState::Unknown;
            false
        } else {
            self.apply_mouse(ui, &appearance, &layout)
        };
        if is_released_on_result {
            action = action.or_else(|| self.open_current(&ctx));
        }

        self.show_input(ui, &appearance, &layout, has_menu);
        self.search(&appearance);
        self.show_results(ui, &appearance, &layout);
        let input = &self.open.as_ref()?.input;
        let shows_first_characters = Query::new(input).is_for_recent_items();
        view::show_hints(ui, &layout, shows_first_characters);
        view::paint_border(ui.painter(), &layout);
        probe::widget(&ctx, NAME, surface);

        let effect = self.show_actions(ui, &layout, opens_menu);
        action.or_else(|| self.apply(effect?, &ctx))
    }

    fn sources(&self) -> Sources<'_> {
        Sources {
            applications: &self.applications,
            snapshot: &self.snapshot,
            recent_items: &self.recent_items,
            files: self.open.as_ref().map_or(&[], |open| &open.files),
        }
    }

    fn current_result(&self) -> Option<&SearchResult> {
        self.results.get(self.current_index)
    }

    /// Tells if the current result has a menu with actions. A file has none.
    fn has_actions(&self) -> bool {
        self.current_result()
            .is_some_and(|result| !matches!(result.target, Target::File(_)))
    }

    /// The number of rows between the input and the hint row. A text without a result has
    /// one row. The row has a message, but not while the file search can still find a result.
    fn row_count(&self) -> usize {
        // A search without a result needs a row for its message. The row is also there while the
        // file search runs, so the height does not change when that search ends.
        let has_message_row = self
            .session
            .as_ref()
            .is_some_and(|session| !Query::new(&session.searched_input).is_for_recent_items());
        self.results.len().max(usize::from(has_message_row))
    }

    /// Adds the files that the file search found since the last call. While the search runs, the
    /// function asks egui for a later frame.
    pub fn receive_files(&mut self, ctx: &Context) {
        let Some(session) = &mut self.session else {
            return;
        };
        let new_file_count = session.file_search.receive_new_paths();
        self.needs_search |= new_file_count > 0;
        if !session.file_search.is_complete() {
            ctx.request_repaint_after(FILE_POLL_INTERVAL);
        }
    }

    /// Runs one pass. If the pass changes [`Self::placement`], the program must run a second pass
    /// without events in the new place. A closed launcher shows nothing.
    pub fn ui(&mut self, ui: &mut Ui) {
        let Some(mut session) = self.session.take() else {
            self.search_for_next_opening(&style::appearance(ui.ctx()));
            return;
        };
        let action = self.show_session(ui, &appearance, &mut session);
        self.session = Some(session);
    }

    pub fn close_if_action_chosen(&mut self, appearance: &Appearance) -> Option<Action> {
        let session = self.session.take()?;
        if let Stage::Finished(action) = session.stage {
            self.close(appearance);
            Some(action)
        } else {
            self.session = Some(session);
            None
        }
    }

    fn show_session(&mut self, ui: &mut Ui, session: &mut Session) {
        let ctx = ui.ctx().clone();
        let appearance = style::appearance(&ctx);
        session.look_focused_until_first_focus(&ctx);

        // egui rounds the size of the surface to a part of a point, which is not a full number of
        // display pixels at each scale.
        let surface = appearance.scale().round_rect(ctx.content_rect());
        let layout = Layout::new(&appearance, surface);
        view::paint_fill_and_lines(ui.painter(), &layout);

        let had_open_actions = session.has_open_actions();
        self.apply_events(ui, &layout, session);
        let opens_actions = session.has_open_actions() && !had_open_actions;

        if !session.file_search.is_complete() {
            ctx.request_repaint_after(FILE_POLL_INTERVAL);
        }
        show_input(ui, &layout, session);
        self.search(&appearance, session);
        self.show_results(ui, &layout, session);
        view::show_hints(ui, &layout, session.query().is_for_recent_items());
        view::paint_border(ui.painter(), &layout);
        probe::widget(&ctx, PROGRAM_NAME, surface);

        self.show_actions(ui, &layout, session, opens_actions);
    }

    fn apply_events(&mut self, ui: &Ui, layout: &Layout, session: &mut Session) {
        // An open menu has the keyboard, and a press closes only the menu. We do not see a move or
        // a release while the menu is open, so its stage has no cursor and no presses.
        let Stage::Results(interaction) = &mut session.stage else {
            return;
        };
        // `egui_muffin` makes each key the first event of its frame. A move of the mouse in the
        // same frame comes later, so the key acts on the result that was the current one before it.
        let next_stage = self
            .apply_keys(ui, interaction)
            .and_then(|command| self.run_user_command(command, ui.ctx()))
            .or_else(|| {
                let command = self.apply_mouse(ui, layout, interaction)?;
                self.run_user_command(command, ui.ctx())
            });
        if let Some(stage) = next_stage {
            session.stage = stage;
        }
    }

    fn run_user_command(&mut self, command: UserCommand, ctx: &Context) -> Option<Stage> {
        match command {
            UserCommand::OpenCurrentResult => self.open_current_result(ctx).map(Stage::Finished),
            UserCommand::ShowActions => {
                let target = &self.results.current()?.target;
                target.has_actions().then(|| Stage::ActionsMenu {
                    target: target.clone(),
                })
            }
            UserCommand::Close => Some(Stage::Finished(Action::Close)),
        }
    }

    fn max_result_count(&self, appearance: &Appearance) -> usize {
        let screen_height = self.screen_size_px.1 as f32 / appearance.scale().factor();
        let count_on_screen = Layout::max_row_count(appearance, screen_height).max(1);
        count_on_screen.min(appearance.settings.max_launcher_results.get() as usize)
    }

    fn are_results_outdated(&self, max_count: usize) -> bool {
        self.needs_search || self.results.max_count() != max_count
    }

    fn search_for_next_opening(&mut self, appearance: &Appearance) {
        let max_count = self.max_result_count(appearance);
        if self.are_results_outdated(max_count) {
            let found = self.sources.search(Query::RecentItems, &[]);
            self.results.replace(found, max_count);
            self.needs_search = false;
        }
    }

    fn search(&mut self, appearance: &Appearance, session: &mut Session) {
        let max_count = self.max_result_count(appearance);
        let has_new_input = session.has_new_input();
        if !has_new_input && !self.are_results_outdated(max_count) {
            return;
        }
        let file_paths = session.file_search.found_paths();
        let found = self.sources.search(session.query(), file_paths);
        if has_new_input {
            self.results.replace(found, max_count);
            session.mark_input_as_searched();
        } else {
            // The user already sees the results for this input. A file that the search finds late
            // must not move the result that the user is about to open.
            self.results
                .update_keeping_order_and_current(found, max_count);
        }
        self.needs_search = false;
    }

    fn apply_keys(&mut self, ui: &Ui, interaction: &mut ResultsInteraction) -> Option<UserCommand> {
        let mut command = None;
        ui.input_mut(|input| {
            input.events.retain(|event| match event {
                Event::WindowFocused(_) => {
                    interaction.target_under_enter_press = None;
                    true
                }
                Event::Key {
                    key: Key::Enter,
                    pressed: false,
                    ..
                } => {
                    let pressed_target = interaction.target_under_enter_press.take();
                    if pressed_target.is_some_and(|target| self.is_current_target(&target)) {
                        command = Some(UserCommand::OpenCurrentResult);
                    }
                    true
                }
                Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } if modifiers.is_none() => {
                    match key {
                        Key::ArrowDown => self.results.select_next(),
                        Key::ArrowUp => self.results.select_previous(),
                        Key::Enter | Key::Tab | Key::Escape if *repeat => {}
                        Key::Enter => {
                            let current = self.results.current();
                            interaction.target_under_enter_press =
                                current.map(|result| result.target.clone());
                        }
                        Key::Tab => command = Some(UserCommand::ShowActions),
                        Key::Escape => command = Some(UserCommand::Close),
                        _ => return true,
                    }
                    false
                }
                _ => true,
            });
        });
        command
    }

    fn is_current_target(&self, target: &Target) -> bool {
        self.results
            .current()
            .is_some_and(|result| result.target == *target)
    }

    fn apply_mouse(
        &mut self,
        ui: &Ui,
        layout: &Layout,
        interaction: &mut ResultsInteraction,
    ) -> Option<UserCommand> {
        ui.input(|input| {
            // After the frame, the cursor is at the last position. The positions before it can be
            // on other results, and they select nothing.
            let mut last_position = None;
            for event in &input.events {
                match *event {
                    Event::PointerMoved(position) => last_position = Some(position),
                    Event::PointerGone => {
                        open.cursor = None;
                        last_position = None;
                    }
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        ..
                    } => {
                        last_position = None;
                        open.cursor = Some(Cursor::new(input, pos));
                        let row = layout.row_at(appearance, pos);
                        let result = row.and_then(|row| self.results.get(row));
                        let target = result.map(|result| &result.target);
                        if pressed {
                            open.pressed = target.cloned();
                        } else {
                            let last = open.pressed.take();
                            is_released_on_result |= last.is_some() && last.as_ref() == target;
                        }
                        if let (true, Some(row), Some(_)) = (pressed, row, target) {
                            self.current_index = row;
                        }
                    }
                    _ => {}
                }
            }
            if let Some(position) = last_position {
                let cursor = Cursor::new(input, position);
                let last = open.cursor.replace(cursor);
                if last.is_some_and(|last| cursor.is_moved_from(last))
                    && let Some(row) = layout.row_at(appearance, position)
                    && row < self.results.len()
                {
                    self.results.select(row_index);
                }
                interaction.cursor = CursorState::OnLauncher(position);
            }
            command
        })
    }

    fn apply_primary_button(
        &mut self,
        row_index: Option<usize>,
        is_pressed: bool,
        interaction: &mut ResultsInteraction,
    ) -> Option<UserCommand> {
        let result = row_index.and_then(|index| self.results.get(index));
        let target = result.map(|result| result.target.clone());
        if is_pressed {
            interaction.target_under_mouse_press = target;
            if let Some(index) = row_index {
                self.results.select(index);
            }
            return None;
        }
        let pressed_target = interaction.target_under_mouse_press.take();
        (pressed_target.is_some() && pressed_target == target)
            .then_some(UserCommand::OpenCurrentResult)
    }

    fn show_results(&self, ui: &mut Ui, layout: &Layout, session: &Session) {
        let ctx = ui.ctx().clone();
        let painter = ui.painter_at(layout.results());
        let hovered = open
            .cursor
            .and_then(|cursor| layout.row_at(appearance, cursor.in_launcher));
        for (index, result) in self.results.iter().enumerate() {
            let target = &result.target;
            let state = if self.results.current_index() != Some(index) {
                RowState::Default
            } else if target.has_actions() && session.is_pressed(layout, index, target) {
                RowState::Pressed
            } else {
                RowState::Current
            };
            view::paint_result(&painter, layout, index, result, state);
            audit::record(&ctx, || Record::Control(result.into()));
        }

        if session.is_searching_files() {
            let mut place = ui.new_child(
                UiBuilder::new()
                    .scope_id(Id::unique("file search"))
                    .max_rect(layout.space_below_rows()),
            );
            let bar = ProgressBar::new("Search the files", Progress::Unknown);
            if let Some(bar) = session.file_search_work.show(&mut place, bar) {
                probe::widget(&ctx, "progress", bar.response.rect);
            }
        } else if self.results.is_empty() && !session.query().is_for_recent_items() {
            view::paint_message(&painter, layout, NOTHING_FOUND);
            audit::record(&ctx, || Record::Label {
                kind: TextKind::Message,
                text: NOTHING_FOUND.to_owned(),
            });
        }
    }

    /// Shows the menu with the actions of the current result while it is open.
    fn show_actions(&mut self, ui: &Ui, layout: &Layout, is_requested: bool) -> Option<Effect> {
        let target = self.current_result().map(|result| result.target.clone());
        let last = self.open.as_mut()?.shows_actions_of.take();
        let target = target.filter(|target| {
            let is_possible = !matches!(target, Target::File(_));
            is_possible && (is_requested || last.as_ref() == Some(target))
        })?;
        let row = layout.row(self.current_index).intersect(layout.results());
        let actions = self.actions();
        let sources = self.sources();
        for window in sources.all_windows() {
            audit::add_name(ui.ctx(), &sources.window_name(window));
        }
        for window in self.sources.all_windows() {
            audit::add_name(ui.ctx(), self.sources.window_name(window));
        }
        let row = layout.row(row_index);
        let opener = menu_opener(ui, row.intersect(layout.results), is_opening);
        let actions = self.actions(session.query());
        let menu = menu_below(ui, &opener, "actions", || {
            let commands = actions.iter().map(MenuAction::command);
            commands.map(Into::into).collect()
        });
        if menu.is_open() {
            return;
        }
        let effect = menu.selected_command().and_then(|command_id| {
            let mut actions = actions.into_iter();
            let selected = actions.find(|action| action.id == command_id.as_str())?;
            selected.effect_or_disabled_reason.ok()
        });
        let action = effect.and_then(|effect| self.apply_menu_effect(effect, ui.ctx()));
        session.stage = action.map_or_else(Stage::default, Stage::Finished);
    }

    fn actions(&self, query: Query) -> Vec<MenuAction<'_>> {
        let Some(result) = self.results.current() else {
            return Vec::new();
        };
        let open = |label: &str| {
            let effect_or_disabled_reason = match result.disabled_reason() {
                Some(reason) => Err(reason),
                None => Ok(MenuEffect::OpenCurrentResult),
            };
            MenuAction::new("open", label, effect_or_disabled_reason)
        };
        let mut actions = match &result.target {
            Target::Application { app_id } => {
                let windows = self.sources.all_windows();
                let windows = windows.filter(|window| window.app_id == *app_id);
                let focus_windows = windows.map(|window| {
                    let id = format!("window-{}", window.id.0);
                    let label = format!("Go to \"{}\"", self.sources.window_name(window));
                    MenuAction::new(id, label, Ok(MenuEffect::FocusWindow(window.id)))
                });
                [open("Open the application")]
                    .into_iter()
                    .chain(focus_windows)
                    .collect()
            }
            Target::Window(id) => vec![
                open("Go to the window"),
                MenuAction::new(
                    "close",
                    "Close the window",
                    Ok(MenuEffect::CloseWindow(*id)),
                ),
            ],
            Target::Command { .. } => vec![open("Run the command")],
            Target::Setting(_) => vec![open("Open the setting")],
            Target::Calculation(calculation) => {
                let copy = match calculation {
                    Ok(number) => Ok(MenuEffect::CopyCalculation {
                        text: format!("{} = {number}", query.text_without_prefix()),
                    }),
                    Err(error) => Err(error.reason()),
                };
                vec![
                    open("Copy the result"),
                    MenuAction::new("copy-calculation", "Copy the calculation", copy),
                ]
            }
            Target::File { .. } => Vec::new(),
        };
        if query.is_for_recent_items()
            && let Some(item) = self.sources.recent_item(&result.target)
        {
            actions.push(MenuAction::new(
                "forget",
                "Remove from the recent items",
                Ok(MenuEffect::RemoveRecentItem(item)),
            ));
        }
        actions
    }

    fn open_current_result(&mut self, ctx: &Context) -> Option<Action> {
        let result = self.results.current()?;
        let action = match &result.target {
            Target::Calculation(Ok(number)) => {
                ctx.copy_text(number.to_string());
                Action::Close
            }
            Target::Calculation(Err(_)) | Target::File { .. } => return None,
            _ if result.disabled_reason().is_some() => return None,
            Target::Application { app_id } => Action::StartProgram {
                program: self.sources.application(app_id)?.program.clone(),
                arguments: Vec::new(),
            },
            Target::Window(id) => Action::FocusWindow(*id),
            Target::Command { window, command_id } => Action::RunCommand {
                window: *window,
                command_id: command_id.clone(),
            },
            Target::Setting(key) => Action::StartProgram {
                program: self.sources.application(SETTINGS_APP_ID)?.program.clone(),
                arguments: vec!["--setting".to_owned(), key.to_string()],
            },
        };
        if let Some(item) = self.sources.recent_item(&result.target) {
            self.sources.recent_items.add_newest(item);
        }
        Some(action)
    }

    fn apply_menu_effect(&mut self, effect: MenuEffect, ctx: &Context) -> Option<Action> {
        match effect {
            MenuEffect::OpenCurrentResult => self.open_current_result(ctx),
            MenuEffect::FocusWindow(id) => {
                let item = RecentItem::Window(id);
                self.sources.recent_items.add_newest(item);
                Some(Action::FocusWindow(id))
            }
            MenuEffect::CloseWindow(id) => Some(Action::CloseWindow(id)),
            MenuEffect::CopyCalculation { text } => {
                ctx.copy_text(text);
                Some(Action::Close)
            }
            MenuEffect::RemoveRecentItem(item) => {
                self.sources.recent_items.remove(&item);
                self.needs_search = true;
                ctx.request_repaint();
                None
            }
        }
    }
}

fn show_input(ui: &mut Ui, layout: &Layout, session: &mut Session) {
    let mut place = ui.new_child(
        UiBuilder::new()
            .scope_id(Id::unique("launcher input"))
            .max_rect(layout.input),
    );
    let output = TextInput::new("Search", &mut session.input)
        .size(Size::Launcher)
        .search()
        .label_place(LabelPlace::Hidden)
        .width(layout.input.width())
        .without_frame()
        .keep_text_after_esc()
        .own_keys(OwnKeys {
            uses_enter: true,
            uses_tab: true,
        })
        .show(&mut place);
    // The input must always have the focus, but a press at a different place takes it away.
    if !output.has_focus() && !session.has_open_actions() {
        output.response.request_focus();
    }
    let ctx = ui.ctx();
    probe::widget(ctx, "input", output.rect);
    if let Some(icon) = output.icon {
        probe::widget(ctx, "input-icon", icon);
    }
    if let Some(caret) = output.caret {
        probe::widget(ctx, "input-caret", caret);
    }
}

// We make this interaction ourselves, because the row is not a control: the input always has the
// focus.
fn menu_opener(ui: &Ui, row: Rect, is_activated: bool) -> Interaction {
    Interaction {
        response: ui.interact(row, Id::unique("actions"), Sense::hover()),
        state: State::Default,
        is_activated,
        has_focus: false,
        arrival: None,
    }
}

#[cfg(test)]
mod tests;
