[Design](../README.md) › [Behaviors](README.md) › Keyboard

# Keyboard

The keyboard is the primary input. A user can do each action without the mouse, and the interface shows how.

## Three modifier keys, three jobs

| Key | Job | Example |
|---|---|---|
| `Super` | The key is for the system: windows, workspaces, and the launcher. | `Super`+`Space` |
| `Ctrl` | The key is for the commands of the application. | `Ctrl`+`C` |
| `Alt` | The key is for the menu row of the window. | Press `Alt`. Then press the arrow keys. |

An application does not use `Super`. Thus a system shortcut works in each application.

## System shortcuts

| Shortcut | Action |
|---|---|
| `Super`+`Space` | Open the [launcher](../components/launcher.md). |
| `Super`+`/` | Show the shortcut sheet. |
| `Super`+arrow key | Move the focus to the window in that direction. |
| `Super`+`Shift`+arrow key | Move the window in that direction. |
| `Super`+`Q` | Close the window. |
| `Super`+`F` | Make the window fill the workspace, or give the window its previous position and size again. |
| `Super`+`R` | Start to change the size of the window. See [tiling](tiling.md). |
| `Super`+`1` to `9`, and `0` for workspace 10 | Go to a workspace. See [workspaces](workspaces.md). |
| `Super`+`Shift`+`1` to `9`, and `0` for workspace 10 | Move the window to a workspace. |
| `Super`+`Tab` | Go to the workspace that was on the screen before. |
| `Super`+`B` | Move the focus to the [menu bar](../components/menu-bar.md). There, the arrow keys move between the cells, and `Space` activates the cell. `Esc` gives the focus to the window again. |
| `Super`+`N` | Move the focus to the newest [notification](../components/notification.md). |
| `Super`+`Esc` | Lock the screen. |

## Shortcuts that each application has

| Shortcut | Action |
|---|---|
| `Ctrl`+`/` | Search the commands of the application. See [menu](../components/menu.md). |
| `Ctrl`+`,` | Open the settings of the application. |
| `Ctrl`+`Q` | Quit the application. |
| `Tab`, `Shift`+`Tab` | Move the [focus](focus.md) to the next or the previous control. |
| `Space` | Activate the control that has the focus. |
| `Enter` | Activate the primary button of the view. This also applies when a different button has the focus. In a list, an open menu, an open select list, and the launcher, act on the current item. |
| `Esc` | Cancel. This closes the menu, the dialog, or the launcher. |

## The shortcut sheet

![The shortcut sheet shows all shortcuts in four groups. It has a search field.](../mocks/shortcut-sheet.svg)

The shortcut sheet covers the workspace below the menu bar. It has a 2 px border in `accent-border`.
It shows the shortcuts in groups: windows, workspaces, system, and the shortcuts that each application has.
Each shortcut has the value that the user sets. The search also finds the shortcuts of the focused application.

The search field gets the focus immediately. `Esc` closes the sheet. While the sheet is open, no window has the accent.

A key cap is 20 px high. Its text is 12 px and uses `text`. Its padding is 8 px at the left and the right.
It has a `surface-sunken` fill and a 1 px `border-strong` outline.

## Rules

- A shortcut is visible at the place of its command: at the right of its menu item, in its tooltip, and in the launcher.
- The user can change each shortcut. If two commands get the same shortcut, the settings show the conflict and keep the old value.
- A shortcut never needs more than two modifier keys.
- Write keys with their names. Put a `+` between them. See [writing](../guidelines/writing.md).

## Related pages

- The page [Focus](focus.md) tells you how the focus moves with the keyboard.
- The page [Accessibility](../guidelines/accessibility.md) describes full keyboard access.
