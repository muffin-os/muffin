[Design](../README.md) › [Components](README.md) › Tabs

# Tabs

Tabs put some views into one area. Only one view is visible at a time.

![This mock shows a tab and a selected tab in each state, in the light theme and the dark theme.](../mocks/tabs.svg)

## Sizes

| Part | Size |
|---|---|
| Tab strip | The tab strip is 28 px high. It has a 1 px line at the bottom. |
| Tab | The tab is 28 px high. It has 12 px padding at the left and at the right. |
| Smallest width of a tab | 64 px |
| Largest width of a tab | The largest width is 240 px. The tab cuts a longer label and shows `…`. |
| Label | The text size is 14 px / 20 px. The label of the selected tab has weight 600. |
| Line at the top of the selected tab | 2 px |
| Close button of a tab | A tab has a close button only when tabs can close. The button is a 16 px `close` icon at the right. The icon is in a target of 28 px × 28 px. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Tab strip | `surface-raised` | `slate-100` | `slate-800` |
| Line at the bottom of the strip | `border` | `slate-300` | `slate-700` |
| Label | `text` | `slate-900` | `slate-100` |
| Fill of the selected tab | `surface` | `slate-50` | `slate-900` |
| Line at the top of the selected tab | `accent-border` | `peach-600` | `peach-300` |

## States

| State | Look |
|---|---|
| default | The label is on the strip. The selected tab has the `surface` fill, the 2 px line, and weight 600. |
| hover | The fill is `fill` (`slate-200` / `slate-700`). The selected tab does not change. |
| focus | The tab has a [focus ring](../behaviors/focus.md) inside its edge. |
| pressed | The fill is `fill-hover` (`slate-300` / `slate-600`). The view changes on the press. |
| disabled | The label is in `text-disabled` (`slate-400` / `slate-600`). A dashed 1 px line in `border-strong` (`slate-500` / `slate-400`) is below the label. A tooltip gives the reason. |

## Rules

- The selected tab has the same fill as the view below it. Thus the tab and its view look like one area.
- The view changes immediately on the press. There is no animation.
- The tab strip is one stop for the `Tab` key. The arrow keys move between the tabs. `Ctrl`+`Tab` goes to the next tab from all places in the window.
- When the tabs do not fit, the strip shows the `more` icon at its right end. A press on the icon opens a [menu](menu.md) that contains the hidden tabs.
- The label is a noun that names the view: `Recent`, `Shared`.
- Use tabs for 2 to 7 views of the same kind. Do not put tabs inside tabs.

## Related pages

- [Application layout](../guidelines/app-layout.md): This page tells you where the tab strip goes in a window.
- [States](../behaviors/states.md): This page gives the common rules for the five states.
