# The design of the muffin user interface

This report specifies how the muffin user interface looks and how it behaves.
It contains the design only. It contains no code.

![The mock shows a screen in the light theme. The menu bar is at the top, and three tiled windows are below it.](mocks/overview-light.svg)

## The visual direction

- **Calm and minimal.** Surfaces are flat, corners are square, and lines are thin. There are no shadows, no transparency, and no decoration.
- **Pastel on cool gray.** The surfaces are cool grays. One pastel accent, peach, is the only strong color. The light theme is the default. This report also specifies a dark theme.
- **Tiled.** Windows fill the screen and do not overlap. There are no desktop icons, no dock, and no taskbar. A menu bar is at the top of the screen. A launcher opens when the user requests it.
- **Instant.** The interface answers each input in the next frame. Nothing moves in answer to an input.
- **The accent shows where the input goes.** Two things on the screen show the accent. One is the place that gets the key presses: the focused window, or a system overlay that has the keyboard. The other is the cell with the number of the active workspace in the menu bar.
- **Each value is a setting.** Each color, size, and time in this report is a default value. A theme or a user can change it.

## How to read this report

Each page is short and is about one topic. If you want more detail, open a link.
The first line of each page is a path. Use the path to go back.

## Topics

| Topic | What the page tells you |
|---|---|
| [Design brief](brief.md) | This page gives the decisions of the project owner. The design obeys these decisions. |
| [Principles](principles.md) | This page gives the seven rules that decide all other pages. |
| [Color palette](palette.md) | This page gives all colors with their names and hex values. |
| [Theme](theme/README.md) | This page gives the color roles, the light theme, the dark theme, and all other named values. |
| [Typography](typography.md) | This page gives the typefaces, the text styles, and the rules for text. |
| [Shapes and spacing](shapes-and-spacing.md) | This page specifies the corners, the lines, the spacing scale, and the row heights. |
| [Iconography](iconography.md) | This page specifies the icon grid, the icon style, and the icon set. |
| [Components](components/README.md) | This page has a link to one page for each part of the interface, from the window to the checkbox. |
| [Behaviors](behaviors/README.md) | This page is about states, focus, motion, speed, the keyboard, tiling, and workspaces. |
| [Style guidelines](guidelines/README.md) | This page tells you how to build an application that agrees with the design. The topics are layout, menus, text, and accessibility. |

## The parts of the screen

| Part | Page |
|---|---|
| The bar at the top shows the workspaces, the window title, and the status items. | [Menu bar](components/menu-bar.md) |
| The tiled windows have a title bar and a menu row. | [Window](components/window.md) |
| This area is behind the windows. | [Desktop](components/desktop.md) |
| This search field opens applications, files, and commands. | [Launcher](components/launcher.md) |
| These messages are at the bottom left. | [Notification](components/notification.md) |
