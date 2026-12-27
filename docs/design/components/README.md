[Design](../README.md) › Components

# Components

A component is one part of the interface. Each component has one page.
Applications use these components and do not make their own components.

![This mock shows a window with a dialog. The dialog contains a text input, a select, a checkbox, and two buttons.](../mocks/dialog.svg)

## The screen

| Component | What it is |
|---|---|
| [Desktop](desktop.md) | The desktop is the area behind the windows. |
| [Menu bar](menu-bar.md) | The menu bar is the bar at the top. It shows the workspaces, the window title, and the status items. |
| [Window](window.md) | A window is a tile that has a title bar and a menu row. |
| [Launcher](launcher.md) | The launcher is the search field that opens applications, files, and commands. |
| [Notification](notification.md) | A notification is a message at the bottom left. |
| [Login screen](login-screen.md) | The login screen is the screen where a user starts a session. |
| [Lock screen](lock-screen.md) | The lock screen is the screen that protects a session. |
| [Cursor](cursor.md) | The cursor page shows the shapes of the cursor, and the caret. |

## Controls

| Component | What it is |
|---|---|
| [Button](button.md) | A button starts a command. |
| [Text input](text-input.md) | A text input takes one line of text. |
| [Checkbox](checkbox.md) | A checkbox selects or clears one option. |
| [Radio button](radio-button.md) | A radio button selects one option from a small group. |
| [Toggle](toggle.md) | A toggle sets a function to on or off. |
| [Slider](slider.md) | A slider sets a value in a range. |
| [Select](select.md) | A select opens a list and selects one option from it. |
| [Scrollbar](scrollbar.md) | A scrollbar shows and changes the position in long content. |

## Containers

| Component | What it is |
|---|---|
| [Menu](menu.md) | The menu page shows the menu row of a window, and the list of commands that opens from it. |
| [Dialog](dialog.md) | A dialog is a question or a short form inside a window. |
| [Tabs](tabs.md) | Tabs put some views in one area. Only one view is visible. |
| [List](list.md) | A list has rows of items that the user can select. |

## How to read a component page

Each page has the same sections.

| Section | Content |
|---|---|
| Mock | This section shows an example in the light theme and the dark theme. |
| Sizes | This section gives each size in pixels at a global scale of 1. |
| Colors | This section gives the [color role](../theme/roles.md) of each part. It also gives the palette color in the two themes. |
| States | This section tells how the component looks in the states default, hover, focus, pressed, and disabled. |
| Rules | This section tells how the component behaves, and when to use it. |

The page [states](../behaviors/states.md) contains the common rules for the five states.
