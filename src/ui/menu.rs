//! 小组件右键上下文菜单（PRD §4.3 / T08 第 6 条）。
//!
//! **v1.20.0（G3）菜单内容**：
//! ```text
//! ✓ 显示歌词
//! ─────────────────
//!   主界面 / 设置 / 版本 vX.Y.Z（只读禁用） / 退出
//! ```
//!
//! 历史变更：v1.1.16 删除随机/循环；v1.2.1 曾把背景扩成 4 项；v1.20.0 按用户
//! 裁决**删除 4 个背景项与「关于」**——背景仍在设置页「外观」里调，小组件菜单
//! 只保留最高频的歌词开关与四个固定入口。版本行由 `ui::tray` 同款词条拼出，
//! 永远置灰，`TrackPopupMenuEx` 不会返回它。
//!
//! 本版仍是 Windows 原生菜单；v1.20.0 的 G4 会把它整体换成 Win11 任务栏风格的
//! 自绘 flyout（圆角、亚克力、阴影、淡入/滑动、hover 高亮、键盘导航）。
//!
//! 文案一律走 `i18n::t(lang, "menu.*")`，与托盘菜单共用同一套词条
//! （v1.1.22 起 `menu.settings` 中文为「设置」，不再是「显示设置」）。
//!
//! ## 两个必须照做的细节
//!
//! 1. **`TrackPopupMenuEx` 之前要 `SetForegroundWindow`**，否则菜单点外面不消失
//!    （这是 Win32 菜单的经典坑，MSDN 明确要求）。之后补一条 `WM_NULL` 更稳。
//! 2. 用 `TPM_RETURNCMD` 同步取回命令号，**不用** `WM_COMMAND`——
//!    我们的窗口没有菜单栏，走 `WM_COMMAND` 会和任务栏的消息流混在一起。

use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, PostMessageW, SetForegroundWindow, TrackPopupMenuEx,
    HMENU, MF_CHECKED, MF_GRAYED, MF_SEPARATOR, MF_STRING, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_NULL,
};

use crate::config::Config;
use crate::i18n;
use crate::platform::wide::to_wide;

/// 菜单命令。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuCommand {
    ToggleLyrics,
    OpenMain,
    OpenSettings,
    /// 只读版本行：永远禁用，正常点击不会返回它。
    ShowVersion,
    Quit,
}

impl MenuCommand {
    /// 菜单项 ID（同时是 `TrackPopupMenuEx` 的返回值）。
    pub fn id(self) -> usize {
        match self {
            MenuCommand::ToggleLyrics => 1,
            MenuCommand::OpenMain => 2,
            MenuCommand::OpenSettings => 3,
            MenuCommand::ShowVersion => 4,
            MenuCommand::Quit => 5,
        }
    }

    pub fn from_id(id: i32) -> Option<Self> {
        Some(match id {
            1 => MenuCommand::ToggleLyrics,
            2 => MenuCommand::OpenMain,
            3 => MenuCommand::OpenSettings,
            4 => MenuCommand::ShowVersion,
            5 => MenuCommand::Quit,
            _ => return None,
        })
    }
}

/// 一条菜单项：文案、命令、可用态、勾选态。
#[derive(Debug, Clone, PartialEq, Eq)]
struct MenuItem {
    label: String,
    cmd: MenuCommand,
    enabled: bool,
    checked: bool,
}

/// 小组件菜单的唯一模型（v1.20.0 / G3）。
///
/// 第一项是歌词开关，其后是四个固定入口；版本行 `enabled=false`。
fn menu_items(config: &Config, lang: i18n::Lang, version: &str) -> [MenuItem; 5] {
    let version_label = format!("{} v{version}", i18n::t(lang, "menu.version"));
    [
        MenuItem {
            label: i18n::t(lang, "menu.toggle_lyrics").to_string(),
            cmd: MenuCommand::ToggleLyrics,
            enabled: true,
            checked: config.lyrics.enabled,
        },
        MenuItem {
            label: i18n::t(lang, "menu.main").to_string(),
            cmd: MenuCommand::OpenMain,
            enabled: true,
            checked: false,
        },
        MenuItem {
            label: i18n::t(lang, "menu.settings").to_string(),
            cmd: MenuCommand::OpenSettings,
            enabled: true,
            checked: false,
        },
        MenuItem {
            label: version_label,
            cmd: MenuCommand::ShowVersion,
            enabled: false,
            checked: false,
        },
        MenuItem {
            label: i18n::t(lang, "menu.quit").to_string(),
            cmd: MenuCommand::Quit,
            enabled: true,
            checked: false,
        },
    ]
}

/// 弹出菜单并返回用户选择的命令（取消返回 `None`）。
///
/// `screen` 是弹出位置的屏幕坐标（一般是右键点击点）。
pub fn show(
    hwnd: HWND,
    screen: (i32, i32),
    config: &Config,
    lang: i18n::Lang,
    version: &str,
) -> Option<MenuCommand> {
    let items = menu_items(config, lang, version);

    // SAFETY: 菜单句柄由本函数创建并在末尾销毁；所有字符串缓冲在调用期间保持存活。
    unsafe {
        let menu: HMENU = CreatePopupMenu().ok()?;

        // 歌词开关单独一组；下方四个入口是第二组。
        add(menu, &items[0]);
        separator(menu);
        for item in &items[1..] {
            add(menu, item);
        }

        // MSDN 要求：弹出前把宿主窗口设为前台，否则点击别处菜单不消失
        let _ = SetForegroundWindow(hwnd);
        let cmd = TrackPopupMenuEx(
            menu,
            (TPM_RETURNCMD | TPM_RIGHTBUTTON).0,
            screen.0,
            screen.1,
            hwnd,
            None,
        )
        .0;
        // 菜单关闭后补一条空消息，修复「菜单残留在屏幕上」的经典问题
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);

        MenuCommand::from_id(cmd)
    }
}

/// 追加一个菜单项。`enabled == false` 时置灰，`checked` 时打勾。
fn add(menu: HMENU, item: &MenuItem) {
    let wide = to_wide(&item.label);
    let mut flags = MF_STRING;
    if item.checked {
        flags |= MF_CHECKED;
    }
    if !item.enabled {
        flags |= MF_GRAYED;
    }
    // SAFETY: wide 是 NUL 结尾缓冲，生命周期覆盖调用；menu 由调用方持有。
    unsafe {
        let _ = AppendMenuW(menu, flags, item.cmd.id(), PCWSTR(wide.as_ptr()));
    }
}

/// 追加分隔线。
fn separator(menu: HMENU) {
    // SAFETY: 分隔线不需要字符串，lpnewitem 传 null。
    unsafe {
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
    }
}

/// 把客户区坐标转成屏幕坐标（菜单需要屏幕坐标）。
///
/// 这里不调 `ClientToScreen`，而是由调用方直接给屏幕坐标——因为 `App` 手上已经有
/// `TaskbarGeometry::target`（屏幕矩形），加一下偏移即可，省一次 API 调用。
pub fn client_to_screen(origin: (i32, i32), client: (i32, i32)) -> (i32, i32) {
    (origin.0 + client.0, origin.1 + client.1)
}

/// 菜单项 ID 的调试名。
pub fn command_name(cmd: MenuCommand) -> &'static str {
    match cmd {
        MenuCommand::ToggleLyrics => "ToggleLyrics",
        MenuCommand::OpenMain => "OpenMain",
        MenuCommand::OpenSettings => "OpenSettings",
        MenuCommand::ShowVersion => "ShowVersion",
        MenuCommand::Quit => "Quit",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.20.0 / G3：菜单固定五项，顺序、勾选态、版本行禁用全部锁死。
    #[test]
    fn menu_has_exactly_five_items_in_order() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = true;
        let items = menu_items(&cfg, i18n::Lang::Zh, "1.20.0");

        assert_eq!(items.len(), 5, "小组件菜单必须恰好五项");
        assert_eq!(items[0].label, "显示歌词");
        assert_eq!(items[0].cmd, MenuCommand::ToggleLyrics);
        assert!(items[0].enabled, "歌词开关必须可点");
        assert!(items[0].checked, "歌词已开启时必须打勾");

        assert_eq!(items[1].label, "主界面");
        assert_eq!(items[1].cmd, MenuCommand::OpenMain);
        assert!(items[1].enabled && !items[1].checked);

        assert_eq!(items[2].label, "设置");
        assert_eq!(items[2].cmd, MenuCommand::OpenSettings);
        assert!(items[2].enabled && !items[2].checked);

        assert_eq!(items[3].label, "版本 v1.20.0");
        assert_eq!(items[3].cmd, MenuCommand::ShowVersion);
        assert!(!items[3].enabled, "版本行必须禁用（只读）");
        assert!(!items[3].checked);

        assert_eq!(items[4].label, "退出");
        assert_eq!(items[4].cmd, MenuCommand::Quit);
        assert!(items[4].enabled);

        // 旧项一个都不能回来
        for gone in [
            "常规背景：透明",
            "常规背景：半透明",
            "悬停背景：透明",
            "悬停背景：半透明",
            "关于",
        ] {
            assert!(
                !items.iter().any(|i| i.label == gone),
                "小组件菜单仍残留旧项：{gone}"
            );
        }
    }

    /// 歌词关闭时第一项不勾选；英文文案同样跟随语言。
    #[test]
    fn menu_is_bilingual_and_lyrics_check_follows_config() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = false;
        let items = menu_items(&cfg, i18n::Lang::En, "1.20.0");
        assert_eq!(items[0].label, "Show lyrics");
        assert!(!items[0].checked, "歌词关闭时不得打勾");
        assert_eq!(items[1].label, "Main window");
        assert_eq!(items[2].label, "Settings");
        assert_eq!(items[3].label, "Version v1.20.0");
        assert_eq!(items[4].label, "Quit");
    }

    #[test]
    fn ids_are_unique_and_roundtrip() {
        let all = [
            MenuCommand::ToggleLyrics,
            MenuCommand::OpenMain,
            MenuCommand::OpenSettings,
            MenuCommand::ShowVersion,
            MenuCommand::Quit,
        ];
        for (i, a) in all.iter().enumerate() {
            assert_eq!(MenuCommand::from_id(a.id() as i32), Some(*a));
            for b in all.iter().skip(i + 1) {
                assert_ne!(a.id(), b.id(), "菜单 ID 重复");
            }
        }
        assert_eq!(MenuCommand::from_id(0), None);
        assert_eq!(MenuCommand::from_id(99), None);

        // ID 布局：歌词 1 / 主界面 2 / 设置 3 / 版本 4 / 退出 5
        for (cmd, want) in [
            (MenuCommand::ToggleLyrics, 1),
            (MenuCommand::OpenMain, 2),
            (MenuCommand::OpenSettings, 3),
            (MenuCommand::ShowVersion, 4),
            (MenuCommand::Quit, 5),
        ] {
            assert_eq!(cmd.id(), want, "{} 的 ID 应为 {want}", command_name(cmd));
        }
    }

    #[test]
    fn client_to_screen_adds_origin() {
        assert_eq!(client_to_screen((100, 200), (10, 5)), (110, 205));
    }

    #[test]
    fn command_names_are_stable() {
        assert_eq!(command_name(MenuCommand::Quit), "Quit");
    }
}
