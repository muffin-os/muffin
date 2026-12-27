use editor::Editor;
use muffin_theme::Role;

fn main() {
    Editor {
        name: "target",
        background: Role::Fill,
        program_after_first_frame: None,
    }
    .run();
}
