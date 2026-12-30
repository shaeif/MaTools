# The service trusts only what it, or an administrator, wrote

Windows lets every user add files under `%ProgramData%`. Up to 0.2.19 the MaTools Service kept its settings there without changing that, so a standard account could leave it a note to start a File Server with the service's own rights. Users could also read the File Server's password and its SFTP keys there.

So, before the service or the setup program reads anything in `%ProgramData%\MaTools`:

- **The folder is locked** (`crates/host/src/windows/data_folder.rs`): only SYSTEM and administrators can write; users can read settings and logs. Anything another account made, and any link, is renamed to `….refused` and not used. If that fails, saved settings are not used at all.
- **Secrets are in `data\private`**, which users can't read. Settings from older versions are moved there.
- **A server never comes back with the service's own rights** after an update: a record without a user, or from the future, starts no File Server.

The same review changed how else the service is reached:

- **The app checks whose pipe it is**: its owner must be SYSTEM, Administrators or the same user. Signed-in users can no longer create instances of the pipe. App and service must be of the same version, as before.
- **Accounts that may only read** (ADR 0005) no longer get Syslog messages or the File Server's password, and can't start Neighbor Discovery, which opens a firewall port.
- **iperf3 runs as LocalService without privileges**, not as SYSTEM: it is a C program that anyone on the network can talk to while it serves.

## Consequences

- The Store version can't take over the File Server's settings from the setup version; the rest still carries over.
- SFTP keys aren't replaced, so clients see the same fingerprint. Where other people use the PC, delete `sftp-host-keys.json` to have new ones made.
