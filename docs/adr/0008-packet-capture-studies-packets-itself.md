# Packet Capture studies packets itself, without Wireshark

Packet Capture needs no Wireshark or tcpdump on the PC: capturing goes through Npcap (ADR 0003), which reads tcpdump's filter language itself, and everything after that (decoding, display filters, conversations, TCP problems, statistics, reading and writing capture files) is MaTools' own code in `matools-netlogic`. It covers the protocols a network technician meets every day, not the thousands Wireshark knows. Display filters use Wireshark's names for the fields there are, and files are ordinary `.pcap`, so anyone who needs more can open them in any other program.

Captured traffic can hold secrets, so only accounts that may change the PC (ADR 0005) can capture or read packets, and the events every connected app gets carry only counts, never packets.

## Considered Options

- **Run Wireshark's `tshark`, or offer "Open in Wireshark".** Everything decoded at once, but the tool would depend on another program being installed.
- **Bundle `tshark`.** Adds a large program, with its own security updates, to a small toolbox.
- **Windows' own `pktmon` instead of Npcap.** Nothing to install, but it needs elevation for each capture and has only simple filters.
