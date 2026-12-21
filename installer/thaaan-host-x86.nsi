!include "MUI2.nsh"

Name "Thaaan Host (32-bit)"
OutFile "..\release\Thaaan-Host-v1.3.0-win32-setup.exe"
Unicode True
RequestExecutionLevel user
SetCompressor /SOLID lzma
InstallDir "$LOCALAPPDATA\Thaaan Host (32-bit)"
InstallDirRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "InstallLocation"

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

Section "Thaaan Host (32-bit)" SecMain
    SetRegView 32
    SetOutPath "$INSTDIR"
    File "..\target\i686-pc-windows-msvc\release\ThaaanHost.exe"
    File "icon.ico"

    CreateDirectory "$SMPROGRAMS\Thaaan Host"
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Thaaan Host (32-bit).lnk" "$INSTDIR\ThaaanHost.exe" "" "$INSTDIR\icon.ico" 0
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Setup Guide.lnk" "$INSTDIR\ThaaanHost.exe" "--setup" "$INSTDIR\icon.ico" 0
    CreateShortcut "$SMPROGRAMS\Thaaan Host\Uninstall (32-bit).lnk" "$INSTDIR\Uninstall.exe" "" "$INSTDIR\icon.ico" 0
    CreateShortcut "$DESKTOP\Thaaan Host (32-bit).lnk" "$INSTDIR\ThaaanHost.exe" "" "$INSTDIR\icon.ico" 0

    WriteUninstaller "$INSTDIR\Uninstall.exe"

    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "DisplayName" "Thaaan Host (32-bit)"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "DisplayVersion" "1.3.0"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "Publisher" "Thaaan"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "DisplayIcon" "$INSTDIR\icon.ico"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "UninstallString" "$\"$INSTDIR\Uninstall.exe$\""
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32" "NoRepair" 1
SectionEnd

Section "Uninstall"
    SetRegView 32
    Delete "$DESKTOP\Thaaan Host (32-bit).lnk"
    RMDir /r "$SMPROGRAMS\Thaaan Host"
    RMDir /r "$INSTDIR"
    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\ThaaanHost32"
SectionEnd
