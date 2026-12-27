use std::time::Duration;

use muffin_theme::{Length, Role};
use notification_steps::{
    FIRST_NOTIFICATIONS, Kind, LAYER_HIDDEN, LAYER_SHOWN, NOTES_FOCUSED, NOTES_UNFOCUSED,
    NotificationLook, REACTION_TIME, ShownNotification, UNCOVERED_POINT_IN_WINDOW, call_newest,
    check_first_notifications, check_no_line_during, close_with_esc, count_marker,
    notes_action_marker, toast_widget, wait_for_clients,
};
use test_look::Screen;
use test_support::host_env;
use test_support::ui::{UiRun, UiSession};

const MAIL_FOCUSED: &str = "notify-mail: focus=true";
const MAIL_UNFOCUSED: &str = "notify-mail: focus=false";
const FADE_STARTS: &str = "layer notification fade starts";
const SETTINGS_STORED: &str = "stored the settings";

const LONGER_THAN_SHORT_TIME_LIMIT: Duration = Duration::from_secs(5);

const ABOVE_THE_MESSAGE: ShownNotification = ShownNotification {
    id: 5,
    kind: Kind::Success,
    index_from_corner: 1,
};

fn fade_only_after_an_event(ui: &mut UiSession) -> Result<(), String> {
    let look = NotificationLook::light();
    let [message, success, critical] = FIRST_NOTIFICATIONS;
    let first_line_index = message.send(ui, &look)?;
    ui.wait_for_lines(first_line_index, &[format!("{FADE_STARTS} for 80ms")])?;
    let first_line_index = success.send(ui, &look)?;
    ui.wait_for_lines(first_line_index, &[count_marker(2)])?;
    ui.check_no_line(first_line_index, FADE_STARTS)?;
    critical.send(ui, &look).map(drop)
}

fn keep_the_fourth_notification_in_the_list(ui: &mut UiSession) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(|ui| ui.key(Kind::Info.key()), &[count_marker(4)])?;
    let look = NotificationLook::light();
    let image = check_first_notifications(ui, &look, "notifications-three-light")?;
    ui.check_no_line(first_line_index, LAYER_SHOWN)?;
    check_window_between_notifications(&Screen::new(&image, &look.look))
}

fn check_window_between_notifications(screen: &Screen) -> Result<(), String> {
    let [_, upper, _] = FIRST_NOTIFICATIONS;
    let gap = upper
        .place(&NotificationLook::light())
        .rows_below(0..screen.look.length(Length::Space8));
    match screen.pixel_count(gap, Role::SurfaceRaised) {
        0 => Ok(()),
        pixel_count => Err(format!("{pixel_count} pixels between two notifications")),
    }
}

fn check_that_the_window_kept_the_keyboard(ui: &mut UiSession) -> Result<(), String> {
    ui.check_no_line(0, NOTES_UNFOCUSED)
}

fn check_focus_ring(ui: &mut UiSession, focused: ShownNotification) -> Result<(), String> {
    let light = NotificationLook::light();
    let image = ui.shot("notification-focus")?;
    let screen = Screen::new(&image, &light.look);
    let card = focused.place(&light);
    focused.kind.check_outline(&screen, card)?;
    let ring = focused.kind.area_inside_outline(&light.look, card);
    screen.check_inner_focus_ring(ring, Role::AccentBorder)
}

/// A release on the text opens the source. The program `notify-mail` does not run yet, and its
/// window gets the key that the user presses before it opens.
fn use_the_mouse(ui: &mut UiSession) -> Result<(), String> {
    let line_count = click(ui, "text-1", &[HIDDEN.to_owned()])?;
    ui.key("x")?;
    let opened = [
        focus_line(NOTES, false),
        focus_line(MAIL, true),
        format!("{MAIL}: key X"),
    ];
    wait_for_all(ui, line_count, &opened)?;
    check_absent(ui, line_count, &format!("{NOTES}: key X"))?;
    // The window of the source of notification 5 exists.
    let opened = [
        focus_line(MAIL, false),
        focus_line(NOTES, true),
        HIDDEN.to_owned(),
    ];
    let line_count = click(ui, "text-5", &opened)?;
    wait_for_all(ui, line_count, &[count_line(Some(1))])?;

    // Notification 4 is only in the list.
    send(ui, look(), "2", 6, 0)?;
    let markers = [format!("{NOTES}: action 6"), HIDDEN.to_owned()];
    click(ui, "action-6", &markers)?;
    send(ui, look(), "4", 7, 0)?;
    let line_count = click(ui, "close-7", &[HIDDEN.to_owned()])?;
    wait_for_all(ui, line_count, &[count_line(Some(1))])?;

    // Only the user closes a critical notification, so it stays after its source is open.
    send(ui, look(), "7", 8, 0)?;
    let line_count = click(ui, "text-8", &[focus_line(MAIL, true)])?;
    ui.sleep(Duration::from_millis(500))?;
    check_absent(ui, line_count, HIDDEN)?;
    click(ui, "close-8", &[HIDDEN.to_owned()])?;
    keys(ui, &["meta_l", "left"], &[focus_line(NOTES, true)])?;

    // The source of this notification does not exist.
    send(ui, look(), "1", 9, 0)?;
    let line_count = click(ui, "text-9", &["cannot open the source".to_owned()])?;
    check_absent(ui, line_count, HIDDEN)?;
    click(ui, "close-9", &[HIDDEN.to_owned()])?;
    ui.move_to(FREE_PLACE)
}

fn take_the_lowest_free_position(ui: &mut UiSession) -> Result<(), String> {
    ABOVE_THE_MESSAGE
        .send(ui, &NotificationLook::light())
        .map(drop)
}

fn click_text(ui: &mut UiSession, shown: ShownNotification) -> Result<(), String> {
    ui.click_widget(&toast_widget("text", shown.id))
}

fn open_a_source_that_does_not_run(ui: &mut UiSession) -> Result<(), String> {
    let [message, _, _] = FIRST_NOTIFICATIONS;
    let first_line_index = ui.act_and_wait(|ui| click_text(ui, message), &[LAYER_HIDDEN])?;
    // The window that opens gets the key that the user presses before it is there.
    ui.key("x")?;
    ui.wait_for_lines(
        first_line_index,
        &[NOTES_UNFOCUSED, MAIL_FOCUSED, "notify-mail: key X"],
    )?;
    ui.check_no_line(first_line_index, "notify-notes: key X")
}

fn open_a_source_that_runs(ui: &mut UiSession) -> Result<(), String> {
    let markers = [
        MAIL_UNFOCUSED,
        NOTES_FOCUSED,
        LAYER_HIDDEN,
        &count_marker(1),
    ];
    ui.act_and_wait(|ui| click_text(ui, ABOVE_THE_MESSAGE), &markers)
        .map(drop)
}

fn send_second(ui: &mut UiSession, second: ShownNotification) -> Result<(), String> {
    let first_line_index = second.send(ui, &NotificationLook::light())?;
    ui.wait_for_lines(first_line_index, &[count_marker(2)])
}

fn close_with_the_button(ui: &mut UiSession, shown: ShownNotification) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget(&toast_widget("close", shown.id)),
        &[LAYER_HIDDEN, &count_marker(1)],
    )
    .map(drop)
}

fn press_the_buttons(ui: &mut UiSession) -> Result<(), String> {
    let success = ShownNotification::at_corner(6, Kind::Success);
    send_second(ui, success)?;
    let markers = [
        LAYER_HIDDEN,
        &notes_action_marker(success.id),
        &count_marker(1),
    ];
    let action = toast_widget("action", success.id);
    ui.act_and_wait(|ui| ui.click_widget(&action), &markers)?;
    let info = ShownNotification::at_corner(7, Kind::Info);
    send_second(ui, info)?;
    close_with_the_button(ui, info)
}

fn keep_a_critical_notification_after_its_source_opens(ui: &mut UiSession) -> Result<(), String> {
    let critical = ShownNotification::at_corner(8, Kind::CriticalMessage);
    send_second(ui, critical)?;
    let first_line_index = ui.act_and_wait(|ui| click_text(ui, critical), &[MAIL_FOCUSED])?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, LAYER_HIDDEN)?;
    close_with_the_button(ui, critical)?;
    ui.act_and_wait(|ui| ui.chord(&["meta_l", "left"]), &[NOTES_FOCUSED])
        .map(drop)
}

fn keep_a_notification_without_a_source(ui: &mut UiSession) -> Result<(), String> {
    let critical = ShownNotification::at_corner(9, Kind::Critical);
    send_second(ui, critical)?;
    let first_line_index =
        ui.act_and_wait(|ui| click_text(ui, critical), &["cannot open the source"])?;
    ui.check_no_line(first_line_index, LAYER_HIDDEN)?;
    close_with_the_button(ui, critical)?;
    ui.move_to(UNCOVERED_POINT_IN_WINDOW)
}

fn select_the_short_time_limit(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("t"), &[SETTINGS_STORED])
        .map(drop)
}

fn move_to_the_list_at_the_time_limit(ui: &mut UiSession) -> Result<(), String> {
    let info = ShownNotification::at_corner(10, Kind::Info);
    let first_line_index = info.send(ui, &NotificationLook::light())?;
    ui.wait_for_lines(first_line_index, &[LAYER_HIDDEN, &count_marker(2)])
}

fn stop_the_time_below_the_pointer(ui: &mut UiSession) -> Result<(), String> {
    let look = NotificationLook::light();
    let info = ShownNotification::at_corner(11, Kind::Info);
    ui.move_to(info.place(&look).center())?;
    let first_line_index = info.send(ui, &look)?;
    check_no_line_during(
        ui,
        LONGER_THAN_SHORT_TIME_LIMIT,
        first_line_index,
        LAYER_HIDDEN,
    )?;
    ui.act_and_wait(|ui| ui.move_to(UNCOVERED_POINT_IN_WINDOW), &[LAYER_HIDDEN])
        .map(drop)
}

fn stop_the_time_with_the_focus(ui: &mut UiSession) -> Result<(), String> {
    let info = ShownNotification::at_corner(12, Kind::Info);
    info.send(ui, &NotificationLook::light())?;
    let first_line_index = call_newest(ui, info.id)?;
    check_no_line_during(
        ui,
        LONGER_THAN_SHORT_TIME_LIMIT,
        first_line_index,
        LAYER_HIDDEN,
    )?;
    close_with_esc(ui).map(drop)
}

fn keep_a_critical_notification(ui: &mut UiSession) -> Result<(), String> {
    let critical = ShownNotification::at_corner(13, Kind::Critical);
    let first_line_index = critical.send(ui, &NotificationLook::light())?;
    check_no_line_during(
        ui,
        LONGER_THAN_SHORT_TIME_LIMIT,
        first_line_index,
        LAYER_HIDDEN,
    )
}

fn check_hidden_notification(ui: &mut UiSession, kind: Kind, new_count: u32) -> Result<(), String> {
    let first_line_index = ui.act_and_wait(|ui| ui.key(kind.key()), &[count_marker(new_count)])?;
    check_no_line_during(ui, REACTION_TIME, first_line_index, LAYER_SHOWN)
}

fn lower_the_limit_to_one(ui: &mut UiSession) -> Result<(), String> {
    let info = ShownNotification {
        id: 14,
        kind: Kind::Info,
        index_from_corner: 1,
    };
    info.send(ui, &NotificationLook::light())?;
    ui.act_and_wait(|ui| ui.key("l"), &[LAYER_HIDDEN])?;
    check_hidden_notification(ui, Kind::Info, 6)
}

fn select_the_quiet_mode(ui: &mut UiSession) -> Result<(), String> {
    ui.act_and_wait(|ui| ui.key("q"), &[SETTINGS_STORED])?;
    check_hidden_notification(ui, Kind::Success, 7)?;
    let critical = ShownNotification {
        id: 17,
        kind: Kind::Critical,
        index_from_corner: 1,
    };
    critical.send(ui, &NotificationLook::light()).map(drop)
}

#[test]
fn notifications_obey_the_design_in_the_light_theme() {
    UiRun::new("notifications", host_env!())
        .time_limit(Duration::from_secs(150))
        .run(|ui| {
            wait_for_clients(ui)?;
            ui.move_to(UNCOVERED_POINT_IN_WINDOW)?;
            fade_only_after_an_event(ui)?;
            keep_the_fourth_notification_in_the_list(ui)?;
            check_that_the_window_kept_the_keyboard(ui)?;

            close_and_act_with_the_keyboard(ui)?;
            take_the_lowest_free_position(ui)?;

            open_a_source_that_does_not_run(ui)?;
            open_a_source_that_runs(ui)?;
            press_the_buttons(ui)?;
            keep_a_critical_notification_after_its_source_opens(ui)?;
            keep_a_notification_without_a_source(ui)?;

            select_the_short_time_limit(ui)?;
            move_to_the_list_at_the_time_limit(ui)?;
            stop_the_time_below_the_pointer(ui)?;
            stop_the_time_with_the_focus(ui)?;
            keep_a_critical_notification(ui)?;

            lower_the_limit_to_one(ui)?;
            select_the_quiet_mode(ui)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
