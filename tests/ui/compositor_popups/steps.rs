use muffin_theme::{Base, Length, Role};
use popup_size::menu_size;
use test_look::{Look, Screen};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{POPUP_CLOSED, UiSession};
use test_support::vnc::Image;

pub fn menu_at((x, y): (i32, i32)) -> Rect {
    Rect {
        x,
        y,
        ..Rect::of_size(menu_size())
    }
}

pub fn menu_below(control: Rect) -> Rect {
    menu_at((control.x, control.y_end()))
}

pub fn menu_right_of(menu: Rect) -> Rect {
    menu_at((menu.x_end(), menu.y))
}

pub fn menu_left_of(menu: Rect) -> Rect {
    let (width, _) = menu_size();
    menu_at((menu.x - width as i32, menu.y))
}

pub fn popup_line(client: &str, popup: &str, place: Rect) -> String {
    WidgetLine {
        program: client,
        name: popup,
        place,
    }
    .to_string()
}

pub fn type_a_into_ready_window(ui: &mut UiSession) -> Result<(), String> {
    ui.wait_for_lines(0, &["window: widget corner"])?;
    type_text(ui, "window", "", "a")
}

/// Fails when a different surface also gets the text.
pub fn type_text(
    ui: &mut UiSession,
    surface: &str,
    earlier_text: &str,
    text: &str,
) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(
        |ui| ui.type_text(text),
        &[format!("{surface}: text={earlier_text}{text}")],
    )?;
    let marker_of_surface = format!("{surface}: text=");
    let mut lines = ui.transcript().iter().skip(first_line_index);
    match lines.find(|line| line.contains(": text=") && !line.contains(&marker_of_surface)) {
        Some(line) => Err(format!("a different surface got the text: {line:?}")),
        None => Ok(()),
    }
}

pub fn open_menu(
    ui: &mut UiSession,
    client: &str,
    control: &str,
    menu: Rect,
) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget(control),
        &[popup_line(client, "menu", menu)],
    )?;
    Ok(())
}

pub fn close_with_esc(ui: &mut UiSession, popup: &str) -> Result<(), String> {
    // The client prints its line before the compositor removes the popup. During that time, the
    // popup still gets the next key, and the next press only closes the popup.
    ui.act_and_wait(
        |ui| ui.key("esc"),
        &[format!("{popup}: closed by Esc"), POPUP_CLOSED.to_owned()],
    )?;
    Ok(())
}

pub fn check_menu(image: &Image, menu: Rect) -> Result<(), String> {
    let look = Look::built_in(Base::Light);
    let screen = Screen::new(image, &look);
    screen.check_outline(menu, Role::BorderStrong)?;
    let first_row_end = menu.y + look.length(Length::SizeRow) as i32;
    let inside = menu.shrink(look.length(Length::LineWidth));
    // The first row is the current row. Its left half has the text.
    let right_half_of_first_row = inside
        .screen_columns(menu.center().0..inside.x_end())
        .screen_rows(inside.y..first_row_end);
    screen.check_fill(right_half_of_first_row, Role::Accent)?;
    let other_rows = inside.screen_rows(first_row_end..inside.y_end());
    screen.check_fill(other_rows, Role::SurfaceRaised)
}

pub fn content_below(popup: Rect, content: Rect) -> Rect {
    content
        .screen_columns(popup.x.max(content.x)..popup.x_end().min(content.x_end()))
        .screen_rows(popup.y_end()..content.y_end())
}
