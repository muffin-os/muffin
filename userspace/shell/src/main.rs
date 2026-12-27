//! This program is a text shell in an egui window. The output area shows the
//! earlier command lines and their output, and the mouse wheel scrolls it.
//! The text field below it always has the focus in the window. The shell gets
//! the keys while its window has the focus. Enter runs the line.
//!
//! The commands are `echo`, `cd`, `ls`, `tree` and `poweroff`. The shell
//! prints each command line and each output line also to stdout, with the
//! prefix `shell: `. It also prints the times of the first frame and of
//! each frame that runs a command.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::process::exit;
use std::{env, io, mem};

use egui::{CentralPanel, Key, Label, Panel, RichText, ScrollArea, TextEdit, TextStyle, Ui};
use egui_muffin::{App, WindowOptions};
use shell_core::session::{Line, Session};

/// The output area keeps at most this number of lines. A new line beyond
/// it removes the oldest line.
const MAX_OUTPUT_LINES: usize = 1000;

struct Shell {
    session: Session,
    /// This is the text of the text field.
    line: String,
    /// These are the lines of the output area, with the oldest line first.
    output: VecDeque<String>,
    /// `enter` sets the flag. `run` clears it before each frame, because egui
    /// can call `ui` twice in one frame.
    ran_command: bool,
}

impl Shell {
    fn new() -> Self {
        Self {
            session: Session::new(env::current_dir().unwrap_or_else(|_| PathBuf::from("/"))),
            line: String::new(),
            output: VecDeque::new(),
            ran_command: false,
        }
    }

    /// The input panel comes first, so that the output area shows the
    /// output of a command in the frame that runs it.
    fn ui(&mut self, ui: &mut Ui) {
        Panel::bottom("input").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.monospace(self.session.prompt());
                let field = ui.add(
                    TextEdit::singleline(&mut self.line)
                        .font(TextStyle::Monospace)
                        .desired_width(f32::INFINITY),
                );
                if field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter)) {
                    self.enter();
                }
                // The field loses the focus at Enter, and no other widget
                // takes input.
                field.request_focus();
            });
        });
        CentralPanel::default().show(ui, |ui| {
            let row_height = ui.text_style_height(&TextStyle::Monospace);
            ScrollArea::both()
                .auto_shrink(false)
                .stick_to_bottom(true)
                .show_rows(ui, row_height, self.output.len(), |ui, rows| {
                    for row in rows {
                        ui.add(Label::new(RichText::new(&self.output[row]).monospace()).extend());
                    }
                });
        });
    }

    fn enter(&mut self) {
        self.ran_command = true;
        self.session.enter(mem::take(&mut self.line));
        self.session
            .run(|| true, |line| print(&mut self.output, &line));
    }
}

/// This function writes `line` as a line of the output area and to stdout.
fn print(output: &mut VecDeque<String>, Line { prompt, text }: &Line) {
    let line = format!("{prompt}{text}");
    println!("shell: {line}");
    if output.len() == MAX_OUTPUT_LINES {
        output.pop_front();
    }
    output.push_back(line);
}

fn run() -> io::Result<()> {
    let mut app = App::open_with(WindowOptions {
        title: "Shell".to_owned(),
        app_id: "shell".to_owned(),
        icon: "terminal".to_owned(),
    })?;
    let window = app.window_rect();
    println!("shell: window {window}");
    let mut shell = Shell::new();
    for frame in 1.. {
        shell.ran_command = false;
        let times = app.next_frame(|ui| shell.ui(ui))?;
        if app.close_requested() {
            return Ok(());
        }
        if frame == 1 || shell.ran_command {
            println!("shell: frame {frame} {times}");
        }
        if frame == 1 {
            println!("shell: ready");
        }
        if shell.session.is_powering_off() {
            muffin_sys::poweroff();
        }
    }
    Ok(())
}

fn main() {
    if let Err(e) = run() {
        println!("shell: FAIL {e}");
        exit(1);
    }
}
