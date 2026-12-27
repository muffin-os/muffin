use layer_client::{Panel, run_layer};
use muffin_theme::{Length, Role};
use test_guest::{exit_on_error, light_length, top_bar};

fn main() {
    let panel = Panel::new("bar", Role::SurfaceRaised, None);
    let options = top_bar(light_length(Length::SizeRow));
    exit_on_error("bar", run_layer(panel, options));
}
