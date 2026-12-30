# Keyboard shortcuts

Shortcuts are window-local. Settings can remap them. Escape is reserved. Ctrl+Alt+R is a system-wide show/hide chord and is not remappable.

| Action | Default |
| --- | --- |
| Open a visible sidebar section | `1`–`7` on Windows. Off Windows, Startup Apps and Services are omitted and Settings is `5`. |
| Focus search | `/` or Ctrl+K / Cmd+K |
| Pause / resume | Space |
| Clear filter / close dialog or context menu | Escape |
| Move Processes selection | Up / Down |
| Jump to a Processes name | A letter key |
| Open inspector | Enter |
| End Task confirm | Delete |

Up and Down move through the same capped visible window used by Copy and End Task, including collapsed tree and group branches. A letter key cycles the selection to the next visible name that starts with that letter. A remapped shortcut on the same letter still wins. Typing in search or a dialog does not jump.

While End Task, Run new task, Columns, or a Stop / Restart / Disable startup confirm is open, Escape closes the dialog and mapped shortcuts are swallowed. Enter in the Run dialog launches a non-empty command. While a row context menu is open, Escape closes the menu and leaves the filter in place; mapped shortcuts and letter jump wait until the menu closes.

Sidebar tabs, filter chips, column headers, and table rows expose roles and help text. Settings lists the live map.
