; Optional cross-build package for the GNU LLVM executable and its WebView2 loader.
; The Windows MSVC workflow uses Tauri's standard NSIS bundle instead.
Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!define APP "DSH Desktop"
!define VERSION "1.3.2"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\com.liuxingar.dshdesktop.gnu"
Name "${APP}"
OutFile "${DIST}/DSH-Desktop-${VERSION}-x64-Setup.exe"
InstallDir "$LOCALAPPDATA\Programs\DSH Desktop GNU"
Icon "../src-tauri/icons/icon.ico"
UninstallIcon "../src-tauri/icons/icon.ico"
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${APP}"
VIAddVersionKey "FileDescription" "DSH Desktop x64 Installer"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "DSH Desktop contributors"
!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\dsh-desktop.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
  MessageBox MB_OKCANCEL|MB_ICONINFORMATION "将为当前用户安装 DSH Desktop x64。请先从托盘退出旧版本。运行需要 Microsoft Edge WebView2 Runtime。" IDOK done
  Abort
  done:
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File "${DIST}/WebView2Loader.dll"
  File "${DIST}/dsh-desktop.exe"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\DSH Desktop.lnk" "$INSTDIR\dsh-desktop.exe"
  CreateShortcut "$DESKTOP\DSH Desktop.lnk" "$INSTDIR\dsh-desktop.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "${APP} (x64 GNU)"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\dsh-desktop.exe"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\DSH Desktop.lnk"
  Delete "$DESKTOP\DSH Desktop.lnk"
  Delete "$INSTDIR\dsh-desktop.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
