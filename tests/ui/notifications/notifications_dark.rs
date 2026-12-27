use muffin_settings::Corner;
use muffin_theme::{Base, Length, Role, Scale};
use notification_steps::{
    FIRST_NOTIFICATIONS, Kind, NotificationLook, ShownNotification, UNCOVERED_POINT_IN_WINDOW,
    call_newest, check_first_notifications, close_with_esc, row_widget, send_first_notifications,
    toast_widget, wait_for_clients,
};
use test_look::check_shot;
use test_support::host_env;
use test_support::ui::{UiRun, UiSession};

const DELAYED: ShownNotification = ShownNotification {
    id: 4,
    kind: Kind::DelayedInfo,
    index_from_corner: 2,
};

fn change_scale_and_corner(ui: &mut UiSession, new_look: &NotificationLook) -> Result<(), String> {
    let new_places = FIRST_NOTIFICATIONS.map(|first| first.place_marker(new_look));
    ui.act_and_wait(|ui| ui.key("s"), &new_places)?;
    check_first_notifications(ui, new_look, "notifications-large").map(drop)
}

fn refuse_to_open_a_source_without_a_program(
    ui: &mut UiSession,
    critical: ShownNotification,
) -> Result<(), String> {
    ui.act_and_wait(
        |ui| ui.click_widget(&toast_widget("text", critical.id)),
        &["cannot open the source: /bin/power"],
    )?;
    ui.move_to(UNCOVERED_POINT_IN_WINDOW)
}

fn close_newest(ui: &mut UiSession, id: u64) -> Result<(), String> {
    keys(ui, &["meta_l", "n"], &[format!("widget focus-{id}")])?;
    keys(ui, &["esc"], &[HIDDEN.to_owned(), focus_line(NOTES, true)]).map(drop)
}

fn cover_a_new_notification_with_the_list(
    ui: &mut UiSession,
    look: &NotificationLook,
) -> Result<(), String> {
    ui.key(DELAYED.kind.key())?;
    let first_line_index = ui.act_and_wait(|ui| ui.click_widget("bell"), &["widget list"])?;
    let arrived = [
        DELAYED.place_marker(look),
        format!("widget {}", row_widget("notification", DELAYED.id)),
    ];
    ui.wait_for_lines(first_line_index, &arrived)?;
    ui.move_to(UNCOVERED_POINT_IN_WINDOW)?;
    check_shot(
        ui,
        "notifications-below-list",
        &look.look,
        ["list"],
        |screen, [list]| screen.check_outline(list, Role::BorderStrong),
    )?;
    // The setting `Reduce motion` is on.
    ui.check_no_line(first_line_index, "fade starts")?;
    close_with_esc(ui).map(drop)
}

fn check_disabled_action_after_the_connection_ended(
    ui: &mut UiSession,
    look: &NotificationLook,
) -> Result<(), String> {
    let ended = ShownNotification::at_corner(5, Kind::SuccessWithEndedConnection);
    ended.send(ui, look)?;
    check_shot(
        ui,
        "notification-ended-connection",
        &look.look,
        [toast_widget("action", ended.id).as_str()],
        |screen, [button]| {
            let line_width = screen.look.length(Length::LineWidth);
            let strip_above_the_label = button.shrink(line_width).rows(0..line_width);
            screen.check_fill(strip_above_the_label, Role::SurfaceRaised)?;
            // At this scale the line is 2 px wide, and the dashes of two sides meet in a corner.
            let top_line_without_corners = button
                .rows(0..line_width)
                .columns(line_width..button.width - line_width);
            screen.check_dashed_line(top_line_without_corners, Role::SurfaceRaised)
        },
    )
}

#[test]
fn notifications_follow_the_theme_the_scale_and_the_corner() {
    UiRun::new("notifications-dark", host_env!())
        .run(|ui| {
            let dark = NotificationLook::built_in(Base::Dark);
            wait_for_clients(ui)?;
            ui.move_to(UNCOVERED_POINT_IN_WINDOW)?;
            send_first_notifications(ui, &dark)?;
            check_first_notifications(ui, &dark, "notifications-three-dark")?;

            let large = NotificationLook {
                look: dark.look.with_scale(Scale::Percent150),
                corner: Corner::TopRight,
            };
            change_scale_and_corner(ui, &large)?;
            let [message, success, critical] = FIRST_NOTIFICATIONS;
            refuse_to_open_a_source_without_a_program(ui, critical)?;
            close_newest(ui, critical.id)?;
            cover_a_new_notification_with_the_list(ui, &large)?;
            for newest in [DELAYED, success, message] {
                close_newest(ui, newest.id)?;
            }
            ui.wait_for_lines(0, &["notify-bar: count=None"])?;
            check_disabled_action_after_the_connection_ended(ui, &large)?;
            ui.check_no_failure()
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
