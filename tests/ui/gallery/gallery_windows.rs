//! This test compares the views of the gallery with the theme while a different window has
//! the focus. Then more windows make the gallery very small.

use gallery_steps::{View, check_each_view, check_no_error_line, point_right_of_row_text};
use muffin_theme::{Base, Focus, Length, Role};
use test_look::{Look, Screen};
use test_support::host_env;
use test_support::screen::Rect;
use test_support::ui::{UiRun, UiSession};

const ACCENTS: [Role; 4] = [
    Role::Accent,
    Role::AccentHover,
    Role::AccentPressed,
    Role::AccentBorder,
];
const MAX_WIDTH_OF_SMALL_GALLERY: u32 = 239;

fn gallery_content(ui: &mut UiSession) -> Result<Rect, String> {
    let menu_row = ui.widget("menu-row")?;
    let status_line = ui.widget("status-line")?;
    Ok(menu_row.screen_rows(menu_row.y..status_line.y_end()))
}

fn accent_pixel_count(screen: Screen, area: Rect) -> usize {
    ACCENTS
        .into_iter()
        .map(|role| screen.pixel_count(area, role))
        .sum()
}

fn check_view_loses_accent_with_focus(
    ui: &mut UiSession,
    look: &Look,
    view: View,
) -> Result<(), String> {
    let content = gallery_content(ui)?;
    let image = ui.shot("focus")?;
    if accent_pixel_count(Screen::new(&image, look), content) == 0 {
        return Err("the gallery has the focus and no accent".to_owned());
    }

    move_focus_to_tile(ui)?;
    let image =
        ui.shot_when(
            &format!("gallery-no-focus-{view}"),
            |_, image| match accent_pixel_count(Screen::new(image, look), content) {
                0 => Ok(()),
                count => Err(format!("{count} pixels have the accent")),
            },
        )?;
    let look_without_focus = look.clone().with_focus(Focus::Unfocused);
    let screen = Screen::new(&image, &look_without_focus);
    let selected_row = ui.widget(&view.sidebar_row())?;
    screen.check_pixel(point_right_of_row_text(selected_row), Role::Accent)?;
    let point_on_bar_of_selected_row = (selected_row.x, selected_row.center().1);
    screen.check_pixel(point_on_bar_of_selected_row, Role::BorderStrong)
}

fn move_focus_to_tile(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.click_widget("tile-surface"), &["tile: focus=true"])?;
    Ok(())
}

fn shrink_gallery_with_new_window(ui: &mut UiSession) -> Result<Rect, String> {
    move_focus_to_tile(ui)?;
    ui.act_and_wait(
        |ui| ui.key("f5"),
        &["tile: waits for the loss of the focus"],
    )?;
    // The next step clicks the title of the gallery. A click on the title here too can make a
    // double click, which gives the gallery the full screen.
    ui.act_and_wait(
        |ui| ui.click_widget("status-line"),
        &["tile: ready", "gallery: widget status-line "],
    )?;
    gallery_content(ui)
}

fn check_command_search_opens_views(ui: &mut UiSession) -> Result<(), String> {
    // The new window has the focus. A very small window cuts off the status line, and in a narrow
    // window, a click on the center of the menu row opens the command search.
    ui.click_widget("gallery-frame-title")?;
    for view in [View::Icons, View::Checkboxes] {
        view.open_with_command_search(ui)?;
    }
    Ok(())
}

fn check_window_cuts_off_picture(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let content = gallery_content(ui)?;
    let picture = ui.widget("picture-mixed-default")?;
    if picture.x_end() <= content.x_end() {
        return Err(format!("{picture:?} is inside {content:?}"));
    }
    // The pointer and a tooltip must not cover the gap.
    let tile = ui.widget("tile-surface")?;
    ui.move_to(tile.center())?;
    let image = ui.shot("gallery-240x160")?;
    let window_border = look.length(Length::LineWindow);
    let gap = look.length(Length::GapWindow);
    let gap_beside_window = content
        .expand(window_border + gap)
        .last_columns(gap)
        .screen_rows(content.y..content.y_end());
    Screen::new(&image, look)
        .check_fill(gap_beside_window, Role::Desktop)
        .map_err(|error| format!("beside the small window: {error}"))
}

fn check_small_window(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    View::Checkboxes.open(ui)?;
    let mut content = gallery_content(ui)?;
    while content.width > MAX_WIDTH_OF_SMALL_GALLERY {
        let smaller_content = shrink_gallery_with_new_window(ui)?;
        if smaller_content == content {
            return Err(format!("the gallery keeps its place {content:?}"));
        }
        content = smaller_content;
    }
    check_command_search_opens_views(ui)?;
    check_window_cuts_off_picture(ui, look)?;

    let smallest_content = shrink_gallery_with_new_window(ui)?;
    if smallest_content.area() >= content.area() {
        return Err(format!(
            "{smallest_content:?} is not smaller than {content:?}"
        ));
    }
    check_command_search_opens_views(ui)?;
    ui.shot("gallery-smaller").map(drop)
}

#[test]
fn the_gallery_works_beside_other_windows() {
    UiRun::new("gallery_windows", host_env!())
        .run(|ui| {
            let look = Look::built_in(Base::Light);
            ui.wait_for("gallery: ready")?;
            check_each_view(ui, |ui, view| {
                check_view_loses_accent_with_focus(ui, &look, view)
            })?;
            check_small_window(ui, &look)?;
            check_no_error_line(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
