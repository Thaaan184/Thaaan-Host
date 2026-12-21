!include "MUI2.nsh"

Name "Thaaan Host (64-bit)"
OutFile "..\release\Thaaan-Host-v1.3.1-win64-setup.exe"
Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Thaaan Host"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "InstallLocation"

!define MUI_ABORTWARNING
!define MUI_ICON "icon.ico"
!define MUI_UNICON "icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\ThaaanHost.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Open Thaaan Host and start the guided setup"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Indonesian"

Section "Thaaan Host" SecMain
    SetRegView 64
    SetOutPath "$INSTDIR"
    File "..\target\x86_64-pc-windows-msvc\release\ThaaanHost.exe"
    File "icon.ico"

    CreateDirectory "$SMPROGRAMS\Thaaan Host"
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Thaaan Host.lnk" "$INSTDIR\ThaaanHost.exe" "" "$INSTDIR\icon.ico" 0
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Setup Guide.lnk" "$INSTDIR\ThaaanHost.exe" "--setup" "$INSTDIR\icon.ico" 0
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Uninstall.lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\icon.ico" 0
    CreateShortcut "$DESKTOP\Thaaan Host.lnk" "$INSTDIR\ThaaanHost.exe" "" "$INSTDIR\icon.ico" 0

    WriteUninstaller "$INSTDIR\Uninstall.exe"

    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "DisplayName" "Thaaan Host (64-bit)"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "DisplayVersion" "1.3.1"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "Publisher" "Thaaan"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "DisplayIcon" "$INSTDIR\icon.ico"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost" "NoRepair" 1
SectionEnd

Section "Uninstall"
    SetRegView 64
    Delete "$DESKTOP\Thaaan Host.lnk"
    RMDir /r "$SMPROGRAMS\Thaaan Host"
    Delete "$APPDATA\Microsoft\Windows\Start Menu\Programs\Startup\Thaaan Host.lnk"
    RMDir /r "$INSTDIR"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost"
SectionEnd
