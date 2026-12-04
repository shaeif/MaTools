# MaTools – Windows 11 Network Toolbox

Desktop widgets for network work on Windows 11: IP configuration, DHCP server,
allow ping, IP scanner, neighbor discovery (CDP/LLDP/…), TFTP, syslog and more.

## Download

Get the setup program from the [latest release](https://github.com/shaeif/MaTools/releases/latest)
(`MaTools_<version>_x64-setup.exe`, for Windows 11 x64), run it and approve the administrator
prompt. It installs MaTools for all users and the MaTools Service, which carries out network
changes so the widgets never need to run as administrator. Uninstall from Settings → Apps.

The setup program isn't code-signed yet (see [Code signing policy](#code-signing-policy)), so
Windows says the publisher is unknown: in the SmartScreen window choose **More info** →
**Run anyway**. Work PCs that only allow signed programs block it until signing is in place.

Neighbor Discovery's CDP, LLDP, EDP, FDP and SONMP need [Npcap](https://npcap.com), installed
separately; everything else works without it.

## Code signing policy

**Status: applied for, not yet provided.** MaTools has applied to the SignPath Foundation for
free code signing. Until it is approved, releases are not signed. Once it is:

Free code signing provided by [SignPath.io](https://signpath.io), certificate by
[SignPath Foundation](https://signpath.org).

- Committers and reviewers: [shaeif](https://github.com/shaeif)
- Approvers: [shaeif](https://github.com/shaeif)

Releases are built from this repository by its release workflow
(`.github/workflows/release.yml`), and each one is approved by hand before it is signed.

## Privacy

MaTools collects no personal data and sends nothing to its authors: see the
[privacy policy](PRIVACY.md).

## Licence

GPL-3.0. See `LICENSE`.

## Layout

| Folder | What's in it |
|---|---|
| `crates/protocol` | Requests, replies and events between the MaTools Service and the desktop app |
| `crates/host` | What the service needs from the PC (host interface), the Windows implementation and the fake host for tests |
| `crates/service` | The MaTools Service (Windows service; console mode for development) |
| `crates/client` | The desktop app's connection to the service |
| `crates/netlogic` | Pure network logic (parsing, building, calculating) |
| `crates/logging` | Rotating log files for both programs |
| `app/` | The desktop app: Svelte widget screens in `app/src`, Tauri shell in `app/src-tauri` |
| `design/` | The UI design (source of the online design canvas) |
| `docs/` | Decisions (`docs/adr/`) |

## Building and testing

MaTools is Windows only. Needs Rust (stable) and Node 24.

```
cd app && npm ci && npm run build && cd ..
cargo test --workspace          # service, protocol, host, client
cd app && npm test              # widget screens
```

Run it for development:

```
cargo run -p matools-service -- --console
cd app && npm run tauri dev
```

On Windows, `matools-service.exe install` registers and starts the MaTools Service
(run as administrator); `matools-service.exe uninstall` removes it.

## Log files

Both programs write one log file per day and keep the newest 14.

| Program | Folder | Files |
|---|---|---|
| MaTools Service | `%ProgramData%\MaTools\logs` | `service.YYYY-MM-DD.log` |
| Desktop app | `%LOCALAPPDATA%\MaTools\logs` | `app.YYYY-MM-DD.log` |

Outside Windows both go to `$XDG_STATE_HOME/matools/logs` (default
`~/.local/state/matools/logs`). Set `MATOOLS_LOG=debug` for more detail.

## Design

- Two pages:
  - **IP Config & DHCP**: IP widget (large light/dark, medium, small), DHCP server, toolbox launcher
  - **Tools**: IP scanner, ping & traceroute, port check, TFTP, syslog, quick actions & firewall,
    Wake-on-LAN, extra IPs, subnet calculator, DNS lookup, traffic, Wi-Fi, hosts file, iperf3,
    internet sharing, neighbor discovery
- `design/canvas/` – one `.dc.html` file per widget plus `canvas.json` (layout and pages).
- `design/tools/generate_widgets.py` – regenerates the Tools-page widgets and the toolbox
  launcher from one shared Windows 11 style. Hand-written files (not generated): `Main`, `Dark`,
  `Medium`, `Small`, `Dhcp`, `DhcpMedium`.

```
python3 design/tools/generate_widgets.py
```

## Style

Windows 11 Fluent look: card `#FBFBFB`, radius 8 px, accent `#005FB8`, text `#1B1B1B` / `#5D5D5D`,
Segoe UI Variable (Inter fallback), JetBrains Mono / Consolas for addresses.

## Notes for the build

- Needs administrator rights (IP changes, firewall, DHCP/TFTP/syslog ports).
- Windows 11 has no built-in DHCP server; the app ships its own.
- CDP/LLDP/EDP/FDP/SONMP need the Npcap driver; MNDP works without it.
- Internet Sharing (ICS) forces 192.168.137.1 on the shared adapter and pauses our DHCP server.
- Speed Test bundles iperf3 from [ar51an/iperf3-win-builds](https://github.com/ar51an/iperf3-win-builds)
  (built from the official source, pinned by version and checksum): the iperf3 project itself
  publishes no Windows programs. There is no ARM64 build, so ARM64 PCs run the x64 one under
  Windows 11's x64 emulation. It needs Cygwin's `cygwin1.dll` (LGPLv3); both programs' licences and
  where their source is are installed with them, from `app/src-tauri/licenses/iperf3/`. Changing
  the pinned iperf3 version means updating those files too.
