; Reuse Tauri's passive installation path and its shortcut / uninstall handling.
!define MUI_CUSTOMFUNCTION_GUIINIT VideoShrinkInit
!macro NSIS_HOOK_PREFINISHPAGE
  Function VideoShrinkInit
    StrCpy $PassiveMode 1
  FunctionEnd
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${IfNot} ${Silent}
  ${AndIf} $UpdateMode != 1
    ${GetOptions} $InstallerArgs "/R" $0
    ${If} ${Errors}
      ClearErrors
      Exec '"$INSTDIR\${MAINBINARYNAME}.exe"'
    ${EndIf}
  ${EndIf}
!macroend
