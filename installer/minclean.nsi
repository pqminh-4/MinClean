!include "MUI2.nsh"
!include "FileFunc.nsh"

!ifndef VERSION
  !define VERSION "0.3.0"
!endif

!system 'if not exist "..\target\release\bundle" mkdir "..\target\release\bundle"'

Name "MinClean"
OutFile "..\target\release\bundle\MinClean_${VERSION}_Native_x64-setup.exe"
InstallDir "$LOCALAPPDATA\MinCleanApp"
InstallDirRegKey HKCU "Software\MinClean" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
Unicode true

!define MUI_ICON "..\crates\minclean-native\assets\icons\icon.ico"
!define MUI_UNICON "..\crates\minclean-native\assets\icons\icon.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN "$INSTDIR\MinClean.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Launch MinClean (Studio Aurora)"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Vietnamese"

Section "MinClean" SecMain
    SetOutPath "$INSTDIR"

    ; Verify executable is not locked by a running instance before overwriting.
    ; In silent auto-update (/S), wait up to 15s (30 x 500ms) for old MinClean.exe to exit cleanly.
    IfFileExists "$INSTDIR\MinClean.exe" 0 lock_ok
    StrCpy $R9 0
    lock_retry:
        ClearErrors
        FileOpen $0 "$INSTDIR\MinClean.exe" a
        IfErrors 0 lock_released
        IfSilent 0 lock_interactive_fail
        IntOp $R9 $R9 + 1
        IntCmp $R9 30 lock_silent_fail 0 lock_silent_fail
        Sleep 500
        Goto lock_retry
    lock_interactive_fail:
        MessageBox MB_OK|MB_ICONEXCLAMATION "MinClean is currently running. Please close MinClean and run the installer again."
        Abort
    lock_silent_fail:
        Abort
    lock_released:
        FileClose $0
    lock_ok:

    File "..\target\release\MinClean.exe"

    WriteRegStr HKCU "Software\MinClean" "InstallDir" "$INSTDIR"
    WriteUninstaller "$INSTDIR\Uninstall.exe"

    ; Compute actual installed size in KB for Windows Apps & Features
    ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
    IntFmt $0 "0x%08X" $0

    ; Register in Windows Apps & Features cleanly
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "DisplayName" "MinClean (Studio Aurora Native)"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "Publisher" "MinClean"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "DisplayIcon" "$INSTDIR\MinClean.exe,0"
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "UninstallString" '"$INSTDIR\Uninstall.exe"'
    WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "QuietUninstallString" '"$INSTDIR\Uninstall.exe" /S'
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "EstimatedSize" "$0"
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "NoModify" 1
    WriteRegDWORD HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean" "NoRepair" 1

    CreateDirectory "$SMPROGRAMS\MinClean"
    CreateShortcut "$SMPROGRAMS\MinClean\MinClean.lnk" "$INSTDIR\MinClean.exe"
    CreateShortcut "$SMPROGRAMS\MinClean\Uninstall MinClean.lnk" "$INSTDIR\Uninstall.exe"
    CreateShortcut "$DESKTOP\MinClean.lnk" "$INSTDIR\MinClean.exe"

    ; Auto-relaunch newly updated MinClean.exe when invoked by built-in Auto-Updater (/S /RELAUNCH)
    ${GetParameters} $R0
    ClearErrors
    ${GetOptions} $R0 "/RELAUNCH" $R1
    IfErrors skip_relaunch
        Exec '"$INSTDIR\MinClean.exe"'
    skip_relaunch:
SectionEnd

Section "Uninstall"
    Delete "$DESKTOP\MinClean.lnk"
    Delete "$SMPROGRAMS\MinClean\MinClean.lnk"
    Delete "$SMPROGRAMS\MinClean\Uninstall MinClean.lnk"
    RMDir "$SMPROGRAMS\MinClean"

    Delete "$INSTDIR\MinClean.exe"
    Delete "$INSTDIR\Uninstall.exe"
    RMDir "$INSTDIR"

    DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\MinClean"
    DeleteRegKey HKCU "Software\MinClean"

    ; Optionally let the user keep or remove settings, audit log & .reg backups (skipped in silent /S mode)
    IfSilent skip_userdata
    MessageBox MB_YESNO|MB_ICONQUESTION "Remove saved MinClean settings, audit log, and .reg backups in $LOCALAPPDATA\MinClean?" IDNO skip_userdata
    RMDir /r "$LOCALAPPDATA\MinClean"
    skip_userdata:
SectionEnd
