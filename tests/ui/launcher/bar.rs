use std::io;

use egui_muffin::{Anchor, LayerApp, Placement};
use muffin_theme::{Focus, Length, Role};
use test_guest::{FocusReport, exit_on_error, fill_surface, light_color, light_length, top_bar};

const NAME: &str = "bar";

// This placement has the same width as `Anchor::Fill`. The compositor sends no event for the
// change from one to the other, so a frame that asks for it must end without the event.
const FULL_LENGTH: Anchor = Anchor::Start {
    margin: 0,
    length: u32::MAX,
};
const NARROW: Anchor = Anchor::Start {
    margin: 0,
    length: 600,
};

struct Bar {
    app: LayerApp,
    placement: Placement,
    focus: FocusReport,
}

impl Bar {
    fn open() -> io::Result<Self> {
        let options = top_bar(light_length(Length::SizeRow));
        Ok(Self {
            app: LayerApp::open(options)?,
            placement: options.placement,
            focus: FocusReport::new(NAME),
        })
    }

    fn show_frame(&mut self) -> io::Result<()> {
        self.run_passes(&[]).map(drop)
    }

    fn show_and_print_passes(&mut self, place_of_each_pass: &[Anchor]) -> io::Result<()> {
        let pass_count = self.run_passes(place_of_each_pass)?;
        let width = self.app.surface_rect().width;
        println!("{NAME}: width={width} passes={pass_count}");
        Ok(())
    }

    fn run_passes(&mut self, place_of_each_pass: &[Anchor]) -> io::Result<usize> {
        let mut pass_count = 0;
        self.app.next_frame_with_placement(|ui| {
            self.focus.update(ui);
            fill_surface(ui, light_color(Role::Surface, Focus::Focused));
            let place = place_of_each_pass.get(pass_count).copied();
            pass_count += 1;
            place.map(|horizontal| Placement {
                horizontal,
                ..self.placement
            })
        })?;
        Ok(pass_count)
    }
}

fn run() -> io::Result<()> {
    let mut bar = Bar::open()?;
    bar.app.show();
    bar.show_frame()?;
    println!("{NAME}: ready");

    bar.app.request_frame();
    bar.show_and_print_passes(&[FULL_LENGTH])?;
    bar.app.request_frame();
    bar.show_and_print_passes(&[NARROW, Anchor::Fill])?;
    // This frame must start without a request, because the last pass before it asked for a new
    // place.
    bar.show_and_print_passes(&[Anchor::Fill, Anchor::Fill])?;
    loop {
        bar.show_frame()?;
    }
}

fn main() {
    exit_on_error(NAME, run());
}
