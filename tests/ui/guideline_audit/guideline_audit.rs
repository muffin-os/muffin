//! This test proves that the audit of the toolkit prints no line for a program
//! that obeys the guidelines, and one line for each rule for a program that
//! breaks each rule.

use muffin_theme::{Base, Role};
use test_look::{Look, check_shot};
use test_support::host_env;
use test_support::ui::{UiRun, UiSession};

const AUDIT_ERROR_PREFIX: &str = "audit: FAIL ";

const SORTED_ERRORS_OF_BAD_DEMO: [&str; 8] = [
    r#"disabled-reason: the disabled control "Delete" gives no reason"#,
    "icon-label: a control shows only the icon `power`, but not all users know its action",
    "icon-tooltip: the icon `volume` has no label and no tooltip",
    r#"label: Button "Yes": a button names the action, and `Yes` is an answer"#,
    "menu-structure: the command `Rename` is in `Notes` and in `Note`",
    r#"needless-tooltip: the control "Rename" has a visible label and no shortcut, but it has the tooltip "Rename""#,
    r#"primary-button: "Save" and "Export" are primary buttons of one view"#,
    "toolbar: the toolbar has 8 controls, but it can have a maximum of 7",
];

fn check_audit_errors(ui: &mut UiSession, sorted_errors: &[&str]) -> Result<(), String> {
    let mut found = ui.values_after(0, AUDIT_ERROR_PREFIX);
    found.sort_unstable();
    if found == sorted_errors {
        Ok(())
    } else {
        Err(format!("the audit printed {found:#?}"))
    }
}

fn check_accent_is_visible(
    ui: &mut UiSession,
    shot_name: &str,
    widget_name: &str,
) -> Result<(), String> {
    ui.park_pointer()?;
    let look = Look::built_in(Base::Light);
    check_shot(ui, shot_name, &look, [widget_name], |screen, [widget]| {
        if screen.pixel_count(widget, Role::Accent) == 0 {
            return Err(format!("{widget_name} does not have the accent"));
        }
        Ok(())
    })
}

fn show_tooltip_and_focus_ring(ui: &mut UiSession) -> Result<(), String> {
    let search = ui.widget("toolbar-Search")?;
    ui.move_to(search.center())?;
    ui.wait_for("widget tooltip")?;
    ui.key("tab")
}

fn open_menus_and_dialog(ui: &mut UiSession) -> Result<(), String> {
    // An open menu gives its own records to the audit, also for the items of its submenu.
    ui.click_widget("menu-title-3")?;
    ui.wait_for("widget grid ")?;
    // While a menu is open, the pointer opens the menu of each title that it is above.
    let image_title = ui.widget("menu-title-1")?;
    ui.move_to(image_title.center())?;
    ui.wait_for("widget send ")?;
    ui.click_widget("send")?;
    ui.wait_for("widget dialog-action ")?;
    ui.wait_for_closed_popups()
}

fn open_bad_demo_in_full_workspace(ui: &mut UiSession) -> Result<(), String> {
    ui.key("f5")?;
    ui.wait_for("audit-bad: ready")?;
    check_audit_errors(ui, &SORTED_ERRORS_OF_BAD_DEMO)?;
    // The row with the name of the rule and the toolbar with 8 controls is wider than a tile
    // beside `audit-good`.
    ui.chord(&["meta_l", "f"])?;
    let last_line_of_frame = "audit-bad: widget toolbar ";
    ui.wait_for(last_line_of_frame)
}

#[test]
fn the_audit_prints_one_line_for_each_broken_rule_and_none_for_a_good_program() {
    UiRun::new("guideline_audit", host_env!())
        .run(|ui| {
            ui.wait_for("audit-good: ready")?;
            show_tooltip_and_focus_ring(ui)?;
            open_menus_and_dialog(ui)?;
            check_accent_is_visible(ui, "audit-good", "dialog-action")?;
            check_audit_errors(ui, &[])?;

            open_bad_demo_in_full_workspace(ui)?;
            check_accent_is_visible(ui, "audit-bad", "primary-button")?;
            // Each new frame has the same errors, and the audit must not print them again.
            let rename = ui.widget("needless-tooltip")?;
            ui.move_to(rename.center())?;
            ui.wait_for("widget tooltip")?;
            check_audit_errors(ui, &SORTED_ERRORS_OF_BAD_DEMO)?;

            let is_error_of_program =
                |line: &&String| line.contains("FAIL") && !line.contains(AUDIT_ERROR_PREFIX);
            match ui.transcript().iter().find(is_error_of_program) {
                Some(line) => Err(format!("unexpected line {line:?}")),
                None => Ok(()),
            }
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
