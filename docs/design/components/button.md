[Design](../README.md) › [Components](README.md) › Button

# Button

A button starts a command. Its label tells what the command does.

![This mock shows the kinds of buttons in each state, in the light theme and the dark theme.](../mocks/button.svg)

## Kinds

| Kind | Use |
|---|---|
| Standard | Use this kind for a normal command. |
| Primary | Use this kind for the command that Enter activates. A view has a maximum of one primary button. |
| Danger | Use this kind for a command that destroys data and that the user cannot undo. |
| Icon only | Use this kind for a command that all users know, for example close. This kind has no outline. |

## Sizes

| Part | Size |
|---|---|
| Height | The button is 28 px high. On the login screen and the lock screen, it is 36 px high. |
| Padding left and right | 12 px |
| Smallest width | 64 px |
| Label | The text is 14 px / 20 px and has the weight 400. The label is in the center. |
| Icon | The icon is 16 px and is before the label. The gap between the icon and the label is 8 px. |
| Icon-only button | 28 px × 28 px |
| Outline | 1 px |
| Distance between two buttons | 8 px |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Standard: fill | `fill` | `slate-200` | `slate-700` |
| Standard: outline | `border-strong` | `slate-500` | `slate-400` |
| Standard: label | `text` | `slate-900` | `slate-100` |
| Primary: fill | `accent` | `peach-300` | `peach-300` |
| Primary: outline | `accent-border` | `peach-600` | `peach-300` |
| Primary: label | `on-accent` | `slate-900` | `slate-900` |
| Danger: fill | `fill` | `slate-200` | `slate-700` |
| Danger: outline | `danger-border` | `rose-600` | `rose-300` |
| Danger: icon | `danger-text` | `rose-700` | `rose-300` |
| Danger: label | `text` | `slate-900` | `slate-100` |
| Icon only: icon | `text` | `slate-900` | `slate-100` |

## States

| State | Look |
|---|---|
| default | The button has the colors in the color table. |
| hover | The fill is `fill-hover` (`slate-300` / `slate-600`). The fill of a primary button is `accent-hover` (`peach-400` / `peach-200`). The fill of an icon-only button is `fill`. |
| focus | The button has a 2 px [focus ring](../behaviors/focus.md) in `accent-border`, with a 2 px gap. The fill does not change. |
| pressed | The fill is `fill-pressed` (`slate-400` / `slate-500`). The fill of a primary button is `accent-pressed` (`peach-500` / `peach-400`). The fill of an icon-only button is `fill-hover`. |
| disabled | The button has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The label is in `text-disabled` (`slate-400` / `slate-600`). An icon-only button has a dashed 1 px line below the icon, in `border-strong`. |

## Rules

- The label is a verb, or a verb and an object: `Export`, `Delete 3 notes`. Do not use `OK` or `Yes`.
- A button starts its command on the release. When the cursor leaves the button before the release, nothing occurs.
- `Space` activates the button that has the focus.
- `Enter` activates the primary button of the view. This also occurs when a different button has the focus.
- Put the primary button at the right end of a row of buttons. Put `Cancel` to its left.
- A danger button is never the primary button. See [dialog](dialog.md).
- A danger button has the `danger` icon before its label. Its fill is the fill of the standard button in all states.
- In a window without the focus, the accent parts use the gray roles. See [focus](../behaviors/focus.md).
- A disabled button shows the reason in a tooltip. In a form, the reason is a visible text next to the button. See [states](../behaviors/states.md).

## Related pages

- [Toggle](toggle.md) and [checkbox](checkbox.md) are the controls for a setting. They are not for a command.
- [Writing](../guidelines/writing.md) gives the words for labels.
