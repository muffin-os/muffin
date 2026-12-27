use std::process::exit;

use gallery_app::{Gallery, SystemOffer};
use muffin_ui::icons::Icon;
use muffin_ui::runtime;

fn main() {
    let mut app = Gallery::new(|notification| Box::new(SystemOffer::send(notification)));
    if let Err(error) = runtime::run_application("gallery", Icon::Image, |ui| app.show(ui)) {
        println!("gallery: FAIL {error}");
        exit(1);
    }
}
