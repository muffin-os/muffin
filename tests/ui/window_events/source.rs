use editor::Editor;
use muffin_theme::Role;

fn main() {
    Editor {
        name: "source",
        background: Role::Surface,
        program_after_first_frame: Some("/bin/events-target"),
    }
    .run();
}
