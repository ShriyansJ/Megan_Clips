; MEGAN's own "is MEGAN still running?" check, in place of Tauri's.
;
; Tauri's check asks Windows' Restart Manager about every program that has megan.exe open, and gives up with
; "Insufficient permissions to close MEGAN" if any of them can't be closed. Antivirus (McAfee, for one) keeps the file
; open, and can't be closed, so updates failed even with MEGAN already shut. This one only looks for MEGAN itself.
; Included from the hooks, after Tauri's macro is defined, so it replaces it for the install and the uninstall.
!ifndef MEGAN_CHECK_DEFINED
!define MEGAN_CHECK_DEFINED
!macroundef CheckIfAppIsRunning
!macro CheckIfAppIsRunning executablePath productName
  !define UniqueID ${__LINE__}
  nsis_tauri_utils::StrReplace "$(appRunningOkKill)" "{{product_name}}" "${productName}"
  Pop $AppRunningPrompt
  nsis_tauri_utils::StrReplace "$(failedToKillApp)" "{{product_name}}" "${productName}"
  Pop $FailedToKillAppMessage

  ; An update starts the installer while MEGAN is still closing itself, which can take a few seconds: wait for it.
  StrCpy $R8 0
  megan_wait_${UniqueID}:
    nsis_tauri_utils::FindProcessCurrentUser "${MAINBINARYNAME}.exe"
    Pop $R0
    ${If} $R0 = 0
    ${AndIf} $UpdateMode = 1
    ${AndIf} $R8 < 30
      IntOp $R8 $R8 + 1
      Sleep 500
      Goto megan_wait_${UniqueID}
    ${EndIf}

  ${If} $R0 = 0
    IfSilent megan_kill_${UniqueID} 0
    ${IfThen} $PassiveMode != 1 ${|} MessageBox MB_OKCANCEL $AppRunningPrompt IDOK megan_kill_${UniqueID} IDCANCEL megan_cancel_${UniqueID} ${|}
    megan_kill_${UniqueID}:
      nsis_tauri_utils::KillProcessCurrentUser "${MAINBINARYNAME}.exe"
      Pop $R0
      Sleep 1000
      ${If} $R0 = 0
      ${OrIf} $R0 = 2
        Goto megan_done_${UniqueID}
      ${EndIf}
      IfSilent 0 +2
        Abort
      Abort $FailedToKillAppMessage
    megan_cancel_${UniqueID}:
      Abort $FailedToKillAppMessage
  ${EndIf}
  megan_done_${UniqueID}:
  !undef UniqueID
!macroend
!endif
