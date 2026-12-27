[Design](../README.md) › [Components](README.md) › Toggle

# Toggle

A toggle sets one function to on or off. The change applies immediately.

![This mock shows a toggle that is off and on, in each state.](../mocks/toggle.svg)

## Sizes

| Part | Size |
|---|---|
| Track | The track is 32 px × 16 px and has a 1 px outline. |
| Thumb | The thumb is 10 px × 10 px. It is 3 px from the edges of the track. |
| Position of the thumb | The thumb is at the left when the toggle is off. It is at the right when the toggle is on. |
| Gap between the label and the toggle | The gap is 8 px or more. |
| Target for the mouse | The target is 28 px high. It includes the label. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Off: track | `surface-sunken` | `white` | `slate-950` |
| Off: outline and thumb | `border-strong` | `slate-500` | `slate-400` |
| On: track | `accent` | `peach-300` | `peach-300` |
| On: outline | `accent-border` | `peach-600` | `peach-300` |
| On: thumb | `on-accent` | `slate-900` | `slate-900` |
| Label | `text` | `slate-900` | `slate-100` |

## States

| State | Look |
|---|---|
| default | The toggle has the colors in the color table. |
| hover | When the toggle is off, the track is `fill` (`slate-200` / `slate-700`). When it is on, the track is `accent-hover` (`peach-400` / `peach-200`). |
| focus | A 2 px [focus ring](../behaviors/focus.md) is around the track, with a 2 px gap. |
| pressed | When the toggle is off, the track is `fill-hover` (`slate-300` / `slate-600`). When it is on, the track is `accent-pressed` (`peach-500` / `peach-400`). |
| disabled | The track has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The thumb and the label are in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- The value changes on the press. The thumb moves to the other side immediately. It does not slide.
- The position of the thumb shows the value. The color is the second sign.
- In a window without the focus, the accent parts use the gray roles. See [focus](../behaviors/focus.md).
- `Space` changes the value of the toggle that has the focus.
- In a list of settings, put the label at the left of the row. Put the toggle at the right end of the row.
- The label is the name of the function: `Bluetooth`, `Do not disturb`. The label does not change with the value.
- Use a toggle only when the change applies immediately. In a form with a button that applies the changes, use a [checkbox](checkbox.md).

## Related pages

- [Customization](../guidelines/customization.md) tells about the settings that use toggles.
- [States](../behaviors/states.md) gives the common rules for the five states.
