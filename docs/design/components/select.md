[Design](../README.md) › [Components](README.md) › Select

# Select

A select shows one selected option. A press opens a list that contains all options.

![This mock shows a closed select in each state.](../mocks/select.svg)

![This mock shows an open select and its list in the light theme and the dark theme.](../mocks/select-open.svg)

## Sizes

| Part | Size |
|---|---|
| Height | 28 px |
| Padding left and right | 8 px |
| Text | 14 px / 20 px |
| Arrow | The arrow is the `chevron-down` icon. The icon has a size of 16 px. It is 8 px from the right edge. |
| Outline | 1 px |
| List | The list has the same width as the select, or it is wider. It is directly below the select. There is no gap between the select and the list. |
| Row of the list | The row is 28 px high. It has a 24 px column for the check mark. |
| Largest height of the list | The largest height is 10 rows. A list that has more rows has a [scrollbar](scrollbar.md). |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Fill | `fill` | `slate-200` | `slate-700` |
| Outline of the select and of the list | `border-strong` | `slate-500` | `slate-400` |
| Text and arrow | `text` | `slate-900` | `slate-100` |
| Fill of the list | `surface-raised` | `slate-100` | `slate-800` |
| Current row of the list | `accent` | `peach-300` | `peach-300` |
| Text of the current row | `on-accent` | `slate-900` | `slate-900` |
| Bar at the left of the current row, 2 px | `on-accent` | `slate-900` | `slate-900` |

## States

| State | Look |
|---|---|
| default | The select has the colors that the color table shows. |
| hover | The fill is `fill-hover` (`slate-300` / `slate-600`). |
| focus | The select has a 2 px [focus ring](../behaviors/focus.md) in `accent-border`. There is a 2 px gap between the select and the focus ring. |
| pressed | The fill is `fill-pressed` (`slate-400` / `slate-500`). The select keeps this fill while the list is open. |
| disabled | The select has no fill. It has a dashed 1 px outline in `border-strong` (`slate-500` / `slate-400`). The text is in `text-disabled` (`slate-400` / `slate-600`). |

## Rules

- The list opens on the press. `Space` opens the list. The selected option has a check mark. When the list opens, the selected option is the current row.
- The cursor and the arrow keys move the current row. `Enter` or a release selects the current row. `Esc` closes the list and does not change the selection.
- When the list is closed, the arrow keys change the selection directly.
- When the user types a letter, the current row moves to the first option that starts with that letter.
- The list is a [menu](menu.md) and obeys the same rules.
- Use a select for 5 options or more. For fewer options, use [radio buttons](radio-button.md). Radio buttons show all options at the same time.

## Related pages

- [Overlays](../behaviors/overlays.md): This page tells you how the list closes.
- [States](../behaviors/states.md): This page gives the common rules for the five states.
