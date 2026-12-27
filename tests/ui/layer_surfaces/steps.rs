use muffin_theme::Base;
use test_look::Look;
use test_support::probe_line::WidgetLine;
use test_support::ui::{DEFAULT_SCREEN, UiSession};

/// Waits until an activation can show each of the layer surfaces, and until the window has the
/// focus and fills the screen.
pub fn wait_for_clients(ui: &mut UiSession, layer_clients: &[&str]) -> Result<(), String> {
    let look = Look::built_in(Base::Light);
    let content = look.window_content(look.only_tile(DEFAULT_SCREEN));
    let mut markers = vec![
        "window: focus=true".to_owned(),
        WidgetLine::of_surface("window", content).to_string(),
    ];
    markers.extend(layer_clients.iter().map(|name| format!("{name}: ready")));
    ui.wait_for_lines(0, &markers)
}
