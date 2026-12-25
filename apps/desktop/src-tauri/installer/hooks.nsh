; Installer hooks (tauri.conf.json, bundle.windows.nsis.installerHooks).
;
; The app was called Lorelamp up to 0.2.0. Tauri derives the install folder, the entry under "Apps" and
; the shortcuts from the product name, so without this an installed Lorelamp would stay beside Lampion.
; Once Lampion is in place, the old version is removed with its own uninstaller, and what the user had
; set up moves over: the desktop shortcut and "start with Windows". The data (%APPDATA%\rp-app and the
; browser data under org.rpapp.spike) belongs to both names and is not touched: the old uninstaller
; only deletes app data when its checkbox is ticked, and it runs silently here.
;
; The names below are the old ones on purpose.

!define OLD_NAME "Lorelamp"
!define OLD_EXE "rp-desktop.exe"
!define OLD_UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\${OLD_NAME}"
!define OLD_MANU "Software\${OLD_NAME}"
!define AUTOSTART "Software\Microsoft\Windows\CurrentVersion\Run"

Var OldDir        ; where Lorelamp is installed, "" when it is not
Var OldAutostart  ; its command line in the Run key, "" when it does not start with Windows
Var OldDesktop    ; 1: there is a desktop shortcut to it

; Finds the old installation. Only a folder that really holds its uninstaller counts.
!macro FindOldVersion
  StrCpy $OldDir ""
  ReadRegStr $R7 HKCU "${OLD_UNINST}" "InstallLocation"
  StrCpy $R8 $R7 1
  ${If} $R8 == '"'
    StrCpy $R7 $R7 -1 1
  ${EndIf}
  ${If} $R7 != ""
  ${AndIf} ${FileExists} "$R7\uninstall.exe"
    StrCpy $OldDir $R7
  ${EndIf}
!macroend

!macro NSIS_HOOK_PREINSTALL
  ; Both names use the same data and port: the old app must be closed before anything is written.
  !insertmacro FindOldVersion
  ${If} $OldDir != ""
  ${AndIf} $OldDir != $INSTDIR
    !insertmacro CheckIfAppIsRunning "$OldDir\${OLD_EXE}" "${OLD_NAME}"
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  !insertmacro FindOldVersion
  ${If} $OldDir != ""
    ; Read first: the old uninstaller removes both.
    ReadRegStr $OldAutostart HKCU "${AUTOSTART}" "${OLD_NAME}"
    !insertmacro IsShortcutTarget "$DESKTOP\${OLD_NAME}.lnk" "$OldDir\${OLD_EXE}"
    Pop $OldDesktop

    ${If} $OldDir != $INSTDIR
      DetailPrint "Replacing ${OLD_NAME} in $OldDir"
      ; "_?=" keeps the uninstaller in its folder, so ExecWait really waits for it.
      ExecWait '"$OldDir\uninstall.exe" /S _?=$OldDir'
    ${Else}
      ; Installed over the old folder: its files are replaced already, only the names are left.
      Delete "$SMPROGRAMS\${OLD_NAME}.lnk"
      ${If} $OldDesktop = 1
        Delete "$DESKTOP\${OLD_NAME}.lnk"
      ${EndIf}
    ${EndIf}

    ${If} $OldDir != $INSTDIR
    ${AndIf} ${FileExists} "$OldDir\${OLD_EXE}"
      ; It could not be removed: its entry under "Apps" stays, so it can be uninstalled there.
      DetailPrint "${OLD_NAME} could not be removed from $OldDir"
    ${Else}
      ${If} $OldDir != $INSTDIR
        Delete "$OldDir\uninstall.exe"
        RMDir "$OldDir" ; only when it is empty
      ${EndIf}
      DeleteRegKey HKCU "${OLD_UNINST}"
      DeleteRegKey HKCU "${OLD_MANU}\${OLD_NAME}"
      DeleteRegKey /ifempty HKCU "${OLD_MANU}"

      ; "Start with Windows": the same command for the new program. An entry of another copy (the
      ; portable EXE) keeps its path. The app does the same for itself (rp-server, autostart.rs).
      ${If} $OldAutostart != ""
        StrLen $R7 '"$OldDir\${OLD_EXE}"'
        StrCpy $R8 $OldAutostart $R7
        ${If} $R8 == '"$OldDir\${OLD_EXE}"'
          StrCpy $R8 $OldAutostart "" $R7
          StrCpy $OldAutostart '"$INSTDIR\${MAINBINARYNAME}.exe"$R8'
        ${EndIf}
        ReadRegStr $R7 HKCU "${AUTOSTART}" "${PRODUCTNAME}"
        ${If} $R7 == ""
          WriteRegStr HKCU "${AUTOSTART}" "${PRODUCTNAME}" $OldAutostart
        ${EndIf}
        DeleteRegValue HKCU "${AUTOSTART}" "${OLD_NAME}"
      ${EndIf}

      ${If} $OldDesktop = 1
      ${AndIf} $NoShortcutMode <> 1
        SetOutPath $INSTDIR
        CreateShortcut "$DESKTOP\${PRODUCTNAME}.lnk" "$INSTDIR\${MAINBINARYNAME}.exe"
        !insertmacro SetLnkAppUserModelId "$DESKTOP\${PRODUCTNAME}.lnk"
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
