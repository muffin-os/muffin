[Design](../README.md) › [Components](README.md) › Dialog

# Dialog

A dialog asks a question or shows a short form. The user must answer or cancel the dialog before the work in the window continues.
A dialog is inside the window that owns it. A dialog is not a window, and it does not float.

![This mock shows a dialog with a form in the light theme. It also shows a dialog for a permanent deletion in the dark theme.](../mocks/dialog.svg)

## Sizes

| Part | Size |
|---|---|
| Position | The dialog is directly below the menu row. It is in the horizontal center of the window. |
| Width | The dialog is 360 px wide. In a window that is narrower than 392 px, the dialog has the full width of the content. |
| Largest height | The largest height is the height of the content area. The text of the dialog scrolls, and the buttons stay visible. |
| Border | The border is 2 px wide on the left, the right, and the bottom. There is no border at the top. |
| Padding | 16 px |
| Title | The text size is 16 px / 24 px. The weight is 600. |
| Text | 14 px / 20 px |
| Distance between two form rows | 16 px |
| Buttons | The buttons are 28 px high. They are at the bottom right. The distance between two buttons is 8 px. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill | `surface-raised` | `slate-100` | `slate-800` |
| Border | `accent-border` | `peach-600` | `peach-300` |
| Border in a window without the focus | `border-strong` | `slate-500` | `slate-400` |
| Title and text | `text` | `slate-900` | `slate-100` |
| Label of a form row | `text-muted` | `slate-600` | `slate-400` |
| Warning icon | `warning-text` | `butter-700` | `butter-300` |

## States

| State | Look |
|---|---|
| default | The dialog covers the top of the content. The other content stays visible. |
| hover | The controls in the dialog show their hover states. The content behind the dialog shows no hover state. |
| focus | The keyboard focus is in the dialog and stays there. `Tab` moves the focus only through the controls of the dialog. |
| pressed | A press on the content behind the dialog has no effect. The focus stays in the dialog. |
| disabled | While the command of the dialog runs, the button that starts the command is disabled. A progress bar is visible. `Cancel` stays active and stops the command. See [response](../behaviors/response.md). |

## Rules

- A dialog blocks only its window. The user can continue to use all other windows.
- A dialog appears immediately. There is no animation. A window shows a maximum of one dialog.
- In a window without the focus, the border of the dialog is `border-strong`.
- `Space` activates the control that has the focus. `Esc` activates `Cancel`.
- `Enter` activates the primary [button](button.md). `Enter` also does this when a different button has the focus.
- The title is a statement or a question that tells the user what occurs: `Export the note`, `Delete 3 notes permanently?`.
- The buttons name the actions. Do not use `OK`, `Yes`, or `No`.
- When the user can undo the command, do not ask for a confirmation. Do the command. Then show `Undo` in a [notification](notification.md).
- When the user cannot undo the command, use a danger button. The focus starts on `Cancel`.
- A dialog that has a danger button has no primary button. Thus `Enter` has no effect there. `Space` on `Cancel` cancels the command. `Esc` also cancels the command.
- For a long form or for settings, use a view in the window. Do not use a dialog. See [application layout](../guidelines/app-layout.md).

## Related pages

- [Overlays](../behaviors/overlays.md): This page gives the order of dialogs, menus, and the launcher.
- [Writing](../guidelines/writing.md): This page gives the words for titles and buttons.
