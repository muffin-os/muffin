use std::borrow::Cow;

use crate::view::View;

macro_rules! actions {
    ($($Action:ident = $id:literal, $label:literal;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Action {
            $($Action,)+
            OpenView(View),
        }

        impl Action {
            pub fn all() -> impl Iterator<Item = Self> {
                let views = View::ALL.into_iter().map(Self::OpenView);
                [$(Self::$Action),+].into_iter().chain(views)
            }

            pub fn id(self) -> Cow<'static, str> {
                match self {
                    $(Self::$Action => Cow::Borrowed($id),)+
                    Self::OpenView(view) => Cow::Owned(format!("show-{}", view.id())),
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$Action => $label,)+
                    Self::OpenView(view) => view.label(),
                }
            }
        }
    };
}

actions! {
    New = "new", "New";
    Export = "export", "Export…";
    CountWords = "count-words", "Count the words";
    StopCount = "stop-count", "Stop the count";
    Restore = "restore", "Restore the deleted notes";
    DeleteAll = "delete-all", "Delete all permanently…";
    Duplicate = "duplicate", "Duplicate";
    Delete = "delete", "Delete";
    ClearSelection = "clear-selection", "Clear the selection";
    ToggleStatusLine = "status-line-switch", "Status line";
    OpenNextView = "show-next", "Show next";
    OpenPreviousView = "show-previous", "Show previous";
}

impl Action {
    pub fn from_id(id: &str) -> Option<Self> {
        Self::all().find(|action| action.id() == id)
    }
}
