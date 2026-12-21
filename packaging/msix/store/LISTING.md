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
- Support contact info: https://github.com/shaeif/MaTools/issues
- Product declarations: leave all unticked (no purchases; not installable to
  other drives, because of the packaged service; Npcap is optional, so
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

Change an adapter between DHCP and a fixed address, run a quick DHCP, file (TFTP, FTP, SFTP) or syslog server, scan for devices, check ports, ping and traceroute, test speed with iperf3, and see which switch and port you are plugged into with CDP, LLDP, EDP, FDP, SONMP and MNDP.

A background service, the MaTools Service, makes the network changes, so the widgets never run as administrator and never show a UAC prompt for each change. The service only answers the MaTools app, and the folders its file and syslog servers use are opened with your own Windows rights.

MaTools is free and open source under the GNU GPL v3. No accounts, no analytics, no telemetry: it sends nothing to its developer.

Notes:
- The Neighbors tool (CDP/LLDP) needs Npcap, installed separately.
- If you installed MaTools from its website, uninstall that copy first: both use the same background service.

**What's new in this version:** First release in the Microsoft Store.

**Product features:**
1. IP Config: switch adapters between DHCP and fixed addresses, with saved presets
2. DHCP Server with options, leases and reservations; checks for another DHCP server first
3. File Server for configs and firmware over TFTP, FTP or SFTP
4. Syslog receiver: filter, search and save messages to files
5. IP Scanner: names, MAC, vendor and open ports; open a device's web page, SSH or Remote Desktop
6. Ping & Trace, Port Check, and DNS Lookup against several servers at once
7. Speed Test with iperf3 (client and server), live Traffic per adapter, Wi-Fi channels
8. Neighbors: which switch and port you're on, via CDP, LLDP, EDP, FDP, SONMP and MNDP
9. Quick Actions: flush DNS, clear the ARP cache, reset the network stack, open firewall ports
10. Subnet Calc, Wake-on-LAN, Extra IPs, Hosts File editor and Internet Sharing
11. Light and dark themes that follow Windows and its accent colour
12. Free and open source: no accounts, no analytics, no telemetry

**Screenshots** (Desktop):
1. `screenshot-1-toolbox.png`, caption: Every network tool from one Toolbox
2. `screenshot-2-dark.png`, caption: Light and dark, following Windows

**Store logos:** `poster-art-1440x2160.png` (9:16 poster), `box-art-2160.png` (1:1 box art), `tile-300.png`, `tile-150.png`, `tile-71.png` (app tile icons). No trailers.

**Supplemental fields:**
- Short title: MaTools
- Sort title: MaTools
- Short description: Network toolbox for Windows 11: IP settings, DHCP, file and syslog servers, IP scanning, speed tests and switch-port discovery.
- Search terms (7 at most): network tools, DHCP server, TFTP server, IP scanner, syslog, LLDP, subnet calculator
- Copyright and trademark info: © 2026 Shaeif Thajudheen. Free software under the GNU GPL v3.
- Additional license terms: GNU General Public License v3.0, https://github.com/shaeif/MaTools/blob/main/LICENSE
- Developed by: Shaeif Thajudheen
- Additional system requirements: A wired or wireless network adapter. The Neighbors tool needs Npcap (https://npcap.com), installed separately.

## Submission options

The first submission (0.2.10) failed certification on 21 Dec 2026 under
policy 10.6.3: Microsoft wanted more about packagedServices and
localSystemServices. The point-by-point answer is
[SERVICE-REVIEW.md](SERVICE-REVIEW.md); 0.2.11 was resubmitted the same day
with the text below.

**Notes for certification** (Additional Testing Information, up to 6000 characters):

Resubmission after the certification report of 21 Dec 2026 (policy 10.6.3, packagedServices and localSystemServices). MaTools 0.2.11 adds new information and changes:

1) Administrator authorization: the service carries out changes only for accounts in Administrators (also when not elevated) or in Windows' Network Configuration Operators group. Other accounts keep the read-only tools; the tools that change the PC show "This Windows account can't change the PC yet" with an "Approve…" button, which runs Windows' own net localgroup command through the UAC prompt. MaTools never sees credentials.
2) Clean stop and uninstall: when the service stops (update, uninstall, shutdown) it stops its servers and removes every MaTools firewall rule; rules the user kept come back when it starts. Uninstalling leaves no rule behind.
3) Failure recovery: the service restarts after 5 s, 30 s and 60 s if it fails.

Point-by-point answers to the report (LocalSystem necessity and APIs, IPC security, network and filesystem safeguards, lifecycle, migration from the website version, Npcap, source, privacy): https://github.com/shaeif/MaTools/blob/main/packaging/msix/store/SERVICE-REVIEW.md (source: tag v0.2.11).

Testing: MaTools needs no account or sign-in. After installing, open MaTools from Start: the Network Toolbox shows "Connected to MaTools Service". Tools that change nothing are safe to try first: Subnet Calc, Ping & Trace, DNS Lookup, and IP Config (lists the adapters). Tools that change settings (applying in IP Config, DHCP Server, Internet Sharing, Extra IPs) act only on the adapter you pick, so please use a test adapter. Neighbor Discovery (CDP/LLDP) needs Npcap, which is optional and not included.

**Restricted capabilities** (one answer each, up to 500 characters):

*runFullTrust:*

MaTools is a free, open-source network toolbox for network technicians (GPL-3.0, source: https://github.com/shaeif/MaTools). Its desktop app is a Win32 app (Tauri with WebView2) that shows small widgets such as IP Config, Ping and Subnet Calc. It runs as an ordinary full-trust desktop app with the user's normal rights, never as administrator. It reads adapter information through the standard Windows networking APIs and talks only to its own packaged MaTools Service.

*packagedServices:*

The packaged MaTools Service makes the network changes a technician asks for in the app (IP/DNS settings, DHCP/TFTP/FTP/SFTP/syslog servers and their firewall rules, ICS, hosts file) and keeps servers running with no one signed in. New in 0.2.11: changes only for Administrators or Network Configuration Operators; servers stop and rules go when it stops; restart on failure. Full answers to the 21 Dec report: https://github.com/shaeif/MaTools/blob/main/packaging/msix/store/SERVICE-REVIEW.md

*localSystemServices:*

LocalSystem: netsh IP changes, firewall rules, ICS, hosts file and Wi-Fi key need it; LocalService/NetworkService can't, and per-change UAC can't keep servers running. IPC: local pipe, remote clients rejected, only MaTools exes from its package, caller known by impersonation, changes only for admin/approved accounts. Files only as that user, never system folders. Npcap not bundled. Details: https://github.com/shaeif/MaTools/blob/main/packaging/msix/store/SERVICE-REVIEW.md
