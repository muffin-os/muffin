//! This client shows a high window. It covers the middle of the first window.

use std::process::exit;

fn main() {
    let result = input_window::run(
        "second",
        |width, height| (width / 4, height * 3 / 4),
        || Ok(()),
    );
    if let Err(e) = result {
        println!("input-second: FAIL {e}");
        exit(1);
    }
}
