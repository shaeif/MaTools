# MaTools

A Windows 11 toolbox for everyday network work: configuring adapters, serving addresses, and finding and checking devices on the local network.

## Language

**MaTools**:
The product as a whole: every tool, widget and the toolbox together.
_Avoid_: NetWidget, the widget, the app (when the whole product is meant)

**Tool**:
One network capability the user can use, such as DHCP Server, IP Scanner or Allow ping.
_Avoid_: feature, module, utility

**Widget**:
A card on the desktop that shows one tool at one size (small, medium or large). One tool can have several widgets.
_Avoid_: window, panel, popup, the app

**Toolbox**:
The widget that lists every tool and opens them.
_Avoid_: launcher, menu, dashboard

**MaTools Service**:
The part of MaTools that runs in the background with administrator rights, carries out every privileged action and hosts the servers. Only the setup program installs it: the Microsoft Store version does this work in the app, and Windows asks before each change (ADR 0007).
_Avoid_: daemon, backend, helper, agent

**Approved account**:
A standard Windows account an administrator let change the PC through MaTools, by adding it to Windows' Network Configuration Operators group (ADR 0005). Administrators need no approval.
_Avoid_: authorized user, elevated user, whitelisted

## DHCP

**Foreign DHCP server**:
Any DHCP server on the same network that is not run by MaTools, such as an office router.
_Avoid_: rogue server, other server, router DHCP

## Addressing

**Preset**:
A saved, named set of address settings (automatic, or a fixed address with mask, gateway and DNS) that can be applied to an adapter in one step. Shared by every user of the PC.
_Avoid_: profile, configuration, template

**Network profile**:
The Windows category a network belongs to (Domain, Private or Public), which decides which firewall rules apply to it.
_Avoid_: profile (on its own), zone, location
