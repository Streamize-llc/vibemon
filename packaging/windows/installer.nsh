; What Tauri's installer does not know. A terminal may be showing the program
; `vibemon` while somebody installs or removes the app. Windows lets a program
; be renamed while it runs, but not replaced or deleted. The names are those of
; src-tauri/src/terminal/link.rs, which does the same before an update.
!macro CREW_ASIDE NAME
  ${If} ${FileExists} "$INSTDIR\vibemon-terminal.exe"
    Delete "$INSTDIR\${NAME}"
    Rename "$INSTDIR\vibemon-terminal.exe" "$INSTDIR\${NAME}"
  ${EndIf}
!macroend
!macro CREW_SWEEP
  Delete "$INSTDIR\vibemon-terminal.old"
  Delete "$INSTDIR\vibemon-terminal.old2"
  Delete "$INSTDIR\vibemon-terminal.old3"
  Delete "$INSTDIR\vibemon-terminal.old4"
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro CREW_ASIDE "vibemon-terminal.old"
  !insertmacro CREW_ASIDE "vibemon-terminal.old2"
  !insertmacro CREW_ASIDE "vibemon-terminal.old3"
  !insertmacro CREW_ASIDE "vibemon-terminal.old4"
  ClearErrors
!macroend
!macro NSIS_HOOK_POSTINSTALL
  !insertmacro CREW_SWEEP
  ClearErrors
!macroend

; The command goes with the app, if it is still the file the app wrote. The
; second line of that says so.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    !insertmacro CREW_SWEEP
    RMDir "$INSTDIR"
    ClearErrors
    FileOpen $R0 "$LOCALAPPDATA\Microsoft\WindowsApps\vibemon.cmd" r
    ${IfNot} ${Errors}
      FileRead $R0 $R1
      FileRead $R0 $R1
      FileClose $R0
      ${If} $R1 == "rem Made by Vibemon. Switched off in Vibemon, it is deleted.$\r$\n"
        Delete "$LOCALAPPDATA\Microsoft\WindowsApps\vibemon.cmd"
      ${EndIf}
    ${EndIf}
    ClearErrors
  ${EndIf}
!macroend
