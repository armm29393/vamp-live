; The installer for Windows, made by dist.sh on a Mac. It installs for one person, so it needs no administrator, and it takes away
; only what it put there: setlists, songs and settings are in %LOCALAPPDATA%\Vamp Live, which it never touches.
;   makensis -DVERSION=… -DSRC=<folder with the program> -DOUT=<installer to write> setup.nsi
Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "LogicLib.nsh"

!define NAME "Vamp Live"
!define EXE "$INSTDIR\Vamp Live.exe"
!define ENTRY "Software\Microsoft\Windows\CurrentVersion\Uninstall\VampLive"

Name "${NAME}"
OutFile "${OUT}"
InstallDir "$LOCALAPPDATA\Programs\${NAME}"
InstallDirRegKey HKCU "${ENTRY}" "InstallLocation"
RequestExecutionLevel user
ManifestDPIAware true
BrandingText "${NAME} ${VERSION}"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${NAME}"
VIAddVersionKey "FileDescription" "${NAME} Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "GPL-3.0-or-later"

!define MUI_ICON "..\icon\icon.ico"
!define MUI_UNICON "..\icon\icon.ico"
!define MUI_FINISHPAGE_RUN "${EXE}"
; drawn by draw.swift
!define MUI_WELCOMEFINISHPAGE_BITMAP "side-100.bmp"
!define MUI_CUSTOMFUNCTION_GUIINIT sharp
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Thai"

; swaps in the picture made for this screen's scale
Function sharp
  System::Call 'user32::GetDpiForSystem() i .r0'
  ${If} $0 >= 180
    File "/oname=$PLUGINSDIR\modern-wizard.bmp" "side-200.bmp"
  ${ElseIf} $0 >= 132
    File "/oname=$PLUGINSDIR\modern-wizard.bmp" "side-150.bmp"
  ${ElseIf} $0 >= 108
    File "/oname=$PLUGINSDIR\modern-wizard.bmp" "side-125.bmp"
  ${EndIf}
FunctionEnd

LangString Running ${LANG_ENGLISH} "${NAME} is running. Close it, then press Retry."
LangString Running ${LANG_THAI} "${NAME} เปิดอยู่ ปิดแอปก่อน แล้วกดลองใหม่"

; Windows lets nobody write to a program that is running, which is how we know
!macro closed un
Function ${un}closed
  again:
  IfFileExists "${EXE}" 0 done
  ClearErrors
  FileOpen $0 "${EXE}" a
  IfErrors 0 free
  MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(Running)" /SD IDCANCEL IDRETRY again
  SetErrorLevel 2
  Abort
  free:
  FileClose $0
  done:
FunctionEnd
!macroend
!insertmacro closed ""
!insertmacro closed "un."

Section
  Call closed
  SetOutPath "$INSTDIR"
  File "${SRC}\Vamp Live.exe"
  File "${SRC}\Licenses.txt"
  File "${SRC}\Thai font license.txt"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\${NAME}.lnk" "${EXE}"
  CreateShortcut "$DESKTOP\${NAME}.lnk" "${EXE}"
  WriteRegStr HKCU "${ENTRY}" "DisplayName" "${NAME}"
  WriteRegStr HKCU "${ENTRY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${ENTRY}" "Publisher" "ARMM"
  WriteRegStr HKCU "${ENTRY}" "DisplayIcon" "${EXE}"
  WriteRegStr HKCU "${ENTRY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${ENTRY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegStr HKCU "${ENTRY}" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
  WriteRegDWORD HKCU "${ENTRY}" "NoModify" 1
  WriteRegDWORD HKCU "${ENTRY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${ENTRY}" "EstimatedSize" "$0"
SectionEnd

Section "Uninstall"
  Call un.closed
  Delete "${EXE}"
  Delete "$INSTDIR\Licenses.txt"
  Delete "$INSTDIR\Thai font license.txt"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\${NAME}.lnk"
  Delete "$DESKTOP\${NAME}.lnk"
  DeleteRegKey HKCU "${ENTRY}"
SectionEnd
