[Design](../README.md) › [Components](README.md) › Window

# Window

A window is one tile on the desktop. It has a border, a title bar, a menu row, and the content of the application.
Windows do not overlap, and a window never floats.

![This mock shows a window without the focus and a window with the focus, in the light theme and the dark theme.](../mocks/window.svg)

## Sizes

| Part | Size |
|---|---|
| Border | The border is 2 px on all sides. |
| Title bar | The title bar is 28 px high. This height includes the line at its bottom. |
| Application icon | The icon is 16 px. It is 8 px from the left edge. |
| Title | The text is 14 px. It starts 32 px from the left edge. |
| Close button | The button is 28 px × 28 px and is at the right end. Its icon is 16 px. |
| Line at the bottom of the title bar | 1 px |
| Menu row | The menu row is 28 px high. This height includes the line at its bottom. See [menu](menu.md). |
| Smallest size | A window has no smallest size. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Content | `surface` | `slate-50` | `slate-900` |
| Border, without the focus | `border` | `slate-300` | `slate-700` |
| Line at the bottom of the title bar, without the focus | `border` | `slate-300` | `slate-700` |
| Title bar, without the focus | `surface-raised` | `slate-100` | `slate-800` |
| Title and icons, without the focus | `text` | `slate-900` | `slate-100` |
| Border and line at the bottom of the title bar, with the focus | `accent-border` | `peach-600` | `peach-300` |
| Title bar, with the focus | `accent` | `peach-300` | `peach-300` |
| Title and icons, with the focus | `on-accent` | `slate-900` | `slate-900` |

## States

| State | Look |
|---|---|
| default | The window does not have the focus. It has a gray border and a gray title bar. Its title is in weight 400. |
| hover | The window does not change. The close button shows its own hover state. See [button](button.md). |
| focus | The window has an accent border and an accent title bar. Its title is in weight 600. A maximum of one window on the screen has this state. |
| pressed | A press in a window gives the focus to the window on the press. The same press also goes to the content. |
| disabled | A window that shows a [dialog](dialog.md) takes no input in its content. The dialog takes the input. |

## Rules

- The title is the name of the document or the place, for example `Shopping list`. The icon shows the application.
- A document with unsaved changes shows a `•` before its title.
- The close button closes the window. The shortcut is `Super`+`Q`.
- A drag on the title bar moves the window to the place of a different window. See [tiling](../behaviors/tiling.md).
- A double press on the title bar makes the window fill the workspace. A second double press returns the window to its previous place.
- The system shows a window in the frame after the command that opens it. The system draws the border, the title bar, and an empty content area before the application is ready. See [response](../behaviors/response.md).
- An application gets no promise about the size of its window. A window that is too small cuts off its content.
- When an application does not answer for 2 seconds, the title shows `(no answer)` after the name. The close button stays active.
- In a window without the focus, each accent part of the content uses its gray role. See [focus](../behaviors/focus.md).
- While a system overlay has the keyboard, all windows have the look without the focus. The [launcher](launcher.md) is such an overlay.

## Related pages

- [Application layout](../guidelines/app-layout.md) tells about the areas inside the content.
- [Menu structure](../guidelines/menu-structure.md) tells about the menu titles in the menu row.
- [Desktop](desktop.md) tells about the gaps around a window.
