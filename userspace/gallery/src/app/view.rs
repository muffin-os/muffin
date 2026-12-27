#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViewGroup {
    Controls,
    Containers,
    Screen,
    Styles,
}

impl ViewGroup {
    pub const ALL: [Self; 4] = [Self::Controls, Self::Containers, Self::Screen, Self::Styles];

    pub const fn submenu_label(self) -> &'static str {
        match self {
            Self::Controls => "Show a control",
            Self::Containers => "Show a container",
            Self::Screen => "Show a part of the screen",
            Self::Styles => "Show a style",
        }
    }
}

macro_rules! views {
    ($($View:ident = $id:literal, $label:literal, $group:ident;)+) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum View {
            $($View,)+
        }

        impl View {
            pub const ALL: [Self; [$($id),+].len()] = [$(Self::$View),+];

            pub const fn id(self) -> &'static str {
                match self {
                    $(Self::$View => $id,)+
                }
            }

            pub const fn label(self) -> &'static str {
                match self {
                    $(Self::$View => $label,)+
                }
            }

            pub const fn group(self) -> ViewGroup {
                match self {
                    $(Self::$View => ViewGroup::$group,)+
                }
            }
        }
    };
}

views! {
    Buttons = "buttons", "Buttons", Controls;
    TextInputs = "text-inputs", "Text inputs", Controls;
    Checkboxes = "checkboxes", "Checkboxes", Controls;
    RadioButtons = "radio-buttons", "Radio buttons", Controls;
    Toggles = "toggles", "Toggles", Controls;
    Sliders = "sliders", "Sliders", Controls;
    Selects = "selects", "Selects", Controls;
    Scrollbars = "scrollbars", "Scrollbars", Controls;
    ProgressBars = "progress-bars", "Progress bars", Controls;
    Menus = "menus", "Menus", Containers;
    Dialogs = "dialogs", "Dialogs", Containers;
    Tabs = "tabs", "Tabs", Containers;
    Lists = "lists", "Lists", Containers;
    Bin = "bin", "Bin", Containers;
    Notifications = "notifications", "Notifications", Screen;
    Cursor = "cursor", "Cursor", Screen;
    TextStyles = "text-styles", "Text styles", Styles;
    Colors = "colors", "Colors", Styles;
    Icons = "icons", "Icons", Styles;
}

impl View {
    pub fn next_view(self) -> Option<Self> {
        Self::ALL.get(self as usize + 1).copied()
    }

    pub fn previous_view(self) -> Option<Self> {
        let index = (self as usize).checked_sub(1)?;
        Some(Self::ALL[index])
    }

    pub const fn design_rules(self) -> &'static [&'static str] {
        // The design in `docs/design/` is not on the disk of the system, so we copy its sentences.
        match self {
            Self::Buttons => &[
                "A button starts a command. Its label tells what the command does.",
                "A button starts its command on the release. When the cursor leaves the button \
                 before the release, nothing occurs.",
                "Space activates the button that has the focus. Enter activates the primary \
                 button of the view.",
                "A danger button is never the primary button.",
            ],
            Self::TextInputs => &[
                "A text input takes one line of text from the user.",
                "Each text input has a visible label above it or to its left. A placeholder is \
                 an example. It is not a label.",
                "The caret does not blink by default.",
                "Enter activates the primary button of the form.",
            ],
            Self::Checkboxes => &[
                "A checkbox selects or clears one option. Each checkbox is independent of the \
                 other checkboxes.",
                "The value changes on the press. Space changes the value of the checkbox that \
                 has the focus.",
                "Use the mixed value only for a checkbox that controls a group.",
            ],
            Self::RadioButtons => &[
                "A radio button selects one option from a small group. Only one radio button of \
                 a group is on.",
                "The group is one stop for the Tab key. The arrow keys move the selection inside \
                 the group.",
                "Use radio buttons for 2 to 5 options. For more options, use a select.",
            ],
            Self::Toggles => &[
                "A toggle sets one function to on or off. The change applies immediately.",
                "The position of the thumb shows the value. The color is the second sign.",
                "In a form with a button that applies the changes, use a checkbox.",
            ],
            Self::Sliders => &[
                "A slider sets a value in a range, for example the volume.",
                "The value applies while the user moves the thumb.",
                "The arrow keys change the value by one step. Shift and an arrow key change it \
                 by 10 steps. Home and End move the thumb to the two ends.",
            ],
            Self::Selects => &[
                "A select shows one selected option. A press opens a list that contains all \
                 options.",
                "When the list is closed, the arrow keys change the selection directly.",
                "Use a select for 5 options or more. For fewer options, use radio buttons.",
            ],
            Self::Scrollbars => &[
                "A scrollbar shows the position in content that is longer than its view.",
                "A press on the track above or below the thumb moves the content by one page.",
                "Page Up, Page Down, Home, and End move the content of the view that has the \
                 focus.",
            ],
            Self::ProgressBars => &[
                "A command never blocks the window. The user can continue to work, and can \
                 cancel the command.",
                "Work shorter than 150 ms shows no progress sign.",
                "After 150 ms, a progress bar shows at the place of the work. The cursor gets \
                 the progress shape above that window.",
            ],
            Self::Menus => &[
                "A menu is a list of commands. It opens when the user requests it.",
                "A menu item always stays in the menu. A command that is not possible now is \
                 disabled, and its tooltip tells the reason.",
                "Alt moves the focus to the menu row. Esc closes one level.",
                "A context menu opens at the cursor on a press of the secondary mouse button.",
            ],
            Self::Dialogs => &[
                "A dialog asks a question or shows a short form.",
                "Enter activates the primary button. Esc activates Cancel.",
                "When the user cannot undo the command, use a danger button. The focus starts \
                 on Cancel.",
                "When the user can undo the command, do not ask for a confirmation.",
            ],
            Self::Tabs => &[
                "Tabs put some views into one area. Only one view is visible at a time.",
                "The tab strip is one stop for the Tab key. The arrow keys move between the \
                 tabs. Ctrl+Tab goes to the next tab from all places in the window.",
                "Use tabs for 2 to 7 views of the same kind. Do not put tabs inside tabs.",
            ],
            Self::Lists => &[
                "A list shows items in rows. The user can select a row and open it.",
                "A press selects the row. A double press or Enter opens the row.",
                "Ctrl with a press adds a row to the selection. Shift with a press selects all \
                 rows between two rows.",
                "A press on a column header sorts the list by that column.",
            ],
            Self::Bin => &[
                "An empty view shows one sentence. This sentence says why the view is empty and \
                 what the user can do.",
            ],
            Self::Notifications => &[
                "A notification tells the user about an event that the user does not start at \
                 that moment. It can also follow a command of the user, for example to offer \
                 Undo.",
                "A notification never takes the keyboard focus automatically.",
                "The list of the bell icon contains all notifications.",
            ],
            Self::Cursor => &[
                "The cursor shows the position of the mouse. Its shape shows what a press does \
                 at that position.",
                "The cursor never blocks input. There is no shape that means \"wait and do \
                 nothing\".",
                "The cursor disappears when the user types text. It appears again when the \
                 mouse moves.",
            ],
            Self::TextStyles => &[
                "Use two weights only: 400 and 600. Weight 600 shows importance or the focus.",
                "In a paragraph, keep each line of text shorter than 80 characters.",
                "Do not write words in capital letters only.",
            ],
            Self::Colors => &[
                "The accent shows where the next key press goes.",
                "In a window without the focus, each accent role changes to a gray role.",
                "Color is never the only sign of a state or a meaning.",
            ],
            Self::Icons => &[
                "Icons are thin outline drawings in one color.",
                "Do not use an icon as decoration. An icon is a label or a control.",
                "Use one icon for one meaning in all applications.",
            ],
        }
    }
}
