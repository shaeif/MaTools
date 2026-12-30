# Contributing to MaTools

Ideas, bug reports and pull requests are welcome.

- **A problem or an idea:** [open an issue](https://github.com/shaeif/MaTools/issues). For a problem,
  say which version you have (About MaTools shows it), what you did and what happened. Logs help, but
  can hold addresses and device names: check them first.
- **A pull request:** for anything larger than a small fix, open an issue first, so we can agree on it
  before you spend time. Keep each pull request to one change, with tests for what it changes.
- **Decisions** that are hard to reverse are written down in [`docs/adr/`](docs/adr/). Read the ones
  about the part you change.

## Layout

| Folder | What's in it |
|---|---|
| `crates/protocol` | Requests, replies and events between the MaTools Service and the desktop app |
| `crates/host` | What the service needs from the PC (host interface), the Windows implementation and the fake host for tests |
| `crates/service` | The MaTools Service (Windows service; console mode for development) |
| `crates/client` | The desktop app's connection to the service |
| `crates/desktop` | The app's per-user state: settings, snapping and placing widgets, accent colour, run at sign-in |
| `crates/netlogic` | Pure network logic (parsing, building, calculating) |
| `crates/logging` | Rotating log files for both programs |
| `app/` | The desktop app: Svelte widget screens in `app/src`, Tauri shell in `app/src-tauri` |
| `design/` | The UI design (source of the online design canvas) |
| `docs/` | The website (`docs/index.html`), its documentation (`docs/docs.html`) and decisions (`docs/adr/`) |

## Building and testing

MaTools is Windows only. Needs Rust (stable) and Node 24.

```
cd app && npm ci && npm run build && cd ..
cargo test --workspace          # service, protocol, host, client
cd app && npm test              # widget screens
```

Before a pull request, also run the other checks CI runs:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cd app && npm run check         # types and Svelte
```

Run it for development:

```
cargo run -p matools-service -- --console
cd app && npm run tauri dev
```

Build the Microsoft Store version, an MSIX package (see `packaging/msix/STORE.md` for how it
differs and how to submit it):

```
scripts/build-msix.ps1           # add -TestSign to install it on this PC first
```

On Windows, `matools-service.exe install` registers and starts the MaTools Service
(run as administrator); `matools-service.exe uninstall` removes it.

Set `MATOOLS_LOG=debug` for more detail in the logs. Outside Windows both logs go to
`$XDG_STATE_HOME/matools/logs` (default `~/.local/state/matools/logs`).

## Documentation

`docs/docs.html` is the documentation on the website, with one `<article>` for each tool. When a tool
changes, update its how-tos, limits and questions in the same pull request. Take its pictures again
from the demo network, light and dark, and look at them before you commit:

```
cd app && npm run dev                    # leave it running
node scripts/docs-pictures.mjs dhcp      # the tools that changed, or none for all
```

Use the words in [`GLOSSARY.md`](GLOSSARY.md), and the names tools have in their own title bar.

## Design

- `design/canvas/`: one `.dc.html` file per widget plus `canvas.json` (layout and pages).
- `design/tools/generate_widgets.py` regenerates the Tools-page widgets and the toolbox
  launcher from one shared Windows 11 style. Hand-written files (not generated): `Main`, `Dark`,
  `Medium`, `Small`, `Dhcp`, `DhcpMedium`.

```
python3 design/tools/generate_widgets.py
```

Windows 11 Fluent look: card `#FBFBFB`, radius 8 px, accent `#005FB8`, text `#1B1B1B` / `#5D5D5D`,
Segoe UI Variable (Inter fallback), JetBrains Mono / Consolas for addresses.

## Notes

- Windows 11 has no built-in DHCP server; MaTools ships its own.
- CDP/LLDP/EDP/FDP/SONMP need the Npcap driver; MNDP works without it.
- Internet Sharing (ICS) normally forces 192.168.137.1 on the shared adapter; MaTools keeps an
  adapter's fixed /24 instead, and pauses its own DHCP Server there while sharing is on.
- The File Server began as the TFTP Server, so its requests, settings document and widget id
  are still named `tftp`.
- Speed Test bundles iperf3 from [ar51an/iperf3-win-builds](https://github.com/ar51an/iperf3-win-builds)
  (built from the official source, pinned by version and checksum): the iperf3 project itself
  publishes no Windows programs. There is no ARM64 build, so ARM64 PCs run the x64 one under
  Windows 11's x64 emulation. It needs Cygwin's `cygwin1.dll` (LGPLv3); both programs' licences and
  where their source is are installed with them, from `app/src-tauri/licenses/iperf3/`. Changing
  the pinned iperf3 version means updating those files too.
