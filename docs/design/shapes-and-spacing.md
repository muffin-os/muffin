[Design](README.md) › Shapes and spacing

# Shapes and spacing

Each shape is a rectangle with square corners. The [radio button](components/radio-button.md) is the one exception. All sizes come from one small scale.
The design is flat. Lines and color steps separate the areas, and nothing has a shadow.

![The mock shows the spacing scale, the row heights, the lines, and the corners.](mocks/shapes.svg)

## Corners

The corner radius is 0 px for all elements except the radio button.
The radio button is the only round control. Its round shape shows that it is not a [checkbox](components/checkbox.md).
A custom theme can make corners round with the token `radius`. This does not change the radio button.

## Lines

| Line | Width | Color role | Used for |
|---|---|---|---|
| Soft line | 1 px | `border` | This line is a separator between two areas. The border of a window without the focus is 2 px in this color. |
| Control outline | 1 px | `border-strong` | This line is the edge of a control, a menu, a tooltip, or a notification. |
| Window border | 2 px | `accent-border` | This line is for the focused window and for an overlay that takes the keyboard. |
| Focus ring | The width is 2 px. The gap is 2 px. | The focus ring uses `accent-border`. On an accent fill, it uses `on-accent`. | This line is for the control that has the keyboard focus. See [focus](behaviors/focus.md). |
| Dashed outline | The width is 1 px. Each dash is 2 px, and each space is 2 px. | `border-strong` | This line is the outline of a disabled control. If the control has no outline, the line is below its label or icon. See [states](behaviors/states.md). |

## Spacing scale

For padding, margins, and gaps, use only these values: 2, 4, 8, 12, 16, 24, 32, and 48 px.

| Space | Value |
|---|---|
| This space is between two windows, and between a window and the edge of the screen. | 4 px |
| This space is between an icon and its label. | 8 px |
| This space is between two controls in a row. | 8 px |
| This space is the left and right padding of a button, a list row, and a menu item. | 12 px |
| This space is the left and right padding of a text input. | 8 px |
| This space is between two groups of controls. | 16 px |
| This space is the padding of a dialog and of window content. | 16 px |
| This space is the padding of the panel on the login screen. | 24 px |

## Row heights

A normal row is 28 px high. The toolbar and a launcher result are 36 px high. The search field of the launcher is 44 px high.

| Name | Height | Used for |
|---|---|---|
| `row` | 28 px | This height is for the menu bar, a title bar, a menu row, a menu item, and a list row. It is also for a button, a text input, a select, and a tab. |
| `row-large` | 36 px | This height is for a toolbar and a launcher result. It is also for the controls of the login screen and the lock screen. |
| `row-input` | 44 px | This height is for the input of the launcher. |

A target for the mouse is as high as a row or higher. The token `size.row` gives the height of a row.
A row is 28 px high in the two default themes. A custom theme can make a row smaller, down to 24 px.
A small control, such as a 16 px checkbox, has a target that is as high as a row and includes its label.
The gap between two windows is an exception. Its target is 8 px. See [tiling](behaviors/tiling.md).

## Depth without shadows

If an element is above a different element, only its edge shows this.

| Element | Border |
|---|---|
| Menu, select list, tooltip, notification | 1 px `border-strong` |
| Launcher, dialog, shortcut sheet | The border is 2 px `accent-border`, because the element takes the keyboard. |

For the order of these elements, see [overlays](behaviors/overlays.md).

## Related pages

- [Tokens](theme/tokens.md): This page gives the token name of each value on this page.
- [Application layout](guidelines/app-layout.md): This page tells you how the spacing applies in a window.
