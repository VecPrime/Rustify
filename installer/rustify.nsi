; Per-user installer. makensis /DVERSION=x.y.z /DEXE=path installer\rustify.nsi
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
Name "Rustify"
OutFile "..\dist\Rustify-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Rustify"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Rustify.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Rustify"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro CloseApp
  nsExec::Exec 'taskkill /F /IM Rustify.exe'
  Pop $0
  nsExec::Exec 'taskkill /F /IM Glasswave.exe'
  Pop $0
  Sleep 800
!macroend

Section
  !insertmacro CloseApp
  ; replace the earlier Glasswave install; its settings are picked up by the app
  Delete "$LOCALAPPDATA\Programs\Glasswave\Glasswave.exe"
  Delete "$LOCALAPPDATA\Programs\Glasswave\uninstall.exe"
  RMDir "$LOCALAPPDATA\Programs\Glasswave"
  Delete "$SMPROGRAMS\Glasswave.lnk"
  Delete "$DESKTOP\Glasswave.lnk"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Glasswave"
  SetOutPath "$INSTDIR"
  File /oname=Rustify.exe "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Rustify.lnk" "$INSTDIR\Rustify.exe"
  CreateShortcut "$DESKTOP\Rustify.lnk" "$INSTDIR\Rustify.exe"
  ; make Windows redraw icons it has cached from an older version
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Rustify"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Rustify.exe"
  WriteRegStr HKCU "${UNKEY}" "Publisher" "VecPrime"
  WriteRegStr HKCU "${UNKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegDWORD HKCU "${UNKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNKEY}" "NoRepair" 1
SectionEnd

; The updater runs "setup.exe /S /RELAUNCH".
Function .onInstSuccess
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELAUNCH" $1
  IfErrors +2
  Exec '"$INSTDIR\Rustify.exe"'
FunctionEnd

Section "Uninstall"
  !insertmacro CloseApp
  Delete "$INSTDIR\Rustify.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Rustify.lnk"
  Delete "$DESKTOP\Rustify.lnk"
  Delete "$LOCALAPPDATA\Rustify\art\*.*"
  RMDir "$LOCALAPPDATA\Rustify\art"
  Delete "$LOCALAPPDATA\Rustify\settings.json"
  Delete "$LOCALAPPDATA\Rustify\device-id"
  Delete "$LOCALAPPDATA\Rustify\recents.json"
  Delete "$LOCALAPPDATA\Rustify\rules.json"
  Delete "$LOCALAPPDATA\Rustify\lyrics-index.json"
  Delete "$LOCALAPPDATA\Rustify\Rustify-setup.exe"
  RMDir "$LOCALAPPDATA\Rustify"
  DeleteRegKey HKCU "${UNKEY}"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Rustify"
  DeleteRegKey HKCU "Software\Classes\AppUserModelId\VecPrime.Rustify"
SectionEnd
