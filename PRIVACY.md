# MaTools privacy policy

MaTools does not collect personal data. It has no accounts, no analytics and
no telemetry, and it sends nothing to the MaTools project or its authors.

## What stays on your PC

- Widget settings, in `%APPDATA%\io.github.shaeif.matools`.
- What you last picked and typed in a tool, so it comes back as you left it: tabs,
  filters, the chosen adapter, and addresses or names in Ping & Traceroute, Port Check,
  DNS Lookup, Speed Test, Subnet Calc and Wake-on-LAN. It is in
  `%LOCALAPPDATA%\io.github.shaeif.matools`. Passwords are not part of it.
- What the MaTools Service keeps (saved Presets, DHCP leases and reservations,
  server settings, ping targets, traffic totals), in `%ProgramData%\MaTools\data`. That
  includes the File Server's user name and password (FTP, SFTP, HTTP), if you set
  one, and its SFTP key; those are in its `private` folder, which only Windows and
  administrators can read.
- The Microsoft Store version has no MaTools Service and keeps the same things in
  `%LOCALAPPDATA%\MaTools\data`.
- Log files, in `%ProgramData%\MaTools\logs` and `%LOCALAPPDATA%\MaTools\logs`.
- Syslog messages, only when you choose to save them, in the folder you pick.

The MaTools Service reads which Windows groups the account using the app is
in (Administrators, Network Configuration Operators), on the PC, to decide
whether it may change the PC for that account. If you click "Approve…" on a
standard account, Windows' own prompt adds that account to Network
Configuration Operators; an administrator can remove it there.

In the Microsoft Store version, Windows' own prompt asks before each change that
needs administrator rights. MaTools never sees a password typed there.

The Wi-Fi tool shows the networks around you. Those can tell where a PC is, so
Windows only shows them to apps that may use the location; the Microsoft Store
version is asked about when you first open the tool. MaTools shows the networks on
your screen. It doesn't work out your location, and doesn't save the list or send
it anywhere.

Uninstalling removes the program, the MaTools Service and its firewall rules.
The Microsoft Store version can leave firewall rules named "MaTools – …"; delete
them in its Routing tool, before uninstalling, or in Windows Firewall.
The folders above can stay behind; delete them if you want them gone.

## What goes over the network

MaTools is a network toolbox, so most tools talk to devices and servers on
your network. Each of these happens only when you use the tool:

- **IP Scanner, Ping & Traceroute, Port Check, Wake-on-LAN:** the addresses you
  enter or scan.
- **DHCP Server, File Server (TFTP, FTP, SFTP, HTTP), Syslog:** answer devices on
  the network adapter you choose, while you have them turned on. The Speed Test
  server answers on every adapter. FTP and HTTP send the password and files unencrypted, as
  those protocols do; SFTP encrypts both.
- **DNS Lookup:** the DNS servers you pick.
- **Speed Test:** the iperf3 server you enter.
- **Traffic, "Public IP":** when you click it, one DNS question to OpenDNS
  (`myip.opendns.com`), or to Google's name servers if OpenDNS doesn't
  answer. Like any DNS question, it shows them your public IP address.
- **Neighbor Discovery:** listens on your local network. If you turn on
  "Announce this PC" (off by default), it sends this PC's name, adapter name
  and address to the devices on that network.
- **Packet Capture:** records the network traffic of the interface you choose,
  from when you press Start until it stops. It can include other people's
  traffic, so capture only where you are allowed to. It stays on this PC: in
  memory until you clear it, start another capture or quit, and in the file you
  choose to save. MaTools sends none of it anywhere.

## Updates

From 0.2.17, MaTools installed with the setup program checks
`https://github.com/shaeif/MaTools/releases/latest/download/latest.json`
once a day for a newer version. The Microsoft Store version doesn't: the Store
updates it. GitHub sees that request like any download;
see [GitHub's privacy statement](https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement).
Nothing is installed unless you click "Install and restart".

## Questions

Email shaeifaj@gmail.com, or open an issue at
https://github.com/shaeif/MaTools/issues.
