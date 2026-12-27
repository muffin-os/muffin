use std::num::NonZeroU32;

use muffin_settings::Corner;
use muffin_theme::{Base, Role};
use test_look::Look;
use test_support::host_env;
use test_support::ui::{
    DEFAULT_SCREEN, FAILURE_MARKER, MouseButton, POPUP_CLOSED, UiRun, UiSession,
};

mod service_lines;
mod session_screen;

use service_lines::{SERVICE_EXITED, SERVICE_READY_LINES};
use session_screen::{HiddenWorkspace, SessionScreen, ShownWindows, ShownWorkspace, Workspaces};

const LAUNCHER_SHOWN: &str = "compositor: layer launcher shown";
const LAUNCHER_HIDDEN: &str = "compositor: layer launcher hidden";
const SHEET_SHOWN: &str = "compositor: layer shortcut-sheet shown";
const SHEET_HIDDEN: &str = "compositor: layer shortcut-sheet hidden";
const NOTIFICATION_SHOWN: &str = "compositor: layer notification shown";
const NOTIFICATION_HIDDEN: &str = "compositor: layer notification hidden";
// The bar prints the place of the title only when the place changes. The windows of this test have
// titles with different widths, so each change of the focus gives a new line.
const TITLE_CHANGED: &str = "bar: widget window-title ";
// The gallery has a command that restores the deleted notes. The command is disabled while the bin
// is empty, so a deletion and its `Undo` each give a new line.
const GALLERY_COMMANDS_CHANGED: &str = "compositor: window \"Notifications\" commands=";

const DESKTOP_HINT_SHOWN: &str = "desktop: widget hint-title ";
const ICON_OF_SECOND_WINDOW_SHOWN: &str = "bar: widget workspace-1-icon-1 ";
const TERMINAL_RESIZED: &str = "shell: widget menu-row ";
const GALLERY_RESIZED: &str = "gallery: widget menu-row ";

const TERMINAL: &str = "shell";
const GALLERY: &str = "gallery";
const SETTINGS: &str = "settings";

// In a correct run, no service of the session ends.
const ERROR_MARKERS: [&str; 4] = [
    FAILURE_MARKER,
    "theme: refused",
    "menu error",
    SERVICE_EXITED,
];

const ONE_WINDOW: NonZeroU32 = NonZeroU32::MIN;
const TWO_WINDOWS: NonZeroU32 = NonZeroU32::new(2).unwrap();

const fn only_window(app_id: &'static str) -> ShownWindows {
    ShownWindows {
        app_ids_left_of_focused: &[],
        focused_app_id: app_id,
        app_ids_right_of_focused: &[],
    }
}

const fn only_workspace(windows: Option<ShownWindows>) -> Workspaces {
    Workspaces {
        before_shown: &[],
        shown: ShownWorkspace { number: 1, windows },
        after_shown: &[],
    }
}

const fn workspace_1_before_2(windows: ShownWindows) -> Workspaces {
    Workspaces {
        before_shown: &[],
        shown: ShownWorkspace {
            number: 1,
            windows: Some(windows),
        },
        after_shown: &[HiddenWorkspace {
            number: 2,
            window_count: ONE_WINDOW,
        }],
    }
}

const GALLERY_AND_TERMINAL_ON_TWO_WORKSPACES: Workspaces =
    workspace_1_before_2(only_window(GALLERY));

fn check_no_error_lines(ui: &mut UiSession) -> Result<(), String> {
    ERROR_MARKERS
        .into_iter()
        .try_for_each(|marker| ui.check_no_line(0, marker))
}

fn run_error_free(
    ui: &mut UiSession,
    step: impl FnOnce(&mut UiSession) -> Result<(), String>,
) -> Result<(), String> {
    let result = step(ui);
    // If a program reports an error, that error is the cause of the failed step.
    check_no_error_lines(ui)?;
    result
}

fn act_and_wait_error_free(
    ui: &mut UiSession,
    action_name: &str,
    action: impl FnOnce(&mut UiSession) -> Result<(), String>,
    markers: &[&str],
) -> Result<(), String> {
    run_error_free(ui, |ui| {
        ui.act_and_wait(action, markers)
            .map(drop)
            .map_err(|e| format!("{action_name}: {e}"))
    })
}

fn press_key(ui: &mut UiSession, qcode: &str, markers: &[&str]) -> Result<(), String> {
    act_and_wait_error_free(ui, qcode, |ui| ui.key(qcode), markers)
}

fn press_with_super(ui: &mut UiSession, qcodes: &[&str], markers: &[&str]) -> Result<(), String> {
    let chord = [&["meta_l"], qcodes].concat();
    act_and_wait_error_free(ui, &chord.join("+"), |ui| ui.chord(&chord), markers)
}

fn click(
    ui: &mut UiSession,
    program: &str,
    widget_name: &str,
    markers: &[&str],
) -> Result<(), String> {
    let place = ui.widget_of(program, widget_name)?;
    ui.move_to(place.center())?;
    act_and_wait_error_free(ui, widget_name, |ui| ui.click(MouseButton::Left), markers)
}

fn shot_when_error_free(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
    check: impl Fn(&mut SessionScreen) -> Result<(), String>,
) -> Result<(), String> {
    run_error_free(ui, |ui| {
        ui.shot_when(name, |ui, image| {
            check(&mut SessionScreen::new(ui, image, look))
        })
        .map(drop)
    })
}

fn shot_of_workspaces(
    ui: &mut UiSession,
    name: &str,
    look: &Look,
    workspaces: &Workspaces,
) -> Result<(), String> {
    ui.park_pointer()?;
    shot_when_error_free(ui, name, look, |screen| screen.check_workspace(workspaces))
}

fn application_widget_name(app_name: &str) -> String {
    format!("Application:{app_name}")
}

fn search_until_first_result_is(ui: &mut UiSession, app_name: &str) -> Result<(), String> {
    press_with_super(ui, &["spc"], &[LAUNCHER_SHOWN])?;
    let result_widget_name = application_widget_name(app_name);
    let marker = format!("launcher: widget {result_widget_name} ");
    let query = app_name.to_lowercase();
    act_and_wait_error_free(ui, &query, |ui| ui.type_text(&query), &[&marker])?;
    run_error_free(ui, |ui| {
        ui.wait_until(&format!("{app_name} is the first result"), |ui| {
            let result = ui.widget_of("launcher", &result_widget_name);
            result == ui.widget_of("launcher", "result-0")
        })
    })
}

fn open_first_result(ui: &mut UiSession, markers: &[&str]) -> Result<(), String> {
    let markers = [&[LAUNCHER_HIDDEN, TITLE_CHANGED], markers].concat();
    press_key(ui, "ret", &markers)
}

fn wait_for_the_session(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let empty_workspace_shown = ["bar: widget workspace-1 ", DESKTOP_HINT_SHOWN];
    run_error_free(ui, |ui| {
        ui.wait_for_lines(0, &SERVICE_READY_LINES)?;
        ui.wait_for_lines(0, &empty_workspace_shown)
    })?;
    shot_of_workspaces(ui, "session-empty-workspace", look, &only_workspace(None))
}

fn use_a_command_in_the_terminal(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    search_until_first_result_is(ui, "Terminal")?;
    shot_when_error_free(ui, "session-launcher", look, |screen| {
        screen.check_launcher(&application_widget_name("Terminal"))
    })?;
    open_first_result(ui, &["shell: ready", "bar: widget workspace-1-icon-0 "])?;
    let type_command = |ui: &mut UiSession| ui.type_text("echo hello\n");
    act_and_wait_error_free(ui, "echo", type_command, &["shell: hello"])?;
    let workspaces = only_workspace(Some(only_window(TERMINAL)));
    shot_of_workspaces(ui, "session-terminal", look, &workspaces)
}

fn open_the_gallery_beside_the_terminal(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    search_until_first_result_is(ui, "Gallery")?;
    let markers = [
        "gallery: ready",
        ICON_OF_SECOND_WINDOW_SHOWN,
        TERMINAL_RESIZED,
    ];
    open_first_result(ui, &markers)?;
    let gallery_has_focus = only_workspace(Some(ShownWindows {
        app_ids_left_of_focused: &[TERMINAL],
        focused_app_id: GALLERY,
        app_ids_right_of_focused: &[],
    }));
    shot_of_workspaces(ui, "session-new-window", look, &gallery_has_focus)?;

    press_with_super(ui, &["left"], &[TITLE_CHANGED])?;
    let terminal_has_focus = only_workspace(Some(ShownWindows {
        app_ids_left_of_focused: &[],
        focused_app_id: TERMINAL,
        app_ids_right_of_focused: &[GALLERY],
    }));
    shot_of_workspaces(ui, "session-two-windows", look, &terminal_has_focus)
}

fn use_two_workspaces(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let terminal_moved = [
        TITLE_CHANGED,
        "bar: widget workspace-2-icon-0 ",
        GALLERY_RESIZED,
        "gallery: widget view-notifications ",
    ];
    press_with_super(ui, &["shift", "2"], &terminal_moved)?;
    let workspace_1 = &GALLERY_AND_TERMINAL_ON_TWO_WORKSPACES;
    shot_of_workspaces(ui, "session-moved-window", look, workspace_1)?;

    press_with_super(ui, &["2"], &[TITLE_CHANGED])?;
    let workspace_2 = Workspaces {
        before_shown: &[HiddenWorkspace {
            number: 1,
            window_count: ONE_WINDOW,
        }],
        shown: ShownWorkspace {
            number: 2,
            windows: Some(only_window(TERMINAL)),
        },
        after_shown: &[],
    };
    shot_of_workspaces(ui, "session-workspace-2", look, &workspace_2)?;

    press_with_super(ui, &["tab"], &[TITLE_CHANGED])?;
    shot_of_workspaces(ui, "session-workspace-1", look, workspace_1)
}

fn undo_a_deletion_in_its_notification(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let page_shown = [
        "gallery: widget page-notifications-Samples ",
        "gallery: widget button-delete ",
        GALLERY_COMMANDS_CHANGED,
    ];
    click(ui, "gallery", "view-notifications", &page_shown)?;

    // A notification stays on the screen while the pointer is on it. Thus we move the pointer to
    // the place of the notification before it appears, and press the button `Delete` with the
    // keyboard. The button comes after the list of the views, so one `Tab` moves the focus to it.
    let place = look.notification_place(DEFAULT_SCREEN, Corner::default(), 0);
    ui.move_to(place.center())?;
    ui.key("tab")?;
    let sent = [
        NOTIFICATION_SHOWN,
        "notifications: widget action-1 ",
        "notifications: widget notification-1 ",
        "bar: widget notifications-text ",
        GALLERY_COMMANDS_CHANGED,
    ];
    press_key(ui, "spc", &sent)?;
    let workspaces = &GALLERY_AND_TERMINAL_ON_TWO_WORKSPACES;
    shot_when_error_free(ui, "session-notification", look, |screen| {
        screen.check_bar(workspaces)?;
        screen.check_only_notification()
    })?;

    // The bell loses its number and gets smaller, so the bar prints its new place.
    let bell_moved = "bar: widget notifications ";
    let undone = [NOTIFICATION_HIDDEN, bell_moved, GALLERY_COMMANDS_CHANGED];
    click(ui, "notifications", "action-1", &undone)?;
    shot_of_workspaces(ui, "session-after-undo", look, workspaces)
}

fn open_a_menu_above_the_shortcut_sheet(ui: &mut UiSession, look: &Look) -> Result<(), String> {
    let sheet = look.work_area_below_bar(DEFAULT_SCREEN);
    let pointer = look.pointer_inside_bottom_right_corner(sheet);
    ui.move_to(pointer)?;
    press_with_super(ui, &["slash"], &[SHEET_SHOWN])?;
    shot_when_error_free(ui, "session-shortcut-sheet", look, |screen| {
        screen.check_shortcut_sheet(Role::AccentBorder)
    })?;

    let menu_shown = ["bar: widget keyboard-layout-menu "];
    click(ui, "bar", "keyboard-layout", &menu_shown)?;
    // The menu has the keyboard, so the sheet has gray accents.
    shot_when_error_free(ui, "session-menu-above-sheet", look, |screen| {
        screen.check_shortcut_sheet(Role::BorderStrong)
    })?;
    press_key(ui, "esc", &[POPUP_CLOSED])?;
    ui.move_to(pointer)?;
    shot_when_error_free(ui, "session-sheet-after-menu", look, |screen| {
        screen.check_shortcut_sheet(Role::AccentBorder)
    })?;

    press_key(ui, "esc", &[SHEET_HIDDEN])?;
    let workspaces = &GALLERY_AND_TERMINAL_ON_TWO_WORKSPACES;
    shot_of_workspaces(ui, "session-after-sheet", look, workspaces)
}

fn select_the_dark_theme(ui: &mut UiSession, light: &Look) -> Result<(), String> {
    search_until_first_result_is(ui, "Settings")?;
    let markers = [
        "settings: ready",
        "settings: widget setting-theme ",
        ICON_OF_SECOND_WINDOW_SHOWN,
        GALLERY_RESIZED,
    ];
    open_first_result(ui, &markers)?;
    let workspaces = workspace_1_before_2(ShownWindows {
        app_ids_left_of_focused: &[GALLERY],
        focused_app_id: SETTINGS,
        app_ids_right_of_focused: &[],
    });
    shot_of_workspaces(ui, "session-settings", light, &workspaces)?;

    let list_shown = ["settings: widget select-list "];
    click(ui, "settings", "setting-theme", &list_shown)?;
    let select_option_after_light = |ui: &mut UiSession| {
        ui.key("down")?;
        ui.key("ret")
    };
    act_and_wait_error_free(ui, "theme", select_option_after_light, &[POPUP_CLOSED])?;
    let dark = Look::built_in(Base::Dark);
    shot_of_workspaces(ui, "session-dark", &dark, &workspaces)?;

    press_with_super(ui, &["3"], &[DESKTOP_HINT_SHOWN])?;
    let workspaces = Workspaces {
        before_shown: &[
            HiddenWorkspace {
                number: 1,
                window_count: TWO_WINDOWS,
            },
            HiddenWorkspace {
                number: 2,
                window_count: ONE_WINDOW,
            },
        ],
        shown: ShownWorkspace {
            number: 3,
            windows: None,
        },
        after_shown: &[],
    };
    shot_of_workspaces(ui, "session-dark-empty-workspace", &dark, &workspaces)
}

#[test]
fn a_user_works_in_the_full_session() {
    UiRun::new("session", host_env!())
        .run(|ui| {
            let light = Look::built_in(Base::Light);
            wait_for_the_session(ui, &light)?;
            use_a_command_in_the_terminal(ui, &light)?;
            open_the_gallery_beside_the_terminal(ui, &light)?;
            use_two_workspaces(ui, &light)?;
            undo_a_deletion_in_its_notification(ui, &light)?;
            open_a_menu_above_the_shortcut_sheet(ui, &light)?;
            select_the_dark_theme(ui, &light)?;
            check_no_error_lines(ui)
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
