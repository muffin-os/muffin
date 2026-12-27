[Design](../README.md) › [Style guidelines](README.md) › Writing

# Writing

The words are a part of the design. They are short and simple, and one word always means one thing.

## Labels

| Element | Form | Example |
|---|---|---|
| Menu title | The label is a noun. | `Note`, `Selection`, `Window` |
| Button, and menu item for a command | The label is a verb, or a verb and an object. | `Rename`, `Delete 3 notes` |
| Menu item that opens a view | The label can be the name of the view. | `Settings`, `Keyboard shortcuts` |
| Menu item that is on or off | The label is the name of the function. | `Sidebar` |
| Toggle, checkbox | The label is the name of the function, as a positive statement. | `Quiet mode`, `Include the completed items` |
| Tab | The label is a noun. | `Recent` |
| Title of a dialog | The title is a statement or a question that says what occurs. | `Export the note`, `Delete 3 notes permanently?` |

- Write a capital letter only for the first word and for names: `Select all`, `About Notes`.
- A label has no period at its end. A full sentence in a message has a period at its end.
- An item that needs more input before it does its command ends with `…`, for example `Export…`. `Settings` has no `…`.
- Do not use `OK`, `Yes`, and `No` for buttons. Name the action.

## Messages

- Say what occurred. Then say what the user can do.
- Use the words of the user. Do not use the words of the system.
- Do not show an error code without an explanation.
- Do not blame the user. Do not use `please`, `sorry`, or an exclamation mark.
- Keep the title of a [notification](../components/notification.md) shorter than 40 characters.

| Do not write | Write |
|---|---|
| `Error 13: EACCES` | `You have no permission to change this folder.` |
| `Invalid input!` | `The name must not contain "/".` |
| `Are you sure?` | `Delete 3 notes permanently?` |
| `Operation completed successfully.` | `The note is in the bin.` |

## One word for one thing

| Use | Do not use | Meaning |
|---|---|---|
| Settings | Preferences, Options | This is the place where the user changes how a thing works. |
| Delete | Erase, Trash | The user destroys data, or moves it to the bin. |
| Remove | Delete | The user takes an item out of a list. The data stays. |
| Close | Exit | The user closes a window or a view. |
| Quit | Exit, Close | The user stops an application. |
| Cancel | Abort, Dismiss | The user leaves a dialog without a change. |
| Bin | Trash, Recycle bin | This is the place for deleted items. |
| Folder | Directory | This is a container for files. |
| Application | App, Program | This is software that the user starts. |
| Log in, Log out | Sign in, Sign out | The user starts or stops a session. |

## Numbers, times, and keys

| Thing | Form | Example |
|---|---|---|
| Number with a unit | There is a space between the number and the unit. | `82 %`, `4 KB` |
| Time | The time uses 24 hours. | `14:32` |
| Short date | The date has the day of the week, the day, and the month. | `Wed 23 Dec` |
| This is a relative time of a maximum of one week. | The time is in words. | `now`, `1 min ago`, `Yesterday` |
| Key | The form is the name of the key. | `Super`, `Ctrl`, `Alt`, `Shift`, `Enter`, `Esc`, `Space`, `Tab` |
| Shortcut | The keys have `+` between them. | `Ctrl+Shift+Z` |

The formats of numbers, times, and dates follow the region that the user sets.

## Related pages

- The page [Typography](../typography.md) gives the text styles. It also tells you how to cut text that is too long.
- The page [Menu structure](menu-structure.md) gives the menu titles.
