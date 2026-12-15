; 曲栏 Barline 安装脚本（v2.6.0 / 卸载询问保留配置与数据）
;
; 由 scripts/build.ps1 -Task package 调用：
;   makensis /DVERSION=2.6.0 /DARCH=x64 barline.nsi
;
; 设计约束：
;   * per-user 安装到 %LOCALAPPDATA%\Programs\Barline，不需要管理员权限。
;   * 把安装目录写进 HKCU\Software\Barline\InstallDir —— 程序靠它判断
;     「安装版 / 便携版」，自动更新只对安装版生效。
;   * 安装最后一步可选「创建桌面快捷方式」，默认勾选，名字为「曲栏Barline」。
;   * 静默安装（/S）成功后由 .onInstSuccess 拉起新版本，旧进程此时已退出。
;   * 安装前用 nsExec 静默结束旧进程，避免 taskkill 弹出控制台窗口。

Unicode true
RequestExecutionLevel user
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"

!ifndef VERSION
    !define VERSION "2.6.0"
!endif
!ifndef ARCH
    !define ARCH "x64"
!endif

!define PRODUCT "曲栏 Barline"
!define PUBLISHER "毅One"
!define UNINST_KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Barline"
!define INSTALL_KEY "Software\Barline"
!define DESKTOP_LNK "曲栏Barline.lnk"

Var DesktopShortcutCheckbox
Var DesktopShortcutState

Name "${PRODUCT}"
BrandingText "${PRODUCT}"
OutFile "..\target\nsis\曲栏Barline-v${VERSION}-${ARCH}-setup.exe"
InstallDir "$LOCALAPPDATA\Programs\Barline"
InstallDirRegKey HKCU "${INSTALL_KEY}" "InstallDir"

VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "${PRODUCT}"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "FileDescription" "${PRODUCT} 安装程序"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "MIT License. 毅One."

!define MUI_ABORTWARNING
!define MUI_ICON "..\assets\icon.ico"
!define MUI_UNICON "..\assets\icon.ico"
!define MUI_FINISHPAGE_RUN "$INSTDIR\barline.exe"
!define MUI_FINISHPAGE_RUN_TEXT "启动 ${PRODUCT}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_DIRECTORY
Page custom DesktopShortcutPage DesktopShortcutLeave
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "SimpChinese"

Function .onInit
    SetShellVarContext current
    ; 覆盖安装前先结束旧进程；没在运行也继续。
    ; 必须用 nsExec：ExecWait 调 taskkill 会闪一个控制台窗口，破坏静默更新。
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM barline.exe'
    Pop $0
FunctionEnd

Function .onInstSuccess
    ; 静默安装（自动更新）没有完成页，由这里拉起新版本。
    ; 交互安装由 MUI_FINISHPAGE_RUN 的「启动」勾选框负责。
    IfSilent 0 +2
    Exec '"$INSTDIR\barline.exe"'
FunctionEnd

Function DesktopShortcutPage
    nsDialogs::Create 1018
    Pop $0
    ${If} $0 == error
        Abort
    ${EndIf}
    ${NSD_CreateCheckBox} 0 0 100% 14u "创建桌面快捷方式"
    Pop $DesktopShortcutCheckbox
    ${NSD_SetState} $DesktopShortcutCheckbox ${BST_CHECKED}
    nsDialogs::Show
FunctionEnd

Function DesktopShortcutLeave
    ${NSD_GetState} $DesktopShortcutCheckbox $DesktopShortcutState
FunctionEnd

Function un.onInit
    SetShellVarContext current
FunctionEnd

Section "Install"
    SetOutPath "$INSTDIR"
    File "..\target\release\barline.exe"
    WriteUninstaller "$INSTDIR\uninstall.exe"

    ; v2.0.0（G3）：自动更新把安装包下载到 `$INSTDIR\temp`，装完尽力清掉。
    ; 正在运行的 setup.exe 自身删不掉（文件被占用），剩下的由新版本**启动时**清理。
    ; `temp` 是本程序保留目录，用户不该往里放东西。
    RMDir /r "$INSTDIR\temp"

    CreateDirectory "$SMPROGRAMS\${PRODUCT}"
    CreateShortcut "$SMPROGRAMS\${PRODUCT}\${PRODUCT}.lnk" "$INSTDIR\barline.exe"
    CreateShortcut "$SMPROGRAMS\${PRODUCT}\卸载 ${PRODUCT}.lnk" "$INSTDIR\uninstall.exe"

    ; 交互安装默认勾选；静默安装跳过页面，不额外创建桌面快捷方式。
    StrCmp $DesktopShortcutState ${BST_CHECKED} 0 +2
        CreateShortcut "$DESKTOP\${DESKTOP_LNK}" "$INSTDIR\barline.exe"

    ; 安装版标记：自动更新据此决定是否允许替换。
    WriteRegStr HKCU "${INSTALL_KEY}" "InstallDir" "$INSTDIR"

    WriteRegStr HKCU "${UNINST_KEY}" "DisplayName" "${PRODUCT}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayVersion" "${VERSION}"
    WriteRegStr HKCU "${UNINST_KEY}" "Publisher" "${PUBLISHER}"
    WriteRegStr HKCU "${UNINST_KEY}" "DisplayIcon" "$INSTDIR\barline.exe"
    WriteRegStr HKCU "${UNINST_KEY}" "InstallLocation" "$INSTDIR"
    WriteRegStr HKCU "${UNINST_KEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoModify" 1
    WriteRegDWORD HKCU "${UNINST_KEY}" "NoRepair" 1
SectionEnd

Section "Uninstall"
    ; 卸载同样走 nsExec，避免 taskkill 控制台窗口。
    nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM barline.exe'
    Pop $0

    ; v1.19.0（需求 9）：数据目录默认就是 `$INSTDIR\data`（缓存 / 日志 / WebView2）。
    ; v2.0.0（G2）：`config.json` 也搬到 `$INSTDIR`，所以两样一起问一次。
    ; 卸载时**由用户决定是否保留**——删掉不心疼（下次播放会重新缓存、设置回默认），
    ; 但有人可能想留着排查问题，所以问一句，默认「是」= 保留。
    ; `lyrics`（用户自己的 .lrc）**永不删**：那是用户文件，不是缓存。
    IfFileExists "$INSTDIR\config.json" 0 check_data_only
        MessageBox MB_YESNO|MB_ICONQUESTION \
            "是否保留配置与数据？$\r$\n（config.json 设置、歌词缓存、日志、设置页 WebView2 数据）$\r$\n选「否」将全部删除，无法恢复。" \
            IDYES keep_all
        RMDir /r "$INSTDIR\data"
        Delete "$INSTDIR\config.json"
        Delete "$INSTDIR\config.json.tmp"
        Delete "$INSTDIR\config.bad.*.json"
        Delete "$INSTDIR\config.json.migrated-*.bak"
        Goto keep_all
    check_data_only:
    IfFileExists "$INSTDIR\data\*.*" 0 keep_all
        MessageBox MB_YESNO|MB_ICONQUESTION \
            "是否保留数据目录 data？$\r$\n（歌词缓存、日志、设置页 WebView2 数据）$\r$\n选「否」将删除该文件夹，无法恢复。" \
            IDYES keep_all
        RMDir /r "$INSTDIR\data"
    keep_all:

    Delete "$INSTDIR\barline.exe"
    Delete "$INSTDIR\uninstall.exe"
    Delete "$SMPROGRAMS\${PRODUCT}\${PRODUCT}.lnk"
    Delete "$SMPROGRAMS\${PRODUCT}\卸载 ${PRODUCT}.lnk"
    Delete "$DESKTOP\${DESKTOP_LNK}"
    RMDir "$SMPROGRAMS\${PRODUCT}"
    ; 还剩 data / lyrics 时这里会失败，安装目录整个保留（符合「保留数据」的意图）
    RMDir "$INSTDIR"

    DeleteRegKey HKCU "${INSTALL_KEY}"
    DeleteRegKey HKCU "${UNINST_KEY}"
SectionEnd
