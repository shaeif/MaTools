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

- **The MaTools Service** is a packaged service (`desktop6:Service`, LocalSystem,
  automatic start). Windows registers and removes it with the package, so the
  service's `install` / `uninstall` commands don't run.
- **Start at sign-in** is the package's startup task (`MaToolsAtSignIn`), not
  the Run key; the app recognises that start (`matools_desktop::launch`). Users
  can turn it off in Settings > Apps > Startup.
- **Updates** come from the Store. Builds made on this PC have no updater key,
  so the app's own update check is off.
- **Not available:** the "Start the service" button (a packaged service can't
  get the setup program's permission for signed-in users to start it; it starts
  with Windows anyway, and Windows restarts it if it fails), and ending Internet
  Sharing on uninstall. Firewall rules don't need the uninstall step: the
  service removes them whenever it stops (ADR 0006).
- **Can't be installed next to the setup program's MaTools**: both register a
  service named `MaToolsService`. Uninstall one before installing the other.
- **Logs and settings** stay where they are (`%LOCALAPPDATA%\MaTools`,
  `%APPDATA%\io.github.shaeif.matools`, `%ProgramData%\MaTools`).

## Submitting a version

The text for every field, and two 1920×1080 screenshots, are in
`store/` (`store/LISTING.md`).

1. Partner Center > Apps and games > MaTools > **Start your submission**.
2. **Pricing and availability:** Free; all markets.
3. **Properties:** category *Developer tools* (or *Utilities & tools*);
   privacy policy <https://github.com/shaeif/MaTools/blob/main/PRIVACY.md>;
   website <https://shaeif.github.io/MaTools/>; support
   <https://github.com/shaeif/MaTools/issues>.
4. **Age ratings:** the questionnaire (no user content, no purchases, no
   sharing of personal data).
5. **Packages:** upload `target/msix/MaTools_<version>_x64.msix`.
6. **Submission options > Restricted capabilities:** paste the text below.
7. **Store listings (English):** the description and features below, and at
   least one screenshot (`docs/assets/toolbox.png` works; 1366×768 or larger
   is better).
8. **Submit to the Store.** Certification takes a few days; a refused
   capability fails the submission with Microsoft's reason.

### Why the package needs runFullTrust, packagedServices and localSystemServices

> MaTools is a network toolbox for network technicians (free, open source,
> GPL-3.0: https://github.com/shaeif/MaTools). The desktop app runs as an
> ordinary full-trust desktop app without administrator rights (runFullTrust).
>
> The changes it makes on the user's request need administrator rights, so they
> are made by the packaged MaTools Service, running as LocalSystem
> (packagedServices, localSystemServices): setting an adapter's IP addresses,
> gateway and DNS servers; running a DHCP, TFTP, FTP, SFTP or syslog server
> on its standard port, with the Windows Firewall rule it needs; Internet
> Connection Sharing; editing the hosts file; flushing the DNS and ARP caches;
> and reading switch-discovery frames (CDP/LLDP) through Npcap if installed.
> Each one is started by the user in the app; the service does nothing on its
> own.
>
> The service is reached only over a local named pipe, \\.\pipe\matools-service.
> It answers only the MaTools app installed in its own package folder and
> refuses every other program. The folders its File Server and Syslog use
> are opened with the rights of the Windows user who started them
> (impersonation), and never Windows' own folders. It makes no network
> connections except the ones the user starts (a ping, a DNS lookup, a speed
> test, a scan) and sends no data to the developer or anyone else. The
> design is documented in docs/adr/0001 and docs/adr/0004 of the repository.

### Listing text

**Short description:** Network toolbox for Windows 11 with desktop widgets for
IP settings, DHCP, file and syslog servers, IP scanning, speed tests and
switch-port discovery.

**Description:** MaTools is a set of small desktop widgets for the everyday jobs
of a network technician. Change adapter addresses, run a quick DHCP, file
(TFTP, FTP, SFTP) or syslog server, scan for devices, check ports, ping and
traceroute, test speed with iperf3, and see which switch port you are plugged
into with CDP, LLDP, EDP, FDP, SONMP and MNDP. A background service makes the
network changes, so the widgets never run as administrator. Free and open
source, with no accounts, analytics or telemetry.

**Features:**
- IP Config: switch adapters between DHCP and fixed addresses, with presets
- DHCP Server with options, leases and reservations
- File Server over TFTP, FTP or SFTP, and a Syslog receiver
- IP Scanner, Port Check, Ping & Trace, DNS Lookup
- Speed Test (iperf3), Traffic, Wi-Fi channels
- Neighbors: which switch and port you're on (CDP/LLDP and more)
