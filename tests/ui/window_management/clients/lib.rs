mod layer;
mod window;

use std::io;
use std::process::Command;

use egui::Event;
use egui_muffin::ActivateEvent;
pub use layer::{LayerInput, TestLayer, centered_row};
pub use window::TestWindow;

pub fn start_program(name: &str) -> io::Result<()> {
    Command::new(format!("/bin/{name}")).spawn().map(drop)
}

fn activation_for(action: Option<&str>) -> ActivateEvent {
    ActivateEvent {
        action: action.map(str::to_owned),
        anchor: None,
    }
}

struct TextReport {
    program: String,
    typed: String,
}

impl TextReport {
    fn new(program: &str) -> Self {
        Self {
            program: program.to_owned(),
            typed: String::new(),
        }
    }

    fn update(&mut self, events: &[Event]) {
        for event in events {
            if let Event::Text(text) = event {
                self.typed.push_str(text);
                println!("{}: text={}", self.program, self.typed);
            }
        }
    }
}
