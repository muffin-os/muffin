use kernel_unix_socket::SOCKET_BUFFER_BYTES;
use test_support::host_env;
use test_support::ui::{UiRun, UiSession};

const CHORD: [&str; 13] = [
    "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m",
];
const EVENTS_PER_KEY_STROKE: usize = 2;
const KEY_EVENTS_PER_CHORD: usize = EVENTS_PER_KEY_STROKE * CHORD.len();

// QEMU ends each chord with one `SYN_REPORT` event. Each event uses one of the buffers that the
// driver of the guest gives to the keyboard, and QEMU drops a chord that needs more buffers.
const REPORT_EVENTS_PER_CHORD: usize = 1;
const KEYBOARD_BUFFER_COUNT: usize = 32;
const _: () = assert!(KEY_EVENTS_PER_CHORD + REPORT_EVENTS_PER_CHORD <= KEYBOARD_BUFFER_COUNT);

const MIN_KEY_EVENT_BYTES: usize = 100;
const CHORDS_FOR_FULL_SOCKET: usize =
    SOCKET_BUFFER_BYTES / MIN_KEY_EVENT_BYTES / KEY_EVENTS_PER_CHORD + 1;
const MAX_CHORDS_AFTER_FULL_SOCKET: usize = 200;

const DISCONNECTED: &str = "compositor: client error";

fn type_until_disconnected(ui: &mut UiSession) -> Result<(), String> {
    for _ in 0..MAX_CHORDS_AFTER_FULL_SOCKET {
        if ui.count_lines_with(DISCONNECTED) > 0 {
            return Ok(());
        }
        ui.chord(&CHORD)?;
    }
    ui.wait_for_lines(0, &[DISCONNECTED])
}

#[test]
fn a_silent_client_does_not_stop_the_compositor() {
    UiRun::new("unread_events", host_env!())
        .run(|ui| {
            ui.wait_for("app=input-silent")?;
            let (left, top) = ui.widget("input-first")?.top_left();
            for _ in 0..CHORDS_FOR_FULL_SOCKET {
                ui.chord(&CHORD)?;
            }
            // The compositor keeps the next events for the client, so it is still connected.
            ui.check_no_line(0, DISCONNECTED)?;
            // The silent window opened at the right after the first window printed its place, but
            // the top-left corner did not move.
            ui.move_to((left + 1, top + 2))?;
            ui.wait_for("input-first: pointer=1,2")?;

            type_until_disconnected(ui)?;
            ui.wait_for("input-first: focus=true")
        })
        .unwrap_or_else(|e| panic!("{e}"));
}
