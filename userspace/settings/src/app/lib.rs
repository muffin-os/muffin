//! `docs/design/guidelines/customization.md` has the rules for the pages.

mod arguments;
mod menu_bar;
mod page;
mod row;
mod scroll;
mod section;
mod shortcuts;
mod store;
#[cfg(test)]
mod tests;
mod themes;

use std::io;
use std::path::PathBuf;
use std::sync::Arc;

pub use arguments::{ArgumentError, requested_setting};
use egui::{Context, Id, Rect, Ui, Vec2};
use menu_bar::{MoveCommand, MoveError, ZoneItem};
use muffin_settings::{Action, SETTINGS_PATH, Setting, SettingKey, Settings, ShortcutError};
use muffin_theme::{DEFAULT_ACCENT, Hue};
use muffin_ui::app::{AppFrame, Content, Menus, SidebarOutcome, WidthClass};
use muffin_ui::controls::dialog::{self, Answer, Dialog};
use muffin_ui::controls::list::{List, ListState, Row};
use muffin_ui::controls::menu::{Command, Menu};
use muffin_ui::controls::scrollbar::ScrollView;
use muffin_ui::style::Appearance;
use muffin_ui::theme_source::THEMES_DIR;
use muffin_ui::{probe, style};
use scroll::PageScroll;
use section::{PageSetting, Section};
use shortcuts::RefusedShortcut;
use store::{ApplyError, Reload, SetError, Store};
use themes::{Accent, Themes};

const RESET_COMMAND: &str = "reset";
const RESET_ALL_COMMAND: &str = "reset-all";
const CANNOT_RESET_REASON: &str = "This setting already has its default.";
const CANNOT_RESET_ALL_REASON: &str = "Each setting already has its default.";

#[derive(Debug, Clone)]
pub struct Files {
    pub settings_file: PathBuf,
    pub themes_directory: PathBuf,
}

impl Files {
    #[must_use]
    pub fn system() -> Self {
        Self {
            settings_file: SETTINGS_PATH.into(),
            themes_directory: THEMES_DIR.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RowId {
    Setting(PageSetting),
    ZoneItem(ZoneItem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PendingScroll {
    PageTop,
    RowToFocus(RowId),
    FocusedRow(RowId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MessagePlace {
    PageTop,
    Below(RowId),
}

enum ChangeProblem {
    RefusedShortcut(RefusedShortcut),
    NotApplied {
        error: ApplyError,
        place: MessagePlace,
    },
}

struct LastFrame {
    appearance: Arc<Appearance>,
    had_focus: bool,
}

pub struct SettingsApp {
    store: Store,
    themes: Themes,
    section: Section,
    section_list: ListState<Section>,
    last_sidebar_size: Option<Vec2>,
    pending_scroll: Option<PendingScroll>,
    page_scroll: PageScroll,
    reset_command_setting: Option<PageSetting>,
    move_command_item: Option<ZoneItem>,
    last_focused_row: Option<RowId>,
    last_change_problem: Option<ChangeProblem>,
    is_reset_dialog_open: bool,
    last_frame: Option<LastFrame>,
}

impl SettingsApp {
    /// The first page shows `opened_setting` and gives its control the focus.
    /// `announce_change` tells the other programs to read the files again. The application
    /// calls it after it stores a change, and after it finds a change in the settings file
    /// that no program announced.
    #[must_use]
    pub fn new(
        files: Files,
        opened_setting: Option<SettingKey>,
        announce_change: impl FnMut() -> io::Result<()> + 'static,
    ) -> Self {
        let store = Store::new(files.settings_file, announce_change);
        let themes = Themes::read(files.themes_directory, &store.settings().theme);
        let page_setting = opened_setting.map(PageSetting::Catalogue);
        Self {
            store,
            themes,
            section: opened_setting.map_or(Section::Appearance, Section::of),
            section_list: ListState::new(),
            last_sidebar_size: None,
            pending_scroll: page_setting
                .map(|setting| PendingScroll::RowToFocus(RowId::Setting(setting))),
            page_scroll: PageScroll::default(),
            reset_command_setting: page_setting,
            move_command_item: None,
            last_focused_row: None,
            last_change_problem: None,
            is_reset_dialog_open: false,
            last_frame: None,
        }
    }

    /// `ui` is the root `Ui` of the window.
    pub fn show(&mut self, ui: &mut Ui) {
        self.follow_other_programs(ui.ctx());
        let mut frame = AppFrame::new(self.menus(), Content::form(Self::show_page).scrollable())
            .title(self.section.label(), false)
            .sidebar(Self::show_section_list)
            .settings_disabled_reason("This window already shows the settings.");
        if WidthClass::of(ui.ctx()) == WidthClass::Narrow {
            // A narrow window hides the sidebar, and only a toolbar has the button that
            // shows it. Thus we give the frame an empty toolbar.
            frame = frame.toolbar(|_, _| {});
        }
        let output = frame.show(ui, self);
        if let Some(command) = &output.command {
            self.run_command(command.as_str());
        }
        if self.is_reset_dialog_open {
            self.show_reset_dialog(ui, output.area_below_menu_row);
        }
    }

    fn follow_other_programs(&mut self, ctx: &Context) {
        let appearance = style::appearance(ctx);
        let has_focus = ctx.input(|input| input.focused);
        let last_frame = self.last_frame.replace(LastFrame {
            appearance: Arc::clone(&appearance),
            had_focus: has_focus,
        });
        let Some(last_frame) = last_frame else {
            return;
        };
        let is_appearance_new = !Arc::ptr_eq(&last_frame.appearance, &appearance);
        // After a change of this program, the appearance has the old settings for some
        // frames. Thus only a new appearance can have a change of a different program.
        if is_appearance_new && appearance.settings != *self.store.settings() {
            self.store
                .take_announced_settings(appearance.settings.clone());
            self.last_change_problem = None;
        }
        // A file can change without a message, so we read the files again when the user
        // comes back to the window.
        let has_new_focus = has_focus && !last_frame.had_focus;
        if has_new_focus && self.store.reload() == Reload::SettingsChanged {
            let place = MessagePlace::PageTop;
            let error = self.store.announce().err();
            self.record_problem(error.map(|error| ChangeProblem::NotApplied { error, place }));
        }
        if is_appearance_new || has_new_focus {
            self.themes.reload(&self.store.settings().theme);
        }
    }

    fn menus(&self) -> Menus {
        let reset = match self.reset_command_setting {
            Some(setting) => {
                let reset = Command::new(RESET_COMMAND, format!("Reset \"{}\"", setting.name()));
                if self.can_reset(setting) {
                    reset
                } else {
                    reset.disabled(CANNOT_RESET_REASON)
                }
            }
            None => {
                Command::new(RESET_COMMAND, "Reset").disabled("Use a setting of the page first.")
            }
        };
        let mut reset_all = Command::new(RESET_ALL_COMMAND, "Reset all settings…");
        if *self.store.settings() == Settings::default() {
            reset_all = reset_all.disabled(CANNOT_RESET_ALL_REASON);
        }
        let menu = Menu::new("Setting", [reset.into(), reset_all.into()]);
        let moves = MoveCommand::ALL.map(|command| {
            let mut entry = Command::new(command.id(), command.label());
            entry.disabled_reason = match self.move_command_item {
                Some(item) => item
                    .move_error(self.store.settings(), command)
                    .map(MoveError::user_message),
                None => Some("Use an item of the menu bar first."),
            }
            .map(ToOwned::to_owned);
            entry.into()
        });
        Menus::new("Settings").document(menu).selection(moves)
    }

    fn run_command(&mut self, id: &str) {
        match id {
            RESET_COMMAND => {
                if let Some(setting) = self.reset_command_setting {
                    self.reset(setting);
                    let row = RowId::Setting(setting);
                    self.pending_scroll = Some(PendingScroll::RowToFocus(row));
                }
            }
            RESET_ALL_COMMAND => self.is_reset_dialog_open = true,
            _ => {
                if let (Some(command), Some(item)) =
                    (MoveCommand::from_id(id), self.move_command_item)
                    && let Ok(zone) = item.moved(self.store.settings(), command)
                {
                    let row = RowId::ZoneItem(item);
                    self.set(row, zone);
                    self.pending_scroll = Some(PendingScroll::RowToFocus(row));
                }
            }
        }
    }

    fn show_section_list(&mut self, ui: &mut Ui) -> SidebarOutcome {
        let id = Id::unique("sections");
        let rows = Section::ALL.map(|section| Row::new(section, section.label()));
        // A new size of the window or a new scale can move the open section out of the view.
        // The list scrolls to a section that we select.
        let size = ui.available_size();
        if self.last_sidebar_size.replace(size) != Some(size) {
            self.section_list.select(self.section);
        }
        let output = ScrollView::vertical("sections")
            .part_of(id)
            .show(ui, |ui| {
                List::new(id, &rows, "There are no sections.")
                    .single_selection()
                    .show(ui, &mut self.section_list)
            })
            .inner;
        for (section, place) in self.section_list.visible_rows() {
            probe::widget(ui.ctx(), &format!("section-{section:?}"), *place);
        }
        let selected = self.section_list.selected(&rows).next().copied();
        if let Some(section) = selected
            && section != self.section
        {
            self.open_section(section);
        }
        if output.response.has_focus() {
            self.last_focused_row = None;
            self.page_scroll.forget_tracked_control();
        }
        // In a narrow window, a press shows the page again, also a press on the section
        // that is already open. The arrow keys only select a section, so that the user can
        // go to a later one.
        let is_pressed =
            output.response.contains_pointer() && ui.input(|input| input.pointer.primary_pressed());
        if output.opened.is_some() || is_pressed {
            SidebarOutcome::ItemOpened
        } else {
            SidebarOutcome::NothingOpened
        }
    }

    fn open_section(&mut self, section: Section) {
        self.section = section;
        self.pending_scroll = Some(PendingScroll::PageTop);
        self.reset_command_setting = None;
        self.move_command_item = None;
        match &mut self.last_change_problem {
            Some(ChangeProblem::NotApplied { place, .. }) => *place = MessagePlace::PageTop,
            Some(ChangeProblem::RefusedShortcut(_)) => self.last_change_problem = None,
            None => {}
        }
    }

    fn show_reset_dialog(&mut self, ui: &Ui, area: Rect) {
        let dialog = Dialog::danger("Reset all settings?", "Reset")
            .text("Each setting gets its default again. The theme files stay on the disk.");
        let output = dialog.show(ui, area, |_| {});
        if let Some(shown) = output.shown() {
            probe::widget(ui.ctx(), "reset-all", shown.buttons.action.response.rect);
            probe::widget(ui.ctx(), "cancel", shown.buttons.cancel.response.rect);
        }
        match output.answer() {
            Some(Answer::Confirm) => {
                dialog::close(ui.ctx());
                self.is_reset_dialog_open = false;
                self.reset_all();
            }
            Some(Answer::Cancel) => self.is_reset_dialog_open = false,
            None => {}
        }
    }

    fn reset_all(&mut self) {
        // The dialog gives the focus back to the last control with the focus, so the user
        // sees a message at the row of that control.
        let place = self
            .last_focused_row
            .map_or(MessagePlace::PageTop, MessagePlace::Below);
        let error = self.store.reset_all().err();
        self.finish_change(error.map(|error| ChangeProblem::NotApplied { error, place }));
        self.page_scroll.show_tracked_control();
        self.themes.reload(&self.store.settings().theme);
    }

    fn can_reset(&self, setting: PageSetting) -> bool {
        match setting {
            // The selects still show a refused shortcut, and the settings file still has a
            // refused value. `Reset` removes them, also if the setting has its default.
            PageSetting::Catalogue(key) => {
                let has_refused_shortcut = matches!(
                    key,
                    SettingKey::Shortcut(action) if self.refused_shortcut(action).is_some()
                );
                has_refused_shortcut || self.store.differs_from_default(key)
            }
            PageSetting::Accent => self.accent() != Accent::Hue(DEFAULT_ACCENT),
        }
    }

    fn reset(&mut self, setting: PageSetting) {
        match setting {
            PageSetting::Catalogue(key) => self.set(RowId::Setting(setting), key.default_value()),
            PageSetting::Accent => self.set_accent(DEFAULT_ACCENT),
        }
    }

    fn refused_shortcut(&self, action: Action) -> Option<RefusedShortcut> {
        match self.last_change_problem {
            Some(ChangeProblem::RefusedShortcut(refused)) if refused.action == action => {
                Some(refused)
            }
            _ => None,
        }
    }

    fn set(&mut self, row: RowId, setting: Setting) {
        let key = setting.key();
        let problem = match (self.store.set(setting), key) {
            (Ok(()), _) => None,
            (Err(SetError::NotApplied(error)), _) => Some(ChangeProblem::NotApplied {
                error,
                place: MessagePlace::Below(row),
            }),
            (
                Err(SetError::RefusedShortcut(ShortcutError::Conflict { shortcut, owner })),
                SettingKey::Shortcut(action),
            ) => Some(ChangeProblem::RefusedShortcut(RefusedShortcut {
                action,
                shortcut,
                owner,
            })),
            (Err(SetError::RefusedShortcut(error)), _) => {
                unreachable!("the page has no option for {key} with this error: {error}")
            }
        };
        self.finish_change(problem);
    }

    fn finish_change(&mut self, problem: Option<ChangeProblem>) {
        self.page_scroll.set_has_new_message(problem.is_some());
        self.record_problem(problem);
    }

    fn record_problem(&mut self, problem: Option<ChangeProblem>) {
        if let Some(ChangeProblem::NotApplied { error, .. }) = &problem {
            println!("settings: {error}");
        }
        self.last_change_problem = problem;
    }

    fn accent(&self) -> Accent {
        self.themes.accent(&self.store.settings().theme)
    }

    fn set_accent(&mut self, accent: Hue) {
        let row = RowId::Setting(PageSetting::Accent);
        let selected = &self.store.settings().theme;
        match self.themes.write_custom(selected, accent) {
            Ok(name) => self.set(row, Setting::Theme(name)),
            Err(error) => self.finish_change(Some(ChangeProblem::NotApplied {
                error,
                place: MessagePlace::Below(row),
            })),
        }
        self.themes.reload(&self.store.settings().theme);
    }
}
