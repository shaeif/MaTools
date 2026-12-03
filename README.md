# MaTools – Windows 11 Network Toolbox

Desktop widgets for network work on Windows 11: IP configuration, DHCP server,
allow ping, IP scanner, neighbor discovery (CDP/LLDP/…), TFTP, syslog and more.

## Licence

GPL-3.0. See `LICENSE`.

## Layout

| Folder | What's in it |
|---|---|
| `design/` | The UI design (source of the online design canvas) |
| `src/` | The Windows app (not started yet) |
| `docs/` | Notes and specs |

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
