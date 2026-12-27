[Design](../README.md) › [Behaviors](README.md) › Workspaces

# Workspaces

A workspace is one screen full of tiled windows. The user has some workspaces and sees one workspace at a time.
Workspaces replace the taskbar, the dock, and the minimize command.

![The picture shows the menu bar. Its start zone shows the workspaces 1, 2, and 4 with the icons of their applications.](../mocks/menu-bar.svg)

## Which workspaces exist

- A workspace has a number from 1 to 10.
- A workspace exists while it has a window or while it is on the screen.
- The [menu bar](../components/menu-bar.md) shows a cell only for a workspace that exists. In the mock, workspace 3 does not exist.
- When the user leaves a workspace without windows, the workspace does not exist after that.

Thus the user never makes or removes a workspace as a separate step.

## Go to a workspace

| Input | Effect |
|---|---|
| `Super`+`1` to `9`, and `0` for workspace 10 | The workspace with that number appears on the screen. |
| The user presses on a workspace cell. | That workspace appears on the screen on the press. |
| `Super`+`Tab` | The workspace that was on the screen before appears again. |

- The change is immediate. The new workspace shows in the next frame. It does not slide.
- A number without a workspace gives an empty workspace. The empty workspace shows the hint of the [desktop](../components/desktop.md).
- The system records the focused window of each workspace. That window has the focus again when the workspace appears again.

## Move a window to a workspace

`Super`+`Shift`+`1` to `9`, and `0` for workspace 10, moves the focused window to that workspace.
The screen continues to show the current workspace. Thus the user can continue to work.
The cell of the other workspace shows the icon of the window immediately.

## What a cell shows

| Sign | Meaning |
|---|---|
| The number | The number is the key that goes to the workspace. The key for workspace 10 is `0`. |
| Application icons | The cell shows one icon for each window. The icons are in the order of the windows. |
| The cell has the `accent` fill. The number has weight 600. The cell has a 2 px line in `on-accent`. | This is the active workspace. It is the workspace on the display that has the focus. |
| The cell shows the `dot` icon. The icon is in `on-accent` on the active workspace and in `info-text` on each other workspace. | A window on that workspace needs attention. |

The page [menu bar](../components/menu-bar.md) gives the states of a cell.

## More than one display

- Each display shows one workspace and has its own menu bar.
- The numbers are common to all displays. A workspace stays on the display on which it started.
- `Super` and the number of a workspace on a different display moves the focus to that display.
- `Super`+arrow key moves the focus across the edge to the next display.
- On a display without the focus, the cell of the visible workspace has the `fill` fill. It also has a 2 px line in `border-strong`.
- The launcher, the shortcut sheet, and notifications appear on the display that has the focus.

## Related pages

- The page [Tiling](tiling.md) tells you how windows share one workspace.
- The page [Keyboard](keyboard.md) gives all system shortcuts.
- The page [Focus](focus.md) tells you which element gets the focus after a change.
