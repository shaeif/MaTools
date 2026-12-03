# Npcap is installed by the user, not bundled

Neighbor Discovery reads and sends link-layer frames (CDP, LLDP, EDP, FDP, SONMP), which Windows only allows through a capture driver. Npcap's free licence does not permit bundling it in our installer, so MaTools detects whether Npcap is present and, if not, the Neighbor Discovery tool explains why and links to the official download; every other tool works without it. Buying the Npcap OEM licence to bundle it silently was considered and declined for now.
