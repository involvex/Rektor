# Startup Apps

Startup Apps is a Windows section. It lists HKCU and HKLM Run keys plus the user and common Startup folders.

![Startup Apps](screenshots/startup.png)

Summary cards count entries, enabled entries, disabled entries, and high-impact entries. The table columns are Name, State, Impact, Provenance, Location, and Command. Click a header to sort. Filter chips are All, Enabled, and Disabled.

Select a row to see details and enable or disable it. Right-click a row (Ctrl-click on macOS), or press Menu or Shift+F10, for the same Enable / Disable action and Copy command. Disabling an enabled HKCU Run or user Startup folder entry asks for confirmation first.

- HKCU Run and the user Startup folder can be toggled. Disabled entries stay listed.
- HKLM and the common Startup folder stay read-only and toast **Needs elevation**.

Enabled state is the StartupApproved flag. A missing flag means on. Impact uses Microsoft bands from WDI `StartupInfo` XML when that folder is readable. Windows often denies that folder for a standard user. Rektor then shows one unavailable banner, and the Impact, Provenance, and High impact values read `—`. A readable file that does not match an entry still shows provenance **Unavailable** on that row.

A later empty collect keeps the last non-empty list and shows a **Stale** badge.
