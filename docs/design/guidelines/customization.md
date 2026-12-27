[Design](../README.md) › [Style guidelines](README.md) › Customization

# Customization

The design makes as many values as possible into settings. Each value in this report is a default, and the defaults give a complete design.
A user who changes nothing gets a system that works well.

## Two kinds of values

| Kind | What it controls | Where the user changes it |
|---|---|---|
| Theme value | It controls the appearance: colors, typefaces, sizes, lines, gaps, and times. | The user changes it in a theme. See [custom themes](../theme/custom-themes.md). |
| Setting | It controls the behavior and the arrangement. | The settings application |

## What a user can change

| Thing | Default | Kind |
|---|---|---|
| Light or dark | Light | Theme |
| Accent hue | Peach | Theme |
| All colors, typefaces, sizes, the corner radius, and line widths | See [tokens](../theme/tokens.md). | Theme |
| Gap between windows | 4 px | Theme |
| Pattern of the desktop | Dots | Theme |
| Time of a fade | The time is 80 ms. Only a notification or a window that appears without an action of the user has a fade. A theme cannot add a fade. | Theme |
| Global scale | 100 % | Setting |
| Tiling layout | Dwindle | Setting |
| This setting controls how a window gets the focus. | A window gets the focus on a press. | Setting |
| This setting controls the items of the menu bar, and their order in each zone. | See [menu bar](../components/menu-bar.md). | Setting |
| Each keyboard shortcut | See [keyboard](../behaviors/keyboard.md). | Setting |
| Corner of the screen for notifications | Bottom left | Setting |
| This setting controls the time that a notification stays. | 6 seconds | Setting |
| Largest number of visible notifications | 3 | Setting |
| Largest number of launcher results | 8 | Setting |
| Hint on an empty workspace | The workspace shows the hint. | Setting |
| Menu row of a window | The window always shows the menu row. With the other value, the window shows the menu row only after `Alt`. | Setting |
| Formats of the time and the date | The time uses 24 hours. The date has the format `Wed 23 Dec`. | Setting |

## Rules for a setting

- Each setting has a default. The default is the value in this report.
- A change applies immediately. There is no `Apply` button, and no change needs a new start of the system.
- Each setting has a `Reset` command that restores the default.
- The [launcher](../components/launcher.md) finds each setting by its name.
- A setting uses the normal controls:
  - A [toggle](../components/toggle.md) is for on and off.
  - A [select](../components/select.md) is for a list of values.
  - A [slider](../components/slider.md) is for a range.
- A setting never removes a sign that [accessibility](accessibility.md) needs.
- Do not add a setting to avoid a design decision. Add a setting when users have different needs that are equally valid.

## Rules for an application

- An application takes all colors and sizes from the theme. It has no theme of its own.
- An application follows a change of the theme immediately. It does not need a new start.
- The settings of an application are a view in its window. `Ctrl`+`,` opens them. See [application layout](app-layout.md).

## Related pages

- The page [Theme](../theme/README.md) tells you how roles and tokens work.
- The page [Principles](../principles.md) gives rule 7. This rule says that each value is a setting.
