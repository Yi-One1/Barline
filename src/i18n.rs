//! 极简 i18n。词条走编译期 `match`，无分配、无 HashMap、无文件。
//!
//! 设置页的文案不在这里——它在内嵌 HTML 里自带字典（§14.6），
//! 避免 200+ 词条跨语言重复维护。

use windows::Win32::Globalization::GetUserDefaultUILanguage;

/// 界面语言。`System` 只存在于配置层（见 `config::LangSerde`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang {
    #[default]
    Zh,
    En,
}

impl Lang {
    /// 从配置枚举映射。`System` → 探测系统语言。
    pub fn from_serde(v: crate::config::LangSerde) -> Self {
        match v {
            crate::config::LangSerde::Zh => Lang::Zh,
            crate::config::LangSerde::En => Lang::En,
            crate::config::LangSerde::System => detect_system_lang(),
        }
    }
}

/// 探测系统 UI 语言：`PRIMARYLANGID(LANG_CHINESE) == 0x04` → 中文，其余 → 英文。
pub fn detect_system_lang() -> Lang {
    // SAFETY: GetUserDefaultUILanguage 无参数、无副作用，返回当前用户 UI 的 LANGID。
    let langid = unsafe { GetUserDefaultUILanguage() };
    let primary = langid & 0x03FF;
    if primary == 0x04 {
        Lang::Zh
    } else {
        Lang::En
    }
}

/// 词条查表。未知 key 返回 key 本身（便于发现漏配，不会 panic）。
///
/// v1.8.1（G6）：删掉 12 条**零调用点**的词条（`app.name` / `app.tagline` /
/// `btn.play` / `btn.pause` / `btn.prev` / `btn.next` / `menu.separator` /
/// `state.no_session` / `state.playing` / `state.paused` / `state.fallback` /
/// `state.no_cover`）。它们只有 zh/en 两条定义、没有任何 `t()` 调用点；
/// 实际活着的只有 `state.unknown_track` / `state.unknown_artist`。
pub fn t(lang: Lang, key: &'static str) -> &'static str {
    match (lang, key) {
        // ---------------- 通用 ----------------
        // ---------------- 播放态 ----------------
        (Lang::Zh, "state.unknown_track") => "未知曲目",
        (Lang::En, "state.unknown_track") => "Unknown track",
        (Lang::Zh, "state.unknown_artist") => "未知艺术家",
        (Lang::En, "state.unknown_artist") => "Unknown artist",
        // WASAPI 兜底态（PRD P1-08）：没有曲目元数据，只显示「正在播放 / 已暂停」+ 来源应用名
        (Lang::Zh, "state.now_playing") => "正在播放",
        (Lang::En, "state.now_playing") => "Now Playing",
        (Lang::Zh, "state.paused") => "已暂停",
        (Lang::En, "state.paused") => "Paused",

        // ---------------- 歌词 ----------------
        (Lang::Zh, "lyric.loading") => "♪ 歌词加载中…",
        (Lang::En, "lyric.loading") => "♪ Loading lyrics…",
        (Lang::Zh, "lyric.missing") => "♪ 暂无歌词",
        (Lang::En, "lyric.missing") => "♪ No lyrics",

        // ---------------- 托盘 / 菜单 ----------------
        (Lang::Zh, "tray.tip") => "曲栏 Barline",
        // v1.20.0（G2）：托盘不再提供「拉黑/恢复当前应用」，相关词条整组删除。
        // 模式切换提示：说清"现在哪一种规则在跑"，这是切换控件唯一的反馈渠道。
        (Lang::Zh, "toast.filter.mode.blacklist") => "已切换为黑名单模式：名单内的应用不被接管",
        (Lang::En, "toast.filter.mode.blacklist") => {
            "Blacklist mode: apps on the list are ignored"
        }
        (Lang::Zh, "toast.filter.mode.whitelist") => "已切换为白名单模式：只接管名单内的应用",
        (Lang::En, "toast.filter.mode.whitelist") => {
            "Whitelist mode: only apps on the list are picked up"
        }
        (Lang::Zh, "settings.webview_missing_title") => "需要 WebView2 运行时",
        (Lang::En, "settings.webview_missing_title") => "WebView2 Runtime required",
        (Lang::Zh, "settings.webview_missing_body") => "设置页需要 Microsoft Edge WebView2 运行时，小组件本身不受影响。\n\n是否现在打开下载页？",
        (Lang::En, "settings.webview_missing_body") => {
            "The settings page needs the Microsoft Edge WebView2 Runtime. The widget itself keeps working.\n\nOpen the download page now?"
        }
        (Lang::Zh, "tray.conflict_title") => "曲栏",
        (Lang::En, "tray.conflict_title") => "Barline",
        (Lang::Zh, "tray.conflict_text") => "部分快捷键被其他程序占用，可在设置中改绑",
        (Lang::En, "tray.conflict_text") => {
            "Some hotkeys are taken by other apps. Rebind them in Settings."
        }
        (Lang::En, "tray.tip") => "Barline",
        // v1.1.22：托盘菜单与小组件右键菜单共用这一条，中文去掉「显示」二字
        (Lang::Zh, "menu.settings") => "设置",
        (Lang::En, "menu.settings") => "Settings",
        // v1.20.0（G2/G3）：显式「主界面」入口与只读版本行
        (Lang::Zh, "menu.main") => "主界面",
        (Lang::En, "menu.main") => "Main window",
        (Lang::Zh, "menu.version") => "版本",
        (Lang::En, "menu.version") => "Version",
        (Lang::Zh, "menu.quit") => "退出",
        (Lang::En, "menu.quit") => "Quit",

        // ---------------- 右键菜单（M2/T08） ----------------
        (Lang::Zh, "menu.toggle_lyrics") => "显示歌词",
        (Lang::En, "menu.toggle_lyrics") => "Show lyrics",
        // v1.20.0（G3）：4 个背景项与「关于」已从小组件菜单删除；
        // 背景仍在设置页「外观」里调，关于页也在设置页里。
        // v1.1.16：menu.shuffle / menu.repeat 已随菜单项删除（播放器普遍拒绝
        // SMTC 远程循环/随机，功能形同虚设）

        // ---------------- 播控 / HUD（M2） ----------------
        (Lang::Zh, "hud.volume") => "音量",
        (Lang::En, "hud.volume") => "Volume",

        // ---------------- 黑名单 toast（v1.9.0 / G7，ARCH-G7 §8.2）----------------
        // 设置页的静态标签在 index.html 自带字典里（blacklist.*）；这里只管
        // Rust 发的 toast 与托盘菜单文案。`blacklist.hint.match` 的末句口径
        // 采用 PRD P0-06 版（「从「检测到的应用」里加入最稳」）。
        (Lang::Zh, "toast.blacklist.added") => "已加入黑名单",
        (Lang::En, "toast.blacklist.added") => "Added to the blacklist",
        (Lang::Zh, "toast.blacklist.dup") => "已在黑名单中",
        (Lang::En, "toast.blacklist.dup") => "Already in the blacklist",
        (Lang::Zh, "toast.blacklist.empty") => "请输入进程名",
        (Lang::En, "toast.blacklist.empty") => "Enter a process name",
        (Lang::Zh, "toast.blacklist.invalid") => "进程名不支持通配符或路径之外的特殊字符",
        (Lang::En, "toast.blacklist.invalid") => "Process name cannot contain wildcards or special characters",
        (Lang::Zh, "toast.blacklist.too_long") => "进程名过长（最多 260 字符）",
        (Lang::En, "toast.blacklist.too_long") => "Process name too long (max 260)",
        (Lang::Zh, "toast.blacklist.full") => "黑名单已满（上限 200 条）",
        (Lang::En, "toast.blacklist.full") => "The blacklist is full (max 200)",
        (Lang::Zh, "toast.blacklist.removed") => "已从黑名单移除",
        (Lang::En, "toast.blacklist.removed") => "Removed from the blacklist",
        (Lang::Zh, "toast.blacklist.cleared") => "黑名单已清空",
        (Lang::En, "toast.blacklist.cleared") => "Blacklist cleared",
        (Lang::Zh, "toast.blacklist.unverified") => "已加入。这个进程名还没在这台机器上出现过；如果之后没生效，请到「检测到的应用」里点「加入」。",
        (Lang::En, "toast.blacklist.unverified") => "Added. This process name hasn't been seen on this machine yet — if it doesn't take effect, use Add in \"Detected apps\" instead.",
        (Lang::Zh, "toast.blacklist.enum_failed") => "未检测到正在播放的应用",
        (Lang::En, "toast.blacklist.enum_failed") => "No playing apps detected",
        // ---------------- 白名单（v1.12.0）----------------
        // 语义：为空 = 不启用；非空 = 只接管名单内的应用。
        (Lang::Zh, "toast.whitelist.added") => "已加入白名单",
        (Lang::En, "toast.whitelist.added") => "Added to the whitelist",
        (Lang::Zh, "toast.whitelist.dup") => "已在白名单中",
        (Lang::En, "toast.whitelist.dup") => "Already in the whitelist",
        (Lang::Zh, "toast.whitelist.empty") => "请输入进程名",
        (Lang::En, "toast.whitelist.empty") => "Enter a process name",
        (Lang::Zh, "toast.whitelist.invalid") => "进程名不支持通配符或路径之外的特殊字符",
        (Lang::En, "toast.whitelist.invalid") => "Process name cannot contain wildcards or special characters",
        (Lang::Zh, "toast.whitelist.too_long") => "进程名过长（最多 260 字符）",
        (Lang::En, "toast.whitelist.too_long") => "Process name too long (max 260)",
        (Lang::Zh, "toast.whitelist.full") => "白名单已满（上限 200 条）",
        (Lang::En, "toast.whitelist.full") => "The whitelist is full (max 200)",
        (Lang::Zh, "toast.whitelist.removed") => "已从白名单移除",
        (Lang::En, "toast.whitelist.removed") => "Removed from the whitelist",
        (Lang::Zh, "toast.whitelist.cleared") => "白名单已清空",
        (Lang::En, "toast.whitelist.cleared") => "Whitelist cleared",
        (Lang::Zh, "toast.whitelist.unverified") => "已加入白名单。这个进程名还没在这台机器上出现过；如果之后没生效，请到「检测到的应用」里点「加入白名单」。",
        (Lang::En, "toast.whitelist.unverified") => "Added to the whitelist. This process name hasn't been seen on this machine yet — if it doesn't take effect, use Add to whitelist in \"Detected apps\" instead.",
        // v1.11.0：歌词缓存一键清空
        (Lang::Zh, "toast.cache.cleared") => "歌词缓存已清空，正在重新查找这首歌",
        (Lang::En, "toast.cache.cleared") => "Lyric cache cleared — looking this track up again",
        // ---------------- 兜底 ----------------
        (_, _) => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_keys_translated() {
        assert_eq!(t(Lang::Zh, "menu.quit"), "退出");
        assert_eq!(t(Lang::En, "menu.quit"), "Quit");
    }

    #[test]
    fn unknown_key_falls_back_to_key() {
        assert_eq!(t(Lang::Zh, "no.such.key"), "no.such.key");
    }

    /// 契约回归（v1.9.0 / G7）：黑名单相关 toast 词条必须中英双语都存在且非空。
    /// `t()` 未知 key 原样返回（`i18n.rs` 兜底）——
    /// **没有这条测试就发现不了漏翻**，界面上会直接显示裸键名。
    ///
    /// v1.20.0（G2）：托盘「拉黑/恢复」入口已删除，`menu.*` 的 5 条词条同步移除；
    /// 这里只保留设置页仍在使用的 toast。
    #[test]
    fn blacklist_keys_are_bilingual_and_non_empty() {
        for key in [
            "toast.filter.mode.blacklist",
            "toast.filter.mode.whitelist",
            "toast.blacklist.added",
            "toast.blacklist.dup",
            "toast.blacklist.empty",
            "toast.blacklist.invalid",
            "toast.blacklist.too_long",
            "toast.blacklist.full",
            "toast.blacklist.removed",
            "toast.blacklist.cleared",
            "toast.blacklist.unverified",
            "toast.blacklist.enum_failed",
            // v1.12.0 白名单
            "toast.whitelist.added",
            "toast.whitelist.dup",
            "toast.whitelist.empty",
            "toast.whitelist.invalid",
            "toast.whitelist.too_long",
            "toast.whitelist.full",
            "toast.whitelist.removed",
            "toast.whitelist.cleared",
            "toast.whitelist.unverified",
        ] {
            for lang in [Lang::Zh, Lang::En] {
                assert_ne!(t(lang, key), key, "{lang:?} 缺词条 {key}");
                assert!(!t(lang, key).is_empty(), "{lang:?} 词条为空：{key}");
            }
        }
        // 旧命名空间不得残留（黑名单 toast 一律走 i18n.rs，不在 app.rs 写中英 match）
        assert_eq!(t(Lang::Zh, "blacklist.invalid"), "blacklist.invalid");
    }

    /// 契约回归（v1.1.22）：托盘菜单与右键菜单共用的「设置」项，中文只留两字。
    /// 改回「显示设置」会让两个菜单一起变形，必须被这条测试拦住。
    #[test]
    fn menu_settings_label_is_short() {
        assert_eq!(t(Lang::Zh, "menu.settings"), "设置");
        assert_eq!(t(Lang::En, "menu.settings"), "Settings");
    }

    /// v1.20.0（G2）：托盘/小组件共用「主界面」「版本」两条词条。
    #[test]
    fn menu_main_and_version_labels_exist() {
        assert_eq!(t(Lang::Zh, "menu.main"), "主界面");
        assert_eq!(t(Lang::En, "menu.main"), "Main window");
        assert_eq!(t(Lang::Zh, "menu.version"), "版本");
        assert_eq!(t(Lang::En, "menu.version"), "Version");
    }

    /// WASAPI 兜底态的主行文案（PRD P1-08）：中英都必须有，不能漏成裸键名。
    #[test]
    fn fallback_now_playing_label_is_bilingual() {
        assert_eq!(t(Lang::Zh, "state.now_playing"), "正在播放");
        assert_eq!(t(Lang::En, "state.now_playing"), "Now Playing");
    }
}
