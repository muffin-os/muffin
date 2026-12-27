[Design](../README.md) › Style guidelines

# Style guidelines

The guidelines tell a developer how to build an application that fits the system.
An application that follows the guidelines looks and behaves as a part of muffin.

## Pages

| Page | What the page tells you |
|---|---|
| [Application layout](app-layout.md) | The page describes the areas of a window, and how they adapt to the size of the window. |
| [Menu structure](menu-structure.md) | The page gives the menu titles of an application. They replace File, Edit, and View. |
| [Writing](writing.md) | The page gives rules for the words in the interface: labels, messages, numbers, and key names. |
| [Accessibility](accessibility.md) | The page describes the global scale, full keyboard access, and the second sign for each state. |
| [Customization](customization.md) | The page tells you what a user can change, and gives the rules for a setting. |
| [Checklist](checklist.md) | The page gives the checks for a new view or a new application. |

## The guidelines in short

1. Use the [components](../components/README.md). Do not make a new control when a component does the job.
2. Use [color roles](../theme/roles.md) and [tokens](../theme/tokens.md). Do not write a hex value or a pixel value that is not in this report.
3. Show the content of the user. Add a toolbar, a sidebar, or a status line only when the application needs it.
4. Answer each input in the next frame. See [response](../behaviors/response.md).
5. Make each command available from the menu row, from the keyboard, and from the command search.
6. Give each state a second sign that is not a color.

The page [principles](../principles.md) gives the reasons for these guidelines.
