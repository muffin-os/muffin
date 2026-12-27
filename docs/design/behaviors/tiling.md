[Design](../README.md) › [Behaviors](README.md) › Tiling

# Tiling

The system puts the windows side by side. Thus the windows fill the workspace. Windows do not overlap, and no window floats.
The default layout is the dwindle layout. Hyprland also has this layout.

![The picture shows the dwindle layout with one, two, three, and four windows. The newest window has the focus.](../mocks/tiling.svg)

## A new window

1. The new window splits the focused window into two equal parts.
2. The split divides the longer side. A wide window splits into left and right. A high window splits into top and bottom.
3. The new window takes the right part or the bottom part. If the user opened the window, it gets the focus.

A window that an application opens by itself splits a window of the same application.
If that application has no window on the workspace, the new window splits the largest window of the workspace.
The new window does not get the focus. It appears with a fade of 80 ms. See [motion](motion.md).

The first window of a workspace fills the workspace.

A window has no smallest size. Thus there is always space for a new window.
If the workspace has a window, a new window always splits a window on the current workspace.

## A window closes

The window that shared the split takes the full space again and gets the focus.

## Move a window

| Input | Effect |
|---|---|
| `Super`+`Shift`+arrow key | The window and the window in that direction exchange their positions. |
| Drag the title bar onto a different window. | A 2 px outline in `accent-border` shows the half to which the window goes. The release puts the window there. |
| `Super`+`Shift`+`1` to `9`, and `0` for workspace 10 | The window goes to that workspace. See [workspaces](workspaces.md). |

## Change the size

| Input | Effect |
|---|---|
| Drag the gap between two windows. | The split moves with the cursor. The cursor has a `resize` shape. |
| Press `Super`+`R`. Then press the arrow keys. | An arrow key moves the right edge or the bottom edge of the focused window by 16 px. If the window is at the right or the bottom edge of the screen, the arrow key moves the opposite edge. `Enter` or `Esc` stops the change of the size. |

The target for the drag is 8 px. It is the 4 px gap and the 2 px border on each side of the gap.
This target is an exception to the rule for the [height of a target](../shapes-and-spacing.md). `Super`+`R` changes the size with the keyboard.
The windows show their new size in each frame of the drag.

## Fill the workspace

`Super`+`F` or a double press on the title bar makes the window fill the workspace. The system hides the other windows.
The [menu bar](../components/menu-bar.md) stays visible. It shows the position after the title, for example `1 of 3`.

- `Super`+arrow key shows the next window, and that window also fills the workspace.
- `Super`+`F` or a double press on the title bar gives the window its previous position and size again. A new window also ends the state.

## Gaps

| Gap | Size |
|---|---|
| This gap is between two windows. | 4 px |
| This gap is between a window and the screen edge or the menu bar. | 4 px |

The gap shows the [desktop](../components/desktop.md).

## Things that do not exist

- No window floats above a different window. A [dialog](../components/dialog.md) is inside its window.
- The system cannot minimize a window. The user moves a window that is not necessary now to a different workspace.
- No command lets the user put windows in free positions by hand.

## Settings

The layout is a setting of the user. A second layout is available. It has one large window and a column of small windows.
A theme sets the gap (`gap.window`) and the border width (`line.window`). See [tokens](../theme/tokens.md).

## Related pages

- The page [Window](../components/window.md) describes the border and the title bar.
- The page [Overlays](overlays.md) describes the elements that can cover a window.
