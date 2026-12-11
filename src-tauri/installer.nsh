; ONNX Runtime loads DirectML.dll from next to the app. Cargo puts it beside megan.exe while compiling,
; which is too late for Tauri's `resources` list, so the installer picks it up here.
!macro NSIS_HOOK_POSTINSTALL
  SetOutPath $INSTDIR
  File "${MAINBINARYSRCPATH}\..\DirectML.dll"
!macroend

; Last, not first: an uninstall that stops early must leave a working app behind.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "MEGAN" ; "Start with Windows"
  ${EndIf}
  Delete "$INSTDIR\DirectML.dll"
  RMDir "$INSTDIR"
!macroend
