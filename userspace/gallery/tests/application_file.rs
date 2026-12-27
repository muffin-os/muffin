use std::path::Path;

use launcher_core::applications;
use muffin_ui::icons::Icon;

#[test]
fn given_application_file_when_loaded_then_the_launcher_finds_the_gallery() {
    let file = std::env::var("APPLICATION_FILE").expect("the path of the file");
    let directory = Path::new(&file).parent().expect("a directory");
    let loaded = applications::load(directory);
    assert_eq!(loaded.errors, []);
    let application = loaded
        .applications
        .iter()
        .find(|application| application.app_id == "gallery")
        .expect("the gallery");
    assert_eq!(application.name, "Gallery");
    // `muffinos/parts/gallery.bzl` puts the program at this path.
    assert_eq!(application.program, "/bin/gallery");
    assert_eq!(application.icon, Icon::Image);
}
