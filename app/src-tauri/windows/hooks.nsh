; MaTools additions to the standard Tauri NSIS setup program.
;
; The MaTools Service is registered, stopped and removed by
; matools-service.exe itself ("install", "stop", "uninstall"), so the rules
; live in one place. The setup program is per machine and runs elevated, so
; these commands run as an administrator. Their output goes to the details
; log of the setup program.

!macro NSIS_HOOK_PREINSTALL
  ; Installing over an earlier version (also what an update does): stop the
  ; service so its file can be replaced. Firewall rules stay; "install"
  ; starts the service again afterwards.
  ${If} ${FileExists} "$INSTDIR\matools-service.exe"
    DetailPrint "Stopping the MaTools Service"
    nsExec::ExecToLog '"$INSTDIR\matools-service.exe" stop'
    Pop $0
    ; Up to 0.2.2 "stop" crashed before stopping anything, which left the
    ; old service running and its file in use. Make sure it is stopped
    ; (net stop waits; it fails harmlessly when already stopped), then give
    ; the process a moment to let go of its file.
    nsExec::ExecToLog '"$SYSDIR\net.exe" stop MaToolsService'
    Pop $0
    Sleep 1000
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Registering and starting the MaTools Service"
  nsExec::ExecToLog '"$INSTDIR\matools-service.exe" install'
  Pop $0
  ${If} $0 != 0
    DetailPrint "The MaTools Service could not be started (exit code $0)"
    ${IfNot} ${Silent}
      MessageBox MB_ICONEXCLAMATION|MB_OK "The MaTools Service could not be registered or started. Run this setup program again, or start $\"MaTools Service$\" in Services."
    ${EndIf}
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode = 1
    ; Removing the old version during an update: only stop the service.
    DetailPrint "Stopping the MaTools Service"
    nsExec::ExecToLog '"$INSTDIR\matools-service.exe" stop'
  ${Else}
    ; A real uninstall: stop and remove the service, end the Internet
    ; Sharing MaTools turned on (the adapter gets its settings back), then
    ; remove every firewall rule named "MaTools – …".
    DetailPrint "Removing the MaTools Service, its Internet Sharing and firewall rules"
    nsExec::ExecToLog '"$INSTDIR\matools-service.exe" uninstall'
    ; "Start MaTools when I sign in", set by the app for the signed-in
    ; user (the one uninstalling).
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MaTools"
  ${EndIf}
  Pop $0
!macroend
