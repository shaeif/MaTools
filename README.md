# MaTools – Windows 11 Network Toolbox

[![Latest release](https://img.shields.io/github/v/release/shaeif/MaTools?label=release)](https://github.com/shaeif/MaTools/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/shaeif/MaTools/total)](https://github.com/shaeif/MaTools/releases)
[![Licence: GPL-3.0](https://img.shields.io/github/license/shaeif/MaTools)](LICENSE)
![Windows 11](https://img.shields.io/badge/Windows-11-0078D4)

Small desktop widgets for the everyday jobs of a network technician on Windows 11: change adapter
addresses, run a quick DHCP, file (TFTP, FTP, SFTP or HTTP) or syslog server, find devices, check
ports, capture packets and see which switch port you're plugged into.

**One app instead of a drawer of tools:** a DHCP server, a file server for configs and firmware
(TFTP, FTP, SFTP or HTTP, where you'd use Tftpd64), an IP scanner (like Advanced IP Scanner), a
syslog receiver, LLDP/CDP switch-port discovery, packet capture with tcpdump filters, ping and
traceroute, an iperf3 speed test, and one-click IP changes instead of `netsh`. No account, no cloud, no telemetry.

Free and open source (GPL-3.0). Website: <https://shaeif.github.io/MaTools/> · [Documentation](https://shaeif.github.io/MaTools/docs.html): how-tos,
limits and common questions for every tool

![MaTools widgets: the IP Scanner finding devices, the File Server sending a switch its firmware over HTTP, and Neighbor Discovery showing the switch port, VLANs and PoE](docs/assets/demo.gif)

<sub>The widgets above run on a made-up lab network (`app/demo/`).</sub>

## Install

Get MaTools from the [Microsoft Store](https://apps.microsoft.com/detail/9NJ2VX8MB3N8), which also
keeps it up to date, or use the setup program. The Store version has no background service:
Windows asks before each change that needs an administrator.

With [winget](https://learn.microsoft.com/windows/package-manager/winget/), which runs the setup
program for you (a new version can take a few days to appear there):

```powershell
winget install shaeif.MaTools
```

With the setup program:

1. Download `MaTools_<version>_x64-setup.exe` from the
   [latest release](https://github.com/shaeif/MaTools/releases/latest) (Windows 11, x64).
2. Run it and approve the administrator prompt. It installs MaTools for all users, with the
   MaTools Service.
3. For Packet Capture, and for CDP, LLDP, EDP, FDP and SONMP in Neighbor Discovery, also install [Npcap](https://npcap.com).
   Everything else works without it.

Windows may warn about an unknown publisher, because the setup program isn't signed with a
publisher certificate. The Microsoft Store version doesn't show that warning.

**Updating:** from 0.2.17, MaTools looks for a newer version once a day and the Toolbox says
when there is one; it installs only when you click. From 0.2.16 or older, run the newer setup
program once. Updating installs over the old version and keeps your settings, presets, DHCP
leases and File Server keys. Servers that were running start again by themselves; the File
Server and Syslog saving only if the Windows user who started them is signed in.

**Uninstalling:** Settings → Apps → MaTools. This removes the service, every firewall rule
MaTools added, and turns off Internet Sharing that MaTools turned on (giving the adapter its
earlier settings back). The Store version can leave rules named "MaTools – …" behind: delete them in
its Routing tool first, or in Windows Firewall. It can't turn Internet Sharing off either, so turn
that off in the widget first.

## The tools

<picture>
  <source srcset="docs/assets/toolbox-dark.png" media="(prefers-color-scheme: dark)">
  <img src="docs/assets/toolbox.png" alt="The MaTools Network Toolbox widget, listing its tools and the Allow ping switch" width="352">
</picture>

Open any tool from the **Network Toolbox** as its own widget. New here? Start with
[your first session](https://shaeif.github.io/MaTools/docs.html#start).

| Tool | What it does |
|---|---|
| IP Config | Every adapter, live. Switch between automatic (DHCP) and a fixed address, and save presets. |
| DHCP Server | Hand out addresses on one adapter, with options, leases and reservations. Checks for another DHCP server first. |
| IP Scanner | Find devices in a range: name, MAC, vendor and open ports. Open their web page, SSH or Remote Desktop. |
| Ping & Traceroute | Continuous ping with loss and average, and traceroute. |
| Port Check | Test TCP and UDP ports on a device, and list this PC's listening ports. |
| File Server | Serve and receive configs and firmware from a folder you choose, over TFTP (UDP 69), FTP (TCP 21), SFTP (TCP 22) or HTTP (TCP 80, for a browser or curl). Optional user name and password for FTP, SFTP and HTTP. |
| Syslog | Receive messages from devices, filter and search them, save them to files. |
| Quick Actions | Flush DNS, clear the ARP cache, reset the network stack, and switch firewall rules, including opening ports. |
| Wake-on-LAN | Wake saved devices with a click. |
| Extra IPs | Add and remove extra addresses on an adapter. |
| Subnet Calc | Network, broadcast and host range, and splitting into subnets. |
| DNS Lookup | Ask several DNS servers at once and spot differences. |
| Traffic | Live throughput and totals per adapter, and your public IP on click. |
| Wi-Fi | Nearby networks, channels and signal, with a crowded-channel hint. The Store version asks to use your location first. |
| Hosts File | Edit the hosts file safely, with a backup. |
| Speed Test | iperf3 client and server. |
| Internet Sharing | Share one adapter's internet connection with another. |
| Neighbor Discovery | Which switch and port you're on, via CDP, LLDP, EDP, FDP, SONMP and MNDP. |
| Routing | View, add, edit and delete IPv4 routes, turn forwarding on per adapter, and manage Windows Firewall rules. |
| Packet Capture | Capture on any interface with tcpdump filters and limits, save `.pcap` files, and study them or any `.pcap`/`.pcapng` file: display filters, packet details, conversations, TCP problems and statistics. |

The Toolbox also has the **Allow ping** switch: whether this PC answers pings, per network
profile (domain, private, public) and for IPv6.

## Using MaTools

- **The tray icon is home.** Click the MaTools icon by the clock, or press **Ctrl+Alt+M**
  anywhere, to bring every widget to the front, or to hide them when they are already in view.
  Right-click it for Open Toolbox, About MaTools, restore at sign-in, and which servers are
  running. A green dot on the icon means a server is running.
- **Tools come back as you left them**, after closing a widget, quitting MaTools or an
  update: the tab, filters, adapter and what you typed. Ping targets come back stopped, so
  nothing is pinged until you press start. Passwords and changes you hadn't applied aren't kept.
- **Widgets** open beside the Toolbox in a free place. Some come in small, medium and large
  sizes (from the widget's ⋯ menu); any widget can be dragged bigger from an edge or corner,
  and MaTools remembers that size. Pin a widget to keep it on top. Dragged near a screen edge
  or another widget, it snaps into line with a 12 px gap.
- **Restore at sign-in** (on by default) reopens your widgets where you left them when you
  sign in to Windows.
- **Light or dark** follows Windows, with your Windows accent colour.
- **About MaTools** shows the version, the connection to the service, project pages,
  licence and credits, and opens the log files.

## How MaTools works

Changing adapter addresses, editing firewall rules and serving DHCP or files need
administrator rights. The version from the setup program (and winget) is therefore two programs.
The Microsoft Store version is only the app: see [below](#the-microsoft-store-version).

```mermaid
flowchart LR
  subgraph user["Runs as you (no admin rights)"]
    W["Widgets<br/>(one small window each)"]
    A["MaTools app<br/>tray icon, Ctrl+Alt+M,<br/>window placement"]
    W --- A
  end
  subgraph sys["Runs as a Windows service (LocalSystem)"]
    S["MaTools Service<br/>every change, every server"]
  end
  A <-- "requests, replies, live events<br/>named pipe \\.\pipe\matools-service" --> S
  S --> N["Windows networking<br/>adapters, firewall, DNS, ICS"]
  S --> D["Devices on your network<br/>DHCP, TFTP/FTP/SFTP/HTTP, syslog,<br/>scans, pings, iperf3"]
```

- **The MaTools Service** (`matools-service.exe`) is a Windows service that starts with the
  PC. It makes every privileged change and runs the servers, so a server keeps running when
  every widget is closed, or nobody is signed in.
- **The MaTools app** (`matools.exe`) runs as the signed-in user, without administrator
  rights, so everyday use brings no permission prompts. Each widget is its own small window.
  The app asks the service to act and passes the service's live events (a new DHCP lease, a
  file transfer, a syslog message) on to the widgets.
- **They talk over a local named pipe** (`\\.\pipe\matools-service`), with JSON messages:
  requests ("start the DHCP Server on this adapter"), replies, and events. The pipe refuses
  connections from other PCs, and the installed service answers only the MaTools programs in
  its own folder: any other program is disconnected. When the app and service are from
  different versions, the widgets say so and block changes until both match.
- **Changes need an administrator, or an account one approved.** Administrators (also
  without elevation) use every tool with no prompt. On a standard account the tools that only
  read or probe the network work as usual; the ones that change the PC ask an administrator
  to approve the account once, through Windows' own prompt, which adds it to Windows'
  Network Configuration Operators group. See
  [ADR 0005](docs/adr/0005-changes-need-an-administrator-or-an-approved-account.md).
- **Files with your rights, not the service's.** The service runs as LocalSystem, but when the
  File Server serves a folder or Syslog saves to one, it works with those files as the Windows
  user who started it. Clients can't reach anything that user couldn't open themselves, links
  included. Windows' own folders (Windows, Program Files, ProgramData) are never served or
  written to.
- **Firewall rules are tidy.** Each server opens only its own ports, only on the adapter it
  serves, and only while it runs. The rules are named "MaTools – …", so they're easy to find
  in Windows Defender Firewall. When the service stops (uninstalling, an update, shutting
  down) its servers stop and Allow ping and opened ports are put away until it starts again,
  so uninstalling leaves no rule behind. If the service ever fails, Windows restarts it.
- **Settings stay on the PC.** MaTools has no accounts, analytics or telemetry. The one thing it
  contacts by itself is GitHub, once a day, to see whether there is a newer version.

### The Microsoft Store version

The same tools and widgets, without the service
([ADR 0007](docs/adr/0007-the-store-version-asks-windows-instead-of-running-a-service.md)):

- **Windows asks before each change** that needs an administrator, once for that change. There is
  no approving of accounts.
- **Servers run while MaTools runs**, also with every widget closed. They stop when you quit it or
  sign out.
- **A server's firewall rule stays when the server stops**, so the next start doesn't ask again. It
  is only for MaTools' own program, port and adapter, and lets nothing in while the server is
  stopped. The Routing tool removes these rules.
- **The Store updates it**, so it doesn't contact GitHub.
- **Internet Sharing** (from 0.2.19) asks once to turn on and once to turn off, and stays on when you
  quit. Turn it off before you uninstall.

### Where things are kept

In the Store version, the first two are in `%LOCALAPPDATA%\MaTools\data` and
`%LOCALAPPDATA%\MaTools\logs`.

| What | Where |
|---|---|
| Service data: server settings, DHCP leases, presets | `%ProgramData%\MaTools\data\*.json` |
| File Server settings with its password, and SFTP keys (administrators only) | `%ProgramData%\MaTools\data\private\*.json` |
| Service logs and crash reports | `%ProgramData%\MaTools\logs` |
| Your open widgets, theme, restore at sign-in | `%APPDATA%\io.github.shaeif.matools\settings.json` |
| What you last picked and typed in each tool | `%LOCALAPPDATA%\io.github.shaeif.matools` |
| App logs and crash reports | `%LOCALAPPDATA%\MaTools\logs` |

Logs keep one file per day, the newest 14. When something fails, the widget says what
happened and the service log has the details: open it from About MaTools.

The design decisions behind this are in [`docs/adr/`](docs/adr/).

## Privacy

MaTools collects no personal data: no accounts, no analytics, no telemetry, and nothing is
sent to its authors. See the [privacy policy](PRIVACY.md).

## Licence

GPL-3.0. See [`LICENSE`](LICENSE). Speed Test includes iperf3 (BSD) and Cygwin (LGPLv3).

## Contributing

Ideas, bug reports and pull requests are welcome. [`CONTRIBUTING.md`](CONTRIBUTING.md) has the
layout, how to build and test, and the design notes.
