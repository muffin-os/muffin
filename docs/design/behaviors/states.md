[Design](../README.md) › [Behaviors](README.md) › States

# States

Each control has the same five states. A state has the same appearance on each control. Thus a user learns each state one time.

## The five states

| State | When | Common look |
|---|---|---|
| default | The control is at rest. | The component page gives the appearance. |
| hover | The cursor is above a control that a press can activate. | The fill changes. The tables below give the color. |
| focus | The control gets the key presses. | The control has a 2 px ring. See [focus](focus.md). |
| pressed | The mouse button or the key is down on the control. | The fill changes again. The tables below give the color. |
| disabled | The control is not available now. | The control has no fill. Its text is gray. It has a dashed outline or a dashed line below the label. |

## Hover and press

![The picture shows the fills for default, hover, and pressed. It shows three kinds of elements in the two themes.](../mocks/states.svg)

The first table gives the role of each fill. The second table gives the exact colors in the two themes.

| Kind of element | default | hover | pressed |
|---|---|---|---|
| The element has no fill. It is a menu title, a list row, a tab, or an icon button. | none | `fill` | `fill-hover` |
| The element has a fill. It is a button or a select. | `fill` | `fill-hover` | `fill-pressed` |
| The element has the accent. It is a primary button, a selected row, or a control that is on. | `accent` | `accent-hover` | `accent-pressed` |

| Role | Light theme | Dark theme |
|---|---|---|
| `fill`, `fill-hover`, `fill-pressed` | `slate-200`, `slate-300`, `slate-400` | `slate-700`, `slate-600`, `slate-500` |
| `accent`, `accent-hover`, `accent-pressed` | `peach-300`, `peach-400`, `peach-500` | `peach-300`, `peach-200`, `peach-400` |

- A state changes in the next frame. There is no fade between two states.
- A control can show more than one state. If the cursor is above a control with the focus, the control shows the ring and the hover fill.
- An element that a press cannot activate has no hover state.
- Text on `fill`, `fill-hover`, or `fill-pressed` always uses `text`. It does not use `text-muted`.

## Disabled

- A disabled control with an outline gets a dashed outline in `border-strong` (`slate-500` / `slate-400`).
  The outline is 1 px wide. Each dash is 2 px long, and each gap is 2 px long.
- The control has no fill. Its text and its icon use `text-disabled` (`slate-400` in the light theme, `slate-600` in the dark theme).
- A disabled element without an outline has a dashed 1 px line below its label or its icon.
  The line uses `border-strong`. The text uses `text-disabled`.
- Such an element is a menu item, a list row, a tab, a status item of the menu bar, or an icon-only button. It has no hover state.
- A disabled control always gives the reason. The reason is in a tooltip or in a text next to the control.
- In a menu, the arrow keys stop on a disabled item. Thus the user can read the reason.
- In a form, `Tab` does not stop on a disabled control. Thus the reason is a visible text next to the control.
- Do not hide a control that is not available. The layout moves when a control appears or disappears.

## Tooltip

A tooltip gives the name of a control and its shortcut, or the reason why a control is disabled.

| Part | Value |
|---|---|
| Height | 24 px |
| Text | The text is 12 px / 16 px. It uses `text`. |
| Padding left and right | 8 px |
| Fill | `surface-sunken` (`white` / `slate-950`) |
| Outline | 1 px `border-strong` (`slate-500` / `slate-400`) |
| Position | The tooltip is 4 px below the control. The tooltip of a menu item is next to the menu item. |
| Appears | The tooltip appears when the cursor rests on the control for 300 ms. It appears immediately when the control gets the focus from the keyboard. |
| Disappears | The tooltip disappears immediately when the cursor leaves the control or when the user presses a key. |

The 300 ms is not a delay of an answer. When the user moves the cursor across the screen, the user does not ask for an answer.
Do not put a tooltip on a control that has a visible label and no shortcut.

## Related pages

- The page [Components](../components/README.md) gives the states of each component.
- The page [Accessibility](../guidelines/accessibility.md) gives the second sign of each state.
