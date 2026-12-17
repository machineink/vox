; vox-stream installer (NSIS 3): Vox Stream (the vox_stream crate), shipped as vox-stream.
; Build on Windows after `cargo build --release -p vox_stream`:
;   makensis /DVERSION=0.1.0 bins\vox-stream\installer\vox-stream.nsi
; Produces installer\vox-stream-v<version>-windows-x64-setup.exe, named like the release's other
; files (.github/workflows/stream.yml). Your own files (settings, clips, logs, questions, gags.txt,
; sounds) live in %APPDATA%\Vox\Stream (the Vox folder the game uses, with a Stream folder in it)
; and are kept when you uninstall.
; An older Block Avatar install is upgraded in place: this installs over its folder (read from its
; old registry key) and removes its old registry keys. The app moves the old Block Avatar folder
; (%APPDATA%\Block Avatar) into %APPDATA%\Vox\Stream on its first start; the installer does not move files.

Unicode true
!ifndef VERSION
  !define VERSION "0.1.0"
!endif
!ifndef SRC
  !define SRC "..\..\.."
!endif
!define APP "vox-stream"
; what cargo builds, and the name it's installed under
!define BUILT "vox_stream.exe"
!define EXE "vox-stream.exe"
; the registry keys this installer writes (named for the app, Vox Stream)
!define REGKEY "Software\Vox Stream"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VoxStream"
; the keys of installs from before the rename: an upgrade reads the folder from them, then removes them
!define OLD_REGKEY "Software\Block Avatar"
!define OLD_UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\BlockAvatar"

Name "${APP}"
OutFile "vox-stream-v${VERSION}-windows-x64-setup.exe"
InstallDir "$PROGRAMFILES64\${APP}"
InstallDirRegKey HKLM "${REGKEY}" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma
!if /FileExists "${SRC}\assets\icon.ico"
  Icon "${SRC}\assets\icon.ico"
  UninstallIcon "${SRC}\assets\icon.ico"
!endif

!include "MUI2.nsh"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXE}"
!define MUI_FINISHPAGE_RUN_TEXT "Start ${APP} now (opens the setup page)"
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "${APP} installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" ""

Function .onInit
  ; the folder of the new key first; an older Block Avatar install gives its folder, so the
  ; upgrade installs over it (InstallDirRegKey above reads the new key the same way)
  ReadRegStr $0 HKLM "${REGKEY}" "InstallDir"
  StrCmp $0 "" 0 +2
  ReadRegStr $0 HKLM "${OLD_REGKEY}" "InstallDir"
  StrCmp $0 "" +2 0
  StrCpy $INSTDIR $0
FunctionEnd

Section "${APP} (required)" SecMain
  SectionIn RO
  SetOutPath "$INSTDIR"
  ; an install from before the rename has block_avatar.exe and its shortcuts: gone, replaced below
  Delete "$INSTDIR\block_avatar.exe" ; from before the rename
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Block Avatar viewer questions"' ; from before the rename
  Delete "$DESKTOP\Block Avatar.lnk" ; from before the rename
  RMDir /r "$SMPROGRAMS\Block Avatar" ; from before the rename
  File /oname=${EXE} "${SRC}\target\release\${BUILT}"
  File /oname=README.md "${SRC}\docs\avatar\manual.md"
  SetOutPath "$INSTDIR\assets"
  File /r "${SRC}\assets\*.*"
  ; data/ holds the surfaces and bare heads the app reads (asset_base in src/main.rs)
  SetOutPath "$INSTDIR\data"
  File /r "${SRC}\data\*.*"
  SetOutPath "$INSTDIR"

  WriteRegStr HKLM "${REGKEY}" "InstallDir" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayName" "${APP}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST_KEY}" "Publisher" "${APP}"
  WriteRegStr HKLM "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\${EXE}"
  WriteRegStr HKLM "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKLM "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST_KEY}" "NoRepair" 1
  WriteUninstaller "$INSTDIR\uninstall.exe"
  ; only now, with the new entry written, the old uninstall entry and key go (the folder was read
  ; in .onInit), so a cancelled install never leaves neither: one Add/Remove Programs entry
  DeleteRegKey HKLM "${OLD_UNINST_KEY}"
  DeleteRegKey HKLM "${OLD_REGKEY}"

  ; the app looks for assets\ next to itself, so the shortcut starts there
  CreateDirectory "$SMPROGRAMS\${APP}"
  CreateShortcut "$SMPROGRAMS\${APP}\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
  ; the app's folder; made now so the shortcut works before the first start
  CreateDirectory "$APPDATA\Vox\Stream"
  CreateShortcut "$SMPROGRAMS\${APP}\Your files (clips, logs, settings).lnk" "$APPDATA\Vox\Stream"
  CreateShortcut "$SMPROGRAMS\${APP}\Uninstall ${APP}.lnk" "$INSTDIR\uninstall.exe"
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${APP}.lnk" "$INSTDIR\${EXE}" "" "$INSTDIR\${EXE}" 0
SectionEnd

Section "Allow the viewer question page through the firewall" SecFirewall
  ; only needed when viewers reach the ask page directly (not through a tunnel)
  nsExec::Exec 'netsh advfirewall firewall add rule name="${APP} viewer questions" dir=in action=allow protocol=TCP localport=7778 program="$INSTDIR\${EXE}"'
SectionEnd

LangString DESC_Main ${LANG_ENGLISH} "The app, characters, props, stage sets and their data."
LangString DESC_Desktop ${LANG_ENGLISH} "A shortcut on your desktop."
LangString DESC_Firewall ${LANG_ENGLISH} "Lets viewers reach the question page on port 7778. Skip this if you use a tunnel or don't take viewer questions."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecMain} $(DESC_Main)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} $(DESC_Desktop)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecFirewall} $(DESC_Firewall)
!insertmacro MUI_FUNCTION_DESCRIPTION_END
Section "Uninstall"
  nsExec::Exec 'netsh advfirewall firewall delete rule name="${APP} viewer questions"'
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Block Avatar viewer questions"' ; from before the rename
  Delete "$DESKTOP\${APP}.lnk"
  RMDir /r "$SMPROGRAMS\${APP}"
  RMDir /r "$INSTDIR\assets"
  RMDir /r "$INSTDIR\data"
  Delete "$INSTDIR\${EXE}"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKLM "${UNINST_KEY}"
  DeleteRegKey HKLM "${REGKEY}"
  ; %APPDATA%\Vox\Stream (your clips, settings and logs) is left alone on purpose: uninstalling must
  ; not delete what you made. The keys above are the new ones; the old ones were removed at install.
SectionEnd
