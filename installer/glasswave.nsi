; Per-user installer. makensis /DVERSION=x.y.z /DEXE=path installer\glasswave.nsi
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
Name "Glasswave"
OutFile "..\dist\Glasswave-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Glasswave"
RequestExecutionLevel user
SetCompressor /SOLID lzma
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\Glasswave.exe"
!define UNKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Glasswave"
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"

!macro CloseApp
  nsExec::Exec 'taskkill /F /IM Glasswave.exe'
  Pop $0
  Sleep 800
!macroend

Section
  !insertmacro CloseApp
  SetOutPath "$INSTDIR"
  File /oname=Glasswave.exe "${EXE}"
  WriteUninstaller "$INSTDIR\uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Glasswave.lnk" "$INSTDIR\Glasswave.exe"
  CreateShortcut "$DESKTOP\Glasswave.lnk" "$INSTDIR\Glasswave.exe"
  WriteRegStr HKCU "${UNKEY}" "DisplayName" "Glasswave"
  WriteRegStr HKCU "${UNKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNKEY}" "DisplayIcon" "$INSTDIR\Glasswave.exe"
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
  Exec '"$INSTDIR\Glasswave.exe"'
FunctionEnd

Section "Uninstall"
  !insertmacro CloseApp
  Delete "$INSTDIR\Glasswave.exe"
  Delete "$INSTDIR\uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Glasswave.lnk"
  Delete "$DESKTOP\Glasswave.lnk"
  Delete "$LOCALAPPDATA\Glasswave\art\*.*"
  RMDir "$LOCALAPPDATA\Glasswave\art"
  Delete "$LOCALAPPDATA\Glasswave\settings.json"
  Delete "$LOCALAPPDATA\Glasswave\device-id"
  Delete "$LOCALAPPDATA\Glasswave\Glasswave-setup.exe"
  RMDir "$LOCALAPPDATA\Glasswave"
  DeleteRegKey HKCU "${UNKEY}"
SectionEnd
