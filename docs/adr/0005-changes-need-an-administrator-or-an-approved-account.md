# Changes need an administrator or an approved account

Decision 0001 let any signed-in user, and any program running as them, have the MaTools Service change the network, because MaTools targets single-user technician PCs. Microsoft Store certification turned the service down on 21 December 2026, asking among other things for administrator authorization of privileged requests. A standard account on a shared or company PC shouldn't be able to reconfigure adapters, the firewall or the hosts file through MaTools when Windows itself wouldn't let it.

So the service now carries out a request that **changes the PC** (`Request::changes_pc`: IP settings, presets, extra addresses, firewall, hosts file, starting or stopping servers, Internet Sharing, Quick Actions, and showing the saved Wi-Fi password or captured traffic) only for an account that is:

- **an administrator**: in the Administrators group, also while working without elevation. The service sees the group in the app's token (enabled or deny-only), so an administrator gets no prompt, exactly as before; or
- **approved**: in Windows' built-in **Network Configuration Operators** group, which exists for letting a standard user change network settings.

Any other account gets `needs_approval` for those requests, and every tool that only reads or probes (scans, pings, trace, ports, DNS, traffic, Wi-Fi networks, Wake-on-LAN, Neighbor Discovery, the Speed Test client) keeps working for it. The service looks the groups up on every request, from the token and from the PC's own group lists, so an approval counts at once without signing out. `service.status` tells the app which of the three the account is, and widgets of tools that change the PC say so, with an **Approve…** button.

**Approve…** runs Windows' own `net localgroup <Network Configuration Operators> <DOMAIN\user> /add` through Windows' elevation prompt. On a standard account Windows asks for an administrator's name and password; MaTools never sees them. An administrator can take the approval back by removing the account from the group.

## Considered Options

- **Approve until sign-out, by elevating the MaTools app.** A one-time "approved" mark in the service for the session. Rejected: the Store version can elevate its own programs only with the `allowElevation` restricted capability, which Microsoft says it rarely grants, and a mark in the service is state Windows can't show or revoke.
- **Elevate (UAC) for every change.** Rejected: it brings back the prompts 0001 removed, for every administrator, every time.
- **Administrators only, no approval.** Simpler, but leaves a standard account no way in short of becoming an administrator.
- **A MaTools group of our own.** Would need the service to create a local group. Network Configuration Operators already means "may change network settings", is known to IT departments and is managed with Windows' usual tools.

## Consequences

- Administrators notice nothing. A standard account sees "This Windows account can't change the PC yet" until approved, once.
- Approving also gives the account Windows' own network-settings rights (what Network Configuration Operators allows outside MaTools). That is the point of the group, and the prompt is Windows' own.
- An app whose account the service can't tell (`Caller::Unknown`) may not change the PC.
- The setup program's `remember_servers` before an update runs elevated, so it is an administrator.
- Groups managed by the organisation (Group Policy "Restricted groups") can undo an approval; the widget then asks again, and its message names the group to ask IT for.
