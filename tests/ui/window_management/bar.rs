use std::io;

use muffin_theme::Length;
use test_clients::TestLayer;
use test_guest::{exit_on_error, light_length, program_name, top_bar};

fn run(name: &'static str) -> io::Result<()> {
    let mut bar = TestLayer::open(name, top_bar(light_length(Length::SizeRow)))?;
    bar.app.show();
    loop {
        bar.next_frame(|_| {})?;
    }
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
