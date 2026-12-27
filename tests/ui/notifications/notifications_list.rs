use std::time::Duration;

use muffin_theme::{Length, Role};
use notification_steps::{
    CALL_NEWEST, Kind, LAYER_HIDDEN, LAYER_SHOWN, NOTES_FOCUSED, NOTES_UNFOCUSED, NotificationLook,
    REACTION_TIME, ShownNotification, UNCOVERED_POINT_IN_WINDOW, call_newest, check_no_line_during,
    close_with_esc, count_marker, focus_marker, notes_action_marker, row_widget,
    send_first_notifications, toast_widget, wait_for_clients, widget_marker,
};
use test_look::{Look, Screen};
use test_support::probe_line::WidgetLine;
use test_support::screen::Rect;
use test_support::ui::{DEFAULT_SCREEN, MouseButton, UiRun, UiSession};
use test_support::{check_eq, host_env};

const BAR_FOCUSED: &str = "notify-bar: focus=true";
const BAR_UNFOCUSED: &str = "notify-bar: focus=false";
const NEW_COUNT: &str = "notify-bar: count=";
const FOCUS_BAR: [&str; 2] = ["meta_l", "b"];

fn header_height(look: &Look) -> u32 {
    look.length(Length::SizeRow) + 2 * look.length(Length::Space8)
}

fn list_place(ui: &mut UiSession, row_count: u32) -> Result<Rect, String> {
    let look = NotificationLook::light().look;
    // An empty list has one row with a message.
    let rows_height = row_count.max(1) * look.length(Length::SizeNotificationHeight);
    let list = Rect {
        y: ui.widget("bell")?.y_end(),
        height: header_height(&look) + rows_height + 2 * look.length(Length::LineWidth),
        ..DEFAULT_SCREEN
    };
    Ok(list.last_columns(look.length(Length::SizeNotificationWidth)))
}

fn list_marker(ui: &mut UiSession, row_count: u32) -> Result<String, String> {
    Ok(widget_marker("list", list_place(ui, row_count)?))
}

fn row_focus_marker(id: u64) -> String {
    format!("widget {} ", row_widget("focus", id))
}

fn open_list(ui: &mut UiSession, ids_from_newest: &[u64]) -> Result<(), String> {
    let place = list_marker(ui, ids_from_newest.len() as u32)?;
    let mut markers = vec![LAYER_SHOWN.to_owned(), NOTES_UNFOCUSED.to_owned()];
    markers.extend(
        ids_from_newest
            .first()
            .map(|&newest| row_focus_marker(newest)),
    );
    ui.act_and_wait(|ui| ui.click_widget("bell"), &markers)?;
    // The client prints no new line for the place that the list had before.
    ui.wait_for_lines(0, &[place])
}

fn close_with_the_bell(ui: &mut UiSession) -> Result<usize, String> {
    ui.act_and_wait(|ui| ui.click_widget("bell"), &[LAYER_HIDDEN, NOTES_FOCUSED])
}

fn press_the_window(ui: &mut UiSession) -> Result<usize, String> {
    ui.move_to(UNCOVERED_POINT_IN_WINDOW)?;
    ui.act_and_wait(|ui| ui.click(MouseButton::Left), &[NOTES_FOCUSED])
}

fn send_to_the_list(ui: &mut UiSession, kind: Kind, new_count: u32) -> Result<usize, String> {
    ui.act_and_wait(|ui| ui.key(kind.key()), &[count_marker(new_count)])
}

fn open_empty_list(ui: &mut UiSession) -> Result<(), String> {
    open_list(ui, &[])?;
    ui.shot("notifications-empty-list")?;
    close_with_esc(ui).map(drop)
}

fn show_the_newest_row_first(ui: &mut UiSession) -> Result<(), String> {
    let ids = [4, 3, 2, 1];
    send_first_notifications(ui, &NotificationLook::light())?;
    send_to_the_list(ui, Kind::Info, 4)?;
    open_list(ui, &ids)?;

    let look = NotificationLook::light().look;
    let image = ui.shot("notifications-list")?;
    let screen = Screen::new(&image, &look);
    let list = list_place(ui, ids.len() as u32)?;
    screen.check_outline(list, Role::BorderStrong)?;
    let content = list.shrink(look.length(Length::LineWidth));
    let row_height = look.length(Length::SizeNotificationHeight);
    let mut row_begin = header_height(&look);
    for id in ids {
        let row = ui.widget(&row_widget("notification", id))?;
        let expected = content.rows(row_begin..row_begin + row_height);
        check_eq(&format!("row {id}"), row, expected)?;
        row_begin += row_height;
    }
    let [newest, ..] = ids;
    let focused_row = ui.widget(&row_widget("focus", newest))?;
    screen.check_inner_focus_ring(focused_row, Role::AccentBorder)
}

fn close_rows_in_the_open_list(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("down"), &[row_focus_marker(3)])?;
    ui.act_and_wait(|ui| ui.key("down"), &[row_focus_marker(2)])?;
    let markers = [
        LAYER_HIDDEN,
        &notes_action_marker(2),
        &count_marker(3),
        &list_marker(ui, 3)?,
        &row_focus_marker(1),
    ];
    let first_line_index = ui.act_and_wait(|ui| ui.key("ret"), &markers)?;
    ui.check_no_line(first_line_index, NOTES_FOCUSED)?;
    ui.act_and_wait(
        |ui| ui.click_widget(&row_widget("close", 4)),
        &[count_marker(2)],
    )
    .map(drop)
}

fn close_with_a_press_in_a_window(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = press_the_window(ui)?;
    ui.wait_for_lines(first_line_index, &[LAYER_HIDDEN])
}

fn add_a_row_at_the_end_of_the_open_list(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.transcript().len();
    ui.key(Kind::DelayedInfo.key())?;
    let ids_from_newest = [3, 1];
    open_list(ui, &ids_from_newest)?;
    let new_id = 5;
    let new_row_widget = row_widget("notification", new_id);
    let markers = [
        format!(
            "notifications: widget {}",
            toast_widget("notification", new_id)
        ),
        format!("notifications: widget {new_row_widget}"),
        list_marker(ui, 3)?,
    ];
    ui.wait_for_lines(first_line_index, &markers)?;
    let [.., oldest_id] = ids_from_newest;
    let new_row = ui.widget(&new_row_widget)?;
    let row_above = ui.widget(&row_widget("notification", oldest_id))?;
    check_eq("top edge of the new row", new_row.y, row_above.y_end())
}

fn keep_the_list_closed_after_a_press_on_the_bell(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = close_with_the_bell(ui)?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, LAYER_SHOWN)
}

fn return_to_the_bar(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.chord(&FOCUS_BAR), &[NOTES_UNFOCUSED, BAR_FOCUSED])?;
    let first_line_index = ui.act_and_wait(
        |ui| ui.key("ret"),
        &[LAYER_SHOWN, BAR_UNFOCUSED, &row_focus_marker(5)],
    )?;
    ui.sleep(Duration::from_secs(1))?;
    check_absent(ui, line_count, "count=")?;
    // The list is open or closed now. The press closes it and ends the activation of the bar.
    ui.move_to((700, 400))?;
    after(
        ui,
        |ui| ui.click(MouseButton::Left),
        &[focus_line(NOTES, true)],
    )
    .map(drop)
}

fn press_esc_before_the_list_has_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.chord(&FOCUS_BAR), &[BAR_FOCUSED])?;
    let call_list_and_press_esc = |ui: &mut UiSession| {
        ui.key("ret")?;
        ui.key("esc")
    };
    let first_line_index = ui.act_and_wait(call_list_and_press_esc, &[LAYER_SHOWN])?;
    check_no_line_during(ui, 2 * REACTION_TIME, first_line_index, NEW_COUNT)?;

    // `Esc` can close the list or come too early for it. In each case, the press in the window
    // closes the list and takes the keyboard from the bar.
    press_the_window(ui)?;
    // A press on the bell in the frame in which the list closes opens no list, so the next step
    // can only start when the list is closed.
    ui.wait_for_lines(first_line_index, &[LAYER_HIDDEN])
}

fn go_from_the_list_to_the_newest_notification(ui: &mut UiSession) -> Result<(), String> {
    open_list(ui, &[5, 3, 1])?;
    // The window has the keyboard for a short time after the list closes, so it loses the
    // keyboard one more time.
    let first_line_index = call_newest(ui, 5)?;
    ui.wait_for_lines(first_line_index, &[LAYER_HIDDEN])?;
    close_with_esc(ui).map(drop)
}

fn hide_all_but_critical_in_the_quiet_mode(ui: &mut UiSession) -> Result<(), String> {
    open_list(ui, &[3, 1])?;
    let first_line_index = ui.act_and_wait(|ui| ui.click_widget("quiet-mode"), &[LAYER_HIDDEN])?;
    ui.shot("notifications-quiet-mode")?;
    ui.check_no_line(first_line_index, NOTES_FOCUSED)?;
    close_with_esc(ui)?;
    let first_line_index = send_to_the_list(ui, Kind::Info, 3)?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, LAYER_SHOWN)?;

    let called = ["widget focus-3".to_owned(), focus_line(NOTES, false)];
    keys(ui, &["meta_l", "n"], &called)?;
    keys(ui, &["esc"], &closed)?;
    // Without a visible notification, the shortcut leaves the keyboard at the window.
    let line_count = ui.transcript().len();
    ui.chord(&["meta_l", "n"])?;
    keys(ui, &["4"], &[count_line(Some(3))])?;
    check_absent(ui, line_count, "layer notification shown")?;
    check_absent(ui, line_count, "does not appear for the keys")
}

fn call_no_visible_notification(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.transcript().len();
    ui.chord(&CALL_NEWEST)?;
    send_to_the_list(ui, Kind::Info, 3)?;
    ui.check_no_line(first_line_index, LAYER_SHOWN)?;
    ui.check_no_line(first_line_index, "does not appear for the keys")
}

fn use_a_row_with_an_ended_connection(ui: &mut UiSession) -> Result<(), String> {
    send_to_the_list(ui, Kind::SuccessWithEndedConnection, 4)?;
    open_list(ui, &[8, 7, 6, 1])?;
    let first_line_index = ui.transcript().len();
    ui.key("ret")?;
    let action = ui.widget(&row_widget("action", 8))?;
    ui.move_to(action.center())?;
    ui.shot("notifications-ended-connection")?;
    ui.click(MouseButton::Left)?;
    ui.chord(&CALL_NEWEST)?;
    ui.sleep(REACTION_TIME)?;
    for marker in [NEW_COUNT, ": action", "focus=", LAYER_HIDDEN] {
        ui.check_no_line(first_line_index, marker)?;
    }
    let source_opened = [LAYER_HIDDEN, NOTES_FOCUSED, &count_marker(3)];
    ui.act_and_wait(|ui| ui.key("spc"), &source_opened)
        .map(drop)
}

fn return_to_the_focused_notification(ui: &mut UiSession) -> Result<(), String> {
    let critical = ShownNotification::at_corner(9, Kind::Critical);
    critical.send(ui, &NotificationLook::light())?;
    let first_line_index = call_newest(ui, critical.id)?;
    let opened = [LAYER_SHOWN, &row_focus_marker(critical.id)];
    let returned = [LAYER_HIDDEN, &focus_marker(critical.id)];
    ui.act_and_wait(|ui| ui.click_widget("bell"), &opened)?;
    ui.act_and_wait(|ui| ui.key("esc"), &returned)?;
    ui.act_and_wait(|ui| ui.click_widget("bell"), &opened)?;
    ui.act_and_wait(|ui| ui.click_widget("bell"), &returned)?;
    ui.chord(&CALL_NEWEST)?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, NOTES_FOCUSED)
}

fn keep_the_notification_after_a_press_in_a_window(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = press_the_window(ui)?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, LAYER_HIDDEN)
}

fn disconnect_an_application_that_does_not_read(ui: &mut UiSession) -> Result<(), String> {
    let disconnected = [
        "client error the application does not read its messages",
        "notify-notes: the client ended the connection",
    ];
    ui.act_and_wait(|ui| ui.key("8"), &disconnected)?;
    ui.act_and_wait(|ui| ui.key(Kind::Info.key()), &["notify-notes: sent "])
        .map(drop)
}

fn check_each_frame_has_space_for_its_rows(ui: &mut UiSession) -> Result<(), String> {
    let mut list = None;
    let mut row_count = 0;
    let lines = ui.transcript().iter();
    let parts = lines
        .filter_map(|line| WidgetLine::parse(line))
        .filter(|line| line.program == "notifications");
    // `muffin_ui::probe` prints the changed parts of a frame in the sequence of their names. Thus
    // the place of the list comes before the places of its rows.
    for WidgetLine { name, place, .. } in parts {
        if name == "list" {
            list = Some(place);
        } else if name.starts_with("row-notification-") {
            row_count += 1;
            let list = list.ok_or("a row appears before the list")?;
            if place.y_end() > list.y_end() {
                return Err(format!(
                    "{name} at {place} is not inside the list at {list}"
                ));
            }
        }
    }
    if row_count == 0 {
        return Err("the list showed no row".to_owned());
    }
    Ok(())
}

#[test]
fn list_shows_all_notifications_and_the_quiet_mode() {
    UiRun::new("notifications-list", host_env!())
        .time_limit(Duration::from_secs(150))
        .run(|ui| {
            wait_for_clients(ui)?;
            open_empty_list(ui)?;
            show_the_newest_row_first(ui)?;
            close_rows_in_the_open_list(ui)?;
            close_with_a_press_in_a_window(ui)?;

            open_list(ui, &[3, 1])?;
            close_with_the_bell(ui)?;
            add_a_row_at_the_end_of_the_open_list(ui)?;
            keep_the_list_closed_after_a_press_on_the_bell(ui)?;
            return_to_the_bar(ui)?;
            press_esc_before_the_list_has_the_keyboard(ui)?;
            go_from_the_list_to_the_newest_notification(ui)?;

            hide_all_but_critical_in_the_quiet_mode(ui)?;
            call_no_visible_notification(ui)?;
            use_a_row_with_an_ended_connection(ui)?;
            return_to_the_focused_notification(ui)?;
            keep_the_notification_after_a_press_in_a_window(ui)?;
            disconnect_an_application_that_does_not_read(ui)?;
            check_each_frame_has_space_for_its_rows(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
