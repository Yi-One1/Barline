//! 设置页的内嵌资源。
//!
//! `include_str!` 在**编译期**把 HTML 塞进 exe——便携版是单文件，
//! 任何"运行时读 assets 目录"的做法都会变成交付缺陷。

/// 整页 HTML（内联 CSS + JS，零外部依赖）。
pub const INDEX_HTML: &str = include_str!("../../assets/ui/index.html");

/// 取整页 HTML。
pub fn index_html() -> String {
    INDEX_HTML.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 取 `id="xxx"` 所在的**整个开始标签**（`<` 到 `>`），用于检查属性。
    ///
    /// 坑：只切到 `id=` 之前是常见写法，但 `data-i18n` 几乎总写在 id 后面——
    /// 那种写法无论怎么加属性都不会红，等于没有断言（v1.12.0 变异测试抓到）。
    fn tag_of(html: &str, anchor: &str) -> String {
        let at = html
            .find(&format!("id=\"{anchor}\""))
            .unwrap_or_else(|| panic!("找不到 #{anchor}"));
        let start = html[..at].rfind('<').unwrap_or(0);
        let rest = &html[start..];
        let end = rest.find('>').map(|e| e + 1).unwrap_or(rest.len());
        rest[..end].to_string()
    }

    /// 取某个 `<section id="...">` 的整段 HTML（到下一个 `<section ` 为止）。
    fn section_of<'a>(html: &'a str, id: &str) -> &'a str {
        let start = html
            .find(&format!("<section id=\"{id}\""))
            .unwrap_or_else(|| panic!("找不到 section #{id}"));
        let rest = &html[start..];
        let end = rest[1..]
            .find("<section ")
            .map(|e| e + 1)
            .unwrap_or(rest.len());
        &rest[..end]
    }

    #[test]
    fn html_is_embedded_and_has_charset() {
        assert!(INDEX_HTML.len() > 10_000, "HTML 太小，可能没内嵌进来");
        assert!(INDEX_HTML.contains("<meta charset=\"utf-8\">"), "缺 charset 会中文乱码");
        assert!(INDEX_HTML.contains("chrome.webview"), "没有 WebView2 消息桥");
        // 体积目标 60–80KB（PRD 要求纯手写、零框架）
        assert!(INDEX_HTML.len() < 200_000, "HTML 过大：{}", INDEX_HTML.len());
    }

    /// v1.16.0 / G2：外观页的「窗口主题」四档 + 五色强调色。
    #[test]
    fn window_theme_cards_and_accent_swatches_exist() {
        for theme in ["follow", "light", "dark", "custom"] {
            assert!(
                INDEX_HTML.contains(&format!("data-theme-choice=\"{theme}\"")),
                "缺少主题档 {theme}"
            );
        }
        for accent in ["orange", "pink", "green", "blue", "purple"] {
            assert!(
                INDEX_HTML.contains(&format!(
                    "class=\"accent-swatch\" data-accent=\"{accent}\""
                )),
                "缺少强调色 {accent}"
            );
        }
        // 控件必须真的发 set，而不是只画样子
        assert!(INDEX_HTML.contains("set(\"ui.theme\""));
        assert!(INDEX_HTML.contains("set(\"ui.accent\""));
        // 显式深色 / 跟随系统两套变量都要有；custom 只走浅色 tint
        assert!(INDEX_HTML.contains(":root[data-theme=\"dark\"]"));
        assert!(INDEX_HTML.contains(":root[data-theme=\"follow\"]"));
        assert!(INDEX_HTML.contains(":root[data-theme=\"custom\"][data-accent=\"orange\"]"));
        // 双语标签都在
        assert!(INDEX_HTML.contains("\"appearance.theme.follow\": \"跟随系统\""));
        assert!(INDEX_HTML.contains("\"appearance.theme.follow\": \"System\""));
        // 圆点与色块共用同一组原始色（v1.18.0）：两处都只引用 --raw-*，
        // 不许再各写一份十六进制，否则换色时会出现「一个橙一个红」。
        for (accent, raw) in [
            ("orange", "--raw-orange: #FF8000;"),
            ("pink", "--raw-pink: #FF99FF;"),
            ("green", "--raw-green: #00FF00;"),
            ("blue", "--raw-blue: #00FFFF;"),
            ("purple", "--raw-purple: #B266FF;"),
        ] {
            assert!(INDEX_HTML.contains(raw), "缺少原始色定义：{raw}");
            let rule = format!(
                ".accent-swatch[data-accent=\"{accent}\"] {{ background: var(--raw-{accent}); }}"
            );
            assert!(INDEX_HTML.contains(&rule), "色块没有引用原始色：{rule}");
        }
    }

    /// v1.20.0 / G1：主题色块从圆形改为 Apple 风格圆角矩形。
    ///
    /// 尺寸与圆角按 Fluent 控件档给定（44×26、6px）；这里锁死 CSS，
    /// 防止后续调布局时又退回 `border-radius: 50%` 或把色块压小。
    #[test]
    fn accent_swatches_are_rounded_rectangles() {
        let at = INDEX_HTML
            .find(".accent-swatch {")
            .expect("缺 .accent-swatch 规则");
        let end = INDEX_HTML[at..]
            .find('}')
            .expect("缺 .accent-swatch 规则闭合");
        let block = &INDEX_HTML[at..at + end + 1];
        assert!(
            block.contains("width: 44px; height: 26px"),
            "主题色块必须是 44×26"
        );
        assert!(
            block.contains("border-radius: var(--radius-ctl)"),
            "主题色块圆角必须走控件档 6px"
        );
        assert!(
            !block.contains("border-radius: 50%"),
            "主题色块不得退回圆形"
        );
        let picker_at = INDEX_HTML
            .find(".accent-picker {")
            .expect("缺 .accent-picker 规则");
        let picker_end = INDEX_HTML[picker_at..]
            .find('}')
            .expect("缺 .accent-picker 规则闭合");
        let picker = &INDEX_HTML[picker_at..picker_at + picker_end + 1];
        assert!(
            picker.contains("gap: 8px"),
            "五个 44px 色块之间应为 8px 间距"
        );
    }

    /// **G3**：控件圆角统一走 6px 档，容器保持 12px；按钮、主题卡、
    /// 预览内嵌件与模态字号按 Fluent 几何锁定。
    #[test]
    fn g3_control_geometry_is_locked() {
        let block = |selector: &str| -> String {
            let start = INDEX_HTML
                .find(&format!("{selector} {{"))
                .unwrap_or_else(|| panic!("找不到样式块：{selector}"));
            let end = INDEX_HTML[start..]
                .find('}')
                .unwrap_or_else(|| panic!("样式块没有闭合：{selector}"));
            INDEX_HTML[start..start + end + 1].to_string()
        };

        assert!(
            INDEX_HTML.contains("--radius-card: 12px") && INDEX_HTML.contains("--radius-ctl: 6px"),
            "容器 12 / 控件 6 两档必须同时存在"
        );
        let button = block(".btn");
        assert!(
            button.contains("height: 32px") && button.contains("border-radius: var(--radius-ctl)"),
            "按钮必须是 32px 高、6px 圆角：{button}"
        );
        let tile = block(".theme-tile");
        assert!(
            tile.contains("border-radius: var(--radius-ctl)"),
            "主题磁贴必须走控件 6px 档：{tile}"
        );
        let preview = block(".theme-preview");
        assert!(
            preview.contains("border-radius: var(--radius-ctl)"),
            "预览图必须走控件 6px 档：{preview}"
        );
        let preview_inner = block(".theme-preview::after");
        assert!(
            preview_inner.contains("border-radius: 4px"),
            "预览内嵌卡片必须比外层小一档（4px）：{preview_inner}"
        );
        let seg = block(".seg");
        let seg_button = block(".seg button");
        assert!(
            seg.contains("border-radius: var(--radius-ctl)")
                && seg_button.contains("border-radius: var(--radius-ctl)"),
            "分段控件容器与按钮必须同走 6px 档"
        );
        let title = block(".modal-title");
        assert!(
            title.contains("font-size: 18px") && title.contains("line-height: 24px"),
            "模态标题必须是 18/24：{title}"
        );
        let text = block(".modal-text");
        assert!(
            text.contains("font-size: 14px")
                && text.contains("line-height: 20px")
                && text.contains("font-family: var(--font)"),
            "模态说明必须是 14/20 的 Text 字体：{text}"
        );
    }

    /// v2.3.2：光标语义按 WebView2 页面的通用做法锁定——内容区可点控件手型、
    /// 禁用箭头、可编辑文本 I 形、拖动柄 grab / grabbing；标题栏系统按钮是唯一例外。
    ///
    /// 开关单独盯死根因：`.track` / `.knob` 画在透明 input 之上，必须
    /// `pointer-events: none`，否则 input 上的 `cursor: pointer` 永远不生效。
    #[test]
    fn cursor_semantics_are_locked() {
        let block = |selector: &str| -> String {
            // 从行首匹配，避免 `.link` 命中 `.list .item .link` 这类更长的选择器。
            let start = INDEX_HTML
                .find(&format!("\n{selector} {{"))
                .unwrap_or_else(|| panic!("找不到样式块：{selector}"))
                + 1;
            let end = INDEX_HTML[start..]
                .find('}')
                .unwrap_or_else(|| panic!("样式块没有闭合：{selector}"));
            INDEX_HTML[start..start + end + 1].to_string()
        };
        let has = |selector: &str, decl: &str| {
            let rule = block(selector);
            assert!(rule.contains(decl), "{selector} 缺少 `{decl}`：{rule}");
        };

        // 开关：透明 input 是唯一命中目标，轨道 / 滑块对指针透明；禁用回落箭头。
        has(".switch input", "cursor: pointer");
        has(".switch .track, .switch .knob", "pointer-events: none");
        has(".switch input:disabled", "cursor: default");

        // 内容区可点控件一律手型。
        for selector in [
            ".btn",
            ".seg button",
            ".theme-tile",
            ".accent-swatch",
            "input.slider",
            ".path",
            ".link",
            ".update-pill",
            ".update-go",
            "select",
        ] {
            has(selector, "cursor: pointer");
        }

        // 禁用态一律回落系统箭头（含 CSS 覆盖了浏览器默认值的分段按钮）。
        for selector in [
            ".btn:disabled",
            ".seg button:disabled",
            "select:disabled",
        ] {
            has(selector, "cursor: default");
        }
        has(
            ".accent-picker[aria-disabled=\"true\"] .accent-swatch",
            "cursor: default",
        );

        // 文本可编辑与拖动柄各自的语义。
        has(".list .item .label.alias-editable", "cursor: text");
        has(".list .item .drag-handle", "cursor: grab");
        has(".list .item .drag-handle:active", "cursor: grabbing");

        // 标题栏系统按钮是唯一例外：保持 Win11 原生箭头。
        has(".win-btn", "cursor: default");
    }

    /// v1.20.0 / G2：托盘 / 小组件菜单的「主界面 / 设置」是显式跳转，
    /// 前端必须在 `forceNav` 时绕过 `navApplied` 一次性守卫。
    #[test]
    fn force_nav_bypasses_the_one_shot_guard() {
        assert!(
            INDEX_HTML.contains("state.openSection && (!navApplied || msg.forceNav)"),
            "forceNav 必须能绕过 navApplied，否则窗口已开时托盘「设置」不切页"
        );
        assert!(
            INDEX_HTML.contains("navApplied = true;\n        activateNav(state.openSection);"),
            "forceNav 仍应走 activateNav 的唯一入口"
        );
    }

    /// v1.18.0 / G1：「自定义」磁贴的预览圆点必须跟随当前强调色，
    /// 与色块共用 `--raw-*`，不能再写死橙色。
    #[test]
    fn custom_theme_dot_follows_current_accent() {
        // 初始 HTML 必须带属性，避免首帧闪一下默认蓝点
        assert!(
            INDEX_HTML.contains("class=\"theme-preview\" data-accent-dot=\"orange\""),
            "「自定义」磁贴首帧缺少 data-accent-dot"
        );
        for accent in ["orange", "pink", "green", "blue", "purple"] {
            let rule = format!(
                ".theme-preview[data-accent-dot=\"{accent}\"] {{ --pv-dot: var(--raw-{accent}); }}"
            );
            assert!(INDEX_HTML.contains(&rule), "缺少圆点跟随规则：{rule}");
        }
        // 切强调色时必须同步属性，而不是只改色块
        assert!(
            INDEX_HTML.contains("preview.dataset.accentDot = accent"),
            "applyUiTheme 没有把强调色写到磁贴预览上"
        );
    }

    /// v1.16.0 / G3：设置页搜索。输入框只在设置页左栏；Ctrl+F 聚焦；
    /// 无结果时左栏与内容区都有提示；过滤范围只到设置页四个分区。
    #[test]
    fn settings_search_is_wired() {
        assert!(INDEX_HTML.contains("id=\"settings-search-input\""));
        assert!(INDEX_HTML.contains("id=\"settings-search-empty-nav\""));
        assert!(INDEX_HTML.contains("id=\"settings-search-empty\""));
        assert!(INDEX_HTML.contains("data-i18n-placeholder=\"settings.search\""));
        assert!(INDEX_HTML.contains("\"settings.search.empty\": \"没有匹配的设置\""));
        assert!(INDEX_HTML.contains("\"settings.search.empty\": \"No matching settings\""));
        assert!(INDEX_HTML.contains("function applySearch()"));
        assert!(INDEX_HTML.contains("settingsSearchEl.addEventListener(\"input\", applySearch)"));
        // Ctrl+F 只在设置页拦截（功能页不抢浏览器的默认行为）
        assert!(INDEX_HTML.contains("e.key.toLowerCase() !== \"f\""));
        // 过滤对象锁死为设置页左栏四处；功能页三个分区不参与。
        // 注意是 `.nav`（div）而不是 `nav`（元素）：写错选择器会永远 0 命中。
        assert!(INDEX_HTML.contains("#nav-settings .nav button[data-group]"));
        assert!(!INDEX_HTML.contains("#nav-settings nav button[data-group]"));
        // 搜索输入必须压掉全局 input[type="text"] 的边框 / 背景，否则会套小框
        assert!(INDEX_HTML.contains(".settings-search input[type=\"text\"]"));
        assert!(INDEX_HTML.contains("section.querySelectorAll(\"h1, .sub, .group-title, .label, .desc, .theme-name\")"));
    }

    /// v1.16.0 / G4：六个分区各有「恢复默认设置」，关于没有；确认框与协议都在。
    #[test]
    fn section_reset_buttons_and_confirm_are_wired() {
        for g in [
            "group-appearance",
            "group-lyrics",
            "group-volume",
            "group-blacklist",
            "group-hotkeys",
            "group-general",
        ] {
            let needle = format!("class=\"btn\" data-reset=\"{g}\"");
            assert!(INDEX_HTML.contains(&needle), "缺少 {g} 的恢复按钮");
            let at = INDEX_HTML.find(&needle).expect("刚断言过");
            let end = at + INDEX_HTML[at..].find("</button>").expect("按钮没有闭合");
            assert!(
                !INDEX_HTML[at..end].contains("<svg"),
                "{g} 的恢复按钮不再带图标"
            );
        }
        assert!(
            !INDEX_HTML.contains("section-reset"),
            "旧的 .section-reset 紧凑样式已删除"
        );
        assert_eq!(
            INDEX_HTML.matches("querySelectorAll(\"[data-reset]\")").count(),
            2,
            "同步置灰与点击绑定都要用 data-reset"
        );
        assert!(!INDEX_HTML.contains("data-reset=\"group-about\""));
        assert!(INDEX_HTML.contains("id=\"reset-confirm\""));
        assert!(INDEX_HTML.contains("id=\"reset-ok\""));
        assert!(INDEX_HTML.contains("type: \"resetSection\""));
        assert!(INDEX_HTML.contains("state.atDefaults"));
        assert!(INDEX_HTML.contains("\"reset.msg.blacklist\""));
        assert!(INDEX_HTML.contains("\"reset.msg.general\""));
        // 双语
        assert!(INDEX_HTML.contains("\"common.reset\": \"恢复默认设置\""));
        assert!(INDEX_HTML.contains("\"common.reset\": \"Reset to defaults\""));
    }

    /// v1.16.0 / G5：关于页分组重排 + 检查更新入口。
    #[test]
    fn about_page_groups_and_update_check_are_wired() {
        for id in [
            "about-version",
            "open-repo",
            "open-repo-btn",
            "open-issues",
            "open-issues-btn",
            "check-update",
            "update-status",
            "update-notes",
            "update-notes-body",
        ] {
            assert!(INDEX_HTML.contains(&format!("id=\"{id}\"")), "缺少 {id}");
        }
        for action in ["openRepo", "openIssues", "openReleases"] {
            assert!(
                INDEX_HTML.contains(&format!("\"{action}\"")),
                "缺少动作 {action}"
            );
        }
        assert!(INDEX_HTML.contains("function checkForUpdates"));
        assert!(INDEX_HTML.contains("function compareVersion"));
        assert!(INDEX_HTML.contains("api.github.com/repos/Yi-One1/Barline/releases"));
        // 双语状态
        assert!(INDEX_HTML.contains("\"update.available\": \"发现新版本 v{version}\""));
        assert!(
            INDEX_HTML.contains("\"update.available\": \"New version v{version} is available\"")
        );
        // 关于页仍然没有恢复默认按钮
        assert!(!INDEX_HTML.contains("data-reset=\"group-about\""));
        // G5 验收：致谢整组删除
        assert!(!INDEX_HTML.contains("about.thanks"));
        assert!(!INDEX_HTML.contains("about.builtWith"));
        // G5 验收：行内垂直居中 + 行尾按钮贴最右
        assert!(INDEX_HTML.contains("align-items: center; gap: 8px; font-size: 14px"));
        assert!(INDEX_HTML.contains(".about-value .btn { margin-left: auto; }"));
        assert!(INDEX_HTML.contains(".about-status .btn { margin-left: auto; }"));
    }

    /// **作者统一为「毅One」**：关于页显示、Cargo 元数据、当前架构文档、
    /// Windows 资源与安装器必须一致；GitHub 账号 `Yi-One1` 只出现在仓库 URL，
    /// 不属于作者显示名，不能跟着替换。
    #[test]
    fn author_metadata_uses_yione_everywhere() {
        let at = INDEX_HTML
            .find("data-i18n=\"about.author\"")
            .expect("关于页缺少作者行");
        let start = INDEX_HTML[..at]
            .rfind("<div class=\"about-line\">")
            .unwrap_or(0);
        let end = INDEX_HTML[at..]
            .find("</div>")
            .map(|i| at + i)
            .unwrap_or(INDEX_HTML.len());
        let row = &INDEX_HTML[start..end];
        assert!(row.contains(">毅One<"), "关于页作者必须显示「毅One」：{row}");
        assert!(!row.contains("Yi-One1"), "关于页作者不能再用 GitHub 账号");

        let cargo = include_str!("../../Cargo.toml");
        assert!(
            cargo.contains("authors      = [\"毅One\"]"),
            "Cargo.toml 作者必须为毅One"
        );

        let arch = include_str!("../../docs/ARCHITECTURE.md");
        assert!(
            arch.contains("| 作者 | 毅One |"),
            "当前架构文档作者必须为毅One"
        );
        assert!(
            arch.contains("authors      = [\"毅One\"]"),
            "架构文档中的 Cargo 示例作者必须为毅One"
        );

        let rc = include_str!("../../assets/barline.rc");
        assert!(rc.contains("\"CompanyName\",      \"毅One\""));
        assert!(rc.contains("\"MIT License. 毅One.\""));
        let nsi = include_str!("../../installer/barline.nsi");
        assert!(nsi.contains("!define PUBLISHER \"毅One\""));
        assert!(nsi.contains("\"MIT License. 毅One.\""));
        assert!(include_str!("../../LICENSE").contains("Copyright (c) 2026 毅One"));
    }

    /// v1.16.0 / G6：安装版在设置页里下载、校验并静默安装；便携版只打开发布页。
    #[test]
    fn auto_update_ui_is_wired() {
        assert!(INDEX_HTML.contains("function canAutoInstall"));
        assert!(INDEX_HTML.contains("type: \"installUpdate\""));
        assert!(INDEX_HTML.contains("msg.type === \"updateState\""));
        assert!(INDEX_HTML.contains("\"Barline-v\" + version + \"-x64-setup.exe\""));
        assert!(INDEX_HTML.contains("setupUrl"));
        assert!(INDEX_HTML.contains("shaUrl"));
        // v1.17.0：优先用 GitHub 资产 digest，缺了才回退 .sha256
        assert!(INDEX_HTML.contains("latestRelease.digest || latestRelease.shaUrl"));
        assert!(INDEX_HTML.contains("digest: latestRelease.digest || \"\""));
        assert!(INDEX_HTML.contains("setup.digest"));
        assert!(INDEX_HTML.contains("state.installed"));
        assert!(INDEX_HTML.contains("\"update.install\": \"立即更新\""));
        assert!(INDEX_HTML.contains("\"update.install\": \"Install update\""));
        assert!(INDEX_HTML.contains("\"update.downloading\""));
        assert!(INDEX_HTML.contains("\"update.verifying\""));
        assert!(INDEX_HTML.contains("\"update.installing\""));
    }

    /// v1.16.0 / G6：安装包脚本必须保留「安装目录 → 注册表 → 静默重启」契约。
    #[test]
    fn installer_script_contract() {
        let nsi = include_str!("../../installer/barline.nsi");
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
        // v1.17.0：最后一步可选创建桌面快捷方式，默认勾选，名字为中英文名。
        assert!(nsi.contains("创建桌面快捷方式"));
        assert!(nsi.contains("!define DESKTOP_LNK \"曲栏Barline.lnk\""));
        assert!(nsi.contains("${NSD_SetState} $DesktopShortcutCheckbox ${BST_CHECKED}"));
        assert!(nsi.contains("CreateShortcut \"$DESKTOP\\${DESKTOP_LNK}\""));
        assert!(nsi.contains("Delete \"$DESKTOP\\${DESKTOP_LNK}\""));
        assert!(nsi.contains("SetShellVarContext current"));
        // v2.0.0（G2）：config.json 搬到 $INSTDIR，卸载时与 data 一起问一次是否保留。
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
        // v2.0.0（G3）：更新包落在 $INSTDIR\temp，安装时尽力清掉旧包。
        assert!(
            nsi.contains(r#"RMDir /r "$INSTDIR\temp""#),
            "安装时必须尝试清理旧更新包目录"
        );
        // NSIS 3 需要 UTF-8 BOM 才能正确读中文。
        let raw = include_bytes!("../../installer/barline.nsi");
        assert!(raw.starts_with(&[0xEF, 0xBB, 0xBF]), "barline.nsi 缺少 UTF-8 BOM");
    }

    /// v2.5.0：打包链输出带架构的 setup 与根目录三文件的便携 zip。
    #[test]
    fn package_names_and_portable_zip_contract() {
        let nsi = include_str!("../../installer/barline.nsi");
        assert!(nsi.contains("曲栏Barline-v${VERSION}-${ARCH}-setup.exe"));
        assert!(!nsi.contains("曲栏Barline-v${VERSION}-setup.exe"));

        let build = include_str!("../../scripts/build.ps1");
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

        let readme = include_str!("../../installer/portable-README.txt");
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
            package_version(include_str!("../../Cargo.toml")).as_deref(),
            Some(version),
            "Cargo.toml 的 [package] version 与编译期版本不一致"
        );
        assert_eq!(
            lock_barline_version(include_str!("../../Cargo.lock")).as_deref(),
            Some(version),
            "Cargo.lock 里 barline 包的 version 与 Cargo.toml 不一致"
        );

        let rc = include_str!("../../assets/barline.rc");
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

        let nsi = include_str!("../../installer/barline.nsi");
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

    /// v1.16.0 / G5 验收（启动器由 bat 换成 PowerShell 后仍适用）：预览要边构建边显示运行日志。
    #[test]
    fn preview_launcher_streams_runtime_log() {
        let ps1 = include_str!("../../1. 一键启动预览.ps1");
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
        // G4：程序退出（含被下一次启动关闭）后脚本必须返回，窗口才会自动关闭。
        assert!(
            ps1.contains("barline.log") && !ps1.contains("-Wait"),
            "预览启动器要用轮询跟日志，不能用阻塞式 -Wait"
        );

        // G6：预览模式要附着到父控制台；窗口关闭时收到 CTRL_CLOSE_EVENT，进程随之退出。
        let main_rs = include_str!("../../src/main.rs");
        assert!(main_rs.contains("BARLINE_PREVIEW"));
        assert!(main_rs.contains("AttachConsole"));
        assert!(main_rs.contains("ATTACH_PARENT_PROCESS"));
    }

    /// 启动器必须是「UTF-8 带 BOM + CRLF」：BOM 让 5.1 也能正确解中文（被 5.1 打开时负责转交 pwsh 7）。
    #[test]
    fn preview_launcher_uses_utf8_bom_and_crlf() {
        let raw = include_bytes!("../../1. 一键启动预览.ps1");
        assert!(
            raw.starts_with(&[0xEF, 0xBB, 0xBF]),
            "启动器缺 UTF-8 BOM：没有它 PowerShell 5.1 会把中文按 GBK 解码"
        );
        let lf = raw.iter().filter(|b| **b == b'\n').count();
        let cr = raw.iter().filter(|b| **b == b'\r').count();
        assert!(lf > 0, "启动器不能为空");
        assert_eq!(lf, cr, "启动器存在 LF-only 行");
    }

    /// v1.9.0（G7）：七个分组（原六组 + `group-blacklist`）都必须存在。
    /// 原名 `html_has_all_six_groups` 随 G7 分区并入扩成七组（断言只增不减）。
    #[test]
    fn html_has_all_seven_groups() {
        for key in [
            "group-appearance",
            "group-lyrics",
            "group-volume",
            "group-blacklist",
            "group-hotkeys",
            "group-general",
            "group-about",
        ] {
            assert!(INDEX_HTML.contains(key), "缺少分组 {key}");
        }
    }

    /// 契约回归（v1.1.22）：「外观-悬停背景」下拉必须「透明」在前、「半透明」在后，
    /// 与「常规背景」(`#bg-idle-mode`) 的次序保持一致。
    ///
    /// 取值走 `option.value`，所以次序纯属观感——但正因为没人会因为功能报错而发现它，
    /// 才需要这条测试钉住，防止以后被顺手改回去。
    #[test]
    fn hover_bg_select_lists_transparent_first() {
        let start = INDEX_HTML
            .find("data-seg=\"bg-mode\"")
            .expect("找不到悬停背景分段控件");
        let block = &INDEX_HTML[start..];
        let end = block.find("</div>").expect("找不到悬停背景控件结尾");
        let buttons = &block[..end];

        let transparent = buttons
            .find("data-value=\"transparent\"")
            .expect("悬停背景缺 transparent 选项");
        let translucent = buttons
            .find("data-value=\"translucent\"")
            .expect("悬停背景缺 translucent 选项");
        assert!(
            transparent < translucent,
            "悬停背景顺序反了：应在「半透明」之前放「透明」"
        );

        // 常规背景本来就是这个次序，一起钉住，避免只改一边改出不一致
        let idle_start = INDEX_HTML
            .find("data-seg=\"bg-idle-mode\"")
            .expect("找不到常规背景分段控件");
        let idle_block = &INDEX_HTML[idle_start..];
        let idle_end = idle_block
            .find("</div>")
            .expect("找不到常规背景控件结尾");
        let idle_buttons = &idle_block[..idle_end];
        let idle_transparent = idle_buttons
            .find("data-value=\"transparent\"")
            .expect("常规背景缺 transparent 选项");
        let idle_translucent = idle_buttons
            .find("data-value=\"translucent\"")
            .expect("常规背景缺 translucent 选项");
        assert!(
            idle_transparent < idle_translucent,
            "常规背景下拉顺序反了：应在「半透明」之前放「透明」"
        );
    }

    /// 契约回归（v1.2.3 / G4）：快捷键体系三件套必须在页面里落地——
    /// ①「录制」已改名「更改」；②每行有 ↺ 单行恢复默认按钮；③前端确实接了
    /// `hotkeys.reset.<action>` 这条配置路径。
    ///
    /// 改名那条是硬要求：`录制` / `Record` 一个都不许再出现（含 i18n 字典）。
    #[test]
    fn hotkey_ui_uses_change_and_per_row_reset() {
        // ① 单行恢复默认：图标 + i18n 键 + 配置路径
        assert!(INDEX_HTML.contains("↺"), "缺少单行恢复默认的 ↺ 图标");
        assert!(
            INDEX_HTML.contains("hotkeys.reset_one"),
            "缺少 hotkeys.reset_one 词条/引用"
        );
        assert!(
            INDEX_HTML.contains("hotkeys.reset."),
            "前端没有拼出 hotkeys.reset.<action> 配置路径"
        );
        assert!(
            INDEX_HTML.contains("btn icon"),
            "↺ 按钮应使用 class=\"btn icon\"（不影响 .btn 本体）"
        );

        // ② 「录制」改名「更改」：中英都不许残留
        for gone in ["\"hotkeys.record\": \"录制\"", "\"hotkeys.record\": \"Record\"", "「录制」"] {
            assert!(
                !INDEX_HTML.contains(gone),
                "「录制」未改名干净，仍存在：{gone}"
            );
        }
        assert!(
            INDEX_HTML.contains("\"hotkeys.record\": \"更改\""),
            "中文按钮文案应为「更改」"
        );
        assert!(
            INDEX_HTML.contains("\"hotkeys.record\": \"Change\""),
            "英文按钮文案应为 Change"
        );
    }

    /// 契约回归（v1.2.2 / G3）：「界面缩放」整项已删除，页面里不许再出现任何痕迹。
    ///
    /// `ui_scale` 曾经是**死配置**（渲染层与布局层从未读取），删除后若有人
    /// "顺手加回来"，控件、i18n 词条、`bind` 调用会一起复活并再次误导用户。
    /// 这里逐个关键字扫一遍，中英标签都查。
    #[test]
    fn ui_scale_widget_is_gone() {
        for needle in [
            "id=\"ui-scale\"",
            "appearance.ui_scale",
            "界面缩放",
            "UI scale",
            "appearance.scale",
        ] {
            assert!(
                !INDEX_HTML.contains(needle),
                "设置页仍残留已删除的「界面缩放」痕迹：{needle}"
            );
        }
        // 反向确认没有把整块外观设置删坏：相邻的两个 row 必须还在
        for keep in [
            "data-seg=\"bg-mode\"",
            "data-seg=\"bg-idle-mode\"",
            "id=\"monitor\"",
        ] {
            assert!(INDEX_HTML.contains(keep), "误删了外观设置里的 {keep}");
        }
    }

    /// 契约回归（v1.1.22）：「开机自启」已改名为「开机自启动」，设置页不得有残留。
    ///
    /// 注意「开机自启动」本身包含「开机自启」子串，所以逐处命中后要求后一个字符必须是
    /// 「动」，否则就是漏改的老文案（含 `general.sub` 那句副标题）。
    #[test]
    fn autostart_label_uses_full_name() {
        const SHORT: &str = "开机自启";

        assert!(
            INDEX_HTML.contains("开机自启动</div>"),
            "general.autostart 的标签文案应为「开机自启动」"
        );

        let mut cursor = 0usize;
        while let Some(pos) = INDEX_HTML[cursor..].find(SHORT) {
            let at = cursor + pos;
            let next = INDEX_HTML[at + SHORT.len()..].chars().next();
            assert_eq!(
                next,
                Some('动'),
                "发现未改名的「开机自启」（字节位置 {at}），应为「开机自启动」"
            );
            // 跳过整个命中片段：中文 3 字节/字，+1 会切在字符中间，`find` 的切片会 panic
            cursor = at + SHORT.len();
        }
    }

    /// 契约回归（v1.8.0 / R2）：歌词磁盘缓存卡片的三条纪律。
    ///
    /// ① **JS 不拼路径**：页面里不许出现 `"lyrics-cache"` 这个**完整字符串字面量**
    ///    （元素 id 是 `lyrics-cache-dir` 之类，语义是 DOM 锚点，不是路径片段）；
    /// ② **动态占用文本不许带 `data-i18n`**：否则 `render()` 会把它打回
    ///    `当前占用 {size} · {files} 个文件` 模板串；
    /// ③ **零轮询**：统计只在用户进入通用分区时那一次，页面里除 toast 之外
    ///    不许有任何超时 / 间隔定时器。
    /// v1.19.0（需求 10）：歌词磁盘缓存卡片**并入「通用-数据目录」卡片**。
    ///
    /// 断言三条，都在整段 section 切片上做：
    /// ① `#lyrics-cache-dir` / `#lyrics-cache-clear` 出现在 `group-general` 分区里；
    /// ② 它们**不在** `group-lyrics` 分区里（否则等于没搬，只是复制了一份）；
    /// ③ 页面里不再有独立的缓存卡片组（`<h2 data-i18n="lyrics.cache">` 那种标题）。
    #[test]
    fn cache_card_is_merged_into_the_general_storage_card() {
        let general = section_of(INDEX_HTML, "group-general");
        let lyrics = section_of(INDEX_HTML, "group-lyrics");
        for anchor in ["lyrics-cache-dir", "lyrics-cache-usage", "lyrics-cache-clear"] {
            assert!(
                general.contains(&format!("id=\"{anchor}\"")),
                "通用分区里缺缓存锚点 #{anchor}"
            );
            assert!(
                !lyrics.contains(&format!("id=\"{anchor}\"")),
                "歌词分区里仍有 #{anchor}：缓存卡片没有真正搬走"
            );
        }
        assert!(
            !INDEX_HTML.contains("id=\"lyrics-cache-card\""),
            "旧的独立缓存卡片容器应整体删除，而不是留在歌词分区"
        );
        // 数据目录与缓存在同一张卡里：两个锚点之间不许出现 </div></div> 级别的收尾
        // （用「同一段 section 内且顺序正确」近似表达，避免脆弱的标签配对解析）
        let dir_at = general.find("id=\"storage-dir\"").expect("缺数据目录锚点");
        let cache_at = general
            .find("id=\"lyrics-cache-dir\"")
            .expect("缺缓存路径锚点");
        assert!(
            dir_at < cache_at,
            "顺序应为「数据目录在上、缓存信息在下」"
        );
    }

    /// **v2.4.0**：「歌词磁盘缓存」+「缓存位置」合并为「缓存占用」。
    ///
    /// ① 标题与说明词条：小字必须同时讲清「当前占用 / 存了什么 / 多久过期 /
    ///    多大自动清」，动态占用仍走不带 `data-i18n` 的 `#lyrics-cache-usage`；
    /// ② 右侧只留一个「清空」按钮，`#lyrics-cache-open` 已删除；路径仍可点开；
    /// ③ 清空确认走应用内居中弹窗（`.modal-backdrop`），不再用 `window.confirm`。
    #[test]
    fn cache_usage_row_merges_path_and_has_one_clear_button() {
        let general = section_of(INDEX_HTML, "group-general");
        assert!(
            general.contains("data-i18n=\"lyrics.cache\">缓存占用"),
            "合并后的标题必须是「缓存占用」"
        );
        assert!(
            !INDEX_HTML.contains("id=\"lyrics-cache-open\""),
            "「打开文件夹」按钮必须删除（路径本身可点开）"
        );
        assert!(
            !INDEX_HTML.contains("lyrics.cache.open.hint"),
            "「打开文件夹」词条应一起删除"
        );
        assert!(
            general.contains("id=\"lyrics-cache-dir\""),
            "路径锚点必须保留：点路径仍是打开缓存目录的唯一入口"
        );
        // 动态占用文本不许挂 data-i18n，否则 render() 会打回模板串
        let usage_at = general.find("id=\"lyrics-cache-usage\"").expect("缺占用量锚点");
        let tag_start = general[..usage_at].rfind('<').expect("找不到占用元素的起始标签");
        let tag_end = usage_at + general[usage_at..].find('>').expect("占用元素没有闭合 >");
        let tag = &general[tag_start..=tag_end];
        assert!(!tag.contains("data-i18n"), "占用数字必须由 JS 填，不能挂词条");

        // 小字覆盖四件事：当前占用 / 存了什么 / 30 天 / 5 MB
        for needle in ["当前占用 {size}", "「查不到」记录", "30 天", "5 MB"] {
            assert!(INDEX_HTML.contains(needle), "缓存说明缺信息：{needle}");
        }
        for needle in ["Currently using {size}", "30 days", "5 MB"] {
            assert!(INDEX_HTML.contains(needle), "英文缓存说明缺信息：{needle}");
        }

        // 清空确认：应用内居中弹窗，不是 window.confirm
        assert!(
            INDEX_HTML.contains("id=\"lyrics-cache-confirm\""),
            "缺清空缓存的居中确认弹窗"
        );
        assert!(
            INDEX_HTML.contains("class=\"modal-backdrop\" id=\"lyrics-cache-confirm\""),
            "确认弹窗必须复用居中的 .modal-backdrop"
        );
        assert!(
            !INDEX_HTML.contains("confirm(t(\"lyrics.cache.clear.confirm\"))"),
            "清空缓存不许再用 window.confirm（它会贴在页面顶部）"
        );
        assert!(
            INDEX_HTML.contains("openCacheConfirm"),
            "清空按钮必须接到应用内确认框"
        );
    }

    /// **v2.4.0**：长歌词滚动设置项已删除，行为固定开启。
    ///
    /// 控件、词条、`bind` 调用、配置键任一个复活都会让用户以为还能关。
    /// 反向确认相邻的歌词开关没有被误删。
    #[test]
    fn lyrics_scroll_setting_is_gone_and_locked_on() {
        for needle in [
            "id=\"lyrics-scroll\"",
            "lyrics.scroll",
            "长歌词滚动",
            "Scroll long lines",
            "lyrics-scroll",
        ] {
            assert!(
                !INDEX_HTML.contains(needle),
                "设置页仍残留已删除的「长歌词滚动」痕迹：{needle}"
            );
        }
        for keep in ["id=\"lyrics-sweep\"", "id=\"lyrics-online\"", "id=\"lyrics-writeback\""] {
            assert!(INDEX_HTML.contains(keep), "误删了歌词页的 {keep}");
        }
    }

    /// v1.19.0（需求 9）：本地歌词默认目录（`<exe 同级>\lyrics`）在设置页可见、可打开，
    /// 且路径由 Rust 下发（`state.lyricsDir`），JS 不拼路径。
    /// v1.19.0（需求 8）：标题栏「新版本 vX.Y.Z」胶囊 +「更新」按钮 + 后台检查。
    ///
    /// 四件事一起锁：① 位置（版本号右侧、拖动区之前）；② 默认隐藏；
    /// ③ 两个拖动处理器都跳过 `.titlebar-update`（否则点按钮 = 拖窗口）；
    /// ④ 自动检查是「10 分钟节流 + 成功才写时间戳」，且没有定时器。
    #[test]
    fn titlebar_update_pill_and_auto_check_contract() {
        // ① 版本号 → 胶囊 → 拖动区，顺序即「版本号右侧、在拖动条之前」
        let version_at = INDEX_HTML.find("id=\"titlebar-version\"").expect("缺版本号");
        let pill_at = INDEX_HTML.find("id=\"titlebar-update\"").expect("缺标题栏更新块");
        let drag_at = INDEX_HTML.find("class=\"titlebar-drag\"").expect("缺拖动区");
        assert!(version_at < pill_at && pill_at < drag_at, "胶囊必须在版本号右侧");
        // ② 默认隐藏，只有发现新版本才显示
        assert!(
            INDEX_HTML.contains("id=\"titlebar-update\" hidden"),
            "胶囊块默认必须 hidden"
        );
        for id in ["titlebar-update-pill", "titlebar-update-btn"] {
            assert!(INDEX_HTML.contains(&format!("id=\"{id}\"")), "缺少 #{id}");
        }
        // ③ 拖动区外：mousedown 与 dblclick 两个处理器都要跳过
        assert!(
            INDEX_HTML.matches("closest(\".titlebar-update\")").count() >= 2,
            "标题栏拖动 / 双击处理器必须都跳过 .titlebar-update"
        );
        // ④ 中英词条（胶囊是动态文本，词条供 JS 用，不挂 data-i18n）
        for (key, zh, en) in [
            ("update.pill", "新版本 v{version}", "New version v{version}"),
            ("update.go", "更新", "Update"),
        ] {
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{zh}\"")),
                "zh 缺词条 {key}"
            );
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{en}\"")),
                "en 缺词条 {key}"
            );
        }
        assert!(
            INDEX_HTML.contains("data-i18n=\"update.go\""),
            "「更新」按钮必须走 i18n"
        );
        // ⑤ 节流口径：10 分钟、成功才写、键名固定
        assert!(
            INDEX_HTML.contains("const UPDATE_CHECK_INTERVAL_MS = 10 * 60 * 1000;"),
            "节流必须是 10 分钟"
        );
        assert!(
            INDEX_HTML.contains("const UPDATE_CHECK_KEY = \"barline.update.last_check_at\";"),
            "缺节流时间戳键"
        );
        // 失败重试退避：不写 10 分钟时间戳，但 60 秒内不再重打 API（state 推送会反复调）
        assert!(
            INDEX_HTML.contains("const UPDATE_CHECK_RETRY_MS = 60 * 1000;"),
            "缺失败重试退避"
        );
        assert!(
            INDEX_HTML.contains("updateAutoCheckAttemptAt"),
            "缺重试闸门变量"
        );
        // markUpdateChecked 只在 fetchLatestRelease 成功解析后调用一次
        let fetch_fn = INDEX_HTML
            .find("async function fetchLatestRelease()")
            .expect("缺共享的拉取函数");
        let auto_fn = INDEX_HTML
            .find("async function autoCheckForUpdates()")
            .expect("缺后台检查函数");
        let fetch_body = &INDEX_HTML[fetch_fn..auto_fn];
        assert!(
            fetch_body.contains("markUpdateChecked();"),
            "成功检查必须在 fetchLatestRelease 里写时间戳"
        );
        // ⑥ 触发点：窗口打开（state 分支）+ 聚焦 + 可见性恢复
        assert!(
            INDEX_HTML.contains("window.addEventListener(\"focus\", autoCheckForUpdates)"),
            "缺窗口聚焦触发"
        );
        assert!(
            INDEX_HTML.matches("autoCheckForUpdates();").count() >= 2,
            "缺「窗口打开 / 可见性恢复」处的调用"
        );
        // ⑦ 静默失败：后台分支 catch 里不许改 updateCheckState
        let catch_body = &INDEX_HTML[auto_fn..];
        let catch_at = catch_body.find("} catch (_) {").expect("后台检查缺 catch");
        let finally_at = catch_body.find("} finally {").expect("缺 finally");
        assert!(
            !catch_body[catch_at..finally_at].contains("updateCheckState ="),
            "后台检查失败不许覆盖状态（保持静默）"
        );
    }

    /// v2.0.0：歌词目录列表由 Rust 下发的 `state.lyricsDirs` 渲染，前端不拼路径。
    #[test]
    fn lyrics_dirs_list_is_wired_to_state() {
        assert!(
            INDEX_HTML.contains("renderDirs(state.lyricsDirs)"),
            "列表必须读 Rust 下发的 lyricsDirs"
        );
        assert!(
            INDEX_HTML.contains("state.lyricsDirs"),
            "前端没有读取 Rust 下发的 lyricsDirs"
        );
        assert!(
            INDEX_HTML.contains("\"openLyricsDir:\""),
            "缺打开目录的动作绑定"
        );
        assert!(
            INDEX_HTML.contains("\"browseLyricsDir:\""),
            "缺更改目录的动作绑定"
        );
        assert!(
            INDEX_HTML.contains("\"lyrics.dirs_remove\""),
            "缺删除本地目录的 set 键"
        );
        assert!(
            INDEX_HTML.contains("\"lyrics.download_reset\""),
            "缺下载目录「恢复默认」的 set 键"
        );
        // 两类标签都必须有，否则用户分不清哪个目录会被程序写入
        assert!(INDEX_HTML.contains("lyrics.dirs.local"), "缺「本地」标签文案");
        assert!(
            INDEX_HTML.contains("lyrics.dirs.download"),
            "缺「下载」标签文案"
        );
        // 旧的单行「默认目录」已并入列表，不许再出现
        assert!(
            !INDEX_HTML.contains("lyrics-default-dir"),
            "旧默认目录行必须删除（下载目录已在列表里）"
        );
    }

    /// v2.0.0（G5）：目录拖拽排序必须是真接线——指针事件、捕获、落点提示、
    /// `lyrics.dirs_reorder` 键一个都不能少，文案不许再写「即将可用」。
    #[test]
    fn lyrics_dirs_drag_is_wired() {
        for needle in [
            "\"lyrics.dirs_reorder\"",
            "setPointerCapture",
            "pointermove",
            "lostpointercapture",
            "drop-line",
            "dataset.dirPath",
        ] {
            assert!(
                INDEX_HTML.contains(needle),
                "拖拽排序缺契约：{needle}"
            );
        }
        assert!(
            !INDEX_HTML.contains("即将可用"),
            "中文文案还在说「即将可用」"
        );
        assert!(
            !INDEX_HTML.contains("coming soon"),
            "英文文案还在说 coming soon"
        );
    }

    /// G5 返工（用户验收）：拖拽手柄必须够大够清楚；所有胶囊标签必须双向居中。
    /// 锁三件事：① 手柄 20×22 + CSS 六点握把，不再靠小号 "⋮⋮" 字形；
    /// ② badge / dir-tag / update-pill 统一 inline-flex + 双向居中 + UI 字体；
    /// ③ 胶囊高度固定，不再用 line-height 撑（中文回退字体基线会偏）。
    #[test]
    fn drag_handle_and_pill_labels_are_centered() {
        let block = |selector: &str| -> &str {
            let start = INDEX_HTML
                .find(&format!("{selector} {{"))
                .unwrap_or_else(|| panic!("缺样式：{selector}"));
            let end = INDEX_HTML[start..]
                .find('}')
                .map(|i| start + i)
                .expect("样式块未闭合");
            &INDEX_HTML[start..end]
        };

        // ① 手柄：20×22 命中区 + CSS 画的六点握把
        let handle = block(".list .item .drag-handle");
        for needle in ["width: 20px", "height: 22px", "display: inline-flex"] {
            assert!(handle.contains(needle), "拖拽手柄样式缺：{needle}\n{handle}");
        }
        for needle in [
            ".list .item .drag-handle::before",
            "radial-gradient(circle at 2px 2px",
            "background-size: 4px 4px",
        ] {
            assert!(
                INDEX_HTML.contains(needle),
                "拖拽手柄缺六点握把契约：{needle}"
            );
        }
        assert!(
            !INDEX_HTML.contains("handle.textContent = \"⋮⋮\""),
            "手柄不应再塞小号 ⋮⋮ 文字（改由 CSS 画点）"
        );

        // ② 三个胶囊：固定高度 + flex 双向居中 + UI 字体 + line-height:1
        //    + 亚像素光学补偿（12px Small 的中文墨迹中心比盒中心低 0.5~1px；
        //      统一用 1px 下内边距上移 0.5px，dir-tag 同时回到水平对称）
        for (selector, height, padding) in [
            (
                ".list .item .item-title .badge",
                "height: 18px",
                "padding: 0 7px 1px;",
            ),
            (
                ".list .item .dir-tag",
                "height: 18px",
                "padding: 0 7px 1px;",
            ),
            (
                ".update-pill",
                "height: 20px",
                "padding: 0 7.5px 1px 8.5px;",
            ),
        ] {
            let css = block(selector);
            for needle in [
                "display: inline-flex",
                "align-items: center",
                "justify-content: center",
                "font-family: var(--font-small)",
                "line-height: 1;",
                height,
                padding,
            ] {
                assert!(
                    css.contains(needle),
                    "{selector} 胶囊样式缺：{needle}\n{css}"
                );
            }
        }
    }

    #[test]
    fn lyrics_cache_card_follows_r2_contract() {
        assert!(
            !INDEX_HTML.contains("\"lyrics-cache\""),
            "页面里出现了 \"lyrics-cache\" 字面量：路径必须由 Rust 下发，JS 不拼"
        );
        assert!(
            INDEX_HTML.contains("id=\"lyrics-cache-dir\""),
            "缺缓存路径锚点"
        );
        assert!(
            INDEX_HTML.contains("id=\"lyrics-cache-usage\""),
            "缺缓存占用锚点"
        );
        // ② 两个锚点都必须是「无 data-i18n」的纯 JS 填充元素
        for anchor in ["lyrics-cache-dir", "lyrics-cache-usage"] {
            let tag = tag_of(INDEX_HTML, anchor);
            assert!(
                !tag.contains("data-i18n"),
                "#{anchor} 的标签带了 data-i18n，动态文本会被 render() 打回模板串：{tag}"
            );
        }
        // ③ 统计相关代码零定时器（`toast` 的自动隐藏与本特性无关）
        assert_eq!(
            INDEX_HTML.matches("setInterval").count(),
            0,
            "页面里不许有 setInterval"
        );
        assert_eq!(
            INDEX_HTML.matches("setTimeout").count(),
            1,
            "只允许 toast 的那一处 setTimeout"
        );
        // 统计动作名必须与 Rust 侧一致（`run_settings_action` 的分支字面量）
        assert!(
            INDEX_HTML.contains("\"lyricsCacheStats\""),
            "缺少 lyricsCacheStats 动作"
        );
        assert!(
            INDEX_HTML.contains("\"openLyricsCacheDir\""),
            "缺少 openLyricsCacheDir 动作"
        );
    }

    /// 契约回归（v1.22.0）：三个页级总开关行下**不再挂说明小字**。
    ///
    /// 用户要求删除「显示歌词 / 音量调节 / 媒体筛选」三处 desc（开关语义已足够直白），
    /// 这里同时锁住：静态标签、zh/en 字典里都不能再出现这些 key 或旧文案。
    #[test]
    fn master_switches_have_no_description() {
        for key in [
            "lyrics.enabled.desc",
            "volume.wheel.desc",
            "filter.enabled.desc",
        ] {
            assert!(
                !INDEX_HTML.contains(&format!("\"{key}\"")),
                "总开关不该再有说明词条：{key}"
            );
        }
        for text in [
            "关闭后不再显示歌词行",
            "仅指针悬停",
            "关闭时不筛选任何应用",
            "Turning this off hides the lyric line",
            "Only while the pointer is over the widget",
            "When off, nothing is filtered",
        ] {
            assert!(!INDEX_HTML.contains(text), "总开关旧说明仍在：{text}");
        }
        for id in ["lyrics-enabled", "wheel-enabled", "filter-enabled"] {
            assert!(
                INDEX_HTML.contains(&format!("id=\"{id}\"")),
                "总开关本体被误删：{id}"
            );
        }
    }

    // ------------------------------------------------ v1.9.0（G7）黑名单分区

    /// **托盘 / 小组件点击行为**：三条设置都是两档分段选择，且**不带小字说明**。
    ///
    /// ① 控件分别为 `tray-single-click` / `tray-double-click` /
    ///    `widget-double-click`，各恰好两个 `data-value`（`none` / `open_app`）；
    /// ② `setSegValue` / `bindSeg` 与配置路径逐字符一致；
    /// ③ 中英词条齐全；旧 `double-click` 三档与 `general.dblclick.*` 不残留；
    /// ④ 三行都不许带定时器（页面唯一的 `setTimeout` 属于 toast）。
    #[test]
    fn click_behaviour_rows_are_two_state_segs_without_descriptions() {
        let rows = [
            ("tray-single-click", "tray_single_click"),
            ("tray-double-click", "tray_double_click"),
            ("widget-double-click", "widget_double_click"),
        ];
        for (seg, config) in rows {
            let needle = format!("data-seg=\"{seg}\"");
            let at = INDEX_HTML
                .find(&needle)
                .unwrap_or_else(|| panic!("设置页缺少 {needle}"));
            let row_start = INDEX_HTML[..at].rfind("<div class=\"row\">").unwrap_or(0);
            let next_row = INDEX_HTML[at..].find("<div class=\"row\">").map(|o| at + o);
            let next_group = INDEX_HTML[at..]
                .find("<div class=\"group\">")
                .map(|o| at + o);
            let row_end = next_row
                .into_iter()
                .chain(next_group)
                .min()
                .unwrap_or(INDEX_HTML.len());
            let row = &INDEX_HTML[row_start..row_end];

            for v in ["none", "open_app"] {
                assert!(
                    row.contains(&format!("data-value=\"{v}\"")),
                    "{seg} 缺少 data-value=\"{v}\""
                );
            }
            assert_eq!(row.matches("data-value=").count(), 2, "{seg} 只允许两档");
            assert!(row.contains("class=\"seg\""), "{seg} 必须用分段选择");
            assert!(
                !row.contains("class=\"desc\""),
                "{seg} 按需求不得增加小字说明"
            );
            assert!(
                !row.contains("setTimeout") && !row.contains("setInterval"),
                "{seg} 不得引入定时器"
            );

            assert!(
                INDEX_HTML.contains(&format!(
                    "setSegValue(\"{seg}\", c.general.{config})"
                )),
                "render() 必须按配置回填 {seg}"
            );
            assert!(
                INDEX_HTML.contains(&format!(
                    "bindSeg(\"{seg}\", \"general.{config}\", \"str\")"
                )),
                "{seg} 必须用 bindSeg(..., \"str\") 绑定"
            );
        }

        for key in [
            "\"general.tray_single_click\"",
            "\"general.tray_double_click\"",
            "\"general.widget_double_click\"",
            "\"general.click.none\"",
            "\"general.click.open_app\"",
        ] {
            assert!(INDEX_HTML.contains(key), "缺点击行为词条 {key}");
        }
        assert!(INDEX_HTML.contains("Left-click tray icon"), "缺英文托盘单击标签");
        assert!(INDEX_HTML.contains("Double-click tray icon"), "缺英文托盘双击标签");
        assert!(INDEX_HTML.contains("Double-click the widget"), "缺英文小组件双击标签");
        assert!(INDEX_HTML.contains("Open app"), "缺英文「打开软件界面」词条");

        for dead in [
            "data-seg=\"double-click\"",
            "general.dblclick",
            "general.double_click",
        ] {
            assert!(
                !INDEX_HTML.contains(dead),
                "{dead} 已随本次改造删除，不许残留在页面里"
            );
        }
    }

    /// **v1.19.0 / G4 需求 12 + 13**：通用页「启动时最小化」在位，
    /// 「显示小组件」整行删除（小组件常显）。
    #[test]
    fn start_minimized_row_exists_and_widget_toggle_is_gone() {
        let at = INDEX_HTML
            .find("id=\"start-minimized\"")
            .expect("设置页缺少 #start-minimized");
        let row_start = INDEX_HTML[..at].rfind("<div class=\"row\">").unwrap_or(0);
        let row_end = INDEX_HTML[at..]
            .find("<div class=\"row\">")
            .map(|o| at + o)
            .unwrap_or(INDEX_HTML.len());
        let row = &INDEX_HTML[row_start..row_end];
        assert!(
            row.contains("class=\"switch\"") && row.contains("type=\"checkbox\""),
            "启动时最小化必须是开关（与开机自启动同款）"
        );
        assert!(
            row.contains("class=\"desc\""),
            "开关要说明「只在开机自启动时生效」"
        );
        assert!(
            INDEX_HTML.contains("bind(\"start-minimized\", \"general.start_minimized\", \"bool\")"),
            "必须用 bind(..., \"bool\") 绑定"
        );
        assert!(
            INDEX_HTML.contains("document.getElementById(\"start-minimized\").checked"),
            "render() 必须回填开关"
        );
        for key in [
            "\"general.start_minimized\"",
            "\"general.start_minimized.desc\"",
        ] {
            assert!(INDEX_HTML.contains(key), "缺词条 {key}");
        }

        // 显示小组件：id / 配置路径 / 取反写法 全删
        for dead in [
            "widget-visible",
            "general.widget_hidden",
            "\"general.widget\"",
            "\"hk.toggle_widget\"",
        ] {
            assert!(
                !INDEX_HTML.contains(dead),
                "{dead} 已随「小组件常显」删除（G4 需求 13）"
            );
        }
    }

    /// **v1.19.0 / G4 需求 13**：快捷键页只剩 5 行（`Ctrl+Alt+H` 随「显示小组件」删除）。
    #[test]
    fn hotkey_page_lists_five_actions() {
        assert!(
            INDEX_HTML.contains(
                "const ACTIONS = [\"play_pause\", \"prev\", \"next\", \"toggle_lyrics\", \"mute\"];"
            ),
            "快捷键页动作表必须恰好 5 项"
        );
        assert!(
            !INDEX_HTML.contains("toggle_widget"),
            "toggle_widget 不许残留在页面脚本 / 词条里"
        );
    }

    /// G7 契约一：黑名单分区的 7 个关键 id 必须存在，且配置路径三条都在页面里。
    #[test]
    fn blacklist_section_ids_and_paths_exist() {
        // v1.13.0：两张名单卡已合并进切换控件（名单相关的 id 由
        // `filter_mode_switch_ids_paths_and_keys_exist` 负责），这里只剩
        // 「检测到的应用」那张卡；v1.22.0 起手动输入的 datalist 已删除。
        for id in [
            "detected-card",
            "detected-at",
            "detected-refresh",
            "detected-items",
        ] {
            assert!(INDEX_HTML.contains(&format!("id=\"{id}\"")), "缺少 #{id}");
        }
        for path in [
            "media.blacklist_add",
            "media.blacklist_remove",
            "media.blacklist_clear",
        ] {
            assert!(INDEX_HTML.contains(path), "页面没有接配置路径 {path}");
        }
        // 新 action 字面量必须进断言（先例 lyricsCacheStats / openLyricsCacheDir）
        assert!(INDEX_HTML.contains("\"blacklistEnumerate\""), "缺少 blacklistEnumerate 动作");
    }

    /// G7 契约二：动态文本不得挂 data-i18n（#blacklist-title 计数会被
    /// render() 的 [data-i18n] 循环打回模板串——先例 #lyrics-cache-usage）；
    /// `nav.blacklist` 与 `blacklist.detected.unverified` 中英词条都在；
    /// `[data-i18n-placeholder]` 循环必须补齐（否则 placeholder 永远中文）。
    #[test]
    fn blacklist_dynamic_title_has_no_data_i18n_and_keys_are_bilingual() {
        // ① #filter-title 不带 data-i18n（v1.13.0：它是两份名单共用的动态标题）
        let tag = tag_of(INDEX_HTML, "filter-title");
        assert!(
            !tag.contains("data-i18n"),
            "#filter-title 带了 data-i18n，动态计数会被 render() 打回模板串：{tag}"
        );
        // ② 关键词条中英都在（I18N.zh 与 I18N.en 各一份；needle = key + 文案前缀）
        for (key, zh, en) in [
            ("nav.blacklist", "媒体筛选", "Media filter"),
            ("blacklist.detected.unverified", "进程名未能验证", "Process name unverified"),
            ("filter.clear.confirm", "清空当前这份名单", "Clear this list"),
        ] {
            let needle_zh = format!("\"{key}\": \"{zh}");
            assert!(INDEX_HTML.contains(&needle_zh), "zh 缺词条：{key}");
            let needle_en = format!("\"{key}\": \"{en}");
            assert!(INDEX_HTML.contains(&needle_en), "en 缺词条：{key}");
        }
        // v1.22.0：手动输入整块已删除，相关文案与键位不许回魂
        for gone in [
            "filter.add.label",
            "filter.hint.match",
            "filter.placeholder",
            "id=\"filter-input\"",
            "id=\"filter-add\"",
        ] {
            assert!(!INDEX_HTML.contains(gone), "手动输入残留：{gone}");
        }
        // ③ placeholder 属性与 JS 循环补齐
        assert!(
            INDEX_HTML.contains("data-i18n-placeholder"),
            "缺少 data-i18n-placeholder（placeholder 永远中文）"
        );
        assert!(
            INDEX_HTML.contains("i18nPlaceholder"),
            "render() 缺 [data-i18n-placeholder] 循环（dataset 名是 i18nPlaceholder）"
        );
    }

    /// **v1.13.0 切换控件契约**：锚点 / 模式取值 / 两份名单的路径 / 中英词条，
    /// 以及**「不同时出现」的机械保证**（旧的两张卡与两套控件必须已被删除）。
    #[test]
    fn filter_mode_switch_ids_paths_and_keys_exist() {
        for id in [
            "filter-mode-card",
            "filter-mode-seg",
            "filter-title",
            "filter-items",
            "filter-clear",
        ] {
            assert!(INDEX_HTML.contains(&format!("id=\"{id}\"")), "缺少 #{id}");
        }
        // 分段控件的两档必须与 Rust `FilterMode` 的 snake_case 一致
        for v in ["data-mode=\"blacklist\"", "data-mode=\"whitelist\""] {
            assert!(INDEX_HTML.contains(v), "切换控件缺 {v}");
        }
        assert!(
            INDEX_HTML.contains("set(\"media.mode\", btn.dataset.mode)"),
            "切换控件没有发 media.mode"
        );
        // 旧的两个按钮不能再出现，避免新旧控件并存
        for gone in ["id=\"filter-mode-blacklist\"", "id=\"filter-mode-whitelist\""] {
            assert!(!INDEX_HTML.contains(gone), "旧切换按钮仍残留：{gone}");
        }
        for path in [
            "media.blacklist_add",
            "media.blacklist_remove",
            "media.blacklist_clear",
            "media.whitelist_add",
            "media.whitelist_remove",
            "media.whitelist_clear",
        ] {
            assert!(INDEX_HTML.contains(path), "页面没有接配置路径 {path}");
        }

        // **不同时出现**（v1.13.0 的核心）：两张名单卡与两套控件必须已被合并掉。
        // 只断言"新元素在"是不够的——旧卡留着也不会让上面任何一条变红，
        // 而用户会同时看到两份列表，正是这次要消灭的形态。
        for gone in [
            "id=\"whitelist-card\"",
            "id=\"blacklist-card\"",
            "id=\"whitelist-items\"",
            "id=\"blacklist-items\"",
            "id=\"whitelist-input\"",
            "id=\"blacklist-input\"",
            "id=\"whitelist-add\"",
            "id=\"blacklist-add\"",
            "id=\"whitelist-clear\"",
            "id=\"blacklist-clear\"",
            "function renderWhitelist",
            "function renderBlacklist",
        ] {
            assert!(
                !INDEX_HTML.contains(gone),
                "旧的两张卡 / 两套控件应已合并进切换控件，仍残留：{gone}"
            );
        }

        // 动态文本不许带 data-i18n（会被 render() 的 [data-i18n] 循环打回模板串）
        for id in ["filter-title"] {
            let tag = tag_of(INDEX_HTML, id);
            assert!(
                !tag.contains("data-i18n"),
                "#{id} 带了 data-i18n，动态文本会被 render() 打回模板串：{tag}"
            );
        }

        // 中英词条各一份
        for (key, zh, en) in [
            ("filter.sub", "一次只用一种筛选方式", "One filter at a time"),
            ("filter.mode", "筛选方式", "Filter mode"),
            ("filter.mode.blacklist", "黑名单", "Blacklist"),
            ("filter.mode.whitelist", "白名单", "Whitelist"),
            ("filter.clear", "清空", "Clear"),
            ("filter.clear.confirm", "清空当前这份名单", "Clear this list"),
            ("filter.empty.blacklist", "黑名单为空", "The blacklist is empty"),
            ("filter.empty.whitelist", "白名单为空", "The whitelist is empty"),
            ("filter.detected.toWhitelist", "加入白名单", "Add to whitelist"),
            ("filter.detected.toBlacklist", "加入黑名单", "Add to blacklist"),
            ("filter.detected.inList", "已在名单内", "Already on the list"),
            ("filter.detected.already.tip", "已经在当前名单里了", "Already on the current list"),
        ] {
            assert!(INDEX_HTML.contains(&format!("\"{key}\": \"{zh}")), "zh 缺词条：{key}");
            assert!(INDEX_HTML.contains(&format!("\"{key}\": \"{en}")), "en 缺词条：{key}");
        }
    }

    /// **2026-12-12 用户裁决**：筛选方式的模式说明小字已删除。
    ///
    /// 只锁三件事：节点没了、中英词条没了、但「使用名单 + 黑/白分段控件」还在。
    /// 删描述时最容易顺手把整行或分段控件一起删掉，页面看起来仍正常，功能却没了。
    #[test]
    fn filter_mode_description_is_removed() {
        assert!(
            !INDEX_HTML.contains("id=\"filter-mode-desc\""),
            "模式说明节点必须删除"
        );
        assert!(
            !INDEX_HTML.contains("filter.mode.desc."),
            "模式说明的中英词条必须一并删除"
        );

        let start = INDEX_HTML
            .find("id=\"filter-mode-card\"")
            .expect("缺筛选方式段");
        let end = INDEX_HTML[start..]
            .find("id=\"filter-list-card\"")
            .expect("缺名单段");
        let body = &INDEX_HTML[start..start + end];
        assert!(
            body.contains("data-i18n=\"filter.mode.current\""),
            "「使用名单」标签必须保留"
        );
        assert!(
            body.contains("id=\"filter-mode-seg\""),
            "黑名单 / 白名单分段控件必须保留"
        );
        assert!(
            !body.contains("class=\"desc\""),
            "筛选方式段里不应再有说明小字"
        );
    }

    /// **v1.13.0 接线锁**：检测行的按钮必须跟着**当前模式**走。
    ///
    /// 退回「两个按钮 / 只认黑名单」时，白名单模式下用户看到的按钮仍是
    /// 「加入黑名单」——点下去改的是此刻不生效的那张表，症状是「点了没反应」，
    /// 而所有 Rust 侧测试照样全绿（它们只测后端判定）。
    #[test]
    fn detected_rows_follow_the_current_filter_mode() {
        let start = INDEX_HTML
            .find("function renderDetected()")
            .expect("找不到 renderDetected");
        // 按**字符**截（不能按字节切：HTML 是中文，切点会落在多字节字符中间 panic）
        let body: String = INDEX_HTML[start..].chars().take(4000).collect();
        assert!(
            body.contains("const white = currentMode() === \"whitelist\""),
            "检测行必须读当前筛选方式"
        );
        // 动作路径按模式二选一（不是写死黑名单）
        assert!(
            body.contains("media.whitelist_add") && body.contains("media.blacklist_add"),
            "检测行的加入路径必须覆盖两张表"
        );
        // 只给一个按钮：两个按钮等于暗示另一份名单也在生效
        assert!(
            !body.contains("filter.detected.toBlacklist\")]"),
            "检测行不得同时渲染两个动作按钮"
        );
        // 已在名单内 → 置灰并给提示，不再提供"换侧"路径（两张表允许重叠）
        assert!(
            body.contains("filter.detected.inList"),
            "已在名单内的行必须标出来"
        );
    }

    /// **v1.13.0 接线锁**：列表渲染必须按模式取配置，且只有**一份**实现。
    ///
    /// 两份 render 函数并存是这次要消灭的重复；只留一份却不看 `currentMode()`
    /// 更糟——切模式后列表纹丝不动，而标题/高亮都变了。
    #[test]
    fn filter_list_renders_the_active_mode_only() {
        assert!(
            INDEX_HTML.contains("function currentMode()"),
            "缺少 currentMode()——模式必须从 media.mode 单点读取"
        );
        // **必须切片到 renderFilterList 函数体**：`renderDetected` 里也写着同一句，
        // 全文 contains 会被它满足——本轮变异测试实测过（只改列表取值仍然全绿）。
        let fstart = INDEX_HTML
            .find("function renderFilterList()")
            .expect("找不到 renderFilterList");
        let body: String = INDEX_HTML[fstart..].chars().take(2500).collect();
        assert!(
            body.contains("(white ? media.whitelist : media.blacklist)"),
            "列表必须按模式二选一取配置"
        );
        assert!(
            body.contains("function renderFilterList"),
            "切片起点必须真的落在函数上"
        );
        // 切换控件的高亮同样由模式推导
        assert!(
            INDEX_HTML.contains("b.dataset.mode === (white ? \"whitelist\" : \"blacklist\")"),
            "切换控件必须按当前模式设置 aria-checked"
        );
        // 清空按模式拼路径；添加只走「检测到的应用」行（v1.22.0 删手动输入）
        assert!(
            INDEX_HTML.contains(
                "currentMode() === \"whitelist\" ? \"media.whitelist_clear\" : \"media.blacklist_clear\""
            ),
            "清空按钮必须按当前模式拼路径"
        );
        assert!(
            INDEX_HTML.contains(
                "currentMode() === \"whitelist\" ? \"media.whitelist_clear\" : \"media.blacklist_clear\""
            ),
            "清空按钮必须按当前模式拼路径"
        );
    }

    /// **v1.21.0（G1）**：名单行显示品牌名（网易云音乐 / QQ 音乐…），
    /// 真实进程名只留在悬停提示；两条没用的常驻小字与词条一起退场。
    ///
    /// 退回「label.textContent = entry」时页面上仍是 `cloudmusic.exe`，
    /// 所有 Rust 侧测试照样全绿（它们只测判定），所以必须锁死在 JS 这一层。
    #[test]
    fn filter_list_shows_brand_names_and_old_hints_are_gone() {
        // ① 两条小字 + 四条词条（中英各一对）都不许回来
        for dead in [
            "blacklist.hint.browser",
            "blacklist.detected.note",
            "浏览器的进程名通常是",
            "只列出有媒体会话的应用",
            "browsers are usually msedge.exe",
            "Only apps with a media session are listed",
        ] {
            assert!(
                !INDEX_HTML.contains(dead),
                "{dead} 已按需求删除（G1），不许残留"
            );
        }

        // ② 列表渲染读 Rust 下发的 mediaNames，查不到就原样回落
        let fstart = INDEX_HTML
            .find("function renderFilterList()")
            .expect("找不到 renderFilterList");
        let body: String = INDEX_HTML[fstart..].chars().take(2500).collect();
        assert!(
            body.contains("state.mediaNames"),
            "列表必须读 state.mediaNames（Rust 从 player_map 静态表下发）"
        );
        assert!(
            body.contains("names[entry] || entry"),
            "查不到品牌名必须原样显示进程名，不许换成「未知应用」"
        );
        assert!(
            !body.contains("label.textContent = entry"),
            "列表行还在直接写进程名——G1 已改为品牌名"
        );
        assert!(
            body.contains("row.title = entry"),
            "真实进程名必须留在行悬停提示里，否则界面上再也看不到具体进程"
        );

        // ③ 「检测到的应用」仍以品牌名为主标题（不跟着退回进程名）
        let dstart = INDEX_HTML
            .find("function renderDetected()")
            .expect("找不到 renderDetected");
        let dbody: String = INDEX_HTML[dstart..].chars().take(4000).collect();
        assert!(
            dbody.contains("a.displayName"),
            "检测行必须继续显示品牌名"
        );
    }

    /// **v2.2.0**：名单条目单击改名（不新增任何按钮）。
    ///
    /// 锁四件事：① 显示名优先取别名；② 单击名字进入原地输入；
    /// ③ 保存路径是 `media.alias`；④ 中英词条齐。
    #[test]
    fn filter_rows_support_inline_alias_editing() {
        assert!(
            INDEX_HTML.contains("function aliasOf("),
            "缺别名读取函数 aliasOf"
        );
        assert!(
            INDEX_HTML.contains("function beginAliasEdit("),
            "缺单击改名入口 beginAliasEdit"
        );
        assert!(
            INDEX_HTML.contains("set(\"media.alias\", { process, name: value })"),
            "保存必须走 media.alias 这条路径"
        );
        assert!(
            INDEX_HTML.contains("aliasOf(entry) || names[entry] || entry"),
            "名单行必须优先显示别名"
        );
        assert!(
            INDEX_HTML.contains("aliasOf(a.process) || a.displayName"),
            "检测行也必须优先显示别名"
        );
        assert!(
            INDEX_HTML.contains("label.addEventListener(\"click\", () => beginAliasEdit"),
            "改名入口必须是单击名字（不是新按钮）"
        );
        assert!(
            !INDEX_HTML.contains("alias-rename"),
            "不许为改名新增按钮"
        );
        assert!(INDEX_HTML.contains("\"filter.alias.hint\": \"单击改名\""));
        assert!(INDEX_HTML.contains("\"filter.alias.hint\": \"Click to rename\""));
    }

    /// **v1.21.0（G2）**：媒体筛选总开关在位；关闭时整页（含检测列表与恢复默认）禁用。
    ///
    /// 只有开关画在页面上是不够的：漏掉 `applyFilterEnabledUI` 的调用、或调用
    /// 排在 `syncResetButtons` 之前，症状分别是「关了照样能点」和「恢复默认又亮起来」。
    #[test]
    fn filter_master_switch_gates_the_whole_section() {
        // ① 开关本体 + 配置路径 + 各一张中英词条
        assert!(
            INDEX_HTML.contains("id=\"filter-enabled\""),
            "缺少总开关 #filter-enabled"
        );
        assert!(
            INDEX_HTML.contains("bind(\"filter-enabled\", \"media.enabled\", \"bool\")"),
            "总开关必须绑定 media.enabled"
        );
        assert!(
            INDEX_HTML.contains("document.getElementById(\"filter-enabled\").checked = !!c.media.enabled"),
            "render() 必须按配置回填总开关"
        );
        for (key, zh, en) in [
            ("common.master", "总开关", "Master switch"),
            ("filter.enabled", "媒体筛选", "Media filter"),
        ] {
            assert!(INDEX_HTML.contains(&format!("\"{key}\": \"{zh}")), "zh 缺词条：{key}");
            assert!(INDEX_HTML.contains(&format!("\"{key}\": \"{en}")), "en 缺词条：{key}");
        }

        // ② 禁用函数必须覆盖：模式分段 / 清空 / 检测刷新（手动输入已删）
        let fstart = INDEX_HTML
            .find("function applyFilterEnabledUI(on)")
            .expect("缺少 applyFilterEnabledUI");
        let body: String = INDEX_HTML[fstart..].chars().take(4000).collect();
        for needle in [
            "filter-mode-seg",
            "filter-mode-card",
            "filter-clear",
            "detected-refresh",
            "detected-card",
            "classList.toggle(\"dimmed\"",
        ] {
            assert!(body.contains(needle), "applyFilterEnabledUI 漏了：{needle}");
        }
        // G5 三卡合一：逐段置灰。整卡（#filter-card）不再压暗，否则段标题会叠两层 opacity。
        assert!(
            body.contains("filter-list-card"),
            "名单段必须单独置灰（G5 后它是三段之一）"
        );
        assert!(
            !body.contains("getElementById(\"filter-card\")"),
            "整卡不许再统一 dim——三段各自 dim 就够了"
        );
        // 回修（v1.21.0）：右上角「恢复默认设置」不归总开关管，只按 atDefaults 判据。
        assert!(
            !body.contains("data-reset"),
            "总开关不许再接管「恢复默认设置」——关掉后它仍要能点来整页复原"
        );
        assert!(
            INDEX_HTML.contains("btn.disabled = !filterEnabled();"),
            "名单行的 × 必须按总开关置灰"
        );
        let rstart = INDEX_HTML
            .find("function renderDetected()")
            .expect("找不到 renderDetected");
        let rbody: String = INDEX_HTML[rstart..].chars().take(4000).collect();
        assert!(
            rbody.contains("const on = filterEnabled()") && rbody.contains("if (!on)"),
            "检测行的「加入」按钮必须按总开关置灰"
        );

        // ⑤ 枚举回推解除置灰时也要看总开关（否则关着开关也会被点亮）
        assert!(
            INDEX_HTML.contains("if (btn) btn.disabled = !filterEnabled();"),
            "mediaApps / detectFailed 解除置灰必须尊重总开关"
        );
    }

    /// **v1.22.0 回归**：总开关关闭后整页（不只是按钮）都要变灰。
    ///
    /// 三张卡都是 `.sec`（不是 `.card`），旧 CSS 只写了 `.card.dimmed`，选择器对不上，
    /// 于是 JS 明明加了 `dimmed`，文字与列表仍保持原色——症状正是「只有按钮变灰」。
    /// 这里同时锁 CSS 选择器与 JS 的三处 toggle。
    #[test]
    fn filter_section_dims_all_content_when_master_off() {
        let css_start = INDEX_HTML
            .find(".group.dimmed")
            .expect("找不到置灰选择器");
        let css: String = INDEX_HTML[css_start..].chars().take(180).collect();
        assert!(
            css.contains(".sec.dimmed"),
            "置灰选择器缺 .sec.dimmed（三张筛选卡都是 .sec）：{css}"
        );
        for (var, card) in [
            ("modeCard", "filter-mode-card"),
            ("listCard", "filter-list-card"),
            ("detectedCard", "detected-card"),
        ] {
            assert!(
                INDEX_HTML.contains(&format!(
                    "const {var} = document.getElementById(\"{card}\");"
                )) && INDEX_HTML.contains(&format!(
                    "if ({var}) {var}.classList.toggle(\"dimmed\", !on);"
                )),
                "总开关关闭时 {card} 没有整段置灰"
            );
        }
    }

    /// **v1.22.0**：检测行「已在名单内」是应用名右侧的小胶囊，不再是第三行小字。
    #[test]
    fn detected_in_list_badge_sits_next_to_the_app_name() {
        let dstart = INDEX_HTML
            .find("function renderDetected()")
            .expect("找不到 renderDetected");
        let dbody: String = INDEX_HTML[dstart..].chars().take(4000).collect();
        assert!(
            dbody.contains("title.className = \"item-title\"")
                && dbody.contains("badge.className = \"badge\""),
            "「已在名单内」必须挂在 item-title 行内的小胶囊上"
        );
        assert!(
            dbody.contains("title.appendChild(badge)") && dbody.contains("span.appendChild(title)"),
            "胶囊必须加在应用名所在行，且整行先于进程名描述"
        );
        assert!(
            !dbody.contains("note.textContent = t(\"filter.detected.inList\")"),
            "「已在名单内」不能再作为第三行 desc 渲染"
        );
        assert!(
            INDEX_HTML.contains(".list .item .item-title .badge"),
            "缺少 badge 的胶囊样式（强调色低透明底 + 12px/600）"
        );
    }

    /// **v1.21.0（G3）**：通用页「数据目录 / 缓存位置」共用 `.path` ——
    /// 等宽 12px、强调色、单行省略、悬停看全路径。两处再各自定义字体就是回退。
    #[test]
    fn general_storage_and_cache_paths_share_one_style() {
        let storage = tag_of(INDEX_HTML, "storage-dir");
        assert!(storage.starts_with("<button"), "数据目录必须是按钮元素：{storage}");
        assert!(
            storage.contains("class=\"path\""),
            "数据目录必须用 .path（与缓存位置同款）：{storage}"
        );
        let cache = tag_of(INDEX_HTML, "lyrics-cache-dir");
        assert!(cache.contains("class=\"path\""), "缓存位置必须用 .path：{cache}");

        // 唯一样式出处：等宽 + 12px + 单行省略 + 强调色
        let css_start = INDEX_HTML.find(".path {").expect("找不到 .path 样式");
        let css: String = INDEX_HTML[css_start..].chars().take(400).collect();
        for needle in [
            "var(--font-mono)",
            "font-size: 12px",
            "white-space: nowrap",
            "text-overflow: ellipsis",
            "var(--accent-text)",
        ] {
            assert!(css.contains(needle), ".path 样式缺少：{needle}");
        }

        // 不许再给这两处各开一套字体/字号
        assert!(!INDEX_HTML.contains("#storage-dir {"), "数据目录不许另开字体");
        assert!(!INDEX_HTML.contains("#lyrics-cache-dir {"), "缓存位置不许另开字体");

        // 省略后必须能悬停看全路径
        assert!(
            INDEX_HTML.contains("el.title = el.textContent"),
            "数据目录必须回填 title，否则省略后看不到全路径"
        );
        assert!(
            INDEX_HTML.contains("dirEl.title = cacheStats.dir"),
            "缓存位置必须继续回填 title"
        );
    }

    /// **v2.3.0 字体统一**：设置页使用同一个可变字体的三档完整族名
    /// （WebView2/Chromium 不解析裸名）、一套等宽和两档标准字重；名单行中文不再继承 Consolas。
    #[test]
    fn fluent_font_tokens_and_type_ramp_are_locked() {
        let block = |selector: &str| -> String {
            let start = INDEX_HTML
                .find(&format!("{selector} {{"))
                .unwrap_or_else(|| panic!("找不到样式块：{selector}"));
            let end = INDEX_HTML[start..]
                .find('}')
                .unwrap_or_else(|| panic!("样式块没有闭合：{selector}"));
            INDEX_HTML[start..start + end + 1].to_string()
        };
        for needle in [
            "--font-small: \"Segoe UI Variable Small\"",
            "--font: \"Segoe UI Variable Text\"",
            "--font-display: \"Segoe UI Variable Display\"",
            "--font-mono: \"Cascadia Mono\", Consolas, monospace",
            "font-size: 14px; line-height: 20px",
            "h1 { font-family: var(--font-display); font-size: 20px; line-height: 28px;",
        ] {
            assert!(INDEX_HTML.contains(needle), "字体令牌/字号缺失：{needle}");
        }

        let group = block(".group-title");
        assert!(
            group.contains("font-size: 14px; line-height: 20px; font-weight: 600"),
            "组标题必须是 14/20/600：{group}"
        );
        let label = block(".row .label");
        assert!(
            label.contains("font-size: 14px; line-height: 20px; font-weight: 400"),
            "行标签必须是 14/20/400：{label}"
        );
        let process = block(".list .item .process");
        assert!(
            process.contains("var(--font-mono)"),
            "进程名必须走唯等等宽令牌：{process}"
        );
        let link = block(".list .item .link");
        assert!(
            link.contains("var(--font-mono)") && link.contains("font-size: 12px"),
            "歌词目录路径必须是等宽 12px：{link}"
        );

        for forbidden in ["font-weight: 650", "font-weight: 500", "Segoe UI Symbol"] {
            assert!(
                !INDEX_HTML.contains(forbidden),
                "字体方案不允许残留：{forbidden}"
            );
        }
    }

    /// **v1.21.0（G4）**：歌词 / 音量页的「总开关」独立成组，与媒体筛选同一叫法与结构。
    ///
    /// 只把 switch 挪进新 group 是不够的：若它还挤在依赖项那张卡里，用户仍会把它
    /// 读成「某一行设置」。这里按顺序锁：主开关在「歌词显示 / 滚轮与步进」组之前。
    #[test]
    fn lyrics_and_volume_master_switches_standalone() {
        let section = |id: &str| -> &str {
            let start = INDEX_HTML
                .find(&format!("id=\"{id}\""))
                .unwrap_or_else(|| panic!("找不到 {id}"));
            let end = INDEX_HTML[start..]
                .find("</section>")
                .unwrap_or_else(|| panic!("{id} 没有闭合"));
            &INDEX_HTML[start..start + end]
        };

        for (sid, master_id, deps_title, first_dep) in [
            ("group-lyrics", "lyrics-enabled", "lyrics.group.display", "lyrics.sweep"),
            ("group-volume", "wheel-enabled", "volume.group", "volume.scope"),
        ] {
            let body = section(sid);
            assert_eq!(
                body.matches("data-i18n=\"common.master\"").count(),
                1,
                "{sid} 必须且只能有一个「总开关」组"
            );
            let head_at = body.find("data-i18n=\"common.master\"").expect("缺总开关组标题");
            let switch_at = body
                .find(&format!("id=\"{master_id}\""))
                .unwrap_or_else(|| panic!("{sid} 缺主开关 #{master_id}"));
            let deps_at = body
                .find(&format!("data-i18n=\"{deps_title}\""))
                .unwrap_or_else(|| panic!("{sid} 缺依赖组标题 {deps_title}"));
            assert!(
                head_at < switch_at && switch_at < deps_at,
                "{sid}：主开关必须夹在「总开关」组标题之后、依赖组标题之前（独立成组）"
            );
            assert!(
                body.find(&format!("data-i18n=\"{first_dep}\"")) > Some(deps_at),
                "{sid}：{first_dep} 等依赖项必须留在后面的组里"
            );
        }

        // 三页同叫法（单一词条），媒体筛选不能还留着旧键
        assert!(
            section("group-blacklist")
                .matches("data-i18n=\"common.master\"")
                .count()
                == 1,
            "媒体筛选的总开关也要用 common.master"
        );
        assert!(
            !INDEX_HTML.contains("filter.group.master"),
            "旧键 filter.group.master 已并入 common.master"
        );
    }

    /// **本轮**：歌词页文案必须跟实际行为一致。
    ///
    /// 三处旧文案曾经把用户带偏：
    /// ① 「逐字扫光」→ 用户能看懂的名字「卡拉OK式歌词」；
    /// ② 在线歌词旧说「先 lrclib 再网易云」，实际是双源并发；
    /// ③ 落盘旧说「第一个本地歌词目录的 Barline 子文件夹」，v2.0.0 起只会写下载目录。
    #[test]
    fn lyrics_copy_matches_actual_behavior() {
        for (old, why) in [
            ("逐字扫光", "旧功能名"),
            ("Karaoke sweep", "旧英文功能名"),
            ("先查 lrclib，再查网易云音乐", "在线歌词旧顺序"),
            ("tries lrclib, then NetEase", "在线歌词旧英文顺序"),
            ("歌词保存到本地", "旧落盘标签"),
            ("Save lyrics locally", "旧落盘英文标签"),
            ("第一个本地歌词目录的 Barline 子文件夹", "旧落盘位置"),
            ("first local lyric folder", "旧落盘英文位置"),
        ] {
            assert!(
                !INDEX_HTML.contains(old),
                "歌词页仍有过时文案（{why}）：{old}"
            );
        }

        for text in [
            "lyrics.sweep\": \"卡拉OK式歌词\"",
            "lyrics.sweep\": \"Karaoke-style lyrics\"",
            "lrclib 与网易云音乐并发查询，谁先返回可用结果用谁；8 秒内必有结论。",
            "Queries lrclib and NetEase Cloud Music in parallel; the first usable result wins, with an 8-second cap.",
            "lyrics.writeback\": \"自动下载歌词\"",
            "lyrics.writeback\": \"Auto-download lyrics\"",
            "lyrics.writeback.desc",
            "{path}",
            "renderWritebackDesc",
            "state.downloadDir",
        ] {
            assert!(INDEX_HTML.contains(text), "歌词页缺新文案/接线：{text}");
        }
    }

    /// **本轮**：读取顺序从布尔开关改成两档分段控件。
    ///
    /// 视觉上必须同时看到「缓存歌词优先 / 本地歌词优先」两个选项；
    /// 内部仍写回 `lyrics.local_first`，所以旧配置和歌词线程都不用迁移。
    #[test]
    fn lyrics_read_order_is_two_option_seg() {
        let at = INDEX_HTML
            .find("class=\"seg\" data-seg=\"lyrics-read-order\"")
            .expect("缺少歌词读取顺序分段控件");
        let rest = &INDEX_HTML[at..];
        let end = rest
            .find("</div></div>")
            .expect("歌词读取顺序分段控件没有闭合")
            + "</div></div>".len();
        let seg = &rest[..end];
        assert_eq!(seg.matches("data-value=").count(), 2, "必须恰好两档");
        assert!(seg.contains("data-value=\"cache\""), "缺缓存档");
        assert!(seg.contains("data-value=\"local\""), "缺本地档");
        assert!(seg.contains("缓存歌词优先"), "缺中文缓存档标签");
        assert!(seg.contains("本地歌词优先"), "缺中文本地档标签");
        assert!(
            !INDEX_HTML.contains("id=\"lyrics-local-first\""),
            "旧布尔开关必须删除，不能和新分段控件并存"
        );
        assert!(
            !INDEX_HTML.contains("\"lyrics.local_first\":"),
            "旧 i18n 词条应删除，避免出现两份说法"
        );

        for text in [
            "setSegValue(\"lyrics-read-order\", c.lyrics.local_first ? \"local\" : \"cache\")",
            "set(\"lyrics.local_first\", local)",
            "document.querySelectorAll('[data-seg=\"lyrics-read-order\"] button')",
            "\"lyrics.read_order\": \"歌词读取顺序\"",
            "\"lyrics.read_order.cache\": \"缓存歌词优先\"",
            "\"lyrics.read_order.local\": \"本地歌词优先\"",
            "\"lyrics.read_order\": \"Lyric lookup order\"",
        ] {
            assert!(INDEX_HTML.contains(text), "读取顺序接线/文案缺失：{text}");
        }
    }

    /// **v1.21.0 验收回修**：缓存占用改成普通说明文字（不再像小标题）；
    /// 歌词「默认目录」并入 `.path`，三处路径共用同一套字体。
    #[test]
    fn cache_usage_is_plain_text_and_every_path_shares_one_style() {
        let usage = tag_of(INDEX_HTML, "lyrics-cache-usage");
        assert!(
            usage.contains("class=\"desc\""),
            "缓存占用应为普通说明文字（12px 常规灰字）：{usage}"
        );
        assert!(
            !usage.contains("class=\"label\""),
            "不许再用 13.5px / 字重 500 的标签样式：{usage}"
        );

        // 比例字体的路径元素与它的专属 CSS 规则一起退场
        assert!(!INDEX_HTML.contains("desc link"), "旧的 desc link 路径已全部删除");
        assert!(
            !INDEX_HTML.contains(".row .desc.link"),
            "旧的比例字体路径 CSS 规则要一并删，别留死代码"
        );

        // 两处固定路径单一出处：都必须是 .path（v2.0.0 起歌词目录走列表里的 .link）
        for id in ["storage-dir", "lyrics-cache-dir"] {
            assert!(
                tag_of(INDEX_HTML, id).contains("class=\"path\""),
                "{id} 必须用 .path 保持同一套字体"
            );
        }
    }

    /// 收集 `prefix` 之后、下一个 `"` 之前的值（只收标识符形态，跳过动态参数）。
    fn attr_values(html: &str, prefix: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut rest = html;
        while let Some(i) = rest.find(prefix) {
            let after = &rest[i + prefix.len()..];
            let Some(end) = after.find('"') else { break };
            let v = &after[..end];
            let ok = !v.is_empty()
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'));
            if ok {
                out.push(v.to_string());
            }
            rest = &after[end..];
        }
        out
    }

    /// **v1.13.0**：JS 里每个 `getElementById("字面量")` 都必须在 HTML 里有对应 id。
    ///
    /// 这次改版把 `whitelist-input` / `blacklist-add` 等一批 id 改名成 `filter-*`，
    /// 漏改一处就是 `null.addEventListener` —— 整段脚本从那一行起全部失效，
    /// 而所有 Rust 测试照样全绿（它们只查"新 id 在不在"）。这条是补那个死角。
    #[test]
    fn every_get_element_by_id_literal_exists_in_dom() {
        let used = attr_values(INDEX_HTML, "getElementById(\"");
        assert!(!used.is_empty(), "没扫到任何 getElementById，前缀写错了？");
        let defined: Vec<String> = attr_values(INDEX_HTML, "id=\"");
        for id in &used {
            assert!(
                defined.iter().any(|d| d == id),
                "JS 引用了不存在的 id：#{id}（改名时漏改了 JS）"
            );
        }
    }

    /// **v1.13.0**：每个 `data-i18n` / `data-i18n-placeholder` 的键都必须在字典里，
    /// 且中文块与英文块各有一份。缺一侧的后果是界面直接显示裸键名。
    #[test]
    fn every_i18n_attribute_has_both_languages() {
        let mut keys = attr_values(INDEX_HTML, "data-i18n=\"");
        keys.extend(attr_values(INDEX_HTML, "data-i18n-placeholder=\""));
        assert!(!keys.is_empty(), "没扫到 data-i18n");
        for key in keys {
            let zh = format!("\"{key}\": ");
            let hits = INDEX_HTML.matches(&zh).count();
            assert!(hits >= 2, "词条 {key} 只有 {hits} 份，中英必须各一份");
        }
    }

    /// G7 契约三：枚举**只允许两处触发**（activateNav 守卫 + 刷新按钮）——
    /// 零定时器（setTimeout 仍只许 toast 那一处）、零轮询；
    /// 清空确认必须走 window.confirm()（裁决 A5，不用原生弹窗）；
    /// P0-03：零新增 CSS（仍只有一个 <style> 块）。
    #[test]
    fn blacklist_enumerate_has_two_triggers_and_no_timers() {
        // ① 触发点恰好两处：守卫 + 刷新按钮
        let guard = INDEX_HTML.matches("requestDetect()").count();
        assert_eq!(
            guard, 2,
            "requestDetect 调用点必须恰好 2 处（activateNav 守卫 + detected-refresh）：{guard}"
        );
        assert!(
            INDEX_HTML.contains("!detectedLoaded) requestDetect()"),
            "首次进入分区必须有 detectedLoaded 守卫"
        );
        // ② 零定时器：setTimeout 仍只许 toast 那一处（既有断言的 G7 侧重申）
        assert_eq!(
            INDEX_HTML.matches("setTimeout").count(),
            1,
            "枚举置灰的解除靠 mediaApps 消息回推，不许加 setTimeout"
        );
        assert_eq!(INDEX_HTML.matches("setInterval").count(), 0);
        // ③ 清空确认走 window.confirm()
        assert!(
            INDEX_HTML.contains("confirm(t(\"filter.clear.confirm\"))"),
            "清空黑名单必须用 window.confirm()"
        );
        // ④ P0-03：不新增 CSS——全页仍只有 1 个 <style> 块
        assert_eq!(INDEX_HTML.matches("<style").count(), 1, "不许新增 <style> 规则");
    }

    /// **G1**：自绘标题栏 + 两页左栏 + BarWright 卡片版式。
    ///
    /// 这次改版把原生标题栏换成 40px 自绘外壳、把 7 个分区收进两页左栏。
    /// 断言必须同时盯住「新结构在」与「窗口动作/Rust 分支对得上」：
    /// 少接一个 action，点击就是静默消失，页面上看不出来。
    #[test]
    fn custom_titlebar_and_two_page_rail_exist() {
        assert!(INDEX_HTML.contains("class=\"titlebar\""), "缺少 40px 自绘标题栏");
        for id in [
            "titlebar-version",
            "brand-version",
            "win-min",
            "win-max",
            "win-close",
            "nav-main",
            "nav-settings",
            "open-settings-page",
            "back-to-main",
        ] {
            assert!(INDEX_HTML.contains(&format!("id=\"{id}\"")), "缺少 #{id}");
        }
        // 三个窗口控制 action（字符串必须与 Rust 的 run_settings_action 一致）
        for action in [
            "windowMinimize",
            "windowMaximizeToggle",
            "windowDragStart",
            "windowClose",
        ] {
            assert!(
                INDEX_HTML.contains(&format!("\"{action}\"")),
                "缺少窗口动作 {action}"
            );
        }
        assert!(
            !INDEX_HTML.contains("-webkit-app-region"),
            "拖动改由 Rust 的 HTCAPTION 处理，HTML 不再依赖 app-region"
        );
        assert!(
            INDEX_HTML.contains("\"windowState\""),
            "缺少最大化状态消息处理"
        );

        // 左栏两页：功能页 3 项、设置页 4 项
        let main_at = INDEX_HTML.find("id=\"nav-main\"").expect("缺少功能页左栏");
        let set_at = INDEX_HTML
            .find("id=\"nav-settings\"")
            .expect("缺少设置页左栏");
        assert!(main_at < set_at, "功能页左栏必须在设置页之前");
        let main = &INDEX_HTML[main_at..set_at];
        for group in ["group-lyrics", "group-volume", "group-blacklist"] {
            assert!(
                main.contains(&format!("data-group=\"{group}\"")),
                "功能页缺少 {group}"
            );
        }
        let settings = &INDEX_HTML[set_at..];
        for group in [
            "group-appearance",
            "group-hotkeys",
            "group-general",
            "group-about",
        ] {
            assert!(
                settings.contains(&format!("data-group=\"{group}\"")),
                "设置页缺少 {group}"
            );
        }

        // 版式：40px 标题栏 / 186px 左栏 / 12px 卡片 / 行 12/16 / 组标题在卡片外
        assert!(INDEX_HTML.contains("height: 40px"), "标题栏应为 40px");
        assert!(
            INDEX_HTML.contains("grid-template-columns: 186px"),
            "左栏应为 186px"
        );
        assert!(
            INDEX_HTML.contains("--radius-card: 12px"),
            "卡片圆角应为 12px"
        );
        assert!(
            INDEX_HTML.contains("padding: var(--s3) var(--s4)"),
            "行内边距应为 12/16"
        );
        assert!(
            INDEX_HTML.contains("group-head") && INDEX_HTML.contains("group-title"),
            "组标题必须在卡片外（group-head）"
        );
        // 用户 2026-12-07 反馈：右侧每张卡片都要有组标题。
        // 现在所有卡片都包在 .group 里，结构上不允许再出现裸卡片。
        let cards = INDEX_HTML.matches("<div class=\"card").count();
        let groups = INDEX_HTML.matches("<div class=\"group\"").count();
        let heads = INDEX_HTML.matches("<div class=\"group-head\">").count();
        assert!(cards > 0, "页面里没有任何卡片");
        assert_eq!(
            cards, groups,
            "有 {cards} 张卡片但只有 {groups} 个分组：每张卡片都必须包在 .group 里"
        );
        assert_eq!(
            groups, heads,
            "有 {groups} 个分组但只有 {heads} 个组标题：每个分组都必须有标题"
        );
        assert!(
            INDEX_HTML.contains(".group + .group"),
            "分组之间必须有统一间距"
        );

        // 双语设置入口 / 返回
        for (key, zh, en) in [
            ("nav.settings", "设置", "Settings"),
            ("nav.back", "返回", "Back"),
        ] {
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{zh}")),
                "zh 缺词条 {key}"
            );
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{en}")),
                "en 缺词条 {key}"
            );
        }
    }

    /// **v1.19.0 / G1**：命名与导航顺序（需求 2、3、5、7）。
    ///
    /// 这些全是「文案/顺序」类改动，行为测试抓不到，只能靠 DOM + 词条契约锁住：
    /// ① 标题栏与主界面品牌区都是「曲栏 Barline」；
    /// ② 设置页左栏第一项是「通用」（改版前是「外观」）；
    /// ③ 「强调色」已改名为「主题色」；
    /// ④ 关于页产品名后面有「（安装版）/（便携版）」后缀位。
    #[test]
    fn naming_and_nav_order_are_locked() {
        // ① 双名：默认文本 + 两份词条
        assert!(INDEX_HTML.contains("data-i18n=\"app.name\">曲栏 Barline</span>"));
        assert!(INDEX_HTML.contains("data-i18n=\"app.name\">曲栏 Barline</div>"));
        assert!(INDEX_HTML.contains("\"app.name\": \"曲栏 Barline\""));
        assert!(INDEX_HTML.contains("\"app.name\": \"Barline\""));

        // ② 设置页左栏顺序：通用在最前，外观随后
        let set_at = INDEX_HTML.find("id=\"nav-settings\"").expect("缺少设置页左栏");
        let settings = &INDEX_HTML[set_at..];
        let general = settings.find("data-group=\"group-general\"").expect("缺通用");
        let appearance = settings.find("data-group=\"group-appearance\"").expect("缺外观");
        let hotkeys = settings.find("data-group=\"group-hotkeys\"").expect("缺快捷键");
        let about = settings.find("data-group=\"group-about\"").expect("缺关于");
        assert!(
            general < appearance && appearance < hotkeys && hotkeys < about,
            "设置页左栏顺序必须是 通用 → 外观 → 快捷键 → 关于"
        );
        // 「设置」入口必须进通用（改版前进外观）
        assert!(INDEX_HTML.contains("activateNav(\"group-general\")"));

        // ③ 改名：标签与词条都是「主题色」，英文用 Theme color
        assert!(INDEX_HTML.contains("data-i18n=\"appearance.accent\">主题色</div>"));
        assert!(INDEX_HTML.contains("\"appearance.accent\": \"主题色\""));
        assert!(INDEX_HTML.contains("\"appearance.accent\": \"Theme color\""));
        // 旧标签「强调色」不得作为**行标签**残留（色块英文名 Accent 仍可保留）
        assert!(!INDEX_HTML.contains(">强调色<"), "行标签不得再写「强调色」");

        // ④ 产品名后缀位：元素 + 双语词条 + Rust 下发的 installed 决定内容
        assert!(INDEX_HTML.contains("id=\"about-product-kind\""));
        for key in [
            "about.product.kind.installed",
            "about.product.kind.portable",
        ] {
            assert!(INDEX_HTML.contains(&format!("\"{key}\": \"")), "zh 缺词条 {key}");
        }
        assert!(INDEX_HTML.contains("state.installed ? \"about.product.kind.installed\""));
    }

    /// **G4**：动态列表行里的胶囊、目录标签与标题栏更新提示都不能被长文本挤走；
    /// 这是 720px 宽度回归时最容易回归的一组保护。
    #[test]
    fn g4_dynamic_chips_and_update_pill_keep_their_slot() {
        fn block(selector: &str) -> &'static str {
            let at = INDEX_HTML
                .find(selector)
                .unwrap_or_else(|| panic!("找不到规则：{selector}"));
            let rest = &INDEX_HTML[at..];
            let end = rest.find('}').expect("规则没有闭合");
            &rest[..=end]
        }

        let item = block("\n.list .item {\n  display: flex; align-items: center; justify-content: space-between;");
        assert!(item.contains("align-items: center"), "列表行必须垂直居中");
        assert!(item.contains("gap: 8px"), "列表行内元素必须有 8px 间隔");

        let title = block("\n.list .item .item-title {");
        assert!(title.contains("min-width: 0"), "标题列必须允许收缩");
        let label = block("\n.list .item .item-title .label {");
        assert!(
            label.contains("overflow: hidden")
                && label.contains("text-overflow: ellipsis")
                && label.contains("white-space: nowrap"),
            "应用名必须单行省略，不能把胶囊挤出行外"
        );
        let badge = block("\n.list .item .item-title .badge {");
        assert!(badge.contains("flex: none"), "胶囊不能被压缩");
        assert!(badge.contains("height: 18px"), "胶囊高度固定为 18px");

        let dir_tag = block("\n.list .item .dir-tag {");
        assert!(dir_tag.contains("flex: none"), "目录标签不能被压缩");
        let dir_span = block("\n.list .item > span {");
        assert!(
            dir_span.contains("flex: 1") && dir_span.contains("min-width: 0"),
            "路径列必须吃掉剩余宽度并允许换行"
        );

        let update = block("\n.titlebar-update {");
        assert!(
            update.contains("display: flex") && update.contains("align-items: center"),
            "标题栏更新提示必须是一行居中布局"
        );
        let pill = block("\n.update-pill {");
        assert!(
            pill.contains("white-space: nowrap") && pill.contains("height: 20px"),
            "版本胶囊必须单行且高度固定"
        );
    }

    /// **v1.19.0 / G2**：版式与控件细节（需求 4、6、11、16 与 15 的删按钮）。
    ///
    /// 全是观感改动，行为测试抓不到；用 DOM/CSS 契约锁住「改成了什么样」，
    /// 避免以后有人改别的样式时顺手把这里的约定带回去：
    /// ① 自定义主题下左栏选中态是白底卡片（不是主题色 tint）；
    /// ② 「恢复默认设置」用 BarWright 同款 32px 常规描边按钮（无图标、顶端对齐）；
    /// **G2**：页头是两列结构，恢复按钮不再绝对定位；组间距与卡片层级收紧。
    #[test]
    fn page_headers_and_group_rhythm_are_locked() {
        assert_eq!(
            INDEX_HTML.matches("class=\"page-head\"").count(),
            7,
            "七个页面都必须有统一页头"
        );
        for g in [
            "group-appearance",
            "group-lyrics",
            "group-volume",
            "group-blacklist",
            "group-hotkeys",
            "group-general",
            "group-about",
        ] {
            let start = INDEX_HTML
                .find(&format!("<section id=\"{g}\""))
                .unwrap_or_else(|| panic!("找不到分区：{g}"));
            let header = &INDEX_HTML[start..(start + 900).min(INDEX_HTML.len())];
            assert!(header.contains("class=\"page-head\""), "{g} 缺页头");
            assert!(
                header.contains("<div class=\"page-head-text\">"),
                "{g} 页头文字没有独立列"
            );
            assert!(header.contains("<h1"), "{g} 缺页标题");
            assert!(header.contains("class=\"sub\""), "{g} 缺页副标题");
        }

        let head_at = INDEX_HTML.find(".page-head {").expect("缺 .page-head 规则");
        let head = &INDEX_HTML[head_at..(head_at + 400).min(INDEX_HTML.len())];
        assert!(
            head.contains("margin-bottom: var(--s5)"),
            "页头下边距必须是 24px"
        );
        assert!(
            head.contains("align-items: flex-start") && head.contains("justify-content: space-between"),
            "页头必须是标题左、恢复按钮右的两列布局"
        );

        // v2.3.2：恢复按钮直接用 .btn（BarWright 同款 32px 常规按钮），
        // 页头 flex-start 顶端对齐；32px 比 28px 标题行高 4px，底部正好落在副标题上方。
        assert!(
            !INDEX_HTML.contains(".section-reset"),
            "恢复按钮不再单独定义紧凑样式"
        );
        assert!(
            !INDEX_HTML.contains(".page-head .btn"),
            "恢复按钮不要单独加 margin，保持 BarWright 的顶端对齐"
        );
        let btn_at = INDEX_HTML.find(".btn {").expect("缺 .btn 规则");
        let btn = &INDEX_HTML[btn_at..(btn_at + 260).min(INDEX_HTML.len())];
        assert!(btn.contains("height: 32px"), "恢复按钮用 32px 常规按钮");
        assert!(btn.contains("padding: 0 12px"), "左右内边距 12px");
        assert!(btn.contains("font-size: 14px"), "文字 14px");
        assert!(
            INDEX_HTML.contains("h1 { font-family: var(--font-display); font-size: 20px; line-height: 28px;"),
            "标题行高 28px，比 32px 按钮矮 4px 是 BarWright 的预期"
        );
        assert!(
            INDEX_HTML.contains(".group + .group { margin-top: var(--s3); }"),
            "组间必须是 12px"
        );
        assert!(
            INDEX_HTML.contains("gap: var(--s2); padding: 0 var(--s4) var(--s3);"),
            "主题磁贴间距必须是 8px"
        );

        let card_at = INDEX_HTML.find(".card {").expect("缺 .card 规则");
        let card = &INDEX_HTML[card_at..(card_at + 220).min(INDEX_HTML.len())];
        assert!(
            !card.contains("box-shadow"),
            "卡片只靠 1px 边框分层，不加阴影"
        );
    }

    /// **v2.4.0**：设置窗口边缘缩放与按钮不换行。
    ///
    /// ① 页面必须给出八块热区（四边 + 四角），都带 `data-edge`；
    /// ② 按下只发 `windowResizeStart:<edge>`，由 Rust 走原生缩放循环；
    /// ③ 最大化时热区消失；
    /// ④ `.btn` / `.seg button` 不许被 flex 压扁、也不许把文案拆成两行——
    ///    媒体筛选页头「恢复默认设置」被挤成两行，根因就是缺这两条。
    #[test]
    fn window_edge_resize_and_nowrap_buttons_are_locked() {
        let edges = [
            "top-left",
            "top",
            "top-right",
            "left",
            "right",
            "bottom-left",
            "bottom",
            "bottom-right",
        ];
        assert_eq!(
            INDEX_HTML.matches("class=\"win-resize\"").count(),
            8,
            "缩放热区必须恰好八块（四边 + 四角）"
        );
        for edge in edges {
            assert!(
                INDEX_HTML.contains(&format!("data-edge=\"{edge}\"")),
                "缺缩放热区 data-edge={edge}"
            );
        }
        assert!(
            INDEX_HTML.contains(".win-resize { position: fixed; z-index: 300; }"),
            "热区必须固定定位并盖在页面内容之上"
        );
        assert!(
            INDEX_HTML.contains(".window-maximized .win-resize { display: none; }"),
            "最大化时必须隐藏缩放热区（原生最大化窗口也不可拖边）"
        );
        assert!(
            INDEX_HTML.contains("payload: \"windowResizeStart:\" + el.dataset.edge"),
            "热区按下必须上报 windowResizeStart:<edge>"
        );
        assert!(
            INDEX_HTML.contains(
                "document.documentElement.classList.toggle(\"window-maximized\", maximized)"
            ),
            "windowState 必须同步最大化类名"
        );

        let block = |selector: &str| -> String {
            let start = INDEX_HTML
                .find(&format!("\n{selector} {{"))
                .unwrap_or_else(|| panic!("找不到样式块：{selector}"))
                + 1;
            let end = INDEX_HTML[start..]
                .find('}')
                .unwrap_or_else(|| panic!("样式块没有闭合：{selector}"));
            INDEX_HTML[start..start + end + 1].to_string()
        };
        let btn = block(".btn");
        assert!(
            btn.contains("flex: 0 0 auto; white-space: nowrap;"),
            "按钮必须禁止压缩与换行：{btn}"
        );
        let seg = block(".seg button");
        assert!(
            seg.contains("white-space: nowrap;"),
            "分段按钮同样禁止换行：{seg}"
        );
    }

    /// ③ 左下「设置」按钮不再撑满 186px 左栏，且离底边更远；
    /// ④ 不透明度数值在滑轨右侧（不再挂在左侧标签下方）；
    /// ⑤ 快捷键卡的「全部恢复默认」按钮已删除。
    #[test]
    fn layout_details_are_locked() {
        // ① 五套自定义主题的 nav-sel 都是纯白
        for accent in ["orange", "pink", "green", "blue", "purple"] {
            let marker = format!(":root[data-theme=\"custom\"][data-accent=\"{accent}\"]");
            let at = INDEX_HTML.find(&marker).expect("缺自定义主题块");
            let block = &INDEX_HTML[at..(at + 220).min(INDEX_HTML.len())];
            assert!(
                block.contains("--nav-sel: #FFFFFF;"),
                "自定义主题 {accent} 的左栏选中态应为白底卡片"
            );
        }

        // ② 恢复默认按钮复用 .btn：常显描边与底色；禁用走 .btn:disabled。
        let btn_at = INDEX_HTML.find(".btn {").expect("缺 .btn 规则");
        let btn = &INDEX_HTML[btn_at..(btn_at + 260).min(INDEX_HTML.len())];
        assert!(
            btn.contains("border: 1px solid var(--ctl-border)"),
            "恢复默认必须常显描边（不能只在 hover 时才出现）"
        );
        assert!(
            btn.contains("background: var(--ctl)"),
            "恢复默认必须常显底色"
        );
        assert!(
            INDEX_HTML.contains(".btn:disabled { opacity: .5; cursor: default; }"),
            "已是默认值时必须整体变淡且不可点"
        );

        // ③ 设置入口：宽度回满（不再 fit-content），靠底部容器 s2 内边距自然收成 154px 并居中；
        //    设置页顶部「返回」共用同一个 .settings-entry，绝不能一起被改窄。
        let entry_at = INDEX_HTML.find(".settings-entry {").expect("缺 .settings-entry");
        let entry = &INDEX_HTML[entry_at..(entry_at + 260).min(INDEX_HTML.len())];
        assert!(
            entry.contains("width: 100%"),
            "「返回」与「设置」共用 .settings-entry，宽度必须是满宽（收窄只能靠容器内边距）"
        );
        assert!(
            !entry.contains("width: fit-content"),
            "不得再对 .settings-entry 本体做 fit-content 收窄（会把「返回」一起改窄）"
        );
        assert!(
            INDEX_HTML.contains(".rail-foot { margin-top: auto; padding: var(--s2) var(--s2) var(--s3); }"),
            "左栏底部必须左右各留 8px：设置按钮自然收成 154px 且水平居中，并与下边界留 12px"
        );

        // ④ 数值在滑轨右侧：同一行里 slider 之后紧跟百分比元素
        for (slider, value) in [
            ("bg-idle-alpha", "idle-alpha-val"),
            ("bg-hover-alpha", "hover-alpha-val"),
        ] {
            let slider_at = INDEX_HTML
                .find(&format!("id=\"{slider}\""))
                .expect("缺不透明度滑条");
            let value_at = INDEX_HTML
                .find(&format!("id=\"{value}\""))
                .expect("缺不透明度数值");
            assert!(
                value_at > slider_at,
                "{value} 必须在 {slider} 之后（数值紧贴滑轨右侧）"
            );
            assert!(
                value_at - slider_at < 200,
                "{value} 必须与 {slider} 在同一行内，不能回到左侧标签下方"
            );
            assert!(
                INDEX_HTML.contains(&format!("id=\"{value}\">"))
                    && INDEX_HTML.contains("textContent = e.target.value + \"%\""),
                "{value} 必须由拖动实时更新并自带 % 号"
            );
        }

        // ⑤ 快捷键卡底部不再有整组重置按钮
        assert!(
            !INDEX_HTML.contains("id=\"hotkeys-reset\""),
            "「全部恢复默认」按钮应已删除（右上角已有整节恢复）"
        );
        assert!(
            !INDEX_HTML.contains("\"hotkeys.reset\": \"全部恢复默认\""),
            "对应词条也应一并删除"
        );
        assert!(
            INDEX_HTML.contains("data-i18n=\"hotkeys.hint\""),
            "冲突提示文案必须保留"
        );
    }

    /// **v1.19.0 / G3（需求 15）**：`启用全局快捷键` 关掉时，下方绑定行必须整体禁用。
    ///
    /// 这条锁的是「主开关 → 行控件」的联动，不锁具体文案：行内两个按钮都要写
    /// `disabled`，整行要挂 `.dimmed`（否则看起来还能点），正在录制还要立刻收干净
    /// （Rust 侧此时热键处于挂起状态，漏收会让全局快捷键一直不可用）。
    #[test]
    fn hotkey_rows_follow_the_master_switch() {
        let at = INDEX_HTML
            .find("function renderHotkeys(hk) {")
            .expect("缺 renderHotkeys");
        let tail: String = INDEX_HTML[at..].chars().take(3000).collect();
        let body = tail.as_str();
        assert!(
            body.contains("const off = !hk.enabled;"),
            "禁用态必须由主开关决定"
        );
        assert!(
            body.contains("row.className = \"row\" + (off ? \" dimmed\" : \"\");"),
            "禁用时整行必须挂 .dimmed（否则看不出不可点）"
        );
        assert!(body.contains("rec.disabled = off;"), "「更改」按钮必须禁用");
        assert!(
            body.contains("resetOne.disabled = off;"),
            "行内「恢复默认」↺ 也必须禁用"
        );
        assert!(
            body.contains("if (off && recording)")
                && body.contains("post({ type: \"record\", payload: \"stop\" });"),
            "关主开关时必须立刻结束正在进行的录制"
        );
        assert!(
            INDEX_HTML.contains(".row.dimmed") || INDEX_HTML.contains(".group.dimmed, .row.dimmed"),
            "必须存在 .row.dimmed 的视觉降级规则"
        );

        // 录制入口本身也要挡住禁用态（键盘 / 脚本触发绕不过按钮）
        let start = INDEX_HTML
            .find("function startRecord(action) {")
            .expect("缺 startRecord");
        let start_tail: String = INDEX_HTML[start..].chars().take(200).collect();
        assert!(
            start_tail.contains("if (!state.config.hotkeys.enabled) return;"),
            "startRecord 必须在禁用态直接返回"
        );
    }

    #[test]
    fn nav_icons_are_geometric_svgs() {        // G3：左栏图标全部改为同风格的几何 SVG，不再依赖字符字形。
        for id in [
            "music", "volume", "filter", "gear", "palette", "keyboard", "sliders", "info",
            "back", "search",
        ] {
            assert!(
                INDEX_HTML.contains(&format!("<symbol id=\"ico-{id}\"")),
                "缺少图标 symbol: ico-{id}"
            );
        }
        for glyph in ["♪", "🔊", "⊘", "◐", "⌨", "⚙", "ⓘ", "‹"] {
            assert!(
                !INDEX_HTML.contains(&format!("<span class=\"ico\">{glyph}</span>")),
                "左栏仍有字符图标 {glyph}，应改为 SVG"
            );
        }
        assert_eq!(
            INDEX_HTML.matches("<use href=\"#ico-").count(),
            10,
            "应有 10 处图标引用：3 功能 + 设置入口 + 返回 + 搜索 + 4 设置项"
        );
        assert!(
            INDEX_HTML.contains(".ico svg"),
            "图标必须通过 .ico svg 统一尺寸与颜色"
        );
    }

    /// G4：Win11 桌面规范的硬指标，防止后续改样式时退化。
    #[test]
    fn windows_11_control_specs_are_locked() {
        assert!(
            INDEX_HTML.contains(":focus-visible")
                && INDEX_HTML.contains("outline: 2px solid var(--accent)"),
            "全局键盘焦点必须用 2px 强调色描边"
        );
        assert!(
            INDEX_HTML.contains("prefers-reduced-motion"),
            "必须尊重系统的减少动效设置"
        );
        assert!(
            INDEX_HTML.contains(".switch { position: relative; width: 40px; height: 23px;"),
            "开关尺寸必须是 Win11 规格 40×23"
        );
        assert!(
            INDEX_HTML.contains("translateX(17px)"),
            "开关滑块行程必须与 40×23 尺寸匹配"
        );
        assert!(
            INDEX_HTML.contains("input.slider {\n  width: 120px; height: 20px; margin: 0;"),
            "滑条必须是 120×20 且清掉默认外边距"
        );
        assert!(
            INDEX_HTML.contains(".row .right { display: flex; align-items: center; justify-content: flex-end; gap: var(--s2); flex: 0 0 auto; min-width: 168px; }"),
            "常规行右侧控件区最小宽度必须是 168px"
        );
        assert!(
            INDEX_HTML.contains("select { height: 28px"),
            "下拉框高度必须是 28px"
        );
        assert!(
            INDEX_HTML.contains("height: 32px; padding: 0 12px"),
            "常规按钮高度必须是 32px"
        );
    }

    /// 2026-12-16 统一滑块标准（三项目一致）：滑轨 120×20，与数值间距 6px，
    /// 数值列 44px 右对齐、14/20 常规文字色、tabular-nums（不用等宽字体），
    /// 控件块 170px、行右侧控件区最小宽 ≥170px；颜色行透明度滑块同规格。
    #[test]
    fn sliders_follow_unified_win11_standard() {
        let slider_at = INDEX_HTML.find("input.slider {").expect("缺 input.slider 规则");
        let slider: String = INDEX_HTML[slider_at..].chars().take(320).collect();
        let slider = slider.as_str();
        assert!(
            slider.contains("width: 120px; height: 20px; margin: 0;"),
            "滑条必须是 120×20 且清掉默认外边距"
        );
        assert!(slider.contains("accent-color: var(--accent)"), "滑条填充用强调色");
        assert!(slider.contains("cursor: pointer"), "滑块悬停必须是手型");
        assert!(
            INDEX_HTML.contains("input.slider:disabled { cursor: default; }"),
            "滑块禁用态必须回落系统箭头"
        );

        let ctl_at = INDEX_HTML.find(".row .right.slider-ctl {").expect("缺 slider-ctl 规则");
        let ctl: String = INDEX_HTML[ctl_at..].chars().take(120).collect();
        let ctl = ctl.as_str();
        assert!(ctl.contains("gap: 6px"), "滑轨与数值间距必须是 6px（4 网格唯一登记例外）");
        assert!(ctl.contains("min-width: 170px"), "滑块行右侧控件区最小宽必须是 170px");

        let val_at = INDEX_HTML.find(".slider-val {").expect("缺 slider-val 规则");
        let val: String = INDEX_HTML[val_at..].chars().take(300).collect();
        let val = val.as_str();
        for needle in [
            "width: 44px",
            "text-align: right",
            "font-family: var(--font)",
            "font-size: 14px",
            "line-height: 20px",
            "color: var(--text)",
            "font-variant-numeric: tabular-nums",
        ] {
            assert!(val.contains(needle), "滑块数值列缺少 {needle}");
        }
        assert!(!val.contains("--font-mono"), "滑块数值不是代码，不许用等宽字体");

        for (slider_id, val_id) in [
            ("bg-idle-alpha", "idle-alpha-val"),
            ("bg-hover-alpha", "hover-alpha-val"),
        ] {
            let block = format!(
                "<div class=\"right slider-ctl\">\n            <input type=\"range\" id=\"{slider_id}\" class=\"slider\" min=\"1\" max=\"100\" step=\"1\">\n            <span class=\"slider-val\" id=\"{val_id}\">"
            );
            assert!(
                INDEX_HTML.contains(&block),
                "{slider_id} / {val_id} 必须使用 .right.slider-ctl + .slider-val（不再挂 .mono）"
            );
            // 拖动只改本地显示：input 事件只刷新百分比文字，绝不发 set；落盘仍由 change（bind）触发
            let at = INDEX_HTML
                .find(&format!("document.getElementById(\"{slider_id}\").addEventListener(\"input\""))
                .expect("缺滑条 input 监听");
            let body: String = INDEX_HTML[at..].chars().take(170).collect();
            assert!(
                body.contains("textContent = e.target.value + \"%\""),
                "{slider_id} 拖动时必须实时刷新百分比"
            );
            assert!(
                !body.contains("set("),
                "{slider_id} 拖动时只改本地显示，不许每动一格就发命令"
            );
            assert!(
                INDEX_HTML.contains(&format!("bind(\"{slider_id}\", \"appearance.")),
                "{slider_id} 必须经 bind（change 事件）才落盘"
            );
        }
    }

    /// G4 返工：歌词 / 媒体筛选的布局契约，防止独占按钮行与孤零零的操作列回来。
    #[test]
    fn win11_layout_actions_live_in_group_heads() {
        assert!(
            INDEX_HTML.contains(".group-head {") && INDEX_HTML.contains(".group-actions"),
            "组标题必须支持右侧操作区"
        );
        let dirs_card = INDEX_HTML.find("id=\"lyrics-dirs-card\"").expect("缺目录卡片");
        let dir_add = INDEX_HTML.find("id=\"dir-add\"").expect("缺添加目录按钮");
        assert!(dir_add < dirs_card, "「添加」必须放在组标题右侧，不能独占卡片内一行");

        // G5：刷新按钮跟着段标题走，仍在「检测到的应用」标题右侧，不独占一行。
        let detected_card = INDEX_HTML.find("id=\"detected-card\"").expect("缺检测段");
        let detected_refresh = INDEX_HTML
            .find("id=\"detected-refresh\"")
            .expect("缺刷新按钮");
        let head_at = INDEX_HTML[..detected_refresh]
            .rfind("class=\"sec-head\"")
            .expect("检测段必须有段标题");
        assert!(
            detected_card < head_at && head_at < detected_refresh,
            "「刷新」必须在检测段的段标题右侧（同排），不能独占一行"
        );

        // 少选项下拉框统一改为分段控件
        for seg in ["bg-idle-mode", "bg-mode", "volume-scope", "volume-step", "language"] {
            assert!(
                INDEX_HTML.contains(&format!("data-seg=\"{seg}\"")),
                "缺少分段控件 {seg}"
            );
            assert!(
                !INDEX_HTML.contains(&format!("id=\"{seg}\"")),
                "{seg} 仍是旧下拉框"
            );
        }
        assert!(
            !INDEX_HTML.contains("class=\"value\" id=\"volume-scope\""),
            "音量范围必须可切换，不能再是只读静态值"
        );

        // 两行式字段：输入/路径占满左侧，操作按钮靠右
        assert!(
            INDEX_HTML.contains("class=\"field-main\""),
            "缺两行式字段容器"
        );
        assert!(
            INDEX_HTML.contains("class=\"path\" id=\"lyrics-cache-dir\""),
            "缓存路径必须是独立一行的路径文本"
        );
        assert!(
            INDEX_HTML.contains("id=\"filter-mode-seg\""),
            "筛选方式必须是分段控件"
        );
    }

    /// **v2.2.0**：音量「调节范围」从只读文字改成两档分段控件（系统音量 / 当前播放器）。
    ///
    /// 一次锁死：控件形态、两个 `data-value`、`bindSeg` 的配置路径、回推渲染、
    /// 中英词条，以及旧的「暂不可用」说明必须彻底消失。路径写错一处就是
    /// 「点了不生效」或「重开又跳回去」，页面上看不出来。
    #[test]
    fn volume_scope_is_two_state_seg() {
        let start = INDEX_HTML
            .find("id=\"group-volume\"")
            .expect("缺音量页");
        let end = INDEX_HTML[start..].find("</section>").expect("没有闭合");
        let body = &INDEX_HTML[start..start + end];

        assert!(
            body.contains("data-seg=\"volume-scope\""),
            "调节范围必须是分段控件"
        );
        assert!(
            !body.contains("id=\"volume-scope\""),
            "调节范围不能再是只读静态值"
        );
        for value in ["system", "current_player"] {
            assert!(
                body.contains(&format!("data-value=\"{value}\"")),
                "调节范围缺 data-value={value}"
            );
        }
        assert!(
            INDEX_HTML.contains("bindSeg(\"volume-scope\", \"volume.scope\", \"str\")"),
            "分段控件必须绑定 volume.scope"
        );
        assert!(
            INDEX_HTML.contains("setSegValue(\"volume-scope\", c.volume.scope)"),
            "render() 必须按配置回填选中态"
        );
        for (key, zh, en) in [
            ("volume.scope.system", "系统音量", "System"),
            ("volume.scope.current", "当前播放器", "Current player"),
        ] {
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{zh}\"")),
                "缺中文词条 {key}"
            );
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{en}\"")),
                "缺英文词条 {key}"
            );
        }
        assert!(
            !INDEX_HTML.contains("「当前播放器」暂不可用"),
            "旧的「暂不可用」说明必须删干净"
        );
    }

    /// **v2.2.0**：「提示停留」不再作为设置项，固定 1.5s（`ui::interaction::VOLUME_HUD_MS`）。
    ///
    /// 页面控件、中英词条、桥接路径三处必须一起消失；只删控件不删绑定会留下
    /// 一条永远写不进去的死路径。
    #[test]
    fn volume_hud_duration_is_not_a_setting_anymore() {
        for gone in ["volume.hud", "volume-hud", "volume.hud_ms"] {
            assert!(
                !INDEX_HTML.contains(gone),
                "提示停留必须彻底从页面消失：{gone}"
            );
        }
        assert!(
            !INDEX_HTML.contains("bindSeg(\"volume-hud\""),
            "桥接绑定也要删掉"
        );
        assert!(
            INDEX_HTML.contains("data-i18n=\"volume.step\""),
            "每次步进仍应保留"
        );
    }

    /// **v1.21.0（G5）**：媒体筛选三卡合一——一张卡、三段、三个段标题 + 段间分隔线。
    #[test]
    fn filter_three_cards_merge_into_one_with_sec_heads() {
        let start = INDEX_HTML
            .find("id=\"group-blacklist\"")
            .expect("缺媒体筛选页");
        let end = INDEX_HTML[start..].find("</section>").expect("没有闭合");
        let body = &INDEX_HTML[start..start + end];

        // ① 只剩两组（总开关 + 筛选设置），也只剩两张卡
        assert_eq!(
            body.matches("class=\"group\"").count(),
            2,
            "媒体筛选页应只剩「总开关」与「筛选设置」两组"
        );
        assert_eq!(
            body.matches("class=\"card\"").count(),
            2,
            "只允许总开关卡 + 合并后的筛选卡"
        );
        assert!(
            body.contains("data-i18n=\"filter.group.settings\""),
            "合并卡需要一个组标题（filter.group.settings）"
        );
        for (zh, en) in [("筛选设置", "Filter settings")] {
            assert!(
                INDEX_HTML.contains(&format!("\"filter.group.settings\": \"{zh}\"")),
                "缺中文词条：{zh}"
            );
            assert!(
                INDEX_HTML.contains(&format!("\"filter.group.settings\": \"{en}\"")),
                "缺英文词条：{en}"
            );
        }

        // ② 三段顺序：筛选方式 → 名单 → 检测到的应用
        let mode = body.find("id=\"filter-mode-card\"").expect("缺筛选方式段");
        let list = body.find("id=\"filter-list-card\"").expect("缺名单段");
        let detected = body.find("id=\"detected-card\"").expect("缺检测段");
        assert!(mode < list && list < detected, "三段顺序必须是方式 → 名单 → 检测");
        for sec in ["filter-mode-card", "filter-list-card", "detected-card"] {
            let at = body.find(&format!("id=\"{sec}\"")).expect("缺段");
            let tag_start = body[..at].rfind('<').expect("段起点");
            assert!(
                body[tag_start..at].contains("class=\"sec\""),
                "{sec} 必须用 .sec 包裹（段间分隔线靠 .sec + .sec 画）"
            );
        }

        // ③ 三个段标题：筛选方式 / 黑名单（动态）/ 检测到的应用
        assert_eq!(
            body.matches("class=\"sec-head\"").count(),
            3,
            "合并卡里应恰好三个段标题"
        );
        let mode_head = body
            .find("data-i18n=\"filter.group.mode\"")
            .expect("缺「筛选方式」段标题");
        let list_head = body.find("id=\"filter-title\"").expect("缺名单段标题");
        let detected_head = body
            .find("data-i18n=\"blacklist.detected.title\"")
            .expect("缺「检测到的应用」段标题");
        assert!(
            mode_head < list_head && list_head < detected_head,
            "段标题顺序必须与三段内容一致"
        );

        // ④ 分隔线样式在位
        assert!(
            INDEX_HTML.contains(".sec + .sec { border-top: 1px solid var(--border); }"),
            "段与段之间必须有分隔线"
        );
        assert!(INDEX_HTML.contains(".sec-head {"), "缺段标题样式");

        // ⑤ 段内列表：左右 16px 内边距、上下留白、末段补底（验收回修「间距不好看」）
        assert!(
            INDEX_HTML.contains(
                ".sec > .list { padding: var(--s3) var(--s4) 0; gap: var(--s2); }"
            ),
            "段内列表必须左右与卡片内边距对齐、上下留白"
        );
        assert!(
            INDEX_HTML.contains(".sec > .list:last-child { padding-bottom: var(--s3); }"),
            "最后一段的列表要补底部内边距，不能贴卡片下沿"
        );
        assert!(
            INDEX_HTML.contains(".sec > .list + .row { border-top: 0; padding-top: var(--s2); }"),
            "列表与输入行之间靠留白分组，不再画分隔线"
        );
    }

    /// v1.21.0（G4 回修）：三处「总开关」的文案统一成短名，旧的长句必须彻底消失。
    #[test]
    fn master_switch_names_are_short_and_consistent() {
        for (key, want) in [
            ("volume.wheel", "音量调节"),
            ("filter.enabled", "媒体筛选"),
            ("hotkeys.enabled", "全局快捷键"),
        ] {
            assert!(
                INDEX_HTML.contains(&format!("\"{key}\": \"{want}\"")),
                "{key} 的中文文案应为「{want}」"
            );
        }
        for gone in ["滚轮调节", "启用媒体筛选", "启用全局快捷键"] {
            assert!(!INDEX_HTML.contains(gone), "旧文案「{gone}」必须彻底消失");
        }
        assert!(
            !INDEX_HTML.contains("\"hotkeys.group\""),
            "快捷键页组标题改用通用 common.master，不再单开 hotkeys.group"
        );

        let start = INDEX_HTML
            .find("id=\"group-hotkeys\"")
            .expect("缺快捷键页");
        let end = INDEX_HTML[start..].find("</section>").expect("没有闭合");
        let body = &INDEX_HTML[start..start + end];
        assert_eq!(
            body.matches("data-i18n=\"common.master\"").count(),
            1,
            "快捷键页必须且只能有一个「总开关」组"
        );
    }

    /// v1.21.0（G4 回修）：音量总开关关闭后，下方两条设置要整片置灰并禁止交互。
    #[test]
    fn volume_master_switch_gates_its_rows() {
        let start = INDEX_HTML
            .find("id=\"group-volume\"")
            .expect("缺音量页");
        let end = INDEX_HTML[start..].find("</section>").expect("没有闭合");
        let body = &INDEX_HTML[start..start + end];

        let switch_at = body.find("id=\"wheel-enabled\"").expect("缺音量总开关");
        let dep_at = body
            .find("data-dep=\"volume\"")
            .expect("音量依赖组必须挂 data-dep=\"volume\"");
        assert!(
            switch_at < dep_at,
            "主开关必须在依赖组之前（依赖组在下面才谈得上置灰）"
        );

        assert!(
            INDEX_HTML.contains("function syncVolumeDeps()"),
            "缺 syncVolumeDeps 置灰函数"
        );
        assert!(
            INDEX_HTML.contains("[data-dep='volume']"),
            "syncVolumeDeps 必须遍历 data-dep=volume"
        );
        assert!(
            INDEX_HTML.contains("addEventListener(\"change\", syncVolumeDeps)"),
            "总开关点击即刷新置灰态，不等 Rust 回推"
        );
        assert!(
            INDEX_HTML.contains("syncVolumeDeps();"),
            "render() 必须重贴置灰态"
        );
        for seg in ["volume-scope", "volume-step"] {
            assert!(
                INDEX_HTML.contains(&format!("[data-seg='{seg}'] button")),
                "关闭总开关后 {seg} 的按钮要 disabled"
            );
        }
    }

    /// 取 i18n 字典里某个键的全部取值（中、英各一条）。
    fn i18n_values(key: &str) -> Vec<&'static str> {
        let needle = format!("\"{key}\": \"");
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(at) = INDEX_HTML[from..].find(needle.as_str()) {
            let start = from + at + needle.len();
            let rest = &INDEX_HTML[start..];
            let end = rest.find('"').expect("i18n 值必须闭合");
            out.push(&rest[..end]);
            from = start + end + 1;
        }
        out
    }

    /// G1：两处旧文案必须随功能删除一起清掉。
    ///
    /// - 「显示小组件」v1.19.0 已整体删除，恢复默认确认不得再提；
    /// - 手动输入进程名 v1.22.0 已删除，检测行按钮的悬停提示不得再教用户去输入。
    #[test]
    fn removed_features_do_not_leak_into_settings_copy() {
        let general = i18n_values("reset.msg.general");
        assert_eq!(general.len(), 2, "中英字典各一条");
        for v in general {
            assert!(
                !v.contains("小组件显示") && !v.contains("widget visibility"),
                "恢复默认确认还在提已删除的「显示小组件」：{v}"
            );
        }

        let unparsed = i18n_values("blacklist.detected.unparsed.title");
        assert_eq!(unparsed.len(), 2, "中英字典各一条");
        for v in unparsed {
            assert!(
                !v.contains("手动输入") && !v.contains("Type the process name"),
                "检测行按钮提示还在教用户手动输入（该入口已删除）：{v}"
            );
        }
    }

    /// G3：设置页「关闭窗口时」必须成套接线——分段控件、二次确认、Esc 兜底。
    #[test]
    fn close_action_segmented_control_and_esc_are_wired() {
        // 1) 分段控件：两个稳定值（与 Rust 的 serde key 一致）+ 双语属性。
        let seg_at = INDEX_HTML
            .find("data-seg=\"close-action\"")
            .expect("缺「关闭窗口时」分段控件");
        let rest = &INDEX_HTML[seg_at..];
        let seg_end = rest.find("<div class=\"row\">").unwrap_or(rest.len());
        let seg = &rest[..seg_end];
        assert!(seg.contains("data-value=\"hide\""), "缺「隐藏到托盘」档");
        assert!(seg.contains("data-value=\"quit\""), "缺「退出程序」档");
        assert!(seg.contains("data-i18n=\"general.close_action.hide\""));
        assert!(seg.contains("data-i18n=\"general.close_action.quit\""));

        // 2) 中英字典成对，组件不靠自己硬编码默认值。
        for key in [
            "general.close_action",
            "general.close_action.hide",
            "general.close_action.quit",
            "quit.confirm.title",
            "quit.confirm.message",
            "quit.confirm.ok",
        ] {
            assert_eq!(i18n_values(key).len(), 2, "{key} 必须中英各一条");
        }
        assert!(INDEX_HTML.contains("setSegValue(\"close-action\", c.general.close_action)"));
        assert!(INDEX_HTML.contains("set(\"general.close_action\""));

        // 3) 改成 quit：先弹确认，确认后才提交；取消不写配置。
        let bind_at = INDEX_HTML
            .find("const root = document.querySelector('.seg[data-seg=\"close-action\"]')")
            .expect("找不到「关闭窗口时」分段的绑定");
        let bind_rest = &INDEX_HTML[bind_at..];
        let bind_end = bind_rest
            .find("bindSeg(\"bg-mode\"")
            .expect("找不到分段绑定代码块的结尾");
        let bind = &bind_rest[..bind_end];
        assert!(
            bind.contains("openQuitConfirm()"),
            "点「退出程序」必须先弹确认框"
        );
        assert!(
            !bind.contains("set(\"general.close_action\", \"quit\")"),
            "未确认前不得直接提交 quit"
        );
        assert!(INDEX_HTML.contains("id=\"quit-confirm\""));
        assert!(INDEX_HTML.contains("id=\"quit-ok\""));
        assert!(INDEX_HTML.contains(
            "setSegValue(\"close-action\", \"quit\");\n  set(\"general.close_action\", \"quit\");"
        ));

        // 4) Esc：先关两个弹窗，再发 windowClose（隐藏/退出由 Rust 读设置决定）。
        let rec_at = INDEX_HTML
            .find("function stopRecord()")
            .expect("找不到快捷键录制收尾函数");
        let rec = &INDEX_HTML[rec_at..rec_at + 600];
        assert!(
            rec.contains("stopImmediatePropagation"),
            "录制态必须吃掉同节点后续监听器，否则 Esc 会顺手关窗"
        );

        let esc_at = INDEX_HTML
            .find("/* G3/G4：Esc 先关弹窗")
            .expect("找不到 Esc 关窗监听器");
        let esc_rest = &INDEX_HTML[esc_at..];
        let esc_end = esc_rest
            .find("/* ---------------- 控件事件")
            .expect("找不到 Esc 监听器的结尾");
        let esc = &esc_rest[..esc_end];
        assert!(esc.contains("getElementById(\"reset-confirm\")"));
        assert!(esc.contains("closeResetConfirm()"));
        assert!(esc.contains("getElementById(\"quit-confirm\")"));
        assert!(esc.contains("closeQuitConfirm()"));
        assert!(esc.contains("payload: \"windowClose\""));
    }
}
