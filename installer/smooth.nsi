; Smooth Shell NSIS Installer Script
; Build via: makensis /DVERSION=0.6.0 installer\smooth.nsi

!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.6.0"
!endif

!define APP_NAME "Smooth"
!define APP_EXE "smooth.exe"
!define STAGE_DIR "..\dist\smooth-win64"
!define UNINSTALL_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Smooth"
!define RUN_REG_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define STARTUP_APPROVED_KEY "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run"

Name "${APP_NAME} ${VERSION}"
OutFile "..\dist\Smooth-v${VERSION}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Smooth"
InstallDirRegKey HKCU "${UNINSTALL_REG_KEY}" "InstallLocation"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ICON "..\crates\shell\res\smooth.ico"
!define MUI_UNICON "..\crates\shell\res\smooth.ico"
!define MUI_ABORTWARNING

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\${APP_EXE}"
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

Section "Smooth Shell" SecCore
  SetOutPath "$INSTDIR"

  ; Gracefully stop any running installed copy before replacing smooth.exe
  IfFileExists "$INSTDIR\${APP_EXE}" 0 +2
    nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --quit'

  File "${STAGE_DIR}\${APP_EXE}"
  File "${STAGE_DIR}\README.txt"

  ; Stop any running portable copy so the newly installed binary starts cleanly
  nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --quit'

  ; Match Smooth's native install.rs shortcut path so there are no duplicate Start Menu entries
  CreateShortCut "$SMPROGRAMS\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "A shell for Windows 11"
  CreateShortCut "$DESKTOP\${APP_NAME}.lnk" "$INSTDIR\${APP_EXE}" "" "$INSTDIR\${APP_EXE}" 0 SW_SHOWNORMAL "" "A shell for Windows 11"

  WriteUninstaller "$INSTDIR\Uninstall.exe"

  ; Keep HKCU Uninstall key aligned with Smooth's install::refresh()
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayName" "${APP_NAME}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "Publisher" "Smooth contributors"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "DisplayIcon" "$INSTDIR\${APP_EXE}"
  WriteRegStr HKCU "${UNINSTALL_REG_KEY}" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_REG_KEY}" "NoRepair" 1

  ; If Start with Windows was already enabled, point it to the newly installed copy
  ReadRegStr $0 HKCU "${RUN_REG_KEY}" "${APP_NAME}"
  StrCmp $0 "" +2 0
    WriteRegStr HKCU "${RUN_REG_KEY}" "${APP_NAME}" "$\"$INSTDIR\${APP_EXE}$\""
SectionEnd

Section "Uninstall"
  ; Note: User configuration and notes in %LOCALAPPDATA%\Smooth are intentionally preserved.
  IfFileExists "$INSTDIR\${APP_EXE}" 0 +4
    nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --quit'
    Sleep 1500
    nsExec::ExecToStack '"$INSTDIR\${APP_EXE}" --restore'

  DeleteRegValue HKCU "${RUN_REG_KEY}" "${APP_NAME}"
  DeleteRegValue HKCU "${STARTUP_APPROVED_KEY}" "${APP_NAME}"
  Delete "$DESKTOP\${APP_NAME}.lnk"
  Delete "$SMPROGRAMS\${APP_NAME}.lnk"
  Delete "$INSTDIR\${APP_EXE}"
  Delete "$INSTDIR\README.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTALL_REG_KEY}"
SectionEnd
