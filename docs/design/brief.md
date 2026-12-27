[Design](README.md) › Design brief

# Design brief

The first table gives the decisions of the project owner. The design obeys them.
The second table gives the decisions that the owner does not make. The design makes these decisions.

## Decisions of the project owner

| Topic | Decision | Where it is specified |
|---|---|---|
| Character | The interface is calm, minimal, clean, and intuitive. | [Principles](principles.md) |
| Colors | The palette is pastel. Peach is the accent. The grays are cool. | [Color palette](palette.md) |
| Themes | The light theme is the default. The report also specifies a dark theme. | [Theme](theme/README.md) |
| Corners | The corners are square. | [Shapes and spacing](shapes-and-spacing.md) |
| Depth | The design is flat. It uses only borders and color steps. It has no shadows. | [Shapes and spacing](shapes-and-spacing.md) |
| Customization | A theme can change all named values. If a value can be a setting, it is a setting. | [Customization](guidelines/customization.md) |
| Speed | The answer to a key press or a mouse press never waits. The interface must feel faster than the user. | [Response](behaviors/response.md) |
| Motion | There is almost no motion. Only a change that the user does not cause has a fade. The fade takes 80 ms. | [Motion](behaviors/motion.md) |
| Windows | The windows are tiled, and they use the dwindle layout. No window floats. The gap is 4 px. | [Tiling](behaviors/tiling.md) |
| Window frame | A window has a title bar with the title and a close button. The focused window has an accent border. | [Window](components/window.md) |
| Dialogs | A dialog is inside the window that owns it. | [Dialog](components/dialog.md) |
| Screen | There are no desktop icons, no dock, and no taskbar. The background is a subtle pattern. | [Desktop](components/desktop.md) |
| Menu bar | The menu bar is at the top of the screen. It has the full width of the screen and is 28 px high. It shows workspaces, the window title, and status items. | [Menu bar](components/menu-bar.md) |
| Workspaces | Workspaces operate as they do in Hyprland. A workspace exists while it is in use. The menu bar shows the application icons of each workspace. The change to a different workspace is instant. | [Workspaces](behaviors/workspaces.md) |
| Launcher | The launcher is a search field in the center of the screen. It finds applications, windows, settings, commands, files, and calculations. | [Launcher](components/launcher.md) |
| Notifications | The notifications are at the bottom left. | [Notification](components/notification.md) |
| Input | The keyboard comes first. Each action also works with the mouse. | [Keyboard](behaviors/keyboard.md) |
| Shortcut help | Menus and tooltips show shortcuts. A full-screen sheet shows all shortcuts. | [Keyboard](behaviors/keyboard.md) |
| Application menus | A window has a row of menu titles. The titles must be better than File, Edit, and View. | [Menu structure](guidelines/menu-structure.md) |
| Accessibility | The interface has a global scale. It gives full keyboard access with a visible focus. Color is never the only sign of a state. | [Accessibility](guidelines/accessibility.md) |
| Login and lock | These screens are minimal, and they have status items. | [Login screen](components/login-screen.md), [lock screen](components/lock-screen.md) |

## Decisions of the design

| Topic | Decision | Reason |
|---|---|---|
| Typefaces | Inter is for the interface. JetBrains Mono is for code. | The two typefaces are for small sizes on displays, and they have a free license. See [typography](typography.md). |
| Density | The text is 14 px, and a normal row is 28 px high. | A row of 28 px is a safe target for the mouse, and it keeps a window compact. See [shapes and spacing](shapes-and-spacing.md). |
| Icons | The icons are outline icons with a 1 px line on a 16 px grid. | Thin, square lines agree with the square corners and stay sharp. See [iconography](iconography.md). |
| Meaning of the accent | The accent marks the place that gets the input. It also marks the active workspace in the menu bar. | One strong color with one meaning keeps the screen calm and makes the focus clear. See [focus](behaviors/focus.md). |
| Disabled controls | A disabled control has a dashed outline, or a dashed line below its label. | Color must not be the only sign of a state. See [states](behaviors/states.md). |
| Press and release | A change of view occurs on the press. A command occurs on the release. | The press is the earliest possible moment. The user must be able to cancel a command. See [response](behaviors/response.md). |
