# Processes

Processes is the start screen. The toolbar filters by name, PID, or command, and by class: All, Apps, Background, or System. **List** is the flat sort. **Tree** nests rows by parent PID, keeps ancestors of a filter match, and collapses on the row twisty. **Groups** buckets rows that share an executable.

![Processes with the inspector open](screenshots/processes.png)

The table caps at 200 rows after filter and sort. The footer shows `Showing N of M` when the cap hides rows. Only the scroll window is mounted. **Copy** writes the same capped window as TSV. **CSV** writes the same window as CSV, quoting a cell that contains a comma, quote, or newline. Both actions write every column, including columns hidden in the chooser. Command lines are normalized so control characters cannot paint over rows. Each row starts with a colored letter chip. CPU, RAM, and GPU values tint as they rise. The scrollbar stays visible.

**Columns** on the Processes toolbar opens a chooser for the table. Process stays first and always visible. Command stays last when it is shown. The middle columns can hide or move up and down. Hiding the column the table is sorted by sorts by Process, ascending. Visible columns, their order, and column widths persist in the settings file. Escape or Close dismisses the dialog. **Reset** in the dialog restores the default columns and widths.

Drag the hairline at the right edge of a header to resize that column. Double-click the handle to restore the default width. Command stays flexible. A hidden column keeps its stored width.

Live process CPU is machine-wide `0–100%`. Per-process GPU, network, and disk provenance badges live in the inspector, not in the table cells. See [Telemetry](telemetry.md).

Letter keys cycle the selection to the next visible name that starts with that letter. A remapped shortcut on the same letter still wins. Typing in the filter or a dialog does not jump.

Right-click a process row (Ctrl-click on macOS) to open a context menu. Menu or Shift+F10 opens the same menu for the selected row. The row is selected; the inspector stays as it was until **View details**. Right-click a header for **Select columns** and **Reset columns**. In Groups view, right-click a family header to expand or collapse that family, expand or collapse every family, or copy the family summary. Family headers have no process kill. **End Task** and **End tree** open the same confirm dialog as the toolbar. **Set priority** offers Idle, Below normal, Normal, Above normal, and High. **Efficiency mode** toggles EcoQoS for that row. **Set affinity** checks the logical CPUs the process may run on, up to 64. Unchecking the last remaining CPU leaves the mask unchanged. **Create dump file** writes `%TEMP%\Rektor\<name>-<pid>.dmp` on Windows and toasts the path. Access denied for affinity or a dump toasts **Needs elevation**. **Copy details** copies one visible column, or every field. **Open file location** and **Copy executable path** stay disabled when the process has no executable path. Escape closes the menu and leaves the filter in place.

GPU consumer rows and Network talker rows reuse this process menu.

## Tree view

![Processes in tree view](screenshots/processes-tree.png)

Tree view follows `parent_pid`. Copy and End Task next-row selection stay inside the same capped window, including collapsed branches.

## Groups view

![Processes in groups view](screenshots/processes-groups.png)

Groups view buckets rows by executable. The family header is not selectable and shows summed CPU, RAM, GPU, network, and disk. Collapse children from the family twisty. The 200-row cap counts processes, not headers.

## Inspector

Select a row, or press Enter, to open the inspector. It shows the process name, PID, user, class, command, CPU, RAM, GPU, network, disk, executable path, working directory, parent PID, threads, and file descriptors. Live file descriptors show `—`. Drag the handle between the table and the inspector to change its width. Double-click the handle to restore the default.

Right-click the inspector for **Copy fields** (executable, command, working directory, PID), **Set priority**, **Efficiency mode**, and **End Task**.

**Copy Command** copies the command line. **Open file location** opens the executable in the file manager (`explorer.exe /select,` on Windows). An empty path or a spawn error is a toast.

Priority buttons set Idle, Below normal, Normal, Above normal, or High. Access denied toasts **Needs elevation**.

The inspector also keeps a short per-process CPU and RAM history (one ring per live PID, pruned when a process ends) and draws it as two sparklines under the metric tiles. CPU uses the usual fixed 0–100% scale. RAM scales to the window maximum, and the caption says how many samples are recorded.

**Efficiency mode** toggles Windows EcoQoS (`PROCESS_POWER_THROTTLING_STATE`, execution-speed throttling) for the selected process. The row menu offers the same toggle. Access denied toasts **Needs elevation** and leaves the state unchanged. No driver and no admin prompt from Rektor itself.

## Run a new task

![Run new task dialog](screenshots/run-task.png)

**Run** opens a command dialog. Empty input keeps Run disabled. Windows launches with `ShellExecuteW`. Arguments after the first token are passed through. Failures toast. Run does not add elevation.

## End Task

![End Task confirm dialog](screenshots/end-task.png)

**End Task** on the toolbar or in the inspector opens a confirm dialog. Escape or Cancel dismisses it. Confirm ends the task and selects the next visible table row. A refused kill stays in the list and shows a toast. Unix `EPERM` / `EACCES` toast elevation; other refusals toast failure.

When the selection has children, the dialog also offers **End tree**. Children end first, then the parent.
