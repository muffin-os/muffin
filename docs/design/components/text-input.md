[Design](../README.md) › [Components](README.md) › Text input

# Text input

A text input takes one line of text from the user.

![This mock shows a text input in each state. The text input is empty, has text, or has text that is not valid.](../mocks/text-input.svg)

## Sizes

| Part | Size |
|---|---|
| Height | The text input is 28 px high. On the login screen and the lock screen, it is 36 px high. In the launcher, it is 44 px high. |
| Padding left and right | 8 px |
| Text | The text is 14 px / 20 px. In the launcher, the text is 18 px / 24 px. |
| Outline | 1 px |
| Caret | The caret is 2 px wide and 18 px high. |
| Label above the input | The text is 12 px / 16 px. The gap between the label and the text input is 4 px. |
| Message below the input | The text is 12 px / 16 px. The gap between the text input and the message is 4 px. |
| Icon inside the input | The icon is 16 px. It is 8 px from the edge. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill | `surface-sunken` | `white` | `slate-950` |
| Outline | `border-strong` | `slate-500` | `slate-400` |
| Text | `text` | `slate-900` | `slate-100` |
| Placeholder and label | `text-muted` | `slate-600` | `slate-400` |
| Caret | `accent-border` | `peach-600` | `peach-300` |
| Background of the selected text | `selection` | `peach-200` | `peach-700` |
| Outline when the text is not valid | `danger-border` | `rose-600` | `rose-300` |
| Icon and message when the text is not valid | `danger-text` | `rose-700` | `rose-300` |

## States

| State | Look |
|---|---|
| default | The text input has the colors in the color table. |
| hover | The outline changes to `text` (`slate-900` / `slate-100`). The cursor has the shape `text`. |
| focus | The text input has a 2 px [focus ring](../behaviors/focus.md) in `accent-border`, with a 2 px gap. The caret is visible. |
| pressed | The look is the same as in the focus state. The press gives the focus to the text input and puts the caret at the cursor. |
| disabled | The text input has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The text is in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- Each text input has a visible label above it or to its left. A placeholder is an example. It is not a label.
- The caret does not blink by default. See [cursor](cursor.md).
- When the text is not valid, the text input has the danger outline, the `danger` icon, and a message below it. The message tells how to correct the text.
- Do not show the danger state while the user types for the first time. Show it when the focus leaves the text input.
- `Enter` activates the primary [button](button.md) of the form.
- `Esc` restores the old text only when the text input is not in an overlay and has a change.
- In a dialog, the launcher, or the shortcut sheet, `Esc` closes the overlay. See [overlays](../behaviors/overlays.md).
- A password input shows a dot for each character. An icon button with the `eye` icon shows the text.
- A search input has the `search` icon at its left. It shows results immediately, while the user types.

## Related pages

- [Select](select.md) is the control to use when the user must select from known options.
- [Launcher](launcher.md) and [login screen](login-screen.md) show the large text inputs.
