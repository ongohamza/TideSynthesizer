; Tide — Windows installer (NSIS 3, Unicode, modern UI)
; Installs the standalone app to C:\Program Files\Tide and the CLAP plugin to
; C:\Program Files\Common Files\CLAP. Built with makensis.exe under Wine on the
; Linux host (see build-windows-installer.sh). NSIS is used because its installers
; run reliably under Wine, enabling full install/uninstall verification here.

Unicode true
!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "x64.nsh"
!include "nsDialogs.nsh"

!define APPNAME "Tide"
!define VERSION "0.1.0"
!define PUBLISHER "Tide Instruments"
!define CLAPDIR "$COMMONFILES64\CLAP"

; User-chosen preset folder (default Documents\Tide\Presets).
Var PresetDir
Var PresetDirField

Name "${APPNAME} ${VERSION}"
OutFile "..\work\release-candidate\windows\installer\Tide-${VERSION}-win64-setup.exe"
InstallDir "$PROGRAMFILES64\${APPNAME}"
InstallDirRegKey HKLM "Software\${APPNAME}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUnInstDetails show

; Version info on the setup exe
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Copyright (c) 2026 Tide Instruments (MIT)"

!define MUI_ABORTWARNING
!define MUI_ICON "${NSISDIR}\Contrib\Graphics\Icons\modern-install.ico"
!define MUI_UNICON "${NSISDIR}\Contrib\Graphics\Icons\modern-uninstall.ico"

!insertmacro MUI_PAGE_LICENSE "payload\LICENSE.txt"
!insertmacro MUI_PAGE_DIRECTORY
Page custom PresetDirPageCreate PresetDirPageLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

; --- Preset folder choice page ---------------------------------------------
Function PresetDirPageCreate
  !insertmacro MUI_HEADER_TEXT "Preset Folder" "Choose where Tide stores and loads its presets."
  SetShellVarContext current
  ${If} $PresetDir == ""
    StrCpy $PresetDir "$DOCUMENTS\Tide\Presets"
  ${EndIf}
  nsDialogs::Create 1018
  Pop $0
  ${NSD_CreateLabel} 0 0 100% 12u "Factory presets are installed into this folder (you can change it later in Tide Settings):"
  Pop $0
  ${NSD_CreateDirRequest} 0 18u 80% 12u "$PresetDir"
  Pop $PresetDirField
  ${NSD_CreateBrowseButton} 82% 18u 18% 12u "Browse..."
  Pop $0
  ${NSD_OnClick} $0 PresetDirBrowse
  nsDialogs::Show
FunctionEnd

Function PresetDirBrowse
  ${NSD_GetText} $PresetDirField $PresetDir
  nsDialogs::SelectFolderDialog "Choose preset folder" "$PresetDir"
  Pop $0
  ${If} $0 != "error"
    StrCpy $PresetDir $0
    ${NSD_SetText} $PresetDirField "$PresetDir"
  ${EndIf}
FunctionEnd

Function PresetDirPageLeave
  ${NSD_GetText} $PresetDirField $PresetDir
FunctionEnd

Section "Tide (standalone + CLAP plugin)" SecMain
  SectionIn RO
  SetRegView 64
  SetOutPath "$INSTDIR"

  ; Standalone app + Protected helper + licenses
  File "payload\Tide.exe"
  File "payload\tide-engine-worker.exe"
  File "payload\LICENSE.txt"
  File "payload\NOTICE.txt"
  SetOutPath "$INSTDIR\licenses"
  File /r "payload\licenses\*.*"

  ; CLAP plugin into the shared CLAP folder (do not disturb other plugins)
  SetOutPath "${CLAPDIR}"
  File "payload\Tide.clap"

  ; Factory presets into the user-chosen preset folder + record the choice so
  ; the app loads from it (per-user Documents/AppData).
  SetShellVarContext current
  ${If} $PresetDir == ""
    StrCpy $PresetDir "$DOCUMENTS\Tide\Presets"
  ${EndIf}
  CreateDirectory "$PresetDir"
  SetOutPath "$PresetDir"
  File /r "payload\presets\*.*"
  CreateDirectory "$APPDATA\tide"
  FileOpen $0 "$APPDATA\tide\preset_folder.txt" w
  FileWrite $0 "$PresetDir"
  FileClose $0
  WriteRegStr HKLM "Software\${APPNAME}" "PresetDir" "$PresetDir"

  ; Shortcuts
  SetOutPath "$INSTDIR"
  CreateDirectory "$SMPROGRAMS\${APPNAME}"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk" "$INSTDIR\Tide.exe"
  CreateShortCut "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk" "$INSTDIR\uninstall.exe"
  CreateShortCut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\Tide.exe"

  ; Install location + Add/Remove Programs entry
  WriteRegStr HKLM "Software\${APPNAME}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "DisplayName" "${APPNAME} ${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "DisplayIcon" "$INSTDIR\Tide.exe"
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "UninstallString" "$\"$INSTDIR\uninstall.exe$\""
  WriteRegStr HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "NoModify" 1
  WriteRegDWORD HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}" "NoRepair" 1

  WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
  SetRegView 64
  ; Remove CLAP plugin (leave the shared CLAP folder for other plugins)
  Delete "${CLAPDIR}\Tide.clap"

  ; Remove the preset-folder override (leave the user's preset files in place).
  SetShellVarContext current
  Delete "$APPDATA\tide\preset_folder.txt"
  RMDir "$APPDATA\tide"

  ; Remove app files
  Delete "$INSTDIR\Tide.exe"
  Delete "$INSTDIR\tide-engine-worker.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\NOTICE.txt"
  Delete "$INSTDIR\uninstall.exe"
  RMDir /r "$INSTDIR\licenses"
  RMDir "$INSTDIR"

  ; Shortcuts
  Delete "$SMPROGRAMS\${APPNAME}\${APPNAME}.lnk"
  Delete "$SMPROGRAMS\${APPNAME}\Uninstall ${APPNAME}.lnk"
  RMDir "$SMPROGRAMS\${APPNAME}"
  Delete "$DESKTOP\${APPNAME}.lnk"

  ; Registry
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\${APPNAME}"
  DeleteRegKey HKLM "Software\${APPNAME}"
SectionEnd