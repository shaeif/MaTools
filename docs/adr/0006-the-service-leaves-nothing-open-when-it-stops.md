# The service leaves nothing open when it stops

The setup program's uninstaller runs `matools-service uninstall`, which removes every "MaTools – …" firewall rule and ends the Internet Sharing MaTools turned on. The Microsoft Store version can't: an MSIX package runs no uninstall step, and Windows only stops its packaged service before removing it. Certification asked for complete clean-up on uninstall and for failure recovery.

So, whatever the reason it stops (uninstalling either version, an update, shutting down):

- **Servers stop with the service** (`Service::stop_servers`), each removing its firewall rule. An update from the setup program still brings them back from the record it asks for first (`resume`).
- **Rules the user keeps are put away** (`kept_rules`): Allow ping and the ports opened in Quick Actions are noted in `%ProgramData%\MaTools\data\kept_rules.json` and removed, then put back when the service starts. The service starts with Windows, so they are there whenever it runs. If the note can't be saved the rules stay, rather than being lost. The setup program's uninstaller forgets the note, so a later install doesn't reopen them.
- **Windows restarts the service if it fails**: after 5 s, 30 s and 1 minute, counting afresh after a day. The service sets this itself as it starts, so the packaged service, which Windows registers from the manifest, gets it too.

## Considered Options

- **Firewall rules in the package manifest** (`desktop2:FirewallRules`), which Windows removes with the package. Rejected: MaTools' rules are made at run time, per adapter and port.
- **Leave the kept rules on uninstall and say so.** Rejected: the user can't tell which "MaTools – …" rules are left, and nothing of MaTools would remove them.

## Consequences

- Allow ping and opened ports don't apply between the service stopping and starting again (during shutdown and early start-up, or while it's stopped by hand).
- Internet Sharing turned on in the Store version stays on after it is uninstalled, like a setting made in Windows; turn it off in the widget first. The setup program's uninstaller still ends it.
