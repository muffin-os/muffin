use std::num::NonZeroU32;

use gallery_steps::{FocusStop, View, check_no_error_line};
use muffin_theme::{Base, Length, Role, Scale};
use test_look::{Look, Screen};
use test_support::ui::{UiRun, UiSession};
use test_support::{check_eq, host_env};

const MAX_TABS_TO_LAST_INPUT: NonZeroU32 = NonZeroU32::new(7).unwrap();

fn check_heights(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let first_sidebar_row = View::Buttons.sidebar_row();
    for (part, length) in [
        ("menu-row", Length::SizeRow),
        ("toolbar", Length::SizeRowLarge),
        ("tab-strip", Length::SizeRow),
        (first_sidebar_row.as_str(), Length::SizeRow),
        ("button-new", Length::SizeRow),
        ("status-line", Length::SizeStatusLine),
    ] {
        let height = ui.widget(part)?.height;
        check_eq(&format!("height of {part}"), height, look.length(length))?;
    }
    Ok(())
}

fn check_primary_button(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    ui.park_pointer()?;
    let image = ui.shot("gallery-scale-200")?;
    let screen = Screen::new(&image, look);
    let button = ui.widget("button-new")?;
    screen.check_outline(button, Role::AccentBorder)?;
    let line_width = look.length(Length::LineWidth);
    screen.check_fill(button.shrink(line_width).rows(0..line_width), Role::Accent)
}

fn open_views_with_arrow_key(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let [first, others @ ..] = View::ALL_IN_SIDEBAR_ORDER;
    let first_row = first.sidebar_row();
    // The keys go to the sidebar only while it has the focus.
    ui.click_widget(&first_row)?;
    ui.park_pointer()?;
    FocusStop::selected_row(&first_row).wait_for_ring(ui, look)?;
    for view in others {
        ui.act_and_wait(|ui| ui.key("down"), &[view.samples_page_marker()])?;
        ui.shot(&format!("gallery-{view}-200"))?;
    }
    Ok(())
}

fn check_scroll_to_focused_control(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    // A letter opens the first view whose name starts with it.
    ui.act_and_wait(|ui| ui.key("t"), &[View::TextInputs.samples_page_marker()])?;
    ui.retry(MAX_TABS_TO_LAST_INPUT, |ui| {
        ui.key("tab")?;
        FocusStop::control("input-search").wait_for_ring(ui, look)
    })
}

#[test]
fn each_view_works_at_200_percent() {
    UiRun::new("gallery_scale", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light).with_scale(Scale::Percent200);
            ui.wait_for("gallery: ready")?;
            check_heights(ui, &look)?;
            check_primary_button(ui, &look)?;
            open_views_with_arrow_key(ui, &look)?;
            check_scroll_to_focused_control(ui, &look)?;
            check_no_error_line(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
