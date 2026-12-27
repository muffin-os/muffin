//! This test uses the gallery only with the keyboard.

use std::num::NonZeroU32;

use gallery_steps::{FocusStop, View, check_no_error_line};
use muffin_theme::Base;
use test_look::Look;
use test_support::host_env;
use test_support::ui::{POPUP_CLOSED, UiRun, UiSession};

const GO_MENU_INDEX: usize = 4;
const MAX_TABS_THROUGH_MENU_ROW: NonZeroU32 = NonZeroU32::new(4).unwrap();

fn stops_in_tab_order(view: View) -> Vec<FocusStop<'static>> {
    match view {
        View::Buttons => vec![
            FocusStop::control("button-duplicate"),
            FocusStop::control("button-count-words"),
            FocusStop::control("button-delete-all"),
            FocusStop::control("button-selection-menu"),
            FocusStop::control("button-new"),
        ],
        View::TextInputs => vec![
            FocusStop::control("input-name"),
            FocusStop::control("button-new"),
            FocusStop::control("input-password"),
            FocusStop::control("input-password-eye"),
            FocusStop::control("input-search"),
        ],
        View::Checkboxes => vec![
            FocusStop::checkbox("checkbox-all"),
            FocusStop::checkbox("checkbox-pictures"),
            FocusStop::checkbox("checkbox-links"),
            FocusStop::checkbox("checkbox-dates"),
        ],
        View::RadioButtons => vec![FocusStop::radio_option("radio-group", 0)],
        View::Toggles => vec![
            FocusStop::toggle("toggle-status-line"),
            FocusStop::toggle("toggle-completed-part"),
        ],
        View::Sliders => vec![FocusStop::control("slider-thumb")],
        View::Selects => vec![FocusStop::control("select")],
        View::Scrollbars => vec![FocusStop::area("scroll-view")],
        View::ProgressBars => vec![FocusStop::control("button-count-words")],
        View::Menus => vec![FocusStop::control("button-selection-menu")],
        View::Dialogs => vec![
            FocusStop::control("button-export"),
            FocusStop::control("button-delete-all"),
        ],
        View::Lists => vec![
            FocusStop::table_title_above("note-0"),
            FocusStop::selected_row("note-0"),
        ],
        View::Notifications => vec![FocusStop::control("button-delete")],
        View::Tabs | View::Bin | View::Cursor | View::TextStyles | View::Colors | View::Icons => {
            Vec::new()
        }
    }
}

fn go_from_window_start_to_sidebar(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.retry(MAX_TABS_THROUGH_MENU_ROW, |ui| {
        ui.key("tab")?;
        FocusStop::control("toolbar-new").wait_for_ring(ui, look)
    })?;
    for stop in [
        FocusStop::control("toolbar-export"),
        FocusStop::control("toolbar-count-words"),
        FocusStop::area("tab-0"),
        FocusStop::selected_row(&View::Buttons.sidebar_row()),
    ] {
        ui.key("tab")?;
        stop.wait_for_ring(ui, look)?;
    }
    Ok(())
}

fn use_keys_of_last_stop(ui: &mut UiSession, look: &Look, view: View) -> Result<(), String> {
    match view {
        View::RadioButtons => {
            ui.key("down")?;
            FocusStop::radio_option("radio-group", 1).wait_for_ring(ui, look)
        }
        View::Sliders => {
            ui.act_and_wait(|ui| ui.key("right"), &["gallery: widget slider-thumb "])?;
            FocusStop::control("slider-thumb").wait_for_ring(ui, look)
        }
        View::Selects => {
            ui.act_and_wait(|ui| ui.key("spc"), &["gallery: widget select-list "])?;
            ui.act_and_wait(
                |ui| {
                    ui.key("down")?;
                    ui.key("ret")
                },
                &[POPUP_CLOSED],
            )?;
            FocusStop::control("select").wait_for_ring(ui, look)
        }
        View::Scrollbars => {
            // The lines are wider than the view, so the view also has a horizontal scrollbar.
            ui.widget("horizontal-thumb")?;
            ui.act_and_wait(|ui| ui.key("end"), &["gallery: widget vertical-thumb "])?;
            Ok(())
        }
        View::Menus => {
            ui.act_and_wait(|ui| ui.key("spc"), &["gallery: widget selection-menu "])?;
            ui.act_and_wait(|ui| ui.key("esc"), &[POPUP_CLOSED])?;
            FocusStop::control("button-selection-menu").wait_for_ring(ui, look)
        }
        View::Lists => {
            ui.key("down")?;
            FocusStop::selected_row("note-1").wait_for_ring(ui, look)?;
            ui.act_and_wait(|ui| ui.key("ret"), &["gallery: widget opened "])?;
            Ok(())
        }
        _ => Ok(()),
    }
}

fn go_through_view_and_back(ui: &mut UiSession, look: &Look, view: View) -> Result<(), String> {
    let stops = stops_in_tab_order(view);
    for stop in &stops {
        ui.key("tab")?;
        stop.wait_for_ring(ui, look)?;
    }
    use_keys_of_last_stop(ui, look, view)?;
    for _ in &stops {
        ui.chord(&["shift", "tab"])?;
    }
    FocusStop::selected_row(&view.sidebar_row()).wait_for_ring(ui, look)
}

fn go_through_views(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    for (index, view) in View::ALL_IN_SIDEBAR_ORDER.into_iter().enumerate() {
        if index > 0 {
            ui.act_and_wait(|ui| ui.key("down"), &[view.samples_page_marker()])?;
        }
        go_through_view_and_back(ui, look, view).map_err(|error| format!("{view}: {error}"))?;
    }
    Ok(())
}

fn show_other_tab_and_go_back(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.chord(&["shift", "tab"])?;
    FocusStop::area("tab-0").wait_for_ring(ui, look)?;
    ui.act_and_wait(|ui| ui.key("right"), &["gallery: widget page-icons-Rules "])?;
    FocusStop::area("tab-1").wait_for_ring(ui, look)?;
    ui.shot("gallery-rules")?;
    ui.act_and_wait(
        |ui| ui.chord(&["ctrl", "tab"]),
        &[&View::Icons.samples_page_marker()],
    )?;
    Ok(())
}

fn show_previous_view_from_menu_row(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(
        |ui| {
            ui.key("alt")?;
            for _ in 0..GO_MENU_INDEX {
                ui.key("right")?;
            }
            ui.key("down")
        },
        &["gallery: widget show-previous "],
    )?;
    ui.shot("gallery-menu")?;
    ui.act_and_wait(
        |ui| {
            // `Show next` is before this item, but it is disabled in the last view.
            ui.key("down")?;
            ui.key("ret")
        },
        &[POPUP_CLOSED, &View::Colors.samples_page_marker()],
    )?;
    Ok(())
}

fn change_and_reset_setting(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.chord(&["ctrl", "comma"]),
        &["gallery: widget setting-completed-part "],
    )?;
    FocusStop::control("back").wait_for_ring(ui, look)?;
    ui.key("tab")?;
    FocusStop::toggle("setting-completed-part").wait_for_ring(ui, look)?;
    ui.key("spc")?;
    ui.key("tab")?;
    FocusStop::control("reset-completed-part").wait_for_ring(ui, look)?;
    ui.shot("gallery-settings")?;
    // The button disables itself, so the toggle gets the focus.
    ui.key("spc")?;
    FocusStop::toggle("setting-completed-part").wait_for_ring(ui, look)?;
    ui.chord(&["shift", "tab"])?;
    ui.act_and_wait(|ui| ui.key("spc"), &[&View::Buttons.samples_page_marker()])?;
    Ok(())
}

#[test]
fn the_keyboard_gets_to_each_control() {
    UiRun::new("gallery_keyboard", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            ui.wait_for("gallery: ready")?;
            go_from_window_start_to_sidebar(ui, &look)?;
            go_through_views(ui, &look)?;
            show_other_tab_and_go_back(ui, &look)?;
            show_previous_view_from_menu_row(ui)?;
            View::Buttons.open_with_command_search(ui)?;
            change_and_reset_setting(ui, &look)?;
            check_no_error_line(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
