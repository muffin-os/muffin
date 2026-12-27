[Design](../README.md) › [Style guidelines](README.md) › Application layout

# Application layout

Each application window has the same areas in the same order.
A user who knows one application knows where to find each area in all applications.

![The picture shows a window with all areas: title bar, menu row, toolbar, sidebar, content, and status line.](../mocks/app-layout.svg)

## The areas

| Area | Size | Fill | Content |
|---|---|---|---|
| Title bar | 28 px high | `accent` or `surface-raised` | The system draws the title bar. See [window](../components/window.md). |
| Menu row | 28 px high | `surface-raised` | The menu row has all commands and the command search. See [menu structure](menu-structure.md). |
| Toolbar, optional | 36 px high | `surface` | The toolbar has the commands that the user needs most. The controls are 28 px high. |
| Sidebar, optional | 168 px to 240 px wide | `surface-raised` | The sidebar has a [list](../components/list.md) of the places or the documents. |
| Content | The content gets all the space that the other areas do not use. | `surface` | The content is the work of the user. |
| Status line, optional | 24 px high | `surface-raised` | The status line shows short facts in 12 px text, for example a count. It has no controls. |

| Role | Light theme | Dark theme |
|---|---|---|
| `surface` | `slate-50` | `slate-900` |
| `surface-raised` | `slate-100` | `slate-800` |
| The role `border` is for the 1 px lines between the areas. | `slate-300` | `slate-700` |

## Spacing

| Space | Value |
|---|---|
| Padding of the toolbar | The padding is 4 px at the top and the bottom. It is 8 px at the left and the right. |
| This space is between two controls in the toolbar. | 8 px |
| This space is the padding of the content for a form or a list. | 16 px |
| This space is the padding of the content for text that the user reads. | 24 px |
| This value is the longest line of text in a paragraph. | 80 characters |

## A window can have each size

The system gives the window its size, and the size changes frequently. An application must adapt.

| Width of the window | The application does this |
|---|---|
| 960 px or more | It shows all areas. Text in a paragraph keeps its longest line and stays at the left. |
| 480 px to 959 px | It shows all areas. A table hides its least important columns. |
| Less than 480 px | It hides the sidebar. A button in the toolbar shows the sidebar in the place of the content. Toolbar buttons show icons only. |

In a window without a toolbar, the item `Sidebar` in the `Window` menu shows the sidebar.
Menu titles that do not fit go behind the `more` icon.

A window has no smallest size, and an application gets no promise about the size of its window.
A window that is too small cuts off its content.

## Rules

- The application draws nothing above the menu row. It has no custom title bar and no custom border.
- The application opens no second window for its settings. The settings are a view in the same window. This view has a `Back` button.
- A view has a maximum of one primary [button](../components/button.md).
- The toolbar has a maximum of 7 controls. All other commands are in the menu row.
- An empty view shows one sentence. This sentence says why the view is empty and what the user can do.
- The content starts at the top left. Do not put the content into a card with a border in the center of the window.

## Related pages

- The page [Shapes and spacing](../shapes-and-spacing.md) gives the spacing scale.
- The page [Tabs](../components/tabs.md) describes the tab strip. A tab strip goes between the toolbar and the content.
- The page [Checklist](checklist.md) gives the checks for a new view.
