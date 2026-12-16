; FUTAPP installer - NSIS script
; Per-user install (no admin required), preserves %APPDATA%\FUTAPP user data.

Unicode true
ManifestSupportedOS all
SetCompressor /SOLID lzma
SetCompressorDictSize 64

!define APP_NAME "FUTAPP"
!define APP_VERSION "1.0.0"
!define APP_PUBLISHER "FUTAPP Project"
!define APP_URL "https://futapp.local"
!define APP_EXE "FUTAPP.exe"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "..\dist\FUTAPP_Setup_${APP_VERSION}_x64.exe"
InstallDir "$LOCALAPPDATA\Programs\FUTAPP"
InstallDirRegKey HKCU "Software\FUTAPP" "InstallDir"
RequestExecutionLevel user
SetOverwrite on

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"
!insertmacro MUI_LANGUAGE "Arabic"

Var CreateDesktopIcon

Section "FUTAPP" SecMain
    SetOutPath "$INSTDIR"
    File "..\dist\staging\FUTAPP.exe"
    File "..\dist\staging\README.txt"
    File "..\dist\staging\THIRD_PARTY_LICENSES.txt"

    ; Start Menu shortcut
    CreateDirectory "$SMPROGRAMS\FUTAPP"
    CreateShortcut "$SMPROGRAMS\FUTAPP\FUTAPP.lnk" "$INSTDIR\${APP_EXE}"
    CreateShortcut "$SMPROGRAMS\FUTAPP\Uninstall FUTAPP.lnk" "$INSTDIR\uninstall.exe"

    ; Optional desktop icon (silent installs default to no desktop icon)
    StrCpy $CreateDesktopIcon "0"
    ${IfNot} ${Silent}
        MessageBox MB_YESNO|MB_ICONQUESTION "Create a desktop shortcut?" IDYES desktop_yes
        Goto desktop_done
        desktop_yes:
        StrCpy $CreateDesktopIcon "1"
        desktop_done:
    ${EndIf}
    ${If} $CreateDesktopIcon == "1"
        CreateShortcut "$DESKTOP\FUTAPP.lnk" "$INSTDIR\${APP_EXE}"
    ${EndIf}

    ; Uninstall registry entry (per-user, no admin)
    WriteRegStr HKCU "Software\FUTAPP" "InstallDir" "$INSTDIR"
    WriteRegStr HKCU "Software\FUTAPP" "Version" "${APP_VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "DisplayName" "${APP_NAME}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "DisplayVersion" "${APP_VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "Publisher" "${APP_PUBLISHER}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "UninstallString" "$INSTDIR\uninstall.exe"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "QuietUninstallString" "$INSTDIR\uninstall.exe /S"
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP" \
        "NoRepair" 1

    WriteUninstaller "$INSTDIR\uninstall.exe"
SectionEnd

Section "Uninstall"
    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\README.txt"
    Delete "$INSTDIR\THIRD_PARTY_LICENSES.txt"
    Delete "$INSTDIR\uninstall.exe"
    RMDir "$INSTDIR"

    Delete "$SMPROGRAMS\FUTAPP\FUTAPP.lnk"
    Delete "$SMPROGRAMS\FUTAPP\Uninstall FUTAPP.lnk"
    RMDir "$SMPROGRAMS\FUTAPP"
    Delete "$DESKTOP\FUTAPP.lnk"

    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\FUTAPP"
    DeleteRegKey HKCU "Software\FUTAPP"

    ; NOTE: user data in %APPDATA%\FUTAPP is intentionally preserved.
SectionEnd
