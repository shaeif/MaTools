# The Microsoft Store version

MaTools is in Partner Center as **MaTools** (Store ID `9NJ2VX8MB3N8`,
<https://apps.microsoft.com/detail/9NJ2VX8MB3N8>). The Store version is an
MSIX package built from the same code as the setup program:

```
scripts/build-msix.ps1            # target/msix/MaTools_<version>_x64.msix, unsigned: the Store signs it
scripts/build-msix.ps1 -TestSign  # signed with a local test certificate, to install on this PC first
```

`packaging/msix/AppxManifest.xml` holds the identity Partner Center reserved
(`shaeifthajudheen.MaTools`, publisher `CN=C7E40DDD-1897-4A5B-A2B5-330D3DE81734`).

## How it differs from the setup program's install

- **No MaTools Service.** Microsoft refused the capabilities a packaged service
  needs. The app does the work itself and Windows asks before each change that
  needs administrator rights (ADR 0007). Servers stop when the app quits.
- **Start at sign-in** is the package's startup task (`MaToolsAtSignIn`), not
  the Run key; the app recognises that start (`matools_desktop::launch`). Users
  can turn it off in Settings > Apps > Startup.
- **Updates** come from the Store. Builds made on this PC have no updater key,
  so the app's own update check is off.
- **Not available:** Internet Sharing, and removing firewall rules on uninstall.
- **Next to the setup program's MaTools:** both can be installed, but only one
  app runs at a time. Uninstall one to avoid confusion.
- **Settings** are in `%LOCALAPPDATA%\MaTools\data`; those of the setup program's
  install are read from `%ProgramData%\MaTools\data` until saved again. Logs are in
  `%LOCALAPPDATA%\MaTools\logs`.

## Submitting a version

The text for every field, and two 1920×1080 screenshots, are in
`store/` (`store/LISTING.md`).

1. Partner Center > Apps and games > MaTools > **Start your submission**.
2. **Pricing and availability:** Free; all markets.
3. **Properties:** category *Developer tools* (or *Utilities & tools*);
   privacy policy <https://github.com/shaeif/MaTools/blob/main/PRIVACY.md>;
   website <https://shaeif.github.io/MaTools/>; support
   shaeifaj@gmail.com.
4. **Age ratings:** the questionnaire (no user content, no purchases, no
   sharing of personal data).
5. **Packages:** upload `target/msix/MaTools_<version>_x64.msix`.
6. **Submission options > Restricted capabilities:** paste the text below.
7. **Store listings (English):** the description and features below, and at
   least one screenshot (`docs/assets/toolbox.png` works; 1366×768 or larger
   is better).
8. **Submit to the Store.** Certification takes a few days; a refused
   capability fails the submission with Microsoft's reason.

### Why the package needs runFullTrust

The text is in `store/LISTING.md`. `runFullTrust` is the only restricted
capability; don't add others.

### Listing text

**Short description:** Network toolbox for Windows 11 with desktop widgets for
IP settings, DHCP, file and syslog servers, IP scanning, speed tests and
switch-port discovery.

**Description:** MaTools is a set of small desktop widgets for the everyday jobs
of a network technician. Change adapter addresses, run a quick DHCP, file
(TFTP, FTP, SFTP) or syslog server, scan for devices, check ports, ping and
traceroute, test speed with iperf3, and see which switch port you are plugged
into with CDP, LLDP, EDP, FDP, SONMP and MNDP. See and change the PC's routes and
firewall rules without a command line. Windows asks before each change that needs
administrator rights. Free and open source, with no accounts, analytics or telemetry.

**Features:**
- IP Config: switch adapters between DHCP and fixed addresses, with presets
- DHCP Server with options, leases and reservations
- File Server over TFTP, FTP or SFTP, and a Syslog receiver
- IP Scanner, Port Check, Ping & Trace, DNS Lookup
- Speed Test (iperf3), Traffic, Wi-Fi channels
- Neighbors: which switch and port you're on (CDP/LLDP and more)
- Packet Capture with tcpdump filters, packet details, conversations and statistics
