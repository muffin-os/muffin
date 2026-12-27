use muffin_theme::Role;
use muffin_ui::{probe, runtime, style};
use test_guest::{exit_on_error, program_name};

fn main() {
    let name = program_name();
    let result = runtime::run(name, |ui| {
        let window = ui.max_rect();
        ui.painter()
            .rect_filled(window, 0.0, style::color(ui.ctx(), Role::Surface));
        probe::widget(ui.ctx(), name, window);
    });
    exit_on_error(name, result);
}
