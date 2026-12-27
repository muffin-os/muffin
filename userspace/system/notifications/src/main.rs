mod client;
mod launch;
mod server;

use std::io;
use std::process::exit;

use client::Client;

const NAME: &str = "notifications";

fn run() -> io::Result<()> {
    let mut client = Client::open()?;
    println!("{NAME}: listening on {}", muffin_notify::SOCKET_PATH);
    loop {
        if !client.do_pending_work()? {
            client.wait_for_work()?;
        }
    }
}

fn main() {
    if let Err(e) = run() {
        println!("{NAME}: FAIL {e}");
        exit(1);
    }
}
