; Isla NSIS installer script
; Compile with: makensis isla.nsi
; Requires NSIS 3.x

Unicode true

!define APP_NAME     "Isla"
!define APP_VERSION  "0.1.0"
!define APP_EXE      "isla.exe"
!define INSTALL_DIR  "$PROGRAMFILES64\Isla"
!define REG_KEY      "Software\Microsoft\Windows\CurrentVersion\Uninstall\Isla"

Name "${APP_NAME} ${APP_VERSION}"
OutFile "isla-setup.exe"
InstallDir "${INSTALL_DIR}"
InstallDirRegKey HKLM "${REG_KEY}" "InstallLocation"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

; ── Pages ─────────────────────────────────────────────────────────────────────
Page license
Page directory
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles

LicenseData "..\LICENSE"

; ── Installer section ─────────────────────────────────────────────────────────
Section "Isla (required)" SecMain
    SectionIn RO

    SetOutPath "$INSTDIR"
    File "..\target\release\${APP_EXE}"

    ; Write uninstaller
    WriteUninstaller "$INSTDIR\uninstall.exe"

    ; Add/Remove Programs entry
    WriteRegStr   HKLM "${REG_KEY}" "DisplayName"      "${APP_NAME} ${APP_VERSION}"
    WriteRegStr   HKLM "${REG_KEY}" "UninstallString"   "$INSTDIR\uninstall.exe"
    WriteRegStr   HKLM "${REG_KEY}" "InstallLocation"   "$INSTDIR"
    WriteRegStr   HKLM "${REG_KEY}" "DisplayVersion"    "${APP_VERSION}"
    WriteRegStr   HKLM "${REG_KEY}" "Publisher"         "Edgar Palacios"
    WriteRegDWORD HKLM "${REG_KEY}" "NoModify"          1
    WriteRegDWORD HKLM "${REG_KEY}" "NoRepair"          1

    ; Start Menu shortcut
    CreateDirectory "$SMPROGRAMS\Isla"
    CreateShortcut  "$SMPROGRAMS\Isla\Isla.lnk"      "$INSTDIR\${APP_EXE}"
    CreateShortcut  "$SMPROGRAMS\Isla\Uninstall.lnk" "$INSTDIR\uninstall.exe"

    ; Desktop shortcut (optional)
    CreateShortcut "$DESKTOP\Isla.lnk" "$INSTDIR\${APP_EXE}"

    ; Launch on install
    Exec '"$INSTDIR\${APP_EXE}"'
SectionEnd

; ── Uninstaller section ───────────────────────────────────────────────────────
Section "Uninstall"
    ; Stop running instance first
    ExecWait '"taskkill" /F /IM ${APP_EXE}'

    Delete "$INSTDIR\${APP_EXE}"
    Delete "$INSTDIR\uninstall.exe"
    RMDir  "$INSTDIR"

    Delete "$SMPROGRAMS\Isla\Isla.lnk"
    Delete "$SMPROGRAMS\Isla\Uninstall.lnk"
    RMDir  "$SMPROGRAMS\Isla"
    Delete "$DESKTOP\Isla.lnk"

    ; Remove autostart entry if present
    DeleteRegValue HKCU "SOFTWARE\Microsoft\Windows\CurrentVersion\Run" "Isla"

    ; Remove Add/Remove Programs entry
    DeleteRegKey HKLM "${REG_KEY}"
SectionEnd
