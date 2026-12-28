# Administrator rights in the Store version

Microsoft refused the `packagedServices` and `localSystemServices` capabilities on 27 December 2026 (policy 10.6.3). From 0.2.13 the Store version has **no Windows service** and doesn't ask for them. `runFullTrust` is its only restricted capability. The decision is in `docs/adr/0007`.

- **The app** runs with the user's normal rights, never as administrator. Its DHCP, file, syslog and iperf3 servers run in the app and stop when it quits.
- **A change that needs administrator rights** (IP settings, a firewall rule, a route, the hosts file, flushing DNS) shows Windows' own permission prompt, once for that change. The app starts Windows' `System32\WindowsPowerShell\v1.0\powershell.exe` with the `runas` verb and a script made for that one change.
  - Nothing is downloaded, and no script file is written.
  - Values are checked first and reach the script only as numbers or quoted text (`crates/host/src/elevation.rs`).
  - If the user says No, nothing is changed and the widget says so.
- **Firewall rules** the app adds for its servers are limited to MaTools' own program, the server's port and the chosen adapter.
- **Internet Sharing** is not in the Store version.
- **Npcap** is not included. Neighbor Discovery says when it is missing and links to its official download.
- **Source code:** <https://github.com/shaeif/MaTools> (GPL-3.0)
- **Contact:** shaeifaj@gmail.com, or <https://github.com/shaeif/MaTools/issues>
