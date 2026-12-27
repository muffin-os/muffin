use std::borrow::Cow;

use egui::{Id, Rect, Response, Ui, Vec2};
use muffin_settings::{
    Action, Choice, Key, MenuBarItem, Modifiers, NamedKey, Setting, SettingKey, SettingKind,
    Settings, SliderStep,
};
use muffin_theme::{Hue, Length, TextStyle};
use muffin_ui::controls::button::{Button, DisabledReason};
use muffin_ui::controls::select::{self, Select, SelectOption};
use muffin_ui::controls::slider::Slider;
use muffin_ui::controls::toggle::Toggle;
use muffin_ui::states::Interaction;
use muffin_ui::{audit, format, probe, style};

use crate::menu_bar::{MoveCommand, MoveError, Zone, ZoneItem};
use crate::row::{self, ControlWidths, LabelPlace, RowLayout};
use crate::section::{PageSetting, Section};
use crate::shortcuts::{self, KEY_OPTIONS};
use crate::themes::{Accent, ThemeChoice};
use crate::{CANNOT_RESET_REASON, ChangeProblem, MessagePlace, PendingScroll, RowId, SettingsApp};

// The design gives no widths for a list of settings, so we chose these. In a wide window,
// the largest width of the page keeps each control near its label.
pub const MAX_PAGE_WIDTH: u16 = 640;
pub const CONTROL_WIDTH: u16 = 212;
pub const SHORTCUT_SELECT_WIDTH: u16 = 120;
pub const MOVE_BUTTON_WIDTH: u16 = 104;
pub const RESET_BUTTON_WIDTH: u16 = 64;

const CONTROL_AND_RESET_WIDTHS: [u16; 2] = [CONTROL_WIDTH, RESET_BUTTON_WIDTH];
const SHORTCUT_SELECTS_AND_RESET_WIDTHS: [u16; 3] = [
    SHORTCUT_SELECT_WIDTH,
    SHORTCUT_SELECT_WIDTH,
    RESET_BUTTON_WIDTH,
];
const MOVE_BUTTONS: ControlWidths<2> = ControlWidths {
    preferred: [MOVE_BUTTON_WIDTH; 2],
    min_first_width: MOVE_BUTTON_WIDTH as f32,
};
const ONLY_RESET: ControlWidths<1> = ControlWidths {
    preferred: [RESET_BUTTON_WIDTH],
    min_first_width: RESET_BUTTON_WIDTH as f32,
};

const REFUSED_THEME_REASON: &str = "The system refuses this theme. The page shows the reasons.";

#[derive(Clone, Copy)]
struct LabelPlaces {
    settings: LabelPlace,
    shortcuts: LabelPlace,
    menu_bar_items: LabelPlace,
}

impl LabelPlaces {
    fn of(ui: &Ui, section: Section) -> Self {
        let (shortcuts, settings): (Vec<_>, Vec<_>) = section
            .keys()
            .partition(|key| matches!(key, SettingKey::Shortcut(_)));
        let label_widths = |keys: Vec<SettingKey>| {
            keys.into_iter()
                .map(move |key| row::label_width(ui, &row_label(key)))
        };
        let toggle_widths = MenuBarItem::ALL
            .iter()
            .map(|item| Toggle::new(item.label()).width_with_full_label(ui));
        Self {
            settings: LabelPlace::for_group(ui, label_widths(settings), CONTROL_AND_RESET_WIDTHS),
            shortcuts: LabelPlace::for_group(
                ui,
                label_widths(shortcuts),
                SHORTCUT_SELECTS_AND_RESET_WIDTHS,
            ),
            menu_bar_items: LabelPlace::for_group(ui, toggle_widths, MOVE_BUTTONS.preferred),
        }
    }
}

pub fn row_label(key: SettingKey) -> Cow<'static, str> {
    match key {
        // The title above a group of shortcuts already says that they are shortcuts.
        SettingKey::Shortcut(action) => action.label(),
        _ => key.name(),
    }
}

struct SettingRow {
    setting: PageSetting,
    rect: Rect,
    reset_place: Rect,
    control: Response,
}

impl SettingRow {
    fn show_with_label(
        ui: &mut Ui,
        setting: PageSetting,
        min_control_width: f32,
        label_place: LabelPlace,
        show_control: impl FnOnce(&mut Ui) -> Response,
    ) -> Self {
        let widths = ControlWidths {
            preferred: CONTROL_AND_RESET_WIDTHS,
            min_first_width: min_control_width,
        };
        let layout = RowLayout::allocate(ui, widths, label_place);
        layout.show_label(ui, &setting.name(), TextStyle::Body);
        let [control_place, reset_place] = layout.controls;
        let control = show_setting_control(ui, setting, control_place, show_control);
        Self {
            setting,
            rect: layout.rect,
            reset_place,
            control,
        }
    }

    fn show_select<T: PartialEq + Clone>(
        ui: &mut Ui,
        setting: PageSetting,
        options: &[SelectOption<'_, T>],
        selected: &mut T,
        label_place: LabelPlace,
    ) -> Self {
        let min_width = select::min_width(ui);
        Self::show_with_label(ui, setting, min_width, label_place, |ui| {
            Select::new(&setting.name(), options).show(ui, selected)
        })
    }

    fn show_toggle(ui: &mut Ui, setting: PageSetting, is_on: &mut bool) -> Self {
        let layout = RowLayout::allocate(ui, ONLY_RESET, LabelPlace::Beside);
        let [reset_place] = layout.controls;
        let control = show_setting_control(ui, setting, layout.label, |ui| {
            Toggle::new(&setting.name()).full_width().show(ui, is_on)
        });
        Self {
            setting,
            rect: layout.rect,
            reset_place,
            control,
        }
    }

    const fn id(&self) -> RowId {
        RowId::Setting(self.setting)
    }
}

fn show_setting_control(
    ui: &mut Ui,
    setting: PageSetting,
    place: Rect,
    show_control: impl FnOnce(&mut Ui) -> Response,
) -> Response {
    let control = row::show_in(ui, (setting, "control"), place, show_control);
    probe::widget(ui.ctx(), &format!("setting-{setting}"), control.rect);
    control
}

struct ZoneItemRow {
    item: ZoneItem,
    rect: Rect,
    focus_before: Option<Id>,
    toggle: Response,
    move_buttons: [(MoveCommand, Interaction); 2],
}

impl ZoneItemRow {
    fn show(ui: &mut Ui, item: ZoneItem, settings: &Settings, label_place: LabelPlace) -> Self {
        let focus_before = ui.memory(|memory| memory.focused());
        let layout = RowLayout::allocate(ui, MOVE_BUTTONS, label_place);
        let mut is_present = item.is_present(settings);
        let toggle = row::show_in(ui, (item, "toggle"), layout.label, |ui| {
            let toggle = Toggle::new(item.item.label()).full_width();
            toggle.show(ui, &mut is_present)
        });
        probe::widget(ui.ctx(), &item.to_string(), toggle.rect);

        let [up_place, down_place] = layout.controls;
        let places = [(MoveCommand::Up, up_place), (MoveCommand::Down, down_place)];
        let move_buttons = places.map(|(command, place)| {
            let error = item.move_error(settings, command);
            let reason = error.map(MoveError::user_message);
            let button = row::show_in(ui, (item, command.id()), place, |ui| {
                Button::standard(command.label())
                    .min_width(MOVE_BUTTON_WIDTH)
                    .disabled_reason(reason.map(DisabledReason::InTooltip))
                    .show(ui)
            });
            let name = format!("{item}-{}", command.id());
            probe::widget(ui.ctx(), &name, button.response.rect);
            (command, button)
        });
        Self {
            item,
            rect: layout.rect,
            focus_before,
            toggle,
            move_buttons,
        }
    }

    const fn id(&self) -> RowId {
        RowId::ZoneItem(self.item)
    }

    fn has_focus(&self) -> bool {
        self.toggle.has_focus() || self.move_buttons.iter().any(|(_, button)| button.has_focus)
    }

    fn next_focus_after_disabled_button(&self, settings: &Settings) -> Option<&Response> {
        let is_enabled = |command: MoveCommand| self.item.move_error(settings, command).is_none();
        let has_lost_focus = self.move_buttons.iter().any(|(command, button)| {
            self.focus_before == Some(button.response.id) && !is_enabled(*command)
        });
        has_lost_focus.then(|| {
            let mut buttons = self.move_buttons.iter();
            buttons
                .find(|(command, _)| is_enabled(*command))
                .map_or(&self.toggle, |(_, button)| &button.response)
        })
    }
}

impl SettingsApp {
    pub(crate) fn show_page(&mut self, ui: &mut Ui) {
        let appearance = style::appearance(ui.ctx());
        let max_width = appearance.scale().round(MAX_PAGE_WIDTH);
        ui.set_max_width(max_width.min(ui.available_width()));
        if self.pending_scroll == Some(PendingScroll::PageTop) {
            self.pending_scroll = None;
            let padding = Vec2::splat(appearance.length(Length::Space16));
            let page_corner = Rect::from_min_size(ui.max_rect().min - padding, Vec2::ZERO);
            ui.scroll_to_rect(page_corner, None);
        }

        self.page_scroll.begin_pass(ui);
        self.show_change_problem(ui, MessagePlace::PageTop);
        let label_places = LabelPlaces::of(ui, self.section);
        // The names of these keys have a capital letter in their second word. The writing
        // rules permit that only in a name that the audit knows.
        for key in [NamedKey::PageUp, NamedKey::PageDown] {
            audit::add_name(ui.ctx(), &format::key(Key::Named(key)));
        }
        let mut last_group = None;
        for key in self.section.keys() {
            if let SettingKey::Shortcut(action) = key
                && last_group.replace(action.group()) != Some(action.group())
            {
                row::show_group_title(ui, shortcuts::group_title(action.group()));
            }
            self.show_setting(ui, key, label_places);
        }
        if self.section == Section::Appearance {
            for choice in self.themes.choices() {
                show_theme_refusal(ui, choice);
            }
        }
        self.page_scroll.end_pass(ui);
    }

    fn show_change_problem(&mut self, ui: &mut Ui, place: MessagePlace) {
        if let Some(ChangeProblem::NotApplied {
            error,
            place: problem_place,
        }) = &self.last_change_problem
            && *problem_place == place
        {
            let message_rect = row::show_error(ui, &error.user_message());
            probe::widget(ui.ctx(), "problem", message_rect);
            self.page_scroll.record_message(message_rect);
        }
    }

    fn show_setting(&mut self, ui: &mut Ui, key: SettingKey, label_places: LabelPlaces) {
        match (key, key.kind()) {
            (SettingKey::Theme, _) => {
                self.show_theme(ui, label_places.settings);
                self.show_accent(ui, label_places.settings);
            }
            (SettingKey::MenuBarStart, _) => {
                self.show_zone(ui, Zone::Start, label_places.menu_bar_items);
            }
            (SettingKey::MenuBarCenter, _) => {
                self.show_zone(ui, Zone::Center, label_places.menu_bar_items);
            }
            (SettingKey::MenuBarEnd, _) => {
                self.show_zone(ui, Zone::End, label_places.menu_bar_items);
            }
            (SettingKey::Shortcut(action), _) => {
                self.show_shortcut(ui, action, label_places.shortcuts);
            }
            (_, SettingKind::Toggle { off, on }) => self.show_toggle(ui, key, off, on),
            (_, SettingKind::Select(options)) => {
                let options: Vec<_> = options
                    .into_iter()
                    .map(|option| SelectOption::new(option.value, option.label))
                    .collect();
                self.show_select(ui, key, &options, label_places.settings);
            }
            (_, SettingKind::Slider { unit, steps }) => {
                self.show_slider(ui, key, unit, &steps, label_places.settings);
            }
            (_, SettingKind::Theme | SettingKind::MenuBarItems | SettingKind::Shortcut) => {
                unreachable!("the arms above show each setting of these kinds")
            }
        }
        if self.store.has_refused_value(key) {
            let sentences = format!(
                "The system cannot use the value of \"{}\" in the settings file, so the \
                 setting has its default. Reset or change the setting.",
                row_label(key)
            );
            let message_rect = row::show_error(ui, &sentences);
            probe::widget(ui.ctx(), &format!("invalid-{key}"), message_rect);
        }
    }

    fn show_toggle(&mut self, ui: &mut Ui, key: SettingKey, off: Setting, on: Setting) {
        let mut is_on = self.store.settings().get(key) == on;
        let row = SettingRow::show_toggle(ui, PageSetting::Catalogue(key), &mut is_on);
        self.finish_setting_row(ui, &row);
        if row.control.changed() {
            self.set(row.id(), if is_on { on } else { off });
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_select(
        &mut self,
        ui: &mut Ui,
        key: SettingKey,
        options: &[SelectOption<Setting>],
        label_place: LabelPlace,
    ) {
        let setting = PageSetting::Catalogue(key);
        let mut selected = self.store.settings().get(key);
        let row = SettingRow::show_select(ui, setting, options, &mut selected, label_place);
        self.finish_setting_row(ui, &row);
        if row.control.changed() {
            self.set(row.id(), selected);
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_slider(
        &mut self,
        ui: &mut Ui,
        key: SettingKey,
        unit: Option<&str>,
        steps: &[SliderStep],
        label_place: LabelPlace,
    ) {
        let setting = PageSetting::Catalogue(key);
        let value = self.store.settings().get(key);
        let old_index = steps.iter().position(|step| step.value == value);
        let mut index = old_index.expect("the catalogue has a step for each value of the setting");
        let last_index = steps.len() - 1;
        let value_text = |index: usize| match unit {
            Some(unit) => format::number_with_unit(steps[index].number, unit),
            None => steps[index].number.to_string(),
        };
        let name = setting.name();
        let slider = Slider::new(&name, &mut index, 0..=last_index, 1).value_text(&value_text);
        let min_width = slider.min_width(ui);
        let row = SettingRow::show_with_label(ui, setting, min_width, label_place, |ui| {
            slider.show(ui).response
        });
        self.finish_setting_row(ui, &row);
        if row.control.changed() {
            self.set(row.id(), steps[index].value.clone());
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_theme(&mut self, ui: &mut Ui, label_place: LabelPlace) {
        let setting = PageSetting::Catalogue(SettingKey::Theme);
        let mut selected = self.store.settings().theme.clone();
        let options: Vec<_> = self
            .themes
            .choices()
            .iter()
            .map(|choice| {
                audit::add_name(ui.ctx(), choice.label());
                let option = SelectOption::new(choice.name.clone(), choice.label());
                match choice.refusal() {
                    Some(_) => option.disabled(REFUSED_THEME_REASON),
                    None => option,
                }
            })
            .collect();
        let row = SettingRow::show_select(ui, setting, &options, &mut selected, label_place);
        self.finish_setting_row(ui, &row);
        if row.control.changed() {
            self.set(row.id(), Setting::Theme(selected));
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_accent(&mut self, ui: &mut Ui, label_place: LabelPlace) {
        let setting = PageSetting::Accent;
        let mut selected = self.accent();
        let custom_color = (selected == Accent::CustomColor).then_some(Accent::CustomColor);
        let options: Vec<_> = Hue::ALL
            .map(Accent::Hue)
            .into_iter()
            .chain(custom_color)
            .map(|accent| SelectOption::new(accent, accent.label()))
            .collect();
        let row = SettingRow::show_select(ui, setting, &options, &mut selected, label_place);
        self.finish_setting_row(ui, &row);
        if row.control.changed()
            && let Accent::Hue(hue) = selected
        {
            self.set_accent(hue);
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_zone(&mut self, ui: &mut Ui, zone: Zone, item_label_place: LabelPlace) {
        let setting = PageSetting::Catalogue(zone.key());
        let zone_id = RowId::Setting(setting);
        let title = RowLayout::allocate(ui, ONLY_RESET, LabelPlace::Beside);
        title.show_label(ui, &setting.name(), TextStyle::Title);
        let [reset_place] = title.controls;
        self.show_reset(ui, setting, title.rect, reset_place);
        self.show_change_problem(ui, MessagePlace::Below(zone_id));

        let items = zone.present_then_absent_items(self.store.settings());
        for (index, item) in items.into_iter().enumerate() {
            let row = ZoneItemRow::show(ui, item, self.store.settings(), item_label_place);
            if index == 0 {
                self.go_to_zone_if_pending(zone_id, title.rect, &row);
            }
            self.finish_zone_item_row(ui, &row);
        }
    }

    fn go_to_zone_if_pending(&mut self, zone_id: RowId, title_rect: Rect, first_row: &ZoneItemRow) {
        if self.pending_scroll == Some(PendingScroll::RowToFocus(zone_id)) {
            // The user did not choose this item. If the commands `Move up` and `Move down` already
            // act on an item that the user used, they must not go to this one.
            self.last_focused_row = Some(first_row.id());
            self.move_command_item.get_or_insert(first_row.item);
        }
        let zone_rect = title_rect.union(first_row.rect);
        self.go_to_row_if_pending(zone_id, zone_rect, &first_row.toggle);
    }

    fn finish_zone_item_row(&mut self, ui: &mut Ui, row: &ZoneItemRow) {
        self.go_to_row_if_pending(row.id(), row.rect, &row.toggle);
        self.record_use(row.id(), row.rect, &row.toggle);
        let mut changed_zone = row
            .toggle
            .changed()
            .then(|| row.item.toggled(self.store.settings()));
        for (command, button) in &row.move_buttons {
            self.record_use(row.id(), row.rect, &button.response);
            if button.is_activated {
                self.set_command_targets(row.id());
                changed_zone = row.item.moved(self.store.settings(), *command).ok();
            }
        }
        if let Some(zone) = changed_zone {
            self.set(row.id(), zone);
            if row.has_focus() {
                self.pending_scroll = Some(PendingScroll::FocusedRow(row.id()));
            }
        }
        // A change of this item, of a different item, or of the full zone can disable the
        // button with the focus.
        if let Some(control) = row.next_focus_after_disabled_button(self.store.settings()) {
            request_focus(control);
            self.pending_scroll = Some(PendingScroll::FocusedRow(row.id()));
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn show_shortcut(&mut self, ui: &mut Ui, action: Action, label_place: LabelPlace) {
        let key = SettingKey::Shortcut(action);
        let setting = PageSetting::Catalogue(key);
        let kept = self.store.settings().shortcuts.get(action);
        let refused = self.refused_shortcut(action);
        // The selects keep a refused shortcut, so that the user can correct one of its parts.
        let mut selected = refused.map_or(kept, |refused| refused.shortcut);

        let widths = ControlWidths {
            preferred: SHORTCUT_SELECTS_AND_RESET_WIDTHS,
            min_first_width: select::min_width(ui),
        };
        let layout = RowLayout::allocate(ui, widths, label_place);
        layout.show_label(ui, &row_label(key), TextStyle::Body);
        let [modifiers_place, key_place, reset_place] = layout.controls;
        let modifiers = row::show_in(ui, (setting, "modifiers"), modifiers_place, |ui| {
            show_modifiers_select(ui, action, &mut selected.modifiers)
        });
        let key_select = row::show_in(ui, (setting, "key"), key_place, |ui| {
            show_key_select(ui, action, &mut selected.key)
        });
        probe::widget(ui.ctx(), &format!("modifiers-{setting}"), modifiers.rect);
        probe::widget(ui.ctx(), &format!("key-{setting}"), key_select.rect);
        let is_changed = modifiers.changed() || key_select.changed();
        let row = SettingRow {
            setting,
            rect: layout.rect,
            reset_place,
            control: modifiers,
        };
        self.record_use(row.id(), row.rect, &key_select);
        self.finish_setting_row(ui, &row);
        if let Some(refused) = refused {
            let message_rect = row::show_error(ui, &refused.message(kept));
            probe::widget(ui.ctx(), &format!("conflict-{setting}"), message_rect);
            self.page_scroll.record_message(message_rect);
        }
        if is_changed {
            self.set(row.id(), Setting::Shortcut(action, selected));
        }
        self.show_change_problem(ui, MessagePlace::Below(row.id()));
    }

    fn finish_setting_row(&mut self, ui: &mut Ui, row: &SettingRow) {
        self.record_use(row.id(), row.rect, &row.control);
        self.show_reset(ui, row.setting, row.rect, row.reset_place);
        self.go_to_row_if_pending(row.id(), row.rect, &row.control);
    }

    fn show_reset(&mut self, ui: &mut Ui, setting: PageSetting, row_rect: Rect, place: Rect) {
        let row = RowId::Setting(setting);
        let focus_before = ui.memory(|memory| memory.focused());
        let reason =
            (!self.can_reset(setting)).then_some(DisabledReason::InTooltip(CANNOT_RESET_REASON));
        let button = row::show_in(ui, (setting, "reset"), place, |ui| {
            Button::standard("Reset")
                .min_width(RESET_BUTTON_WIDTH)
                .disabled_reason(reason)
                .show(ui)
        });
        probe::widget(ui.ctx(), &format!("reset-{setting}"), button.response.rect);
        self.record_use(row, row_rect, &button.response);
        if button.is_activated {
            self.set_command_targets(row);
            self.reset(setting);
            if button.has_focus {
                self.page_scroll.show_tracked_control();
            }
        }
        // This button, a different control, the dialog, or a different program can give the
        // setting its default. Then the button is disabled and cannot keep the focus.
        if focus_before == Some(button.response.id) && !self.can_reset(setting) {
            self.pending_scroll = Some(PendingScroll::RowToFocus(row));
        }
    }

    fn record_use(&mut self, row: RowId, row_rect: Rect, control: &Response) {
        self.page_scroll.record_control(control, row_rect);
        // The focus stays in its row while the user presses a toggle or a button of a
        // different row, and a menu that closes gives the focus back to that row. Thus the
        // focus shows a use of the control only when it comes from a different row.
        let has_new_focus = control.has_focus() && self.last_focused_row != Some(row);
        if has_new_focus {
            self.last_focused_row = Some(row);
        }
        if has_new_focus || control.changed() || control.is_pointer_button_down_on() {
            self.set_command_targets(row);
        }
    }

    fn set_command_targets(&mut self, row: RowId) {
        match row {
            RowId::Setting(setting) => self.reset_command_setting = Some(setting),
            RowId::ZoneItem(item) => {
                self.reset_command_setting = Some(PageSetting::Catalogue(item.zone.key()));
                self.move_command_item = Some(item);
            }
        }
    }

    fn go_to_row_if_pending(&mut self, row: RowId, row_rect: Rect, control: &Response) {
        match self.pending_scroll {
            Some(PendingScroll::RowToFocus(target)) if target == row => {
                request_focus(control);
            }
            Some(PendingScroll::FocusedRow(target)) if target == row => {}
            _ => return,
        }
        self.pending_scroll = None;
        self.page_scroll.record_control(control, row_rect);
        self.page_scroll.show_tracked_control();
    }
}

fn request_focus(control: &Response) {
    control.request_focus();
    // The control shows its focus ring in the next frame.
    control.ctx.request_repaint();
}

fn show_modifiers_select(ui: &mut Ui, action: Action, selected: &mut Modifiers) -> Response {
    let options: Vec<_> = shortcuts::permitted_modifiers(action.group())
        .map(|(modifiers, label)| SelectOption::new(*modifiers, label))
        .collect();
    Select::new(&action.label(), &options).show(ui, selected)
}

fn show_key_select(ui: &mut Ui, action: Action, selected: &mut Key) -> Response {
    let options: Vec<_> = KEY_OPTIONS
        .iter()
        .map(|(key, label)| SelectOption::new(*key, label))
        .collect();
    Select::new(&action.label(), &options).show(ui, selected)
}

fn show_theme_refusal(ui: &mut Ui, choice: &ThemeChoice) {
    let Some(refusal) = choice.refusal() else {
        return;
    };
    let sentences = format!(
        "The system refuses the theme \"{}\". Use a disk with a correct file for it.",
        choice.label()
    );
    let message_rect = row::show_error(ui, &sentences);
    let name = choice.name.as_str().replace(char::is_whitespace, "-");
    probe::widget(ui.ctx(), &format!("refused-{name}"), message_rect);
    row::show_error_details(ui, &refusal.reasons().join("\n"));
}
