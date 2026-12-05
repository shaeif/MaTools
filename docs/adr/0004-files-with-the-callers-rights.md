# The service works with files as the user who asked, and serves only the MaTools programs

The MaTools Service runs as LocalSystem, which may open any file on the PC. Two tools work with files in a folder the request names: the File Server serves and receives files under its root folder, and Syslog saves messages to a folder (and deletes old ones). Before 0.2.10 the service did that with its own rights, so any program on the PC, without administrator rights, could start a File Server on `C:\Windows\System32` with uploads allowed and replace system files: a full takeover of the PC. Decision 0001 accepted that any signed-in user may change the network; it did not mean to hand out the service's file rights.

So the service now works with those files **as the user of the app that asked**: the app connects to the pipe allowing the service to act as its user, and every file operation of the File Server and Syslog runs with that user's access token. Windows then refuses whatever the user couldn't do themselves (system files, other users' folders, and links leading to them), without MaTools re-implementing permission checks. On top of that, a root or Syslog folder that is, is in, or holds Windows, Program Files or ProgramData is refused, the File Server's root is resolved when it starts (one later replaced by a link is refused), and the installed service accepts connections only from `matools.exe` and `matools-service.exe` in its own folder.

## Considered Options

- **Check permissions by hand (AccessCheck on each file) with the caller's identity.** Needs the same token, and re-implements what Windows does on open, including links. Rejected: acting as the user is simpler and exact.
- **Only refuse system folders.** Leaves other users' folders and admin-only folders on data drives open to any user. Rejected as not enough on its own; kept as a second line for callers that do run as administrator.
- **Only accept the MaTools app on the pipe.** Raises the bar for other programs but not for malware running as the user, which can drive or inject into `matools.exe`. Kept as a second line, not the fix.

## Consequences

- An app that connects without allowing the service to act as its user (older apps) can't start the File Server or set up Syslog saving: those requests fail with `unknown_user`. App and service are updated together, so this only affects mixed versions.
- After an update, the File Server and Syslog saving come back only as the same user, and only if that user is signed in at the PC's screen; otherwise the File Server stays off and Syslog doesn't save until started again from its widget. A record left by 0.2.9 or older names no user, so after that one update the File Server must be started again by hand.
- Servers started in the service's own process (tests, development) work with the service's rights. The development console mode accepts any program.
