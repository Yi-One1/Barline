//! 原生设置窗文案（从内嵌 HTML 的 `I18N` 字典逐条搬来，zh/en 同源）。
//!
//! 设置页文案原先只在 HTML 的 JS 字典里；原生化后逐组搬到这里。
//! 未知 key 返回 key 本身（与 `crate::i18n::t` 一致，便于发现漏配）。
use crate::i18n::Lang;

/// 查设置页文案。
pub fn t(lang: Lang, key: &'static str) -> &'static str {
    match (lang, key) {
        // ---- 导航 ----
        (Lang::Zh, "nav.lyrics") => "歌词",
        (Lang::En, "nav.lyrics") => "Lyrics",
        (Lang::Zh, "nav.volume") => "音量",
        (Lang::En, "nav.volume") => "Volume",
        (Lang::Zh, "nav.blacklist") => "媒体筛选",
        (Lang::En, "nav.blacklist") => "Media filter",
        (Lang::Zh, "nav.general") => "通用",
        (Lang::En, "nav.general") => "General",
        (Lang::Zh, "nav.appearance") => "外观",
        (Lang::En, "nav.appearance") => "Appearance",
        (Lang::Zh, "nav.hotkeys") => "快捷键",
        (Lang::En, "nav.hotkeys") => "Hotkeys",
        (Lang::Zh, "nav.about") => "关于",
        (Lang::En, "nav.about") => "About",
        // ---- 通用 ----
        (Lang::Zh, "common.master") => "总开关",
        (Lang::En, "common.master") => "Master switch",
        (Lang::Zh, "common.reset") => "恢复默认设置",
        (Lang::En, "common.reset") => "Reset to defaults",
        // ---- 音量 ----
        (Lang::Zh, "volume.sub") => "滚轮在小组件上滚动即可调音量。",
        (Lang::En, "volume.sub") => "Scroll on the widget to change volume.",
        (Lang::Zh, "volume.group") => "滚轮与步进",
        (Lang::En, "volume.group") => "Wheel & step",
        (Lang::Zh, "volume.wheel") => "音量调节",
        (Lang::En, "volume.wheel") => "Volume adjustment",
        (Lang::Zh, "volume.scope") => "调节范围",
        (Lang::En, "volume.scope") => "Scope",
        (Lang::Zh, "volume.scope.desc") => "系统音量会改变整机音量；当前播放器只改正在发声的那个应用。",
        (Lang::En, "volume.scope.desc") => {
            "System volume changes everything; Current player only changes the app that is playing."
        }
        (Lang::Zh, "volume.scope.system") => "系统音量",
        (Lang::En, "volume.scope.system") => "System",
        (Lang::Zh, "volume.scope.current") => "当前播放器",
        (Lang::En, "volume.scope.current") => "Current player",
        (Lang::Zh, "volume.step") => "每次步进",
        (Lang::En, "volume.step") => "Step",
        // ---- 歌词 ----
        (Lang::Zh, "lyrics.sub") => "缓存歌词与本地 .lrc 的先后可在下方切换；在线歌词只在前两者都没有时使用。",
        (Lang::En, "lyrics.sub") => "Choose whether cached lyrics or local .lrc files come first; online lyrics are used only when neither is available.",
        (Lang::Zh, "lyrics.enabled") => "显示歌词",
        (Lang::En, "lyrics.enabled") => "Show lyrics",
        (Lang::Zh, "lyrics.group.display") => "歌词显示",
        (Lang::En, "lyrics.group.display") => "Lyrics display",
        (Lang::Zh, "lyrics.sweep") => "卡拉OK式歌词",
        (Lang::En, "lyrics.sweep") => "Karaoke-style lyrics",
        (Lang::Zh, "lyrics.online") => "在线歌词",
        (Lang::En, "lyrics.online") => "Online lyrics",
        (Lang::Zh, "lyrics.online.desc") => "lrclib 与网易云音乐并发查询，谁先返回可用结果用谁；8 秒内必有结论。",
        (Lang::En, "lyrics.online.desc") => "Queries lrclib and NetEase Cloud Music in parallel; the first usable result wins, with an 8-second cap.",
        (Lang::Zh, "lyrics.writeback") => "自动下载歌词",
        (Lang::En, "lyrics.writeback") => "Auto-download lyrics",
        (Lang::Zh, "lyrics.writeback.desc") => "只新建、不覆盖已有文件；保存到下方「歌词目录」的下载目录：{path}。",
        (Lang::En, "lyrics.writeback.desc") => "New files only — never overwrites; saved to the Download folder under Lyric folders: {path}.",
        (Lang::Zh, "lyrics.read_order") => "歌词读取顺序",
        (Lang::En, "lyrics.read_order") => "Lyric lookup order",
        (Lang::Zh, "lyrics.read_order.desc") => "缓存优先：先读内存/磁盘缓存；本地优先：先按下方歌词目录顺序查找。",
        (Lang::En, "lyrics.read_order.desc") => "Cache first: memory/disk before lyric folders. Local first: lyric folders before the cache; folder order is the list below.",
        (Lang::Zh, "lyrics.read_order.cache") => "缓存歌词优先",
        (Lang::En, "lyrics.read_order.cache") => "Cache-first",
        (Lang::Zh, "lyrics.read_order.local") => "本地歌词优先",
        (Lang::En, "lyrics.read_order.local") => "Local-first",
        (Lang::Zh, "lyrics.dirs") => "歌词目录",
        (Lang::En, "lyrics.dirs") => "Lyric folders",
        (Lang::Zh, "lyrics.dirs.add") => "添加",
        (Lang::En, "lyrics.dirs.add") => "Add",
        (Lang::Zh, "lyrics.dirs.change") => "更改",
        (Lang::En, "lyrics.dirs.change") => "Change",
        (Lang::Zh, "lyrics.dirs.empty") => "还没有添加目录",
        (Lang::En, "lyrics.dirs.empty") => "No folders yet",
        (Lang::Zh, "lyrics.dirs.local") => "本地",
        (Lang::En, "lyrics.dirs.local") => "Local",
        (Lang::Zh, "lyrics.dirs.download") => "下载",
        (Lang::En, "lyrics.dirs.download") => "Download",
        (Lang::Zh, "lyrics.dirs.reset") => "恢复默认",
        (Lang::En, "lyrics.dirs.reset") => "Reset",
        // ---- 通用 ----
        (Lang::Zh, "general.sub") => "开机自启动、启动时最小化、关闭行为、语言与点击行为。",
        (Lang::En, "general.sub") => "Autostart, start-minimized, close behaviour, language and click behaviour.",
        (Lang::Zh, "general.group") => "启动与显示",
        (Lang::En, "general.group") => "Startup & display",
        (Lang::Zh, "general.group.storage") => "数据与缓存",
        (Lang::En, "general.group.storage") => "Data & cache",
        (Lang::Zh, "general.autostart") => "开机自启动",
        (Lang::En, "general.autostart") => "Start with Windows",
        (Lang::Zh, "general.start_minimized") => "启动时最小化",
        (Lang::En, "general.start_minimized") => "Start minimized",
        (Lang::Zh, "general.start_minimized.desc") => "只在开机自启动时生效；手动启动不受影响。",
        (Lang::En, "general.start_minimized.desc") => "Only applies when started by Windows; manual launch is unaffected.",
        (Lang::Zh, "general.close_action") => "关闭窗口时",
        (Lang::En, "general.close_action") => "When closing the window",
        (Lang::Zh, "general.close_action.hide") => "隐藏到托盘",
        (Lang::En, "general.close_action.hide") => "Hide to tray",
        (Lang::Zh, "general.close_action.quit") => "退出程序",
        (Lang::En, "general.close_action.quit") => "Quit the app",
        (Lang::Zh, "general.language") => "界面语言",
        (Lang::En, "general.language") => "Language",
        (Lang::Zh, "general.lang.system") => "跟随系统",
        (Lang::En, "general.lang.system") => "System",
        (Lang::Zh, "general.tray_single_click") => "左键单击托盘图标",
        (Lang::En, "general.tray_single_click") => "Left-click tray icon",
        (Lang::Zh, "general.tray_double_click") => "左键双击托盘图标",
        (Lang::En, "general.tray_double_click") => "Double-click tray icon",
        (Lang::Zh, "general.widget_double_click") => "左键双击小组件",
        (Lang::En, "general.widget_double_click") => "Double-click the widget",
        (Lang::Zh, "general.click.none") => "无操作",
        (Lang::En, "general.click.none") => "Nothing",
        (Lang::Zh, "general.click.open_app") => "打开软件界面",
        (Lang::En, "general.click.open_app") => "Open app",
        // ---- 存储与缓存 ----
        (Lang::Zh, "storage.dir") => "数据目录",
        (Lang::En, "storage.dir") => "Data folder",
        (Lang::Zh, "storage.dir.desc") => "默认在程序同级 data 文件夹；更改后重启生效，点路径打开目录。",
        (Lang::En, "storage.dir.desc") => "Defaults to a data folder next to the program; applies after restart, click the path to open it.",
        (Lang::Zh, "storage.browse") => "更改",
        (Lang::En, "storage.browse") => "Change",
        (Lang::Zh, "storage.reset") => "恢复默认",
        (Lang::En, "storage.reset") => "Reset",
        (Lang::Zh, "lyrics.cache") => "缓存占用",
        (Lang::En, "lyrics.cache") => "Cache usage",
        (Lang::Zh, "lyrics.cache.clear") => "清空",
        (Lang::En, "lyrics.cache.clear") => "Clear",
        (Lang::Zh, "lyrics.cache.clear.title") => "清空歌词缓存？",
        (Lang::En, "lyrics.cache.clear.title") => "Clear the lyric cache?",
        (Lang::Zh, "lyrics.cache.clear.confirm") => "已缓存的歌词和「查不到」的记录都会删除，之后播放会重新联网查找。你自己保存的 .lrc 文件不受影响。",
        (Lang::En, "lyrics.cache.clear.confirm") => "Cached lyrics and \"not found\" records will be deleted; playback will look them up online again. Your own .lrc files are not affected.",
        (Lang::Zh, "lyrics.cache.usage") => "当前占用 {size} · {files} 个文件",
        (Lang::En, "lyrics.cache.usage") => "Currently using {size} · {files} files",
        (Lang::Zh, "lyrics.cache.usage.more") => "当前占用 {size} · {files}+ 个文件",
        (Lang::En, "lyrics.cache.usage.more") => "Currently using {size} · {files}+ files",
        (Lang::Zh, "lyrics.cache.scanning") => "统计中…",
        (Lang::En, "lyrics.cache.scanning") => "Counting…",
        (Lang::Zh, "lyrics.cache.detail") => "存的是命中歌曲的歌词和「查不到」记录；单条 30 天过期，总量超过 5 MB 时自动清理最旧的。",
        (Lang::En, "lyrics.cache.detail") => "Stores lyrics for matched tracks and \"not found\" records. Entries expire after 30 days; the oldest are pruned beyond 5 MB.",
        // ---- 弹窗 ----
        (Lang::Zh, "common.cancel") => "取消",
        (Lang::En, "common.cancel") => "Cancel",
        (Lang::Zh, "common.reset.confirm") => "恢复默认",
        (Lang::En, "common.reset.confirm") => "Reset",
        (Lang::Zh, "reset.title") => "恢复「{section}」默认设置？",
        (Lang::En, "reset.title") => "Reset “{section}” to defaults?",
        (Lang::Zh, "reset.msg.default") => "只重置这一节，其它设置不受影响；恢复后立即生效。",
        (Lang::En, "reset.msg.default") => "Only this section is reset; everything else stays as is. Changes apply immediately.",
        (Lang::Zh, "reset.msg.appearance") => "会恢复小组件背景、透明度与显示位置，以及本窗口的主题和强调色。",
        (Lang::En, "reset.msg.appearance") => "This restores the widget background, opacity and monitor, plus this window's theme and accent color.",
        (Lang::Zh, "reset.msg.lyrics") => "会清空已添加的本地歌词目录，并恢复歌词开关与在线歌词选项。",
        (Lang::En, "reset.msg.lyrics") => "This clears added local lyric folders and restores the lyric and online options.",
        (Lang::Zh, "reset.msg.blacklist") => "会清空黑名单与白名单，并把筛选方式恢复为黑名单；检测到的应用缓存保留。",
        (Lang::En, "reset.msg.blacklist") => "This clears both lists and sets the filter mode back to blacklist; the detected-app cache is kept.",
        (Lang::Zh, "reset.msg.hotkeys") => "会恢复全部默认按键，并立即重新注册。",
        (Lang::En, "reset.msg.hotkeys") => "This restores all default key bindings and re-registers them immediately.",
        (Lang::Zh, "reset.msg.general") => "会恢复开机自启动、界面语言、托盘与小组件点击行为、关闭窗口行为；数据目录不变。",
        (Lang::En, "reset.msg.general") => "This restores autostart, language, tray and widget click behaviour, and the close behaviour; the data folder is unchanged.",
        (Lang::Zh, "quit.confirm.title") => "关闭窗口时退出程序？",
        (Lang::En, "quit.confirm.title") => "Quit the app when closing the window?",
        (Lang::Zh, "quit.confirm.message") => "设置后点窗口右上角的 × 或按 Esc 会直接退出程序（托盘图标也会消失）。",
        (Lang::En, "quit.confirm.message") => "After this, clicking the title-bar × or pressing Esc will quit the app (the tray icon disappears too).",
        (Lang::Zh, "quit.confirm.ok") => "仍然退出",
        (Lang::En, "quit.confirm.ok") => "Quit anyway",
        // ---- 媒体筛选 ----
        (Lang::Zh, "filter.enabled") => "媒体筛选",
        (Lang::En, "filter.enabled") => "Media filter",
        (Lang::Zh, "filter.sub") => "一次只用一种筛选方式：选哪一档，就只有那一份名单参与判定。另一份会原样保留，切回来还在。",
        (Lang::En, "filter.sub") => "One filter at a time: whichever side is selected is the only list that counts. The other list is kept as-is and comes back when you switch.",
        (Lang::Zh, "filter.group.settings") => "筛选设置",
        (Lang::En, "filter.group.settings") => "Filter settings",
        (Lang::Zh, "filter.group.mode") => "筛选方式",
        (Lang::En, "filter.group.mode") => "Filter mode",
        (Lang::Zh, "filter.mode.current") => "使用名单",
        (Lang::En, "filter.mode.current") => "Active list",
        (Lang::Zh, "filter.mode.blacklist") => "黑名单",
        (Lang::En, "filter.mode.blacklist") => "Blacklist",
        (Lang::Zh, "filter.mode.whitelist") => "白名单",
        (Lang::En, "filter.mode.whitelist") => "Whitelist",
        (Lang::Zh, "filter.title.blacklist") => "黑名单（{n}）",
        (Lang::En, "filter.title.blacklist") => "Blacklist ({n})",
        (Lang::Zh, "filter.title.blacklist.empty") => "黑名单",
        (Lang::En, "filter.title.blacklist.empty") => "Blacklist",
        (Lang::Zh, "filter.title.whitelist") => "白名单（{n}）",
        (Lang::En, "filter.title.whitelist") => "Whitelist ({n})",
        (Lang::Zh, "filter.title.whitelist.empty") => "白名单",
        (Lang::En, "filter.title.whitelist.empty") => "Whitelist",
        (Lang::Zh, "filter.empty.blacklist") => "黑名单为空 —— 所有应用都会被接管。",
        (Lang::En, "filter.empty.blacklist") => "The blacklist is empty — every app is picked up.",
        (Lang::Zh, "filter.empty.whitelist") => "白名单为空 —— 不接管任何应用，小组件显示空态。",
        (Lang::En, "filter.empty.whitelist") => "The whitelist is empty — no app is picked up, so the widget shows its empty state.",
        (Lang::Zh, "filter.clear") => "清空",
        (Lang::En, "filter.clear") => "Clear",
        (Lang::Zh, "filter.clear.confirm") => "清空当前这份名单？另一份名单不受影响。",
        (Lang::En, "filter.clear.confirm") => "Clear this list? The other list is not affected.",
        (Lang::Zh, "filter.detected.toBlacklist") => "加入黑名单",
        (Lang::En, "filter.detected.toBlacklist") => "Add to blacklist",
        (Lang::Zh, "filter.detected.toWhitelist") => "加入白名单",
        (Lang::En, "filter.detected.toWhitelist") => "Add to whitelist",
        (Lang::Zh, "filter.detected.inList") => "已在名单内",
        (Lang::En, "filter.detected.inList") => "Already on the list",
        (Lang::Zh, "blacklist.remove") => "移除",
        (Lang::En, "blacklist.remove") => "Remove",
        (Lang::Zh, "blacklist.detected.title") => "检测到的应用",
        (Lang::En, "blacklist.detected.title") => "Detected apps",
        (Lang::Zh, "blacklist.detected.at") => "上次检测：",
        (Lang::En, "blacklist.detected.at") => "Last checked: ",
        (Lang::Zh, "blacklist.detected.never") => "尚未检测",
        (Lang::En, "blacklist.detected.never") => "Not checked yet",
        (Lang::Zh, "blacklist.detected.refresh") => "刷新",
        (Lang::En, "blacklist.detected.refresh") => "Refresh",
        (Lang::Zh, "blacklist.detected.empty") => "未检测到正在播放的应用。",
        (Lang::En, "blacklist.detected.empty") => "No playing apps detected.",
        (Lang::Zh, "blacklist.detected.unparsed") => "无法解析进程名",
        (Lang::En, "blacklist.detected.unparsed") => "Cannot resolve process name",
        (Lang::Zh, "blacklist.detected.unverified") => "进程名未校验",
        (Lang::En, "blacklist.detected.unverified") => "unverified name",
        (Lang::Zh, "blacklist.detected.unknown") => "未知应用",
        (Lang::En, "blacklist.detected.unknown") => "Unknown app",
        // ---- 外观 ----
        (Lang::Zh, "appearance.sub") => "窗口主题，以及小组件的背景、缩放与显示位置。",
        (Lang::En, "appearance.sub") => "Window theme, plus the widget's background, scaling and position.",
        (Lang::Zh, "appearance.group.theme") => "主题",
        (Lang::En, "appearance.group.theme") => "Theme",
        (Lang::Zh, "appearance.group.widget") => "小组件背景",
        (Lang::En, "appearance.group.widget") => "Widget background",
        (Lang::Zh, "appearance.theme.follow") => "跟随系统",
        (Lang::En, "appearance.theme.follow") => "System",
        (Lang::Zh, "appearance.theme.light") => "浅色",
        (Lang::En, "appearance.theme.light") => "Light",
        (Lang::Zh, "appearance.theme.dark") => "深色",
        (Lang::En, "appearance.theme.dark") => "Dark",
        (Lang::Zh, "appearance.theme.custom") => "自定义",
        (Lang::En, "appearance.theme.custom") => "Custom",
        (Lang::Zh, "appearance.accent") => "主题色",
        (Lang::En, "appearance.accent") => "Theme color",
        (Lang::Zh, "appearance.bg.idle") => "常规背景",
        (Lang::En, "appearance.bg.idle") => "Idle background",
        (Lang::Zh, "appearance.bg.idle.alpha") => "常规不透明度",
        (Lang::En, "appearance.bg.idle.alpha") => "Idle opacity",
        (Lang::Zh, "appearance.bg.hover") => "悬停背景",
        (Lang::En, "appearance.bg.hover") => "Hover background",
        (Lang::Zh, "appearance.bg.hover.alpha") => "悬停不透明度",
        (Lang::En, "appearance.bg.hover.alpha") => "Hover opacity",
        (Lang::Zh, "appearance.bg.transparent") => "透明",
        (Lang::En, "appearance.bg.transparent") => "Transparent",
        (Lang::Zh, "appearance.bg.translucent") => "半透明",
        (Lang::En, "appearance.bg.translucent") => "Translucent",
        (Lang::Zh, "appearance.monitor") => "显示显示器",
        (Lang::En, "appearance.monitor") => "Monitor",
        (Lang::Zh, "appearance.monitor.primary") => "主显示器",
        (Lang::En, "appearance.monitor.primary") => "Primary",
        // ---- 迁移期占位（该分区尚未原生化）----
        (Lang::Zh, "native.pending") => "该分区正在原生化，暂请用旧版界面。",
        (Lang::En, "native.pending") => "This section is being ported; please use the legacy UI for now.",
        _ => key,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn volume_keys_exist_in_both_langs() {
        for key in [
            "volume.sub", "volume.group", "volume.wheel", "volume.scope",
            "volume.scope.system", "volume.scope.current", "volume.step",
        ] {
            assert_ne!(t(Lang::Zh, key), key, "zh 缺 {key}");
            assert_ne!(t(Lang::En, key), key, "en 缺 {key}");
        }
    }

    #[test]
    fn unknown_key_returns_itself() {
        assert_eq!(t(Lang::Zh, "no.such.key"), "no.such.key");
    }

    #[test]
    fn appearance_keys_exist_in_both_langs() {
        for key in [
            "appearance.sub", "appearance.group.theme", "appearance.group.widget",
            "appearance.theme.follow", "appearance.theme.light", "appearance.theme.dark",
            "appearance.theme.custom", "appearance.accent", "appearance.bg.idle",
            "appearance.bg.idle.alpha", "appearance.bg.hover", "appearance.bg.hover.alpha",
            "appearance.bg.transparent", "appearance.bg.translucent",
            "appearance.monitor", "appearance.monitor.primary",
        ] {
            assert_ne!(t(Lang::Zh, key), key, "zh 缺 {key}");
            assert_ne!(t(Lang::En, key), key, "en 缺 {key}");
        }
    }

    #[test]
    fn lyrics_keys_exist_in_both_langs() {
        for key in [
            "lyrics.sub", "lyrics.enabled", "lyrics.group.display", "lyrics.sweep",
            "lyrics.online", "lyrics.online.desc", "lyrics.writeback", "lyrics.writeback.desc",
            "lyrics.read_order", "lyrics.read_order.desc", "lyrics.read_order.cache",
            "lyrics.read_order.local", "lyrics.dirs", "lyrics.dirs.add", "lyrics.dirs.change",
            "lyrics.dirs.empty", "lyrics.dirs.local", "lyrics.dirs.download", "lyrics.dirs.reset",
        ] {
            assert_ne!(t(Lang::Zh, key), key, "zh 缺 {key}");
            assert_ne!(t(Lang::En, key), key, "en 缺 {key}");
        }
    }

    #[test]
    fn general_and_modal_keys_exist_in_both_langs() {
        for key in [
            "general.sub", "general.group", "general.group.storage", "general.autostart",
            "general.start_minimized", "general.start_minimized.desc", "general.close_action",
            "general.close_action.hide", "general.close_action.quit", "general.language",
            "general.lang.system", "general.tray_single_click", "general.tray_double_click",
            "general.widget_double_click", "general.click.none", "general.click.open_app",
            "storage.dir", "storage.dir.desc", "storage.browse", "storage.reset",
            "lyrics.cache", "lyrics.cache.clear", "lyrics.cache.clear.title",
            "lyrics.cache.clear.confirm", "lyrics.cache.usage", "lyrics.cache.usage.more",
            "lyrics.cache.scanning", "lyrics.cache.detail", "common.cancel", "common.reset.confirm",
            "reset.title", "reset.msg.default", "reset.msg.appearance", "reset.msg.lyrics",
            "reset.msg.blacklist", "reset.msg.hotkeys", "reset.msg.general",
            "quit.confirm.title", "quit.confirm.message", "quit.confirm.ok",
        ] {
            assert_ne!(t(Lang::Zh, key), key, "zh 缺 {key}");
            assert_ne!(t(Lang::En, key), key, "en 缺 {key}");
        }
    }

    #[test]
    fn filter_and_blacklist_keys_exist_in_both_langs() {
        for key in [
            "filter.enabled", "filter.sub", "filter.group.settings", "filter.group.mode",
            "filter.mode.current", "filter.mode.blacklist", "filter.mode.whitelist",
            "filter.title.blacklist", "filter.title.blacklist.empty", "filter.title.whitelist",
            "filter.title.whitelist.empty", "filter.empty.blacklist", "filter.empty.whitelist",
            "filter.clear", "filter.clear.confirm", "filter.detected.toBlacklist",
            "filter.detected.toWhitelist", "filter.detected.inList", "blacklist.remove",
            "blacklist.detected.title", "blacklist.detected.at", "blacklist.detected.never",
            "blacklist.detected.refresh", "blacklist.detected.empty", "blacklist.detected.unparsed",
            "blacklist.detected.unverified", "blacklist.detected.unknown",
        ] {
            assert_ne!(t(Lang::Zh, key), key, "zh 缺 {key}");
            assert_ne!(t(Lang::En, key), key, "en 缺 {key}");
        }
        // 计数占位符必须由调用方替换，模板里要带 {n}
        assert!(t(Lang::Zh, "filter.title.blacklist").contains("{n}"));
        assert!(t(Lang::En, "filter.title.whitelist").contains("{n}"));
    }
}