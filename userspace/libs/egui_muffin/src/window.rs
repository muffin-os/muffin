use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::{env, io};

use compositor_protocol::seat::InputSerial;
use compositor_protocol::window::{
    DisplayInfoRequest, DisplayInfoResponse, OpenWindowRequest, OpenWindowResponse,
    SetCommandsRequest, SetCommandsResponse, SetTitleRequest, SetTitleResponse, WindowCause,
    WindowCommand, WindowRequest, WindowResponse,
};
use compositor_protocol::{Connection, connect};

use crate::surface::{Surface, call, unexpected};

/// An app of [`WindowOptions::new`] has this icon.
const DEFAULT_ICON: &str = "window";

static HAS_OPENED_WINDOW: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowOptions {
    /// The title is the name of the document or the place that the window shows.
    pub title: String,
    /// All windows of one app have the same id.
    pub app_id: String,
    /// This is the name of an icon, for example `terminal`.
    pub icon: String,
    /// The compositor decides the real size and does not use these two values, because the
    /// windows fill the workspace. The two sides are in display pixels.
    pub preferred_width: u32,
    pub preferred_height: u32,
}

impl Default for WindowOptions {
    /// The title and the application id are the file name of the program.
    fn default() -> Self {
        let program = env::args()
            .next()
            .as_deref()
            .and_then(|path| Path::new(path).file_name()?.to_str())
            .unwrap_or("app")
            .to_owned();
        Self {
            title: program.clone(),
            app_id: program,
            icon: DEFAULT_ICON.to_owned(),
            preferred_width,
            preferred_height,
        }
    }
}

pub fn screen_size_px() -> io::Result<(u32, u32)> {
    let request = WindowRequest::DisplayInfo(DisplayInfoRequest {});
    match compositor_protocol::window::call(&connect()?, request)? {
        WindowResponse::DisplayInfo(DisplayInfoResponse { width, height }) => Ok((width, height)),
        other => Err(unexpected(other)),
    }
}

pub struct Window {
    surface: Surface,
    title: String,
    has_unsaved_changes: bool,
    commands: Vec<WindowCommand>,
}

impl Window {
    pub fn open(options: WindowOptions) -> io::Result<Self> {
        let cause = if HAS_OPENED_WINDOW.load(Ordering::Relaxed) {
            WindowCause::Program
        } else {
            WindowCause::ProgramStart
        };
        Self::open_with_cause(options, cause)
    }

    pub fn open_for_input(options: WindowOptions, input: InputSerial) -> io::Result<Self> {
        Self::open_with_cause(options, WindowCause::Input(input))
    }

    fn open_with_cause(options: WindowOptions, cause: WindowCause) -> io::Result<Self> {
        let WindowOptions {
            title,
            app_id,
            icon,
            preferred_width,
            preferred_height,
        } = options;
        let mut connection = Connection::open()?;
        let request = WindowRequest::OpenWindow(OpenWindowRequest {
            title: title.clone(),
            app_id,
            icon,
            preferred_width,
            preferred_height,
            cause,
        });
        match call(&mut connection, request)? {
            WindowResponse::OpenWindow(OpenWindowResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        HAS_OPENED_WINDOW.store(true, Ordering::Relaxed);
        Ok(Self {
            surface: Surface::new(connection)?,
            title,
            has_unsaved_changes: false,
            commands: Vec::new(),
        })
    }

    pub fn set_title(&mut self, title: &str, has_unsaved_changes: bool) -> io::Result<()> {
        if self.title == title && self.has_unsaved_changes == has_unsaved_changes {
            return Ok(());
        }
        let request = WindowRequest::SetTitle(SetTitleRequest {
            title: title.to_owned(),
            has_unsaved_changes,
        });
        match call(&mut self.surface.connection_mut(), request)? {
            WindowResponse::SetTitle(SetTitleResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        title.clone_into(&mut self.title);
        self.has_unsaved_changes = has_unsaved_changes;
        Ok(())
    }

    pub fn set_commands(&mut self, commands: Vec<WindowCommand>) -> io::Result<()> {
        if self.commands == commands {
            return Ok(());
        }
        let request = WindowRequest::SetCommands(SetCommandsRequest {
            commands: commands.clone(),
        });
        match call(&mut self.surface.connection_mut(), request)? {
            WindowResponse::SetCommands(SetCommandsResponse {}) => {}
            other => return Err(unexpected(other)),
        }
        self.commands = commands;
        Ok(())
    }
}

impl AsRef<Surface> for Window {
    fn as_ref(&self) -> &Surface {
        &self.surface
    }
}

impl AsMut<Surface> for Window {
    fn as_mut(&mut self) -> &mut Surface {
        &mut self.surface
    }
}
