use std::{fmt, io};

use compositor_protocol::shell::{
    FocusedWindow, ShellClient, ShellEvent, Snapshot, StatusChangedEvent, Workspace,
};
use test_guest::{exit_on_error, program_name};

struct SnapshotLine<'a>(&'a Snapshot);

impl fmt::Display for SnapshotLine<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self(snapshot) = self;
        f.write_str("snapshot")?;
        for Workspace {
            number,
            windows,
            needs_attention,
        } in &snapshot.workspaces
        {
            let active = if *number == snapshot.active_workspace {
                "*"
            } else {
                ""
            };
            let attention = if *needs_attention { "!" } else { "" };
            let titles = joined(windows.iter().map(|window| window.title.as_str()));
            write!(f, " {number}{active}{attention}[{titles}]")?;
        }
        if let Some(FocusedWindow { commands, .. }) = &snapshot.focused_window
            && let Some(window) = snapshot.focused_shell_window()
        {
            let ids = joined(commands.iter().map(|command| command.id.as_str()));
            write!(
                f,
                " focused={} app={} icon={} commands=[{ids}]",
                window.title, window.app_id, window.icon
            )?;
        }
        if let Some(position) = snapshot.fill_position() {
            write!(f, " fill={position}")?;
        }
        f.write_str(" end")
    }
}

fn joined<'a>(texts: impl Iterator<Item = &'a str>) -> String {
    texts.collect::<Vec<_>>().join(",")
}

fn run(name: &str) -> io::Result<()> {
    let (state, mut subscription) = ShellClient::open()?.subscribe()?;
    println!("{name}: {}", SnapshotLine(&state.snapshot));
    loop {
        match subscription.next_event()? {
            ShellEvent::Snapshot(snapshot) => println!("{name}: {}", SnapshotLine(&snapshot)),
            ShellEvent::StatusChanged(StatusChangedEvent { key, value }) => {
                println!("{name}: status {key}={value:?}");
            }
        }
    }
}

fn main() {
    let name = program_name();
    exit_on_error(name, run(name));
}
