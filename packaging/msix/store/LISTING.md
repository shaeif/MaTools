# Microsoft Store submission: what goes in each field

For Partner Center > Apps and games > MaTools > submission. Screenshots are in
this folder. See `../STORE.md` for how the Store version differs.

## Pricing and availability

- Markets: all markets
- Visibility: Public audience, discoverable in the Store
- Pricing: Free, no free trial
- Publish: as soon as it passes certification

## Properties

- Category: Developer tools (subcategory Networking, if offered); otherwise Utilities & tools
- Privacy policy URL: https://github.com/shaeif/MaTools/blob/main/PRIVACY.md
- Website: https://shaeif.github.io/MaTools/
- Support contact info: shaeifaj@gmail.com
- Product declarations: leave all unticked (no purchases; Npcap is optional, so
  "depends on non-Microsoft drivers" doesn't apply)
- System requirements: Minimum: x64 processor. Recommended: none

## Age ratings (questionnaire)

App, not a game. Every question **No**: no violence, sexual content, bad
language, drugs, gambling; users can't talk to or share content with other
users; it doesn't share the user's location; no in-app purchases; no
unrestricted web browsing. Expected rating: Everyone / 3+.

## Packages

- Upload `MaTools_<version>_x64.msix` (from `scripts/build-msix.ps1`)
- Device families: Windows 10/11 Desktop only

## Store listing (English, United States)

**Product name:** MaTools

**Description:**

MaTools is a set of small desktop widgets for the everyday jobs of a network technician. Open any tool from the Network Toolbox as its own widget and keep it on screen while you work.

Change an adapter between DHCP and a fixed address, run a quick DHCP, file (TFTP, FTP, SFTP, HTTP) or syslog server, scan for devices, check ports, ping and traceroute, test speed with iperf3, and see which switch and port you are plugged into with CDP, LLDP, EDP, FDP, SONMP and MNDP.

Capture packets on any interface with tcpdump filters, then look into them: display filters, packet details, whole conversations, retransmissions and other TCP problems, and statistics. Open and save .pcap files.

See this PC's routes in one table and add, edit or delete them, turn forwarding on for each adapter, and manage Windows Firewall rules, all without a command line.

MaTools runs with your normal rights. When a change needs administrator rights, Windows asks you first, once for that change.

MaTools is free and open source under the GNU GPL v3. No accounts, no analytics, no telemetry: it sends nothing to its developer.

Notes:
- Packet Capture and Neighbor Discovery (CDP/LLDP) need Npcap, installed separately. Capture files open without it.
- Servers (DHCP, File Server, Syslog) run while MaTools runs, also with every widget closed. They stop when you quit it.
- Internet Sharing stays on when you quit MaTools. Turn it off before you uninstall.

**What's new in this version:**

- Important security fixes: please update.
- Speed Test comes with iperf3 3.22.2, which closes a security hole in its server.
- The File Server limits how much one device can ask of it, and its web pages are better protected.
- CSV files are safer to open in a spreadsheet.

**Product features:**
1. IP Config: switch adapters between DHCP and fixed addresses, with saved presets
2. DHCP Server with options, leases and reservations; checks for another DHCP server first
3. File Server for configs and firmware over TFTP, FTP, SFTP or HTTP
4. Syslog receiver: filter, search and save messages to files
5. IP Scanner: names, MAC, vendor and open ports; open a device's web page, SSH or Remote Desktop
6. Ping & Traceroute, Port Check, and DNS Lookup against several servers at once
7. Speed Test with iperf3 (client and server), live Traffic per adapter, Wi-Fi channels
8. Neighbor Discovery: which switch and port you're on, via CDP, LLDP, EDP, FDP, SONMP and MNDP
9. Quick Actions: flush DNS, clear the ARP cache, reset the network stack, open firewall ports
10. Packet Capture with tcpdump filters: packet details, conversations, statistics and .pcap files
11. Routing: view, add, edit and delete routes, turn on forwarding and manage firewall rules; plus Subnet Calc, Wake-on-LAN, Extra IPs and a Hosts File editor
12. Internet Sharing: share one adapter's internet connection with the devices on another
13. Light and dark themes that follow Windows and its accent colour
14. Free and open source: no accounts, no analytics, no telemetry

**Screenshots** (Desktop):
1. `screenshot-1-toolbox.png`, caption: Every network tool from one Toolbox
2. `screenshot-2-dark.png`, caption: Light and dark, following Windows
3. `screenshot-3-routing.png`, caption: Routes, forwarding and firewall rules without a command line
4. `screenshot-4-capture.png`, caption: Capture packets and see what goes wrong

They are captures of `app/demo/store.html` (`npm run dev`).

**Store logos:** `poster-art-1440x2160.png` (9:16 poster), `box-art-2160.png` (1:1 box art), `tile-300.png`, `tile-150.png`, `tile-71.png` (app tile icons). No trailers.

**Supplemental fields:**
- Short title: MaTools
- Sort title: MaTools
- Short description: Network toolbox for Windows 11: IP settings, DHCP, file and syslog servers, IP scanning, speed tests and switch-port discovery.
- Search terms (7 at most): network tools, DHCP server, TFTP server, IP scanner, syslog, LLDP, subnet calculator
- Copyright and trademark info: © 2026 Shaeif Thajudheen. Free software under the GNU GPL v3.
- Additional license terms: GNU General Public License v3.0, https://github.com/shaeif/MaTools/blob/main/LICENSE
- Developed by: Shaeif Thajudheen
- Additional system requirements: A wired or wireless network adapter. Packet Capture and Neighbor Discovery need Npcap (https://npcap.com), installed separately.

## Submission options

0.2.13 passed certification on 28 December 2026. 0.2.10 and 0.2.11 failed certification (21 and 27 December 2026, policy 10.6.3):
Microsoft refused `packagedServices` and `localSystemServices`. From 0.2.13 the
Store version has no service and doesn't ask for them; see
[SERVICE-REVIEW.md](SERVICE-REVIEW.md).

**Notes for certification** (Additional Testing Information, up to 6000 characters):

MaTools 0.2.20 contains security fixes and no new features: a newer iperf3, limits on File Server connections, and safer web pages and CSV files. The capabilities are unchanged: runFullTrust is the only restricted capability, and the package contains no Windows service.

Internet Sharing (since 0.2.19) turns Windows' own Internet Connection Sharing on or off between two adapters the user picks, only after they press the button and accept Windows' permission prompt. Turning it off gives the adapter its earlier settings back. Sharing stays on when the app quits, like the same setting made in Windows, and the widget says to turn it off before uninstalling.

Packet Capture (since 0.2.18) records the network traffic of the interface the user picks, only after they press Start, to the PC's memory and to a file in a folder they choose; nothing is sent anywhere. It works only if the user has installed the Npcap driver themselves, and says so with a link to its official site if not. Opening a .pcap file works without Npcap.

How it works now: the app runs with the user's normal rights. When the user makes a change that needs administrator rights (for example an IP address, a route or a firewall rule), Windows shows its own permission prompt (UAC) for that one change. If the user says No, nothing is changed and the widget says so. The app's servers (DHCP, TFTP/FTP/SFTP/HTTP, syslog, iperf3) start only when the user starts them and stop when the app quits.

Testing: MaTools needs no account or sign-in. Open MaTools from Start; the Network Toolbox opens. About MaTools, at its top right, shows "Windows asks before each change that needs an administrator". Tools that change nothing are safe to try first: Subnet Calc, Ping & Traceroute, DNS Lookup, IP Config (lists the adapters) and Routing (lists the routes and firewall rules). Tools that change settings act only on the adapter, route or rule you pick, so please use a test adapter. To see the prompt safely, use Quick Actions > Flush DNS. The Wi-Fi tool lists nearby networks, so Windows asks for the location when you first open it; the app does not store or send the location or the networks. Neighbor Discovery (CDP/LLDP) and Packet Capture need Npcap, which is optional and not included.

Support contact: shaeifaj@gmail.com. Website: https://shaeif.github.io/MaTools/. Source: https://github.com/shaeif/MaTools.

**Restricted capabilities** (one answer each, up to 500 characters):

*runFullTrust:*

MaTools is a free, open-source network toolbox (GPL-3.0, https://github.com/shaeif/MaTools). It is a Win32 desktop app (Tauri with WebView2) that shows small widgets such as IP Config, Ping and Routing. It needs full trust to read adapters, routes and firewall rules through the Win32 networking APIs and to open sockets for its servers. It runs with the user's normal rights; Windows' own UAC prompt appears before each change that needs administrator rights.
