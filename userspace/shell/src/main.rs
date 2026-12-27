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
use std::path::{Path, PathBuf};
use std::process::exit;
use std::{env, fs, io, mem};

use egui::{CentralPanel, Key, Label, Panel, RichText, ScrollArea, TextEdit, TextStyle, Ui};
use egui_muffin::{App, WindowOptions, screen_size};
use shell_core::command::Command;
use shell_core::path::resolve;
use shell_core::tree::{Entry, tree};

/// The output area keeps at most this number of lines. A new line beyond
/// it removes the oldest line.
const MAX_OUTPUT_LINES: usize = 1000;
/// The shell prefers a window of `WINDOW_SHARE_NUMERATOR /
/// WINDOW_SHARE_DENOMINATOR` of the screen size, in each direction.
const WINDOW_SHARE_NUMERATOR: u32 = 3;
const WINDOW_SHARE_DENOMINATOR: u32 = 5;

struct Shell {
    /// `chdir` is a stub, so the shell keeps the current directory itself.
    /// It is absolute and holds no `.` and no `..`.
    cwd: PathBuf,
    /// This is the text of the text field.
    line: String,
    /// These are the lines of the output area, with the oldest line first.
    output: VecDeque<String>,
    /// `enter` sets the flag. `run` clears it before each frame, because egui
    /// can call `ui` twice in one frame.
    ran_command: bool,
    /// The flag is `true` after a `poweroff` command. The machine stops after
    /// the frame that shows the command.
    is_powering_off: bool,
}

impl Shell {
    fn new() -> Self {
        Self {
            cwd: env::current_dir().unwrap_or_else(|_| PathBuf::from("/")),
            line: String::new(),
            output: VecDeque::new(),
            ran_command: false,
            is_powering_off: false,
        }
    }

    /// The input panel comes first, so that the output area shows the
    /// output of a command in the frame that runs it.
    fn ui(&mut self, ui: &mut Ui) {
        Panel::bottom("input").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.monospace(self.prompt_text());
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

    fn prompt_text(&self) -> String {
        format!("{}> ", self.cwd.display())
    }

    /// This function writes `text` as a line of the output area and to stdout.
    fn print(&mut self, text: &str) {
        println!("shell: {text}");
        if self.output.len() == MAX_OUTPUT_LINES {
            self.output.pop_front();
        }
        self.output.push_back(text.to_owned());
    }

    fn enter(&mut self) {
        self.ran_command = true;
        let line = mem::take(&mut self.line);
        self.print(&format!("{}{line}", self.prompt_text()));
        match Command::parse(&line) {
            Command::Empty => {}
            Command::Echo(text) => self.print(text),
            Command::Cd(path) => self.cd(path.unwrap_or("/")),
            Command::Ls(path) => self.ls(path.unwrap_or(".")),
            Command::Tree(path) => self.tree(path.unwrap_or(".")),
            Command::Poweroff => {
                self.print("powering off");
                self.is_powering_off = true;
            }
            Command::Unknown(name) => self.print(&format!("unknown command: {name}")),
        }
    }

    fn cd(&mut self, path: &str) {
        let target = resolve(&self.cwd, path);
        match fs::metadata(&target) {
            Ok(metadata) if metadata.is_dir() => {}
            Ok(_) => return self.print(&format!("cd: {path}: not a directory")),
            Err(e) => return self.print(&format!("cd: {path}: {e}")),
        }
        match env::set_current_dir(&target) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::Unsupported => {}
            Err(e) => return self.print(&format!("cd: {path}: {e}")),
        }
        self.cwd = target;
    }

    fn ls(&mut self, path: &str) {
        match list_dir(&resolve(&self.cwd, path)) {
            Ok(entries) => {
                for Entry { name, is_dir } in entries {
                    let suffix = if is_dir { "/" } else { "" };
                    self.print(&format!("{name}{suffix}"));
                }
            }
            Err(e) => self.print(&format!("ls: {path}: {e}")),
        }
    }

    fn tree(&mut self, path: &str) {
        let root = resolve(&self.cwd, path);
        if let Err(e) = fs::read_dir(&root) {
            return self.print(&format!("tree: {path}: {e}"));
        }
        for line in tree(&root, &mut |dir| list_dir(dir)) {
            self.print(&line);
        }
    }
}

/// Returns the entries of `dir`, sorted by name.
fn list_dir(dir: &Path) -> io::Result<Vec<Entry>> {
    let mut entries = fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            Ok(Entry {
                name: entry.file_name().to_string_lossy().into_owned(),
                is_dir: entry.file_type().is_ok_and(|kind| kind.is_dir()),
            })
        })
        .collect::<io::Result<Vec<_>>>()?;
    entries.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(entries)
}

fn run() -> io::Result<()> {
    let (screen_width, screen_height) = screen_size()?;
    let mut app = App::open_with(WindowOptions {
        title: "Shell".to_owned(),
        app_id: "shell".to_owned(),
        icon: "terminal".to_owned(),
        preferred_width: screen_width * WINDOW_SHARE_NUMERATOR / WINDOW_SHARE_DENOMINATOR,
        preferred_height: screen_height * WINDOW_SHARE_NUMERATOR / WINDOW_SHARE_DENOMINATOR,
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
        if shell.is_powering_off {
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
