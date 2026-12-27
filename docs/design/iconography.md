[Design](README.md) › Iconography

# Iconography

Icons are thin outline drawings in one color. They use the same square, flat style as the other shapes.

![The mock shows the icon set at two sizes, in the light theme and the dark theme.](mocks/icons.svg)

## Style

| Property | Value |
|---|---|
| Grid | 16 px × 16 px |
| Line width | 1 px |
| Line ends and corners | The lines have square ends and sharp corners. |
| Position | The lines are on the pixel grid. Thus they stay sharp at a scale of 1. |
| Color | An icon has one color. This color is the text color of the place where the icon is. |
| Fill | An icon has no fill. Only a small mark, such as the level of the battery, is solid. |
| Shapes | An icon contains straight lines, rectangles, and circles. |
| Empty margin | The margin is 1 px or more on each side. |

If the global scale is larger, the icon and its line width increase by the same factor.
The mock shows each icon at a scale of 2 and at a scale of 1.

## Colors

| Place | Role | Light theme | Dark theme |
|---|---|---|---|
| The icon is on a surface. | `text` | `slate-900` | `slate-100` |
| The icon is less important. | `text-muted` | `slate-600` | `slate-400` |
| The icon is on an accent fill. | `on-accent` | `slate-900` | `slate-900` |
| The icon is disabled. | `text-disabled` | `slate-400` | `slate-600` |

## Status icons

Each status has its own outline shape. Thus a user can identify each status without color.

| Status | Icon | Shape | Text role |
|---|---|---|---|
| Info | `info` | The shape is a circle with the letter i. | `info-text` |
| Success | `success` | The shape is a circle with a check mark. | `success-text` |
| Warning | `warning` | The shape is a triangle with an exclamation mark. | `warning-text` |
| Danger | `danger` | The shape is an octagon with a cross. | `danger-text` |

## Application icons

An application has one icon in the same style: an outline drawing on the 16 px grid in one color.
The [menu bar](components/menu-bar.md) shows this icon for each window of a workspace. The [title bar](components/window.md) and the [launcher](components/launcher.md) also show the icon.

The design does not use full-color application icons. On a calm screen, a row of full-color icons gets the most attention.

## Rules

- Use an icon without a label only for an action that all users know. These actions are close, search, and add.
- Give an icon without a label a tooltip. The tooltip shows the name and the shortcut of the action.
- Use one icon for one meaning in all applications.
- Do not use an icon as decoration. An icon is a label or a control.
- Put the icon before its label. Make the gap 8 px.

## Related pages

- [Shapes and spacing](shapes-and-spacing.md): This page specifies the lines and corners that the icons use.
- [Cursor](components/cursor.md): This page gives the shapes of the cursor.
