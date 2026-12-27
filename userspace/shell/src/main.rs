use std::path::PathBuf;
use std::process::exit;
use std::time::Instant;
use std::{env, io, mem};

use compositor_protocol::Connection;
use compositor_protocol::seat::{
    GetClipboardRequest, GetClipboardResponse, SeatRequest, SeatResponse, call,
};
use egui::Context;
use muffin_ui::icons::Icon;
use muffin_ui::runtime;
use terminal_app::{System, TerminalApp};

fn read_clipboard() -> io::Result<String> {
    let connection = Connection::open()?;
    let request = SeatRequest::GetClipboard(GetClipboardRequest {});
    match call(connection.stream(), request)? {
        SeatResponse::GetClipboard(GetClipboardResponse { text }) => Ok(text),
        other => Err(io::Error::other(format!("unexpected answer {other:?}"))),
    }
}

fn power_off() {
    muffin_sys::poweroff()
}

// The tests of the full system find the window on the screen with this line.
fn print_window(ctx: &Context) {
    if let Some(window) = ctx.input(|input| input.viewport().inner_rect) {
        println!(
            "shell: window {}x{} at ({},{})",
            window.width(),
            window.height(),
            window.left(),
            window.top()
        );
    }
}

fn main() {
    let cwd = env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let system = System {
        read_clipboard: Box::new(read_clipboard),
        power_off: Box::new(power_off),
        now: Box::new(Instant::now),
    };
    let mut app = TerminalApp::new(&cwd, system);
    let mut is_first_frame = true;
    let result = runtime::run_application("shell", Icon::Terminal, |ui| {
        if mem::take(&mut is_first_frame) {
            print_window(ui.ctx());
        }
        app.show(ui);
    });
    if let Err(error) = result {
        println!("shell: FAIL {error}");
        exit(1);
    }
}
