Unicode true
!include "MUI2.nsh"
!define UNINSTALL_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\RongPin"
!define MUI_ICON "assets\rongpin.ico"
!define MUI_UNICON "assets\rongpin.ico"

Name "RongPin"
OutFile "target\RongPin-${VERSION}-windows-x64-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\RongPin"
RequestExecutionLevel user
SetCompressor /SOLID lzma
ShowInstDetails show
ShowUninstDetails show
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "RongPin"
VIAddVersionKey "FileDescription" "RongPin Setup"
VIAddVersionKey "FileVersion" "${VERSION}"

!insertmacro MUI_PAGE_INSTFILES
!define MUI_FINISHPAGE_RUN "$INSTDIR\RongPin.exe"
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "SimpChinese"

LangString CloseApp ${LANG_ENGLISH} "Exit RongPin from the tray before continuing."
LangString CloseApp ${LANG_SIMPCHINESE} "请先从托盘退出 RongPin，然后重试。"

!macro CheckRunning
  FindWindow $0 "" "RongPin · 捕获"
  StrCmp $0 0 done
    MessageBox MB_ICONEXCLAMATION|MB_OK "$(CloseApp)" /SD IDOK
    Abort
  done:
!macroend

Function .onInit
  !insertmacro CheckRunning
FunctionEnd
Function un.onInit
  !insertmacro CheckRunning
FunctionEnd

Section "RongPin"
  SetShellVarContext current
  SetOutPath "$INSTDIR"
  File "target\release\RongPin.exe"
  File "README.md"
  SetOutPath "$INSTDIR\assets"
  File "assets\banner.svg"
  File "assets\features.svg"
  File "assets\workflow.svg"
  SetOutPath "$INSTDIR\runtime\win-x64"
  File "target\release\runtime\win-x64\onnxruntime.dll"
  File "target\release\runtime\win-x64\onnxruntime_providers_shared.dll"
  SetOutPath "$INSTDIR\licenses"
  File "licenses\*"
  SetOutPath "$INSTDIR"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\RongPin.lnk" "$INSTDIR\RongPin.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayName" "RongPin"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "DisplayIcon" "$INSTDIR\RongPin.exe"
  WriteRegStr HKCU "${UNINSTALL_KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTALL_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
  SetShellVarContext current
  DeleteRegKey HKCU "${UNINSTALL_KEY}"
  Delete "$SMPROGRAMS\RongPin.lnk"
  Delete "$INSTDIR\RongPin.exe"
  Delete "$INSTDIR\README.md"
  Delete "$INSTDIR\assets\banner.svg"
  Delete "$INSTDIR\assets\features.svg"
  Delete "$INSTDIR\assets\workflow.svg"
  Delete "$INSTDIR\runtime\win-x64\onnxruntime.dll"
  Delete "$INSTDIR\runtime\win-x64\onnxruntime_providers_shared.dll"
  Delete "$INSTDIR\licenses\README.md"
  Delete "$INSTDIR\licenses\PaddleOCR-LICENSE"
  Delete "$INSTDIR\licenses\onnxruntime-LICENSE"
  Delete "$INSTDIR\licenses\onnxruntime-ThirdPartyNotices.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR\licenses"
  RMDir "$INSTDIR\assets"
  RMDir "$INSTDIR\runtime\win-x64"
  RMDir "$INSTDIR\runtime"
  RMDir "$INSTDIR"
SectionEnd
