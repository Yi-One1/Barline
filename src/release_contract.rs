//! 发布契约：作者口径、安装器行为、打包命名、版本四处同步、预览启动器。
//!
//! 这些断言原本挂在 `settings/assets.rs`（那时它顺手校验了设置页 HTML）。
//! 设置页改成原生 D2D 后 HTML 没了，但**发布契约与界面实现无关**，
//! 所以把这几条搬到这里继续生效——它们防的是发布事故，不是界面回归。

#[cfg(test)]
mod tests {
    /// **作者统一为「毅One」**：关于页、Cargo 元数据、当前架构文档、Windows 资源
    /// 与安装器必须一致；GitHub 账号 `Yi-One1` 只出现在仓库 URL，不属于作者显示名。
    #[test]
    fn author_metadata_uses_yione_everywhere() {
        let strings = include_str!("settings/native/strings.rs");
        assert!(
            strings.contains(r#""about.author.name") => "毅One""#),
            "原生关于页作者必须显示「毅One」"
        );

        let cargo = include_str!("../Cargo.toml");
        assert!(
            cargo.contains("authors      = [\"毅One\"]"),
            "Cargo.toml 作者必须为毅One"
        );

        let arch = include_str!("../docs/ARCHITECTURE.md");
        assert!(
            arch.contains("| 作者 | 毅One |"),
            "当前架构文档作者必须为毅One"
        );

        let rc = include_str!("../assets/barline.rc");
        assert!(rc.contains("\"CompanyName\",      \"毅One\""));
        assert!(rc.contains("\"MIT License. 毅One.\""));
        let nsi = include_str!("../installer/barline.nsi");
        assert!(nsi.contains("!define PUBLISHER \"毅One\""));
        assert!(nsi.contains("\"MIT License. 毅One.\""));
        assert!(include_str!("../LICENSE").contains("Copyright (c) 2026 毅One"));
    }

    /// 安装包脚本必须保留「安装目录 → 注册表 → 静默重启」契约。
    #[test]
    fn installer_script_contract() {
        let nsi = include_str!("../installer/barline.nsi");
        assert!(nsi.contains("Software\\Barline"));
        assert!(nsi.contains("InstallDir"));
        assert!(nsi.contains("RequestExecutionLevel user"));
        assert!(nsi.contains("!ifndef ARCH"));
        assert!(nsi.contains("!define ARCH \"x64\""));
        assert!(nsi.contains("Barline-v${VERSION}-${ARCH}-setup.exe"));
        // 发布包文件名必须带中英文名与架构
        assert!(nsi.contains("曲栏Barline-v${VERSION}-${ARCH}-setup.exe"));
        assert!(nsi.contains("VIAddVersionKey \"FileVersion\" \"${VERSION}\""));
        assert!(nsi.contains("VIAddVersionKey \"ProductVersion\" \"${VERSION}\""));
        assert!(nsi.contains("/IM barline.exe"));
        assert!(
            nsi.contains(r#"nsExec::Exec '"$SYSDIR\taskkill.exe" /F /IM barline.exe'"#),
            "taskkill 必须走 nsExec，避免静默更新时弹出控制台窗口"
        );
        assert!(
            !nsi.contains(r#"ExecWait '"$SYSDIR\taskkill.exe" /F /IM barline.exe'"#),
            "ExecWait 调 taskkill 会闪控制台窗口"
        );
        assert!(nsi.contains("IfSilent 0 +2"));
        assert!(nsi.contains("Exec '\"$INSTDIR\\barline.exe\"'"));
        assert!(nsi.contains("创建桌面快捷方式"));
        assert!(nsi.contains("!define DESKTOP_LNK \"曲栏Barline.lnk\""));
        assert!(nsi.contains("${NSD_SetState} $DesktopShortcutCheckbox ${BST_CHECKED}"));
        assert!(nsi.contains("CreateShortcut \"$DESKTOP\\${DESKTOP_LNK}\""));
        assert!(nsi.contains("Delete \"$DESKTOP\\${DESKTOP_LNK}\""));
        assert!(nsi.contains("SetShellVarContext current"));
        assert!(
            nsi.contains(r#"IfFileExists "$INSTDIR\config.json" 0 check_data_only"#),
            "卸载必须先探测 $INSTDIR\\config.json"
        );
        assert!(nsi.contains("是否保留配置与数据"), "卸载询问文案要涵盖配置");
        assert!(nsi.contains("keep_all"), "两条询问分支必须汇到同一出口");
        assert!(
            nsi.contains(r#"Delete "$INSTDIR\config.json""#),
            "选「否」时必须删 config.json"
        );
        assert!(
            nsi.contains(r#"Delete "$INSTDIR\config.bad.*.json""#),
            "损坏备份也要清掉"
        );
        assert!(
            nsi.contains(r#"RMDir /r "$INSTDIR\temp""#),
            "安装时必须尝试清理旧更新包目录"
        );
        // NSIS 3 需要 UTF-8 BOM 才能正确读中文。
        let raw = include_bytes!("../installer/barline.nsi");
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "barline.nsi 缺少 UTF-8 BOM");
    }

    /// 打包链输出带架构的 setup 与根目录三文件的便携 zip。
    #[test]
    fn package_names_and_portable_zip_contract() {
        let nsi = include_str!("../installer/barline.nsi");
        assert!(nsi.contains("曲栏Barline-v${VERSION}-${ARCH}-setup.exe"));
        assert!(!nsi.contains("曲栏Barline-v${VERSION}-setup.exe"));

        let build = include_str!("../scripts/build.ps1");
        assert!(build.contains("$arch = 'x64'"));
        assert!(build.contains("\"/DARCH=$arch\""));
        assert!(build.contains("曲栏Barline-v${version}-${arch}-setup.exe"));
        assert!(build.contains("曲栏Barline-v${version}-${arch}-portable.zip"));
        assert!(!build.contains("曲栏Barline-v${version}-setup.exe"));
        assert!(build.contains("portable-README.txt"));
        assert!(build.contains("Compress-Archive"));
        assert!(build.contains("Expand-Archive"));
        assert!(build.contains("@('barline.exe', 'LICENSE.txt', 'README.txt')"));
        assert!(build.contains("target\\portable"));

        let readme = include_str!("../installer/portable-README.txt");
        assert!(readme.contains("{{VERSION}}"));
        assert!(readme.contains("barline.exe"));
        assert!(readme.contains("LICENSE.txt"));
        assert!(readme.contains("SmartScreen"));
        assert!(readme.contains("config.json"));
        assert!(readme.contains("自动替换"));
    }

    /// 取 `[package]` 段的 `version`（不碰依赖里的 `version = ...`）。
    fn package_version(toml: &str) -> Option<String> {
        let mut in_package = false;
        for line in toml.lines() {
            let t = line.trim();
            if t.starts_with('[') {
                in_package = t == "[package]";
                continue;
            }
            if in_package {
                if let Some(rest) = t.strip_prefix("version") {
                    return Some(
                        rest.trim()
                            .trim_start_matches('=')
                            .trim()
                            .trim_matches('"')
                            .to_string(),
                    );
                }
            }
        }
        None
    }

    /// 取 `Cargo.lock` 里 `barline` 包的 `version`。
    fn lock_barline_version(lock: &str) -> Option<String> {
        for block in lock.split("[[package]]").skip(1) {
            let name = block
                .lines()
                .find_map(|l| l.trim().strip_prefix("name = "))
                .map(|v| v.trim().trim_matches('"'));
            if name == Some("barline") {
                return block
                    .lines()
                    .find_map(|l| l.trim().strip_prefix("version = "))
                    .map(|v| v.trim().trim_matches('"').to_string());
            }
        }
        None
    }

    /// 把 `x.y.z` 拆成三个数字（版本号必须严格三段）。
    fn semver_triplet(version: &str) -> (u64, u64, u64) {
        let mut parts = version.split('.');
        let major = parts.next().and_then(|s| s.parse().ok()).expect("版本缺少 MAJOR");
        let minor = parts.next().and_then(|s| s.parse().ok()).expect("版本缺少 MINOR");
        let patch = parts.next().and_then(|s| s.parse().ok()).expect("版本缺少 PATCH");
        assert!(parts.next().is_none(), "版本号必须是 x.y.z 三段：{version}");
        (major, minor, patch)
    }

    /// 取 `barline.rc` 里行首的数值字段（如 `FILEVERSION     1,17,0,0`）。
    ///
    /// 只认行首，避免命中注释里的 `// FILEVERSION / PRODUCTVERSION ...`。
    fn rc_number_field<'a>(rc: &'a str, key: &str) -> Option<&'a str> {
        rc.lines()
            .find_map(|l| l.trim().strip_prefix(key))
            .map(|rest| rest.trim())
    }

    /// 取 `barline.rc` 里 `VALUE "Key", "value"` 的 value。
    fn rc_string_field<'a>(rc: &'a str, key: &str) -> Option<&'a str> {
        let needle = format!("\"{key}\",");
        rc.lines()
            .find(|l| l.contains(&needle))
            .and_then(|l| l.split_once(&needle))
            .map(|(_, rest)| rest.trim().trim_matches('"'))
    }

    /// 发布元数据版本同步契约：`Cargo.toml` / `Cargo.lock` / `barline.rc` /
    /// `barline.nsi` 四处必须是同一个版本。
    ///
    /// 只改一处会出现「exe 属性 1.17.0、安装器还是 1.16.0」这类发布事故，
    /// 而编译器完全不会提醒；这里用源码断言把它变成红灯。
    #[test]
    fn release_version_metadata_is_in_sync() {
        let version = env!("CARGO_PKG_VERSION");

        assert_eq!(
            package_version(include_str!("../Cargo.toml")).as_deref(),
            Some(version),
            "Cargo.toml 的 [package] version 与编译期版本不一致"
        );
        assert_eq!(
            lock_barline_version(include_str!("../Cargo.lock")).as_deref(),
            Some(version),
            "Cargo.lock 里 barline 包的 version 与 Cargo.toml 不一致"
        );

        let rc = include_str!("../assets/barline.rc");
        let (major, minor, patch) = semver_triplet(version);
        let expected_file_version = format!("{major},{minor},{patch},0");
        assert_eq!(
            rc_number_field(rc, "FILEVERSION"),
            Some(expected_file_version.as_str()),
            "barline.rc 的 FILEVERSION 与 Cargo 版本不一致"
        );
        assert_eq!(
            rc_string_field(rc, "FileVersion"),
            Some(version),
            "barline.rc 的 FileVersion 与 Cargo 版本不一致"
        );
        assert_eq!(
            rc_string_field(rc, "ProductVersion"),
            Some(version),
            "barline.rc 的 ProductVersion 与 Cargo 版本不一致"
        );

        let nsi = include_str!("../installer/barline.nsi");
        let tokens: Vec<&str> = nsi.split_whitespace().collect();
        let define = tokens
            .windows(3)
            .find(|w| w[0] == "!define" && w[1] == "VERSION")
            .map(|w| w[2].trim_matches('"'))
            .expect("barline.nsi 缺少 `!define VERSION`");
        assert_eq!(
            define, version,
            "barline.nsi 的默认 VERSION 与 Cargo 版本不一致"
        );
    }

    /// 预览要边构建边显示运行日志。
    #[test]
    fn preview_launcher_streams_runtime_log() {
        let ps1 = include_str!("../1. 一键启动预览.ps1");
        assert!(
            ps1.contains("$env:BARLINE_LOG = 'debug'"),
            "预览启动器没把日志级别提到 debug"
        );
        assert!(
            ps1.contains("$env:BARLINE_PREVIEW = '1'"),
            "预览启动器没有标记预览模式，关闭窗口不会带动曲栏退出"
        );
        assert!(
            ps1.contains("build.ps1") && ps1.contains("-Task build"),
            "预览启动器没有按项目规定走 build.ps1（禁裸 cargo）"
        );
        assert!(
            ps1.contains("target\\release\\barline.exe"),
            "预览启动器没有启动构建产物"
        );
        assert!(
            ps1.contains("Stop-Process -Name barline -Force"),
            "预览启动器没有先关掉旧实例（单实例互斥体会让新进程静默退出）"
        );
        assert!(
            ps1.contains("barline.log") && !ps1.contains("-Wait"),
            "预览启动器要用轮询跟日志，不能用阻塞式 -Wait"
        );

        let main_rs = include_str!("main.rs");
        assert!(main_rs.contains("BARLINE_PREVIEW"));
        assert!(main_rs.contains("AttachConsole"));
        assert!(main_rs.contains("ATTACH_PARENT_PROCESS"));
    }

    /// 启动器必须是「UTF-8 带 BOM + CRLF」：BOM 让 5.1 也能正确解中文（被 5.1 打开时负责转交 pwsh 7）。
    #[test]
    fn preview_launcher_uses_utf8_bom_and_crlf() {
        let raw = include_bytes!("../1. 一键启动预览.ps1");
        assert!(
            raw.starts_with(&[0xEF, 0xBB, 0xBF]),
            "启动器缺 UTF-8 BOM：没有它 PowerShell 5.1 会把中文按 GBK 解码"
        );
        let lf = raw.iter().filter(|b| **b == b'\n').count();
        let cr = raw.iter().filter(|b| **b == b'\r').count();
        assert!(lf > 0, "启动器不能为空");
        assert_eq!(lf, cr, "启动器存在 LF-only 行");
    }
}