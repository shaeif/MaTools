# MaTools Service: information for Microsoft Store certification

This answers the points in the certification report of 21 December 2026 (policy 10.6.3) on the `packagedServices` and `localSystemServices` capabilities. It describes MaTools **0.2.11**. Everything below can be checked in the source code at <https://github.com/shaeif/MaTools> (tag `v0.2.11`, the same code the Store package is built from by `scripts/build-msix.ps1`). Design decisions are in `docs/adr`.

What changed since the first submission (0.2.10):

- Changes now need an administrator, or an account an administrator approved (see 2).
- The service leaves no firewall rule behind when it stops or is uninstalled (see 5).
- Windows restarts the service if it fails (see 5).

## 1. Why the service runs as LocalSystem

MaTools is a toolbox for network technicians. These are its jobs, and the Windows APIs behind them, which all need administrator rights:

| Job | Windows API | Why it needs administrator rights |
|---|---|---|
| Set an adapter's IP addresses, gateway, DNS; add extra addresses | `%SystemRoot%\System32\netsh.exe interface ipv4 …` with arguments built from validated values | Changing TCP/IP settings is limited to Administrators and Network Configuration Operators |
| Release / renew a DHCP address | IP Helper `IpReleaseAddress`, `IpRenewAddress` | Same |
| Open each server's port, Allow ping, open a port | Windows Firewall COM API (`INetFwPolicy2`) | Firewall rules can only be changed by administrators |
| DHCP server on UDP 67, TFTP on 69, FTP on 21, SFTP on 22, syslog on 514, kept running with no one signed in | Sockets on the chosen adapter, each with an inbound firewall rule | Inbound firewall rules need administrator rights; servers that outlive sign-out need a service |
| Internet Connection Sharing | `HNetCfg` sharing manager | Administrators only |
| Edit the hosts file | `%SystemRoot%\System32\drivers\etc\hosts` | Writable by administrators only |
| Flush DNS / ARP caches, reset the network stack | `System32\ipconfig.exe /flushdns`, IP Helper `FlushIpNetTable2`, `System32\netsh.exe winsock reset` / `int ip reset` | Administrators only |
| Read and send CDP/LLDP frames | Npcap (optional, installed by the user) | Npcap's driver may be limited to administrators |
| Show the connected Wi-Fi network's saved password | WLAN API `WlanGetProfile` with `WLAN_PROFILE_GET_PLAINTEXT_KEY` | Clear key only for administrators or LocalSystem |

**Why an on-demand elevated helper isn't enough:**

- The servers (DHCP, File Server, Syslog) must keep running while the widgets are closed and when nobody is signed in. A technician leaves a DHCP or TFTP server running for a switch to boot from.
- Asking for elevation (UAC) on every change was the alternative we rejected (ADR 0001). Also, the Store version could only elevate its own programs with the `allowElevation` capability, which Microsoft says it rarely grants.

**Why a lower-privileged service account isn't enough:**

- LocalService and NetworkService can't change TCP/IP settings, firewall rules or the hosts file.
- Running as the signed-in user would stop the servers at sign-out.

## 2. Security of the connection to the service (IPC)

- **Local named pipe only:** `\\.\pipe\matools-service`.
  - Created with `PIPE_REJECT_REMOTE_CLIENTS`, so other PCs can't connect.
  - Its DACL is `D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;AU)`. Signed-in users may read and write; only SYSTEM and Administrators get full access.
  - It is opened as the first pipe instance, so no other program can create or impersonate it.
  - Code: `crates/service/src/transport.rs`.
- **Only the MaTools programs:**
  - The service looks up the client's process with `GetNamedPipeClientProcessId` and `QueryFullProcessImageNameW`.
  - It accepts only `matools.exe` and `matools-service.exe` from its own package folder, which only Windows can write to. Any other program is disconnected before it can send a request.
- **Who is asking:**
  - The app connects at impersonation level. The service takes the caller's token (`ImpersonateNamedPipeClient`) and knows the Windows account behind every request.
  - A caller whose account can't be determined may not change anything.
- **Administrator authorization (new in 0.2.11):**
  - Every request is typed (`crates/protocol/src/lib.rs`). `Request::changes_pc()` marks the ones that change the PC:
    - IP settings, presets and extra addresses;
    - firewall changes and the hosts file;
    - starting, stopping or configuring a server;
    - Internet Sharing and Quick Actions;
    - showing the Wi-Fi password.
  - The service carries those out only for an account that is in **Administrators** or in Windows' built-in **Network Configuration Operators** group. It reads the groups from the caller's token, including Administrators as a deny-only group for an administrator working without elevation, and from the PC's own group lists (`NetLocalGroupGetMembers`).
  - Any other account gets `needs_approval`. Read-only tools (scan, ping, trace, DNS, traffic, Wi-Fi list) stay available to every account.
  - A standard account can be approved once with **Approve…**. This runs Windows' own `net localgroup` command through the UAC prompt, so an administrator enters their credentials in Windows' consent UI. MaTools never sees them.
  - Code: `crates/service/src/lib.rs` (`Caller::permission`), `crates/host/src/windows/users.rs` (`rights_from`), tests in `crates/service/tests/permission.rs`. Decision: ADR 0005.
- **Parameter validation:**
  - Requests are JSON lines deserialised into Rust enums and structs; anything that doesn't parse is refused.
  - Each tool validates its values before acting: adapters must exist; addresses, masks and ports are range-checked; names have no control characters; DHCP pools are checked against the adapter's subnet; folder paths are checked as described in 4.
  - Requests never contain commands, program paths or registry paths. The only programs the service starts are Windows' `netsh.exe` and `ipconfig.exe`, by their full System32 path, and the bundled `iperf3.exe` from its own package folder.

## 3. Network-facing servers and safeguards

- **Nothing listens by default.** Each server starts only when the user starts it in its widget, and only on the one adapter the user picks.
- **Firewall rules:**
  - Each running server gets one rule, named "MaTools – <server>". The rule is scoped to that adapter (interface) and the server's own protocol and port.
  - The rule is removed when the server stops, when the service stops, and at service start if anything was left over.
- **No unintended DHCP:**
  - Before starting, the DHCP Server sends a DHCP Discover and listens for 2 s. If another DHCP server answers, it doesn't start and names that server. Starting anyway is a separate, deliberate button.
  - It serves only the adapter chosen, only from the pool the user set, which must be inside that adapter's subnet.
  - Internet Sharing pauses it on the shared adapter.
- **Isolation:**
  - The DHCP, TFTP/FTP/SFTP and syslog servers run inside the service process. They are written in Rust, which is memory-safe; their protocol code has no `unsafe` blocks.
  - Nothing a network client sends can reach a privileged action:
    - DHCP clients can only receive a lease from the configured pool.
    - Syslog senders can only add messages to the in-memory list.
    - File-server clients can only read or write files under the chosen root, with the access rights of the user who started the server (see 4). Uploads and overwriting are off unless the user turns them on. FTP/SFTP can require a user name and password.
  - The servers have no command channel.
- **Speed Test server:** it runs the bundled `iperf3.exe` (iperf 3.22.1, BSD licence) on a port the user chooses, only while the user keeps it on, with its own rule. It runs as a child of the service.
- **No outbound traffic by the service** except what the user starts: ping, trace, scan, DNS lookup, speed test, and the "Public IP" lookup on click.

## 4. Filesystem security (user impersonation)

The File Server's root and Syslog's save folder are chosen in the app.

- **The user's own rights.** The service works with them only while impersonating the user who started the server (`User::act` puts the user's impersonation token on the thread). Windows therefore refuses anything that user couldn't open themselves, including through links and junctions.
- **System folders refused.**
  - A root or save folder that is, is inside, or contains Windows, Program Files or ProgramData is refused, following links.
  - The root is resolved when the server starts; a root later replaced by a link is refused.
- **After an update**, a server resumes as the same user only if that user is signed in.

Code: `crates/host/src/files.rs`, `crates/host/src/windows/users.rs`, `crates/service/src/tools/tftp.rs`. Decision: ADR 0004.

## 5. Service lifecycle

- **Declaration:** `desktop6:Service` `MaToolsService`, `matools-service.exe`, `StartAccount="localSystem"`, `StartupType="auto"` (`packaging/msix/AppxManifest.xml`). The Store package registers, updates and removes it. The package runs no custom install or uninstall step.
- **Startup:** on start the service:
  1. removes firewall rules left by servers that aren't running;
  2. puts back the rules the user keeps (see below);
  3. listens on the pipe.

  It starts no server by itself. The one exception: after an update from the website installer, it restarts servers that were running a few minutes earlier, as the same user.
- **Failure recovery (new in 0.2.11):**
  - At start the service sets its own failure actions: restart after 5 s, 30 s and 60 s, with the count reset after a day without failures. This applies to non-crash failures too.
  - Crashes are written to `%ProgramData%\MaTools\logs`.
- **Clean stop (new in 0.2.11):** whenever the service stops (update, uninstall, shutdown):
  - It stops every server and removes its firewall rule.
  - It notes, then removes, the rules the user keeps: Allow ping and ports opened in Quick Actions. They are put back when it starts. So uninstalling the package, which stops the service, leaves no "MaTools – …" rule behind. ADR 0006.
- **Network configuration:**
  - IP settings the user applies are the user's own configuration, just as if made in Windows Settings, so they stay.
  - Internet Sharing restores the shared-to adapter's previous settings when turned off in the widget. With the website version, the uninstaller also ends it.
- **Updates:** the Store replaces the package. The service never downloads or runs installers. The website version's own updater is off in the Store build (no updater key).
- **Moving from the website version:**
  - Both register a service named `MaToolsService`, so they can't be installed side by side.
  - The user uninstalls the website version first: its uninstaller stops and deletes its service, ends Internet Sharing it turned on, and removes every "MaTools – …" firewall rule.
  - Saved settings, presets and DHCP leases in `%ProgramData%\MaTools\data` carry over to the Store version.
- **Uninstall:** Windows stops and removes the packaged service and its files. `%ProgramData%\MaTools` (settings, leases and logs) stays, as the privacy policy says. The user can delete it.

## 6. External dependencies and documentation

- **Npcap is not bundled and not installed by MaTools.** Its free licence doesn't allow redistribution (ADR 0003).
  - Only the Neighbor Discovery tool uses it. That tool says when Npcap is missing and links to the official download, <https://npcap.com/#download>; the user installs it.
  - The service loads Npcap's `wpcap.dll` only from Npcap's own folder, `%SystemRoot%\System32\Npcap`, with `LoadLibraryExW` and an absolute path.
  - Every other tool works without Npcap.
- **iperf3** (BSD licence) is bundled for the Speed Test; its licence is in the package.
- **Source code:** <https://github.com/shaeif/MaTools>, tag `v0.2.11` (GPL-3.0).
- **Privacy policy:** <https://github.com/shaeif/MaTools/blob/main/PRIVACY.md>. It covers network traffic, file transfers (FTP sends unencrypted, SFTP encrypts), logs, and the group lookup and approval.
- **Contact:** <https://github.com/shaeif/MaTools/issues>
