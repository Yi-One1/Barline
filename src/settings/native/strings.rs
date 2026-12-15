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
}