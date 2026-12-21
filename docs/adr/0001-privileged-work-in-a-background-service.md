# Privileged work runs in a background service, widgets run as the user

Changing adapter addresses, editing firewall rules and serving DHCP, TFTP and syslog all need administrator rights. We split MaTools into a **MaTools Service**, a Windows service that runs with those rights and does every privileged action, and the widgets, which run as the signed-in user without elevation and ask the service to act. The servers therefore keep running when every widget is closed or nobody is signed in, and the user never sees a permission prompt after installation, other than when installing an update (see Consequences).

## Considered Options

- **Run the whole app elevated.** Simpler to build, but it shows a permission prompt on every start (or needs a scheduled-task workaround), and every server stops when the app closes. Rejected because the servers are expected to run unattended.

## Consequences

- Any signed-in user of the PC, and any program running as that user, can ask the service to change the network. This was accepted because MaTools targets single-user technician PCs; restricting it to administrators was considered and declined. **Superseded by 0005:** since 0.2.11 changes need an administrator or an account an administrator approved. It does not extend to files: the service reaches files only with the rights of the user who asked, and the installed service talks only to the MaTools programs (see 0004).
- Installing an update shows Windows' permission prompt once, like the first installation: the setup program replaces the service's own files, so it needs administrator rights, and the Toolbox says so before installing. Having the service download and run the setup program itself would avoid the prompt, but it would make the service, running as LocalSystem, start programs fetched from the internet; that was declined.
