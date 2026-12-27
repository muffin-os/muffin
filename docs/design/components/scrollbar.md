[Design](../README.md) › [Components](README.md) › Scrollbar

# Scrollbar

A scrollbar shows the position in content that is longer than its view. When the user drags the scrollbar, the position changes.

![This mock shows a view and its scrollbar in each state, in the light theme and the dark theme.](../mocks/scrollbar.svg)

## Sizes

| Part | Size |
|---|---|
| Track | The track is 12 px wide. It is at the right edge of the view. It has no fill and no outline. |
| Thumb | The thumb is 4 px wide. It is 2 px from the right edge. |
| Thumb in the hover state and the pressed state | The thumb is 8 px wide. It is 2 px from each edge of the track. |
| Smallest length of the thumb | 32 px |
| Distance from the thumb to the ends of the track | 2 px |
| Horizontal scrollbar | The horizontal scrollbar has the same sizes. It is at the bottom edge of the view. |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Thumb in the default state and the hover state | `border-strong` | `slate-500` | `slate-400` |
| Thumb in the pressed state | `accent-border` | `peach-600` | `peach-300` |

## States

| State | Look |
|---|---|
| default | The thumb is 4 px wide. Its color is `border-strong`. |
| hover | The thumb is 8 px wide. Its color is `border-strong`. The state applies when the cursor is on the 12 px track. |
| focus | The scrollbar does not take the keyboard focus. The view takes the keyboard focus and shows a [focus ring](../behaviors/focus.md) inside its edge. |
| pressed | The thumb is 8 px wide. Its color is `accent-border`. The thumb follows the cursor. |
| disabled | When all content fits in the view, the scrollbar is not visible. |

## Rules

- The scrollbar is always visible when the content is longer than the view. The scrollbar does not disappear after a time.
- The thumb changes its width immediately. There is no animation.
- A press on the track above or below the thumb moves the content by one page.
- One step of the mouse wheel moves the content by 3 rows. This distance is 84 px. The content moves in one step, and there is no animation.
- A touchpad moves the content by the exact distance that the fingers move.
- `Page Up`, `Page Down`, `Home`, and `End` move the content of the view that has the focus.
- The length of the thumb shows how large the visible part is in relation to all content.

## Related pages

- [List](list.md): This component is the most common view that has a scrollbar.
- [Motion](../behaviors/motion.md): This page tells you why the content moves in one step.
