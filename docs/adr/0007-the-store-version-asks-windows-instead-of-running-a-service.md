# The Store version asks Windows instead of running a service

Microsoft refused the `packagedServices` and `localSystemServices` capabilities for MaTools (certification report of 27 December 2026, policy 10.6.3), so the Store package can't contain the MaTools Service. The website version keeps it (ADR 0001).

In the Store version:

- **The engine runs inside the desktop app** (`matools_service::open_in_app`), with the user's own rights. The app talks to it over an in-memory stream with the same protocol as the named pipe, so the widgets and every tool are the same code.
- **Each change that needs administrator rights goes through Windows' prompt** (UAC). `WindowsHost::asking` turns the change into one short script for Windows' own PowerShell, started with the `runas` verb (`crates/host/src/elevation.rs`). One action is one prompt, however many steps it has. MaTools itself never runs as administrator, and the package needs only `runFullTrust`.
- **A server's firewall rule stays when the server stops**, so starting it again doesn't ask again. To make that safe, the rule is for MaTools' own program (or iperf3), port and adapter: with the server stopped, it lets nothing in. The Routing tool names the rules of stopped servers and removes them together, with one prompt.
- **Servers run while the app runs**, also with every widget closed (the tray icon stays). They stop on quit and at sign-out.
- **Settings are the user's own**, in `%LOCALAPPDATA%\MaTools\data`. Those saved by the website version are read from `%ProgramData%\MaTools\data` until saved again.

## Considered Options

- **Ask for the capabilities a third time.** Rejected: refused twice, the second time after a point-by-point answer.
- **A helper program of our own, elevated from the package.** Rejected: needs the `allowElevation` capability, which Microsoft rarely grants.
- **One elevated helper that stays running**, for one prompt per session. Rejected: it would be a service by another name, reachable by any program of the same user.

## Consequences

- Internet Sharing was left out of the Store version up to 0.2.18, because its undo information must outlive the app and Windows' calls for it (`INetSharingManager`) need administrator rights also to read. Neither turned out to stand in the way, so it is in from 0.2.19:
  - The note to undo it is a saved document like any other, so it outlives the app.
  - The status is read from WMI (`HNet_ConnectionProperties` in `root\Microsoft\HomeNet`), without administrator rights.
  - Turning it off and giving the adapter its settings back is one script, so one prompt.
  - Sharing stays on when the app quits. A package can't clean up when it is uninstalled, and its note goes with it, so the widget says to turn sharing off first.
- No approval step (ADR 0005): on a standard account Windows' prompt asks for an administrator's password each time.
- After uninstalling, "MaTools – …" firewall rules can remain. They name a program that is gone, except Allow ping and ports opened in Quick Actions, which stay until switched off. The Routing tool lists and deletes them.
- Windows asks for the location the first time the Wi-Fi is read, because a Store app has its own location permission. So the engine doesn't read the Wi-Fi until the Wi-Fi tool is opened, and the tool says why Windows asks.
- Windows ends the app itself to update or remove the package. The app answers that message before the window library does, which could crash when a window was closing at that moment (`crates/desktop/src/session_end.rs`).
- Scripts call .NET, COM and System32 programs, and cmdlets only from Windows' own module folder. They take values only through one quoting function.
