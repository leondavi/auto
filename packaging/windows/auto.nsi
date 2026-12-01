; auto — Windows installer (NSIS).
;
; Per-user install: no administrator rights needed. Installs auto.exe into
; %LOCALAPPDATA%\Programs\auto, adds that folder to the user PATH, creates a
; Start Menu shortcut that opens the UI, and registers an uninstaller under
; Apps & features.
;
; Built by scripts/build.ps1, which passes:
;   /DVERSION=x.y.z  /DSRCDIR=<staging folder>  /DOUTFILE=<setup .exe path>

Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\auto"

Name "auto ${VERSION}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\Programs\auto"
RequestExecutionLevel user
SetCompressor /SOLID lzma
BrandingText "auto ${VERSION} · MIT License"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "auto"
VIAddVersionKey "FileDescription" "auto — Set the route once. auto drives the distance."
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License"

!define MUI_ICON "${SRCDIR}\auto.ico"
!define MUI_UNICON "${SRCDIR}\auto.ico"
!define MUI_ABORTWARNING
!define MUI_WELCOMEPAGE_TITLE "auto — set the route once"
!define MUI_WELCOMEPAGE_TEXT "Set the route once — auto drives the distance. Launch long AI-agent flows (prompts + skills + files) with one short command, through Claude Code, Copilot CLI, Gemini CLI, Codex or any agent CLI.$\r$\n$\r$\nauto installs for your user only; no administrator rights are needed."
!define MUI_FINISHPAGE_RUN "$INSTDIR\auto.exe"
!define MUI_FINISHPAGE_RUN_PARAMETERS "ui"
!define MUI_FINISHPAGE_RUN_TEXT "Open auto now"
!define MUI_FINISHPAGE_TEXT "auto is installed and on your PATH.$\r$\n$\r$\nOpen a new terminal and try:$\r$\n    auto --scan$\r$\n    auto ui"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${SRCDIR}\LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

Section "auto"
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\auto.exe"
  File "${SRCDIR}\auto.ico"
  File "${SRCDIR}\README.md"
  File "${SRCDIR}\LICENSE.txt"
  WriteUninstaller "$INSTDIR\uninstall.exe"

  CreateShortCut "$SMPROGRAMS\auto.lnk" "$INSTDIR\auto.exe" "ui" "$INSTDIR\auto.ico" 0 SW_SHOWNORMAL "" "auto — Set the route once. auto drives the distance."

  ; Add the install folder to the *user* PATH. PowerShell edits the string
  ; safely (no length limits, no duplicates) and .NET broadcasts the change.
  nsExec::ExecToLog `powershell -NoProfile -ExecutionPolicy Bypass -Command "$$d='$INSTDIR'; $$p=[Environment]::GetEnvironmentVariable('Path','User'); $$parts=@(); if ($$p) { $$parts=$$p.Split(';') | Where-Object { $$_ -and $$_ -ne $$d } }; [Environment]::SetEnvironmentVariable('Path', (@($$parts) + $$d) -join ';', 'User')"`

  WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "auto"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "leondavi"
  WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\auto.ico"
  WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  nsExec::ExecToLog `powershell -NoProfile -ExecutionPolicy Bypass -Command "$$d='$INSTDIR'; $$p=[Environment]::GetEnvironmentVariable('Path','User'); if ($$p) { [Environment]::SetEnvironmentVariable('Path', (($$p.Split(';') | Where-Object { $$_ -and $$_ -ne $$d }) -join ';'), 'User') }"`

  Delete "$SMPROGRAMS\auto.lnk"
  Delete "$INSTDIR\auto.exe"
  Delete "$INSTDIR\auto.ico"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINST_KEY}"
  ; Your flows in %USERPROFILE%\.auto are kept on purpose.
SectionEnd
