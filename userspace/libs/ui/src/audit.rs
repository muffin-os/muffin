//! The audit of the design guidelines. The controls record facts about themselves in each frame.
//! At the end of the frame, the audit prints `audit: FAIL <rule>: <detail>` on the serial console
//! for each new error. It does this only on a test disk.

use std::fmt::{self, Display, Formatter};
use std::mem;

use egui::{Context, LayerId, Ui, ViewportId};

use crate::app::WidthClass;
use crate::icons::Icon;
use crate::writing::{self, TextKind};
use crate::{menu_structure, probe};

const MAX_TOOLBAR_CONTROLS: usize = 7;

const ICONS_OF_KNOWN_ACTIONS: [Icon; 5] =
    [Icon::Close, Icon::Search, Icon::Plus, Icon::More, Icon::Eye];

#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Label {
        kind: TextKind,
        text: String,
    },
    Control(ControlRecord),
    PrimaryButton {
        label: String,
        view: LayerId,
    },
    ToolbarControl {
        name: String,
    },
    Menus(Vec<MenuOutline>),
    /// Only for an icon that is not the name of a [`Self::Control`].
    IconWithoutLabel {
        icon: Icon,
        tooltip: Option<String>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ControlRecord {
    pub name: ControlName,
    pub availability: Availability,
    pub shortcut: Option<String>,
    pub tooltip: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlName {
    VisibleLabel(String),
    /// The control shows only this icon, and a click on it starts an action.
    ActionIcon(Icon),
    /// For example the name of a status item, which shows a state with its icon.
    HiddenLabel(String),
}

impl Display for ControlName {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::VisibleLabel(label) | Self::HiddenLabel(label) => label,
            Self::ActionIcon(icon) => icon.name(),
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Availability {
    Enabled,
    Disabled { reason: Option<String> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuOutline {
    pub title: String,
    pub entries: Vec<MenuEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Item {
        command_id: String,
        kind: TextKind,
        label: String,
    },
    Submenu(MenuOutline),
}

/// Starts the audit if the disk is a test disk.
pub fn install(ctx: &Context) {
    if probe::is_test_disk() {
        ctx.add_plugin(Audit::default());
    }
}

/// Does not call `record` if the audit does not run.
pub fn record(ctx: &Context, record: impl FnOnce() -> Record) {
    ctx.with_plugin(|audit: &mut Audit| audit.records.push(record()));
}

/// Excludes a name from the writing rules, for example the name of a person in a label. The name
/// also applies to the labels that the current frame recorded before this call. The audit already
/// knows the name of the application and the names that [`writing::violations`] knows.
pub fn add_name(ctx: &Context, name: &str) {
    ctx.with_plugin(|audit: &mut Audit| {
        if !audit.names.iter().any(|known| known == name) {
            audit.names.push(name.to_owned());
        }
    });
}

/// Takes the records of the last frame. The audit does not examine the records that a program takes
/// before the end of their frame.
#[must_use]
pub fn take_records(ctx: &Context) -> Vec<Record> {
    ctx.with_plugin(|audit: &mut Audit| mem::take(&mut audit.records))
        .unwrap_or_default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    Label,
    DisabledReason,
    NeedlessTooltip,
    IconTooltip,
    IconLabel,
    PrimaryButton,
    Toolbar,
    MenuStructure,
}

impl Rule {
    const fn name(self) -> &'static str {
        match self {
            Self::Label => "label",
            Self::DisabledReason => "disabled-reason",
            Self::NeedlessTooltip => "needless-tooltip",
            Self::IconTooltip => "icon-tooltip",
            Self::IconLabel => "icon-label",
            Self::PrimaryButton => "primary-button",
            Self::Toolbar => "toolbar",
            Self::MenuStructure => "menu-structure",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GuidelineError {
    rule: Rule,
    detail: String,
}

impl Display for GuidelineError {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.rule.name(), self.detail)
    }
}

fn errors_of_frame(
    records: &[Record],
    names: &[String],
    width_class: WidthClass,
) -> Vec<GuidelineError> {
    let application_names = records.iter().filter_map(|record| match record {
        Record::Menus(menus) => Some(menus.first()?.title.as_str()),
        _ => None,
    });
    let names: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .chain(application_names)
        .collect();

    let mut errors = Vec::new();
    for record in records {
        match record {
            Record::Label { kind, text } => check_label(*kind, text, &names, &mut errors),
            Record::Control(control) => check_control(control, &mut errors),
            Record::Menus(menus) => check_menus(menus, &names, &mut errors),
            Record::IconWithoutLabel { icon, tooltip } => {
                check_icon_tooltip(*icon, tooltip.as_deref(), &mut errors);
            }
            Record::PrimaryButton { .. } | Record::ToolbarControl { .. } => {}
        }
    }
    check_action_icons(records, width_class, &mut errors);
    check_primary_buttons(records, &mut errors);
    check_toolbar(records, &mut errors);
    errors
}

fn is_blank(text: Option<&str>) -> bool {
    text.is_none_or(|text| text.trim().is_empty())
}

fn check_label(kind: TextKind, text: &str, names: &[&str], errors: &mut Vec<GuidelineError>) {
    for violation in writing::violations(kind, text, names) {
        errors.push(GuidelineError {
            rule: Rule::Label,
            detail: format!("{kind:?} {text:?}: {violation}"),
        });
    }
}

fn check_icon_tooltip(icon: Icon, tooltip: Option<&str>, errors: &mut Vec<GuidelineError>) {
    if is_blank(tooltip) {
        errors.push(GuidelineError {
            rule: Rule::IconTooltip,
            detail: format!("the icon `{}` has no label and no tooltip", icon.name()),
        });
    }
}

fn check_control(control: &ControlRecord, errors: &mut Vec<GuidelineError>) {
    let ControlRecord {
        name,
        availability,
        shortcut,
        tooltip,
    } = control;
    if let ControlName::ActionIcon(icon) = name {
        check_icon_tooltip(*icon, tooltip.as_deref(), errors);
    }
    let reason = match availability {
        Availability::Enabled => None,
        Availability::Disabled { reason } => {
            if is_blank(reason.as_deref()) {
                errors.push(GuidelineError {
                    rule: Rule::DisabledReason,
                    detail: format!(
                        "the disabled control {:?} gives no reason",
                        name.to_string()
                    ),
                });
            }
            reason.as_ref()
        }
    };
    if let ControlName::VisibleLabel(label) = name
        && let Some(tooltip) = tooltip
        && shortcut.is_none()
        && Some(tooltip) != reason
    {
        errors.push(GuidelineError {
            rule: Rule::NeedlessTooltip,
            detail: format!(
                "the control {label:?} has a visible label and no shortcut, but it has the \
                 tooltip {tooltip:?}"
            ),
        });
    }
}

fn check_menus(menus: &[MenuOutline], names: &[&str], errors: &mut Vec<GuidelineError>) {
    for menu in menus {
        check_label(TextKind::MenuTitle, &menu.title, names, errors);
        check_menu_entries(&menu.entries, names, errors);
    }
    for violation in menu_structure::violations(menus) {
        // The writing rules of the menu title find the same error. We skip it here, so that the
        // audit prints one line for it.
        if !matches!(
            violation,
            menu_structure::Violation::TitleWithoutObject { .. }
        ) {
            errors.push(GuidelineError {
                rule: Rule::MenuStructure,
                detail: violation.to_string(),
            });
        }
    }
}

fn check_menu_entries(entries: &[MenuEntry], names: &[&str], errors: &mut Vec<GuidelineError>) {
    for entry in entries {
        match entry {
            MenuEntry::Item { kind, label, .. } => check_label(*kind, label, names, errors),
            MenuEntry::Submenu(submenu) => {
                check_label(TextKind::MenuCommand, &submenu.title, names, errors);
                check_menu_entries(&submenu.entries, names, errors);
            }
        }
    }
}

fn check_action_icons(
    records: &[Record],
    width_class: WidthClass,
    errors: &mut Vec<GuidelineError>,
) {
    let has_toolbar = records
        .iter()
        .any(|record| matches!(record, Record::ToolbarControl { .. }));
    // In a narrow window, the buttons of the toolbar show only their icons, which is correct. The
    // record of a control does not tell if the control is in the toolbar, so this rule accepts all
    // icons of such a window.
    if has_toolbar && width_class == WidthClass::Narrow {
        return;
    }
    for record in records {
        if let Record::Control(control) = record
            && let ControlName::ActionIcon(icon) = control.name
            && !ICONS_OF_KNOWN_ACTIONS.contains(&icon)
        {
            errors.push(GuidelineError {
                rule: Rule::IconLabel,
                detail: format!(
                    "a control shows only the icon `{}`, but not all users know its action",
                    icon.name()
                ),
            });
        }
    }
}

fn check_primary_buttons(records: &[Record], errors: &mut Vec<GuidelineError>) {
    let buttons: Vec<(&str, LayerId)> = records
        .iter()
        .filter_map(|record| match record {
            Record::PrimaryButton { label, view } => Some((label.as_str(), *view)),
            _ => None,
        })
        .collect();
    for (index, (label, view)) in buttons.iter().enumerate() {
        if let Some((first_label, _)) = buttons[..index].iter().find(|(_, other)| other == view) {
            errors.push(GuidelineError {
                rule: Rule::PrimaryButton,
                detail: format!("{first_label:?} and {label:?} are primary buttons of one view"),
            });
        }
    }
}

fn check_toolbar(records: &[Record], errors: &mut Vec<GuidelineError>) {
    let control_count = records
        .iter()
        .filter(|record| matches!(record, Record::ToolbarControl { .. }))
        .count();
    if control_count > MAX_TOOLBAR_CONTROLS {
        errors.push(GuidelineError {
            rule: Rule::Toolbar,
            detail: format!(
                "the toolbar has {control_count} controls, but it can have a maximum of \
                 {MAX_TOOLBAR_CONTROLS}"
            ),
        });
    }
}

#[derive(Default)]
struct Audit {
    records: Vec<Record>,
    names: Vec<String>,
    printed_errors: Vec<GuidelineError>,
}

// A popup runs its pass inside the pass of the window. Its records are a part of the frame of the
// window, so the hooks do nothing for the pass of a popup.
impl egui::Plugin for Audit {
    fn debug_name(&self) -> &'static str {
        "muffin_ui audit"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        // egui can run more than one pass for a frame. The user sees only the last pass.
        if ui.ctx().viewport_id() == ViewportId::ROOT {
            self.records.clear();
        }
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx();
        if ctx.viewport_id() != ViewportId::ROOT || ctx.will_discard() {
            return;
        }
        for error in errors_of_frame(&self.records, &self.names, WidthClass::of(ctx)) {
            if !self.printed_errors.contains(&error) {
                println!("audit: FAIL {error}");
                self.printed_errors.push(error);
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use egui::{Id, Order, RawInput, Rect, Vec2, ViewportBuilder, pos2};

    use super::*;
    use crate::controls::button::{Button, DisabledReason};
    use crate::controls::checkbox::Checkbox;
    use crate::controls::dialog::Dialog;
    use crate::controls::list::{List, ListState, Row};
    use crate::controls::menu::{Command, Menu, MenuRow, Submenu};
    use crate::controls::progress_bar::{Progress, ProgressBar};
    use crate::controls::radio_button::{RadioGroup, RadioOption};
    use crate::controls::slider::Slider;
    use crate::controls::tabs::{Tab, TabStrip};
    use crate::controls::text_input::TextInput;
    use crate::controls::toggle::Toggle;
    use crate::style;

    const REASON: &str = "Select a note first.";

    pub(crate) fn install_on_test_disk(ctx: &Context) {
        ctx.add_plugin(Audit::default());
    }

    fn label(text: &str) -> Record {
        Record::Label {
            kind: TextKind::Button,
            text: text.to_owned(),
        }
    }

    fn frame(ctx: &Context, texts: &[&str]) {
        ctx.run_ui(RawInput::default(), |ui| {
            for text in texts {
                record(ui.ctx(), || label(text));
            }
        })
        .drop_without_applying_deltas();
    }

    #[test]
    fn given_two_frames_when_records_taken_then_only_the_last_frame() {
        let ctx = Context::default();
        install_on_test_disk(&ctx);

        frame(&ctx, &["Export"]);
        frame(&ctx, &["Rename", "Delete"]);

        assert_eq!(take_records(&ctx), [label("Rename"), label("Delete")]);
        assert_eq!(take_records(&ctx), []);
    }

    #[test]
    fn given_normal_disk_when_control_reports_then_no_record_made() {
        let ctx = Context::default();
        install(&ctx);

        ctx.run_ui(RawInput::default(), |ui| {
            record(ui.ctx(), || panic!("the audit does not run on this disk"));
        })
        .drop_without_applying_deltas();

        assert_eq!(take_records(&ctx), []);
    }

    fn context() -> Context {
        let ctx = Context::default();
        install_on_test_disk(&ctx);
        ctx
    }

    fn printed_errors(ctx: &Context) -> Vec<GuidelineError> {
        ctx.with_plugin(|audit: &mut Audit| audit.printed_errors.clone())
            .unwrap()
    }

    fn correct_control(label: &str) -> ControlRecord {
        ControlRecord {
            name: ControlName::VisibleLabel(label.to_owned()),
            availability: Availability::Enabled,
            shortcut: None,
            tooltip: None,
        }
    }

    fn disabled(reason: Option<&str>) -> Availability {
        Availability::Disabled {
            reason: reason.map(str::to_owned),
        }
    }

    fn icon_button(icon: Icon, tooltip: Option<&str>) -> Record {
        Record::Control(ControlRecord {
            name: ControlName::ActionIcon(icon),
            availability: Availability::Enabled,
            shortcut: None,
            tooltip: tooltip.map(str::to_owned),
        })
    }

    fn menu(title: &str, items: &[(&str, TextKind)]) -> MenuOutline {
        MenuOutline {
            title: title.to_owned(),
            entries: items
                .iter()
                .map(|(label, kind)| MenuEntry::Item {
                    command_id: format!("{title}-{label}"),
                    kind: *kind,
                    label: (*label).to_owned(),
                })
                .collect(),
        }
    }

    fn rules_of(errors: &[GuidelineError]) -> Vec<Rule> {
        errors.iter().map(|error| error.rule).collect()
    }

    fn broken_rules(records: &[Record], width_class: WidthClass) -> Vec<Rule> {
        rules_of(&errors_of_frame(records, &[], width_class))
    }

    fn lines_of(errors: &[GuidelineError]) -> Vec<String> {
        errors.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn given_error_in_some_frames_when_frames_end_then_printed_one_time() {
        let ctx = context();

        frame(&ctx, &["Rename"]);
        assert_eq!(printed_errors(&ctx), []);

        let yes = r#"label: Button "Yes": a button names the action, and `Yes` is an answer"#;
        let no = r#"label: Button "No": a button names the action, and `No` is an answer"#;
        frame(&ctx, &["Yes", "Yes"]);
        frame(&ctx, &["Yes"]);
        frame(&ctx, &["Rename"]);
        frame(&ctx, &["No", "Yes"]);
        assert_eq!(lines_of(&printed_errors(&ctx)), [yes, no]);
    }

    #[test]
    fn given_pass_that_egui_discards_when_frame_ends_then_only_the_last_pass_counts() {
        let ctx = context();
        let mut texts = ["Yes", "Rename"].into_iter();

        ctx.run_ui(RawInput::default(), |ui| {
            let text = texts.next().unwrap();
            record(ui.ctx(), || label(text));
            if text == "Yes" {
                ui.ctx().request_discard("the test needs a second pass");
            }
        })
        .drop_without_applying_deltas();

        assert_eq!(texts.next(), None);
        assert_eq!(printed_errors(&ctx), []);
    }

    #[test]
    fn given_popup_in_the_pass_of_the_window_when_frame_ends_then_one_frame() {
        let ctx = context();
        let popup = ViewportId(Id::unique("popup"));
        ctx.set_embed_viewports(false);
        Context::set_immediate_viewport_renderer(|ctx, mut viewport| {
            let mut input = RawInput {
                viewport_id: viewport.ids.this,
                ..RawInput::default()
            };
            input
                .viewports
                .insert(viewport.ids.this, Default::default());
            ctx.run_ui(input, |ui| (viewport.viewport_ui_cb)(ui))
                .drop_without_applying_deltas();
        });
        let primary = |label: &str| Record::PrimaryButton {
            label: label.to_owned(),
            view: LayerId::background(),
        };

        ctx.run_ui(RawInput::default(), |ui| {
            let ctx = ui.ctx();
            record(ctx, || primary("Save"));
            ctx.show_viewport_immediate(popup, ViewportBuilder::default(), |ui, _| {
                record(ui.ctx(), || label("Yes"));
            });
            assert_eq!(
                printed_errors(ctx),
                [],
                "the end of the pass of the popup is not the end of the frame"
            );
            record(ctx, || primary("Export"));
        })
        .drop_without_applying_deltas();

        assert_eq!(
            rules_of(&printed_errors(&ctx)),
            [Rule::Label, Rule::PrimaryButton]
        );
        assert_eq!(
            take_records(&ctx),
            [primary("Save"), label("Yes"), primary("Export")]
        );
    }

    #[test]
    fn given_names_when_labels_examined_then_a_name_is_correct() {
        let share = || label("Share with Alex");

        let ctx = context();
        frame(&ctx, &["Share with Alex"]);
        assert_eq!(rules_of(&printed_errors(&ctx)), [Rule::Label]);

        let ctx = context();
        ctx.run_ui(RawInput::default(), |ui| {
            record(ui.ctx(), share);
            add_name(ui.ctx(), "Alex");
        })
        .drop_without_applying_deltas();
        frame(&ctx, &["Share with Alex"]);
        assert_eq!(printed_errors(&ctx), []);

        let about = Record::Label {
            kind: TextKind::MenuView,
            text: "About Photo Viewer".to_owned(),
        };
        let menu_of_application = |name| Record::Menus(vec![menu(name, &[])]);
        let own_name = [about.clone(), menu_of_application("Photo Viewer")];
        assert_eq!(broken_rules(&own_name, WidthClass::Wide), []);
        let other_name = [about, menu_of_application("Photo")];
        assert_eq!(broken_rules(&other_name, WidthClass::Wide), [Rule::Label]);
    }

    #[test]
    fn given_controls_when_examined_then_reason_and_tooltip_as_the_design_says() {
        let tooltip = |text: &str| Some(text.to_owned());
        for (record, expected) in [
            (correct_control("Save"), &[] as &[Rule]),
            (
                ControlRecord {
                    availability: disabled(None),
                    ..correct_control("Save")
                },
                &[Rule::DisabledReason],
            ),
            (
                ControlRecord {
                    availability: disabled(Some(" ")),
                    ..correct_control("Save")
                },
                &[Rule::DisabledReason],
            ),
            (
                ControlRecord {
                    availability: disabled(Some(REASON)),
                    ..correct_control("Save")
                },
                &[],
            ),
            (
                ControlRecord {
                    availability: disabled(Some(REASON)),
                    tooltip: tooltip(REASON),
                    ..correct_control("Save")
                },
                &[],
            ),
            (
                ControlRecord {
                    availability: disabled(Some(REASON)),
                    tooltip: tooltip("Save"),
                    ..correct_control("Save")
                },
                &[Rule::NeedlessTooltip],
            ),
            (
                ControlRecord {
                    tooltip: tooltip("Save"),
                    ..correct_control("Save")
                },
                &[Rule::NeedlessTooltip],
            ),
            (
                ControlRecord {
                    tooltip: tooltip("Save  Ctrl+S"),
                    shortcut: tooltip("Ctrl+S"),
                    ..correct_control("Save")
                },
                &[],
            ),
            (
                ControlRecord {
                    name: ControlName::ActionIcon(Icon::Search),
                    tooltip: tooltip("Search"),
                    ..correct_control("Search")
                },
                &[],
            ),
        ] {
            assert_eq!(
                broken_rules(&[Record::Control(record.clone())], WidthClass::Wide),
                expected,
                "{record:?}"
            );
        }
    }

    #[test]
    fn given_disabled_icon_without_help_when_examined_then_tooltip_error_before_reason_error() {
        let control = Record::Control(ControlRecord {
            name: ControlName::ActionIcon(Icon::Search),
            availability: disabled(None),
            shortcut: None,
            tooltip: None,
        });

        assert_eq!(
            broken_rules(&[control], WidthClass::Wide),
            [Rule::IconTooltip, Rule::DisabledReason]
        );
    }

    #[test]
    fn given_label_with_a_line_break_when_control_has_errors_then_one_line_for_each_error() {
        let control = Record::Control(ControlRecord {
            availability: disabled(None),
            tooltip: Some("Save".to_owned()),
            ..correct_control("Save\nall")
        });

        assert_eq!(
            lines_of(&errors_of_frame(&[control], &[], WidthClass::Wide)),
            [
                r#"disabled-reason: the disabled control "Save\nall" gives no reason"#,
                r#"needless-tooltip: the control "Save\nall" has a visible label and no shortcut, but it has the tooltip "Save""#,
            ]
        );
    }

    #[test]
    fn given_icon_without_label_when_examined_then_tooltip_needed() {
        for (tooltip, expected) in [
            (Some("Sound"), &[] as &[Rule]),
            (Some(""), &[Rule::IconTooltip]),
            (None, &[Rule::IconTooltip]),
        ] {
            let status_icon = Record::IconWithoutLabel {
                icon: Icon::Volume,
                tooltip: tooltip.map(str::to_owned),
            };
            for record in [status_icon, icon_button(Icon::Search, tooltip)] {
                assert_eq!(
                    broken_rules(std::slice::from_ref(&record), WidthClass::Wide),
                    expected,
                    "{record:?}"
                );
            }
        }
    }

    #[test]
    fn given_each_icon_when_it_starts_an_action_then_label_needed_for_unknown_actions() {
        let known = ["close", "search", "plus", "more", "eye"];
        for icon in Icon::ALL {
            let expected: &[Rule] = if known.contains(&icon.name()) {
                &[]
            } else {
                &[Rule::IconLabel]
            };
            assert_eq!(
                broken_rules(&[icon_button(icon, Some("Name"))], WidthClass::Wide),
                expected,
                "{icon:?}"
            );
        }
    }

    #[test]
    fn given_toolbar_when_window_is_narrow_then_icons_need_no_label() {
        let mut records = vec![icon_button(Icon::Folder, Some("Open"))];
        assert_eq!(
            broken_rules(&records, WidthClass::Narrow),
            [Rule::IconLabel]
        );

        records.push(Record::ToolbarControl {
            name: "Open".to_owned(),
        });
        assert_eq!(
            broken_rules(&records, WidthClass::Medium),
            [Rule::IconLabel]
        );
        assert_eq!(broken_rules(&records, WidthClass::Narrow), []);
    }

    #[test]
    fn given_width_of_the_window_when_frame_ends_then_the_audit_uses_it() {
        let toolbar = || Record::ToolbarControl {
            name: "Open".to_owned(),
        };
        for (width, expected) in [(480.0, &[Rule::IconLabel] as &[Rule]), (479.0, &[])] {
            let ctx = context();
            let input = RawInput {
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(width, 400.0))),
                ..RawInput::default()
            };
            ctx.run_ui(input, |ui| {
                record(ui.ctx(), toolbar);
                record(ui.ctx(), || icon_button(Icon::Folder, Some("Open")));
            })
            .drop_without_applying_deltas();
            assert_eq!(rules_of(&printed_errors(&ctx)), expected, "{width}");
        }
    }

    #[test]
    fn given_primary_buttons_when_examined_then_one_for_each_view() {
        let dialog = LayerId::new(Order::Foreground, Id::unique("dialog"));
        let primary = |view| Record::PrimaryButton {
            label: "Save".to_owned(),
            view,
        };
        let window = LayerId::background();

        assert_eq!(
            broken_rules(&[primary(window), primary(dialog)], WidthClass::Wide),
            []
        );
        assert_eq!(
            broken_rules(
                &[primary(window), primary(dialog), primary(window)],
                WidthClass::Wide
            ),
            [Rule::PrimaryButton]
        );
    }

    #[test]
    fn given_number_of_toolbar_controls_when_examined_then_seven_is_the_maximum() {
        let controls = |count| {
            vec![
                Record::ToolbarControl {
                    name: "Open".to_owned()
                };
                count
            ]
        };

        assert_eq!(broken_rules(&controls(7), WidthClass::Wide), []);
        assert_eq!(
            broken_rules(&controls(8), WidthClass::Wide),
            [Rule::Toolbar]
        );
    }

    #[test]
    fn given_menus_when_examined_then_each_label_and_the_structure() {
        use TextKind::{MenuCommand, MenuSwitch, MenuView, SubmenuCommand};

        let standard = || {
            let mut window = menu(
                "Window",
                &[("Zoom in", MenuCommand), ("Sidebar", MenuSwitch)],
            );
            window.entries.push(MenuEntry::Submenu(menu(
                "Sort by",
                &[("Date", SubmenuCommand), ("Folders first", MenuSwitch)],
            )));
            vec![
                menu("Notes", &[("Settings", MenuView), ("Quit", MenuCommand)]),
                menu("Note", &[("New", MenuCommand), ("Rename", MenuCommand)]),
                menu("Selection", &[("Copy", MenuCommand)]),
                window,
            ]
        };
        let errors_of = |menus| errors_of_frame(&[Record::Menus(menus)], &[], WidthClass::Wide);
        assert_eq!(errors_of(standard()), []);

        let mut menus = standard();
        menus[1] = menu("Tools", &[("Sidebar", MenuCommand)]);
        menus[3].entries.push(MenuEntry::Submenu(menu(
            "Colors",
            &[("Program", MenuSwitch)],
        )));
        assert_eq!(
            lines_of(&errors_of(menus)),
            [
                r#"label: MenuTitle "Tools": the menu title names no object"#,
                r#"label: MenuCommand "Sidebar": a command starts with a verb, but `Sidebar` is not a verb"#,
                r#"label: MenuCommand "Colors": a command starts with a verb, but `Colors` is not a verb"#,
                r#"label: MenuSwitch "Program": use `Application`, not `Program`"#,
            ]
        );

        let mut menus = standard();
        menus.swap(2, 3);
        assert_eq!(
            broken_rules(&[Record::Menus(menus)], WidthClass::Wide),
            [Rule::MenuStructure; 2]
        );
    }

    fn errors_of_one_frame_with(show: impl Fn(&mut Ui)) -> Vec<GuidelineError> {
        let ctx = style::tests::context(style::tests::appearance_with(""));
        install_on_test_disk(&ctx);
        style::tests::frame(&ctx, style::tests::window_input(), show);
        printed_errors(&ctx)
    }

    #[test]
    fn given_correct_controls_of_the_toolkit_when_examined_then_no_error() {
        let errors = errors_of_one_frame_with(|ui| {
            let sort_by = Submenu::new("Sort by", [Command::new("date", "Date").into()]);
            let menus = [
                Menu::new("Notes", [Command::new("quit", "Quit").into()]),
                Menu::new("Selection", [Command::new("cut", "Cut").into()]).disabled(REASON),
                Menu::new("Window", [sort_by.into()]),
            ];
            MenuRow::new(&menus).show(ui);

            let rows = [Row::new(0, "Garden").disabled(REASON)];
            List::new(Id::unique("notes"), &rows, "There are no notes.")
                .show(ui, &mut ListState::new());

            let tabs = [
                Tab::new(0, "Recent").closable(),
                Tab::new(1, "Shared").disabled(REASON).closable(),
            ];
            TabStrip::new("views", &tabs).show(ui, &mut 0);

            Button::primary("Save").show(ui);
            for reason in [
                DisabledReason::InTooltip(REASON),
                DisabledReason::NextToButton(REASON),
            ] {
                let reason = Some(reason);
                Button::danger("Delete").disabled_reason(reason).show(ui);
                Button::icon_only(Icon::Search, "Search")
                    .shortcut("Ctrl+F")
                    .disabled_reason(reason)
                    .show(ui);
            }

            Toggle::new("Quiet mode")
                .disabled(REASON)
                .show(ui, &mut false);
            Checkbox::new("Include the completed items")
                .disabled(REASON)
                .show(ui, &mut false);
            let formats = [RadioOption::new(0, "PDF"), RadioOption::new(1, "Text")];
            RadioGroup::new(&formats).disabled(REASON).show(ui, &mut 0);
            TextInput::new("Password", &mut String::new())
                .password()
                .disabled_reason(Some(REASON))
                .show(ui);
            Slider::new("Volume", &mut 4, 0..=9, 1)
                .disabled_reason(Some(REASON))
                .show(ui);
            ProgressBar::new("Export", Progress::Unknown).show(ui);
            let _ = Dialog::primary("Export the note", "Export")
                .action_disabled_reason(Some(REASON))
                .show(ui, ui.max_rect(), |_| {});
        });

        assert_eq!(errors, []);
    }

    #[test]
    fn given_wrong_controls_of_the_toolkit_when_examined_then_rule_of_each_error() {
        let errors = errors_of_one_frame_with(|ui| {
            let menus = ["Notes", "Tools"]
                .map(|title| Menu::new(title, [Command::new("quit", "Quit").into()]));
            MenuRow::new(&menus).show(ui);

            Button::standard("Yes").show(ui);
            Button::icon_only(Icon::Plus, "").show(ui);
            Button::standard("Delete")
                .disabled_reason(Some(DisabledReason::InTooltip("")))
                .show(ui);
            Toggle::new("Do not disturb").show(ui, &mut false);
            Button::icon_only(Icon::Power, "Shut down").show(ui);
            Button::primary("Save").show(ui);
            Button::primary("Export").show(ui);
        });

        assert_eq!(
            rules_of(&errors),
            [
                Rule::Label,
                Rule::MenuStructure,
                Rule::Label,
                Rule::IconTooltip,
                Rule::DisabledReason,
                Rule::Label,
                Rule::IconLabel,
                Rule::PrimaryButton,
            ],
            "{errors:#?}"
        );
    }

    #[test]
    fn given_normal_disk_when_name_added_then_nothing_kept() {
        let ctx = Context::default();
        install(&ctx);

        add_name(&ctx, "Alex");

        assert_eq!(
            ctx.with_plugin(|audit: &mut Audit| audit.names.clone()),
            None
        );
    }
}
