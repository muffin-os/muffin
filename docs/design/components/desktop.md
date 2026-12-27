[Design](../README.md) › [Components](README.md) › Desktop

# Desktop

The desktop is the area below the menu bar. The tiled windows cover it.
The desktop has no icons, no dock, and no taskbar.

![This mock shows an empty workspace. It has the menu bar, the dot pattern, and a hint in the center.](../mocks/desktop.svg)

## Sizes

| Part | Size |
|---|---|
| Gap between two windows | 4 px |
| Gap between a window and the screen edge or the menu bar | 4 px |
| Dot of the pattern | 2 px × 2 px |
| Distance between two dots | The distance is 16 px in each direction. |
| Title of the hint | The text is 16 px / 24 px and has the weight 600. |
| Text of the hint | 14 px / 20 px |
| Key cap in the hint | The key cap is 20 px high. Its text is 12 px. The padding is 8 px at the left and at the right. |
| Distance between two hint rows | 12 px |

## Colors

| Part | Role | Light theme | Dark theme |
|---|---|---|---|
| Background | `desktop` | `slate-200` | `slate-950` |
| Dots | `desktop-pattern` | `slate-300` | `slate-800` |
| Title of the hint | `text` | `slate-900` | `slate-100` |
| Text of the hint | `text-muted` | `slate-600` | `slate-400` |
| Text of a key cap | `text` | `slate-900` | `slate-100` |
| Fill of a key cap | `surface-sunken` | `white` | `slate-950` |
| Outline of a key cap, 1 px | `border-strong` | `slate-500` | `slate-400` |

## States

| State | Look |
|---|---|
| default | The pattern is visible in the gaps between windows. |
| hover | The desktop does not change. It has no action for the cursor. |
| focus | An empty workspace has the focus when the user goes to it. The center of the desktop shows the hint. |
| pressed | The desktop does not change. A press on the desktop has no effect. |
| disabled | On the [lock screen](lock-screen.md), the desktop shows only the pattern. |

## Rules

- Only a workspace without windows shows the hint. The hint tells a new user the two most important shortcuts. A setting hides the hint.
- The desktop never contains files, icons, or widgets. The [launcher](launcher.md) finds files and applications.
- The pattern is a part of the theme. A theme can supply a different pattern or one plain color.
- The pattern is always faint. Its contrast to the background is lower than 1.5:1. Thus the pattern does not take the attention of the user from the windows.

## Related pages

- [Tiling](../behaviors/tiling.md) tells how the windows fill the desktop.
- [Workspaces](../behaviors/workspaces.md) tells how a user gets an empty workspace.
- [Menu bar](menu-bar.md) tells about the bar above the desktop.
