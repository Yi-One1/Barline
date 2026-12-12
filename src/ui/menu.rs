//! 小组件右键上下文菜单（PRD §4.3 / T08 第 6 条）。
//!
//! **v1.20.0（G3）菜单内容**：
//! ```text
//! ✓ 显示歌词
//! ─────────────────
//!   主界面 / 设置 / 版本 vX.Y.Z（只读禁用） / 退出
//! ```
//!
//! **v1.20.0（G4）外观**：不再用 `TrackPopupMenuEx` 的系统原生菜单，改成
//! [`super::flyout`] 里的自绘 Win11 任务栏风格 flyout——圆角、半透明亚克力色、
//! 阴影、180ms 淡入 + 上滑、hover 高亮、键盘上下/回车/Esc。
//!
//! 本模块只负责**菜单模型**（文案 / 顺序 / 尺寸 / 命中 / 弹出位置），绘制与窗口
//! 过程在 `flyout.rs`。这样位置、尺寸、键盘遍历都能用纯函数单测，不必创建真窗口。
//!
//! 历史：v1.1.16 删除随机/循环；v1.2.1 曾把背景扩成 4 项；v1.20.0（G3）按用户
//! 裁决删除 4 个背景项与「关于」——背景仍在设置页「外观」里调。版本行永远置灰，
//! 任何输入都不会返回它。

use windows::Win32::Foundation::{HWND, RECT};

use crate::config::Config;
use crate::i18n::{self, Lang};
use crate::media::Rgb;
use crate::render::layout::TaskbarEdge;
use crate::taskbar::geometry::TaskbarGeometry;

use super::flyout;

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
    /// 菜单项 ID（同时是 `MenuCommand::from_id` 的输入）。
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

/// 一条菜单项：文案、图标字形、命令、可用态、勾选态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MenuItem {
    pub(crate) label: String,
    /// Segoe Fluent Icons / MDL2 码位（`\u{E713}` 这种形式），空则只画文字。
    pub(crate) glyph: String,
    pub(crate) cmd: MenuCommand,
    pub(crate) enabled: bool,
    pub(crate) checked: bool,
}

/// 菜单的唯一模型（v1.20.0 / G3 / G5）。
///
/// 第一项是歌词开关，其后是四个固定入口；版本行 `enabled=false`。
///
/// v1.20.0（G5）起**小组件与托盘共用这一份**：两处右键菜单逐项一致，只是弹出锚点
/// 不同（一个贴鼠标点的任务栏位置、一个贴托盘图标），所以不再有第二份菜单模型。
pub(crate) fn menu_items(config: &Config, lang: Lang, version: &str) -> Vec<MenuItem> {
    let version_label = format!("{} v{version}", i18n::t(lang, "menu.version"));
    vec![
        MenuItem {
            label: i18n::t(lang, "menu.toggle_lyrics").to_string(),
            // View（眼睛）
            glyph: "\u{E890}".to_string(),
            cmd: MenuCommand::ToggleLyrics,
            enabled: true,
            checked: config.lyrics.enabled,
        },
        MenuItem {
            label: i18n::t(lang, "menu.main").to_string(),
            // Home（房子）
            glyph: "\u{E80F}".to_string(),
            cmd: MenuCommand::OpenMain,
            enabled: true,
            checked: false,
        },
        MenuItem {
            label: i18n::t(lang, "menu.settings").to_string(),
            // Settings（齿轮）
            glyph: "\u{E713}".to_string(),
            cmd: MenuCommand::OpenSettings,
            enabled: true,
            checked: false,
        },
        MenuItem {
            label: version_label,
            // Info
            glyph: "\u{E946}".to_string(),
            cmd: MenuCommand::ShowVersion,
            enabled: false,
            checked: false,
        },
        MenuItem {
            label: i18n::t(lang, "menu.quit").to_string(),
            // PowerButton
            glyph: "\u{E7E8}".to_string(),
            cmd: MenuCommand::Quit,
            enabled: true,
            checked: false,
        },
    ]
}

/// Win11 flyout 的尺寸规格（逻辑 px，最终乘以 DPI scale）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MenuMetrics {
    pub(crate) scale: f32,
    /// 卡片（不含阴影）宽 / 高
    pub(crate) card_w: f32,
    pub(crate) card_h: f32,
    /// 卡片四角圆角 / 四周阴影留白
    pub(crate) radius: f32,
    pub(crate) shadow: f32,
    pub(crate) pad_x: f32,
    pub(crate) pad_y: f32,
    pub(crate) item_h: f32,
    /// 图标列宽（图标槽本身）
    pub(crate) icon_w: f32,
    /// 图标槽与文字之间的间隔（v1.20.0 修正：原先图标贴着文字，比系统菜单挤）
    pub(crate) text_gap: f32,
    /// 分隔线 y（相对卡片顶）
    pub(crate) sep_y: f32,
    /// 分隔线之后第一项的 y
    pub(crate) bottom_y: f32,
    /// 分层窗口总尺寸（含阴影）
    pub(crate) window_w: f32,
    pub(crate) window_h: f32,
}

impl MenuMetrics {
    /// `card_w` 由 [`card_width`] 量出；高度是固定 5 项 + 1 条分隔线。
    ///
    /// v1.20.0 修正为任务栏 jump list 的尺寸：36px 行高、16px 左右内边距、20px 图标
    /// 槽 + 14px 图标与文字的间隔。原先的 32px 行高 + 8px 内边距更像旧式上下文菜单，
    /// 且图标紧贴文字，和系统任务栏菜单差得很明显。
    pub(crate) fn new(card_w: f32, scale: f32) -> Self {
        let item_h = 36.0 * scale;
        let pad_x = 16.0 * scale;
        let pad_y = 4.0 * scale;
        let icon_w = 20.0 * scale;
        let text_gap = 14.0 * scale;
        let radius = 8.0 * scale;
        let shadow = 10.0 * scale;
        let sep_gap = 4.0 * scale;
        let sep_y = pad_y + item_h + sep_gap;
        let bottom_y = sep_y + 1.0 * scale + sep_gap;
        let card_h = bottom_y + 4.0 * item_h + pad_y;
        Self {
            scale,
            card_w,
            card_h,
            radius,
            shadow,
            pad_x,
            pad_y,
            item_h,
            icon_w,
            text_gap,
            sep_y,
            bottom_y,
            window_w: card_w + 2.0 * shadow,
            window_h: card_h + 2.0 * shadow,
        }
    }

    /// 文字列起点（相对卡片左边缘）：左边距 + 图标槽 + 图标与文字的间隔。
    pub(crate) fn text_x(&self) -> f32 {
        self.pad_x + self.icon_w + self.text_gap
    }

    /// 第 `idx` 项的顶边（相对卡片顶）。
    pub(crate) fn item_top(&self, idx: usize) -> f32 {
        if idx == 0 {
            self.pad_y
        } else {
            self.bottom_y + (idx - 1) as f32 * self.item_h
        }
    }

    /// 第 `idx` 项在卡片坐标系里的矩形：`(x, y, w, h)`。
    pub(crate) fn item_rect(&self, idx: usize) -> (f32, f32, f32, f32) {
        (
            self.pad_x,
            self.item_top(idx),
            self.card_w - 2.0 * self.pad_x,
            self.item_h,
        )
    }

    /// 卡片矩形（相对分层窗口，含阴影偏移）。
    pub(crate) fn card_rect(&self) -> (f32, f32, f32, f32) {
        (self.shadow, self.shadow, self.card_w, self.card_h)
    }
}

/// 按最长标签量卡片宽度。
///
/// `measure` 由 flyout 注入 DirectWrite 的真实文本宽度；单测用等宽估算即可。
/// 宽度夹在 224..320 逻辑 px：Win11 任务栏菜单大约 240–280，太窄会挤，太宽会飘。
pub(crate) fn card_width(
    labels: &[&str],
    measure: &dyn Fn(&str) -> f32,
    scale: f32,
) -> f32 {
    let label_w = labels
        .iter()
        .map(|s| measure(s))
        .fold(0.0_f32, f32::max);
    // 左内边距 + 图标槽 + 图标与文字的间隔 + 右内边距
    let leading = 16.0 * scale + 20.0 * scale + 14.0 * scale;
    let trailing = 12.0 * scale;
    (label_w + leading + trailing).clamp(224.0 * scale, 320.0 * scale)
}

/// 弹出位置（物理像素）。
///
/// `window` 是分层窗口左上角（含阴影），`card` 是卡片左上角；`slide` 是入场
/// 动画的起始偏移（收尾时归零）：bottom 从下方 +8px 升上来，top 从上方 -8px 落下来。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    pub(crate) window: (i32, i32),
    pub(crate) card: (i32, i32),
    pub(crate) slide: (i32, i32),
}

/// 托盘菜单定位：以**右键位置**为锚，按「右下 > 右上 > 左下 > 左上」的优先级
/// 选第一个能完整放下的角（v1.20.0 / G5 真机验收要求）。
///
/// 可用区域是「显示器减去任务栏那一条」：托盘图标在任务栏上，若直接用整块显示器，
/// 「右下」会判定放得下、卡片就压在任务栏上了。
pub(crate) fn place_menu_at_cursor(
    cursor: (i32, i32),
    metrics: &MenuMetrics,
    geom: &TaskbarGeometry,
) -> Placement {
    let area = usable_rect(geom);
    let cw = metrics.card_w.round() as i32;
    let ch = metrics.card_h.round() as i32;
    let gap = (4.0 * metrics.scale).round() as i32;
    let shadow = metrics.shadow.round() as i32;

    let fits = |x: i32, y: i32| {
        x >= area.left && y >= area.top && x + cw <= area.right && y + ch <= area.bottom
    };
    let candidates = [
        (cursor.0 + gap, cursor.1 + gap),           // 右下
        (cursor.0 + gap, cursor.1 - gap - ch),      // 右上
        (cursor.0 - gap - cw, cursor.1 + gap),      // 左下
        (cursor.0 - gap - cw, cursor.1 - gap - ch),  // 左上
    ];
    let (cx, cy) = candidates
        .iter()
        .copied()
        .find(|&(x, y)| fits(x, y))
        .unwrap_or_else(|| {
            // 四个角都放不下（屏幕比菜单还小之类）：退化成夹进可用区。
            let max_x = (area.right - cw).max(area.left);
            let max_y = (area.bottom - ch).max(area.top);
            (
                cursor.0.clamp(area.left, max_x),
                (cursor.1 + gap).clamp(area.top, max_y),
            )
        });

    Placement {
        window: (cx - shadow, cy - shadow),
        card: (cx, cy),
        // 与小组件菜单同一种入场感：从下方 8px 升上来。
        slide: (0, (8.0 * metrics.scale).round() as i32),
    }
}

/// 显示器减去任务栏条带后的可用矩形。
pub(crate) fn usable_rect(geom: &TaskbarGeometry) -> RECT {
    let mut r = geom.monitor_rect;
    match geom.edge {
        TaskbarEdge::Bottom => r.bottom = r.bottom.min(geom.bar_rect.top),
        TaskbarEdge::Top => r.top = r.top.max(geom.bar_rect.bottom),
        TaskbarEdge::Left => r.left = r.left.max(geom.bar_rect.right),
        TaskbarEdge::Right => r.right = r.right.min(geom.bar_rect.left),
    }
    r
}

/// 仿 Win11 任务栏菜单定位：贴着任务栏那一侧，水平/垂直围绕鼠标，再夹进显示器。
///
/// - bottom 任务栏：卡片底边贴在任务栏顶上方 8px，水平以鼠标为中心；
/// - top：卡片顶边贴任务栏底下方 8px；
/// - left：卡片左边贴任务栏右方 8px，垂直以鼠标为中心；
/// - right：卡片右边贴任务栏左方 8px。
pub(crate) fn place_menu(
    cursor: (i32, i32),
    metrics: &MenuMetrics,
    geom: &TaskbarGeometry,
) -> Placement {
    let cw = metrics.card_w.round() as i32;
    let ch = metrics.card_h.round() as i32;
    let gap = (8.0 * metrics.scale).round() as i32;
    let (mut cx, mut cy) = match geom.edge {
        TaskbarEdge::Bottom => (
            cursor.0 - cw / 2,
            geom.bar_rect.top - gap - ch,
        ),
        TaskbarEdge::Top => (
            cursor.0 - cw / 2,
            geom.bar_rect.bottom + gap,
        ),
        TaskbarEdge::Left => (
            geom.bar_rect.right + gap,
            cursor.1 - ch / 2,
        ),
        TaskbarEdge::Right => (
            geom.bar_rect.left - gap - cw,
            cursor.1 - ch / 2,
        ),
    };

    // 夹进显示器；任务栏本身可能在 autohide 时贴边，仍以 monitor 为硬边界。
    let min_x = geom.monitor_rect.left + gap;
    let max_x = (geom.monitor_rect.right - cw - gap).max(min_x);
    let min_y = geom.monitor_rect.top + gap;
    let max_y = (geom.monitor_rect.bottom - ch - gap).max(min_y);
    cx = cx.clamp(min_x, max_x);
    cy = cy.clamp(min_y, max_y);

    let slide = match geom.edge {
        TaskbarEdge::Bottom => (0, gap),
        TaskbarEdge::Top => (0, -gap),
        TaskbarEdge::Left => (-gap, 0),
        TaskbarEdge::Right => (gap, 0),
    };
    let shadow = metrics.shadow.round() as i32;
    Placement {
        window: (cx - shadow, cy - shadow),
        card: (cx, cy),
        slide,
    }
}

/// 卡片坐标里的命中：返回可交互项下标；分隔线 / 阴影 / 禁用项都返回 `None`。
pub(crate) fn hit_test(metrics: &MenuMetrics, items: &[MenuItem], x: f32, y: f32) -> Option<usize> {
    if x < 0.0 || y < 0.0 || x > metrics.card_w || y > metrics.card_h {
        return None;
    }
    for (i, item) in items.iter().enumerate() {
        let top = metrics.item_top(i);
        if y >= top && y < top + metrics.item_h && item.enabled {
            return Some(i);
        }
    }
    None
}

/// 键盘上下遍历：跳过禁用项，循环一圈；没有可用项时返回 `None`。
pub(crate) fn next_enabled(
    items: &[MenuItem],
    current: Option<usize>,
    dir: i32,
) -> Option<usize> {
    let n = items.len() as i32;
    if n == 0 {
        return None;
    }
    let start = match current {
        Some(i) => i as i32,
        None if dir > 0 => -1,
        None => n,
    };
    let mut idx = start;
    for _ in 0..n {
        idx = (idx + dir).rem_euclid(n);
        if items[idx as usize].enabled {
            return Some(idx as usize);
        }
    }
    None
}

/// 菜单跟随的明暗与强调色（弹出瞬间由 App 取运行时的值）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct MenuStyle {
    pub(crate) dark: bool,
    pub(crate) accent: Rgb,
}

/// 菜单是从哪儿弹出来的（v1.20.0 / G5）。
///
/// 只影响**宿主窗口**与**弹出锚点**，不影响内容、外观、动画——两处菜单是同一份。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MenuOrigin {
    /// 小组件上右键：锚点是任务栏上的点击点，任务栏 child 模式下宿主挂到托盘窗口。
    Widget,
    /// 托盘图标上右键：锚点是托盘图标上的光标位置，宿主恒为托盘窗口。
    Tray,
}

/// 菜单的三个「上下文」参数：`owner` 决定 Z 序归属与「点别处关闭」，
/// `notify` 收选中结果（小组件窗口），`origin` 决定宿主选择与弹出定位规则。
/// 收成结构体是为了绕开 clippy 的 7 参上限。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct MenuTarget {
    pub(crate) owner: HWND,
    pub(crate) notify: HWND,
    pub(crate) origin: MenuOrigin,
}

/// 弹出菜单（v1.20.0 起**非模态**）：创建窗口后立即返回，结果通过
/// `WM_BARLINE_MENU_DONE` 投递给 `target.notify`（`lparam` 带窗口句柄）。
///
/// 返回弹出窗口句柄：App 保存它，才能「菜单开着时再右键 → 立刻关旧开新」。
/// `screen` 是右键点击点的屏幕坐标。
pub(crate) fn open(
    target: MenuTarget,
    screen: (i32, i32),
    config: &Config,
    lang: Lang,
    version: &str,
    style: MenuStyle,
    geom: &TaskbarGeometry,
) -> Option<HWND> {
    let items = menu_items(config, lang, version);
    flyout::open(
        target.owner,
        target.notify,
        screen,
        items,
        style,
        geom,
        target.origin,
    )
}

/// 卡片坐标 → 屏幕坐标（保留给测试 / 诊断）。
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
    use windows::Win32::Foundation::RECT;

    fn geom(edge: TaskbarEdge, bar: RECT) -> TaskbarGeometry {
        TaskbarGeometry {
            edge,
            bar_rect: bar,
            tray_rect: RECT::default(),
            monitor_rect: RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
            dpi: 96,
            auto_hide: false,
            collapsed: false,
            target: RECT::default(),
            epoch: 0,
        }
    }

    /// v1.20.0 / G3：菜单固定五项，顺序、勾选态、版本行禁用全部锁死。
    #[test]
    fn menu_has_exactly_five_items_in_order() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = true;
        let items = menu_items(&cfg, Lang::Zh, "1.20.0");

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

    #[test]
    fn menu_is_bilingual_and_lyrics_check_follows_config() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = false;
        let items = menu_items(&cfg, Lang::En, "1.20.0");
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

    /// v1.20.0 / G4：尺寸常量必须能被纯函数钉住，UI 改版时先跑测试再验收。
    ///
    /// 2026-12 修正为 jump list 尺寸：36px 行高、16px 左右内边距、20px 图标槽 +
    /// 14px 图标与文字间隔（原先图标贴着文字，真机验收被指出太挤）。
    #[test]
    fn menu_metrics_are_locked() {
        let m = MenuMetrics::new(224.0, 1.0);
        assert_eq!(m.item_h, 36.0);
        assert_eq!(m.pad_x, 16.0);
        assert_eq!(m.pad_y, 4.0);
        assert_eq!(m.icon_w, 20.0);
        assert_eq!(m.text_gap, 14.0);
        assert_eq!(m.text_x(), 50.0, "文字起点 = 16 + 20 + 14");
        assert_eq!(m.radius, 8.0);
        assert_eq!(m.shadow, 10.0);
        assert_eq!(m.sep_y, 44.0);
        assert_eq!(m.bottom_y, 49.0);
        assert_eq!(m.card_h, 197.0);
        assert_eq!(m.window_w, 244.0);
        assert_eq!(m.window_h, 217.0);
        assert_eq!(m.item_top(0), 4.0);
        assert_eq!(m.item_top(1), 49.0);
        assert_eq!(m.item_top(4), 157.0);
        assert_eq!(m.card_rect(), (10.0, 10.0, 224.0, 197.0));
    }

    /// G4：托盘菜单在 100% / 125% / 150% / 200% 下按同一套逻辑像素放大；
    /// 文字列不侵入右侧留白，窗口尺寸与卡片尺寸保持固定差值。
    #[test]
    fn menu_metrics_scale_linearly_to_200_percent() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let m = MenuMetrics::new(224.0 * scale, scale);
            assert!((m.item_h - 36.0 * scale).abs() < 0.01, "scale={scale}: item_h");
            assert!((m.pad_x - 16.0 * scale).abs() < 0.01, "scale={scale}: pad_x");
            assert!((m.pad_y - 4.0 * scale).abs() < 0.01, "scale={scale}: pad_y");
            assert!((m.icon_w - 20.0 * scale).abs() < 0.01, "scale={scale}: icon_w");
            assert!((m.text_gap - 14.0 * scale).abs() < 0.01, "scale={scale}: text_gap");
            assert!((m.text_x() - 50.0 * scale).abs() < 0.01, "scale={scale}: text_x");
            assert!((m.radius - 8.0 * scale).abs() < 0.01, "scale={scale}: radius");
            assert!((m.card_h - 197.0 * scale).abs() < 0.01, "scale={scale}: card_h");
            assert!((m.window_w - m.card_w - 2.0 * m.shadow).abs() < 0.01, "scale={scale}: window_w");
            assert!((m.window_h - m.card_h - 2.0 * m.shadow).abs() < 0.01, "scale={scale}: window_h");
            assert!(m.text_x() + 12.0 * scale <= m.card_w + 0.01, "scale={scale}: 文字列侵入右侧留白");
            let (x, _, w, _) = m.item_rect(4);
            assert!((x - 16.0 * scale).abs() < 0.01, "scale={scale}: item x");
            assert!((w - (m.card_w - 32.0 * scale)).abs() < 0.01, "scale={scale}: item w");
        }
    }

    /// 图标列必须存在：jump list 的辨识度一半来自左列图标。
    #[test]
    fn every_item_carries_an_icon_glyph() {
        let items = menu_items(&Config::default(), Lang::Zh, "1.20.0");
        for item in &items {
            assert_eq!(
                item.glyph.chars().count(),
                1,
                "{} 的图标必须是单个字形",
                item.label
            );
        }
    }

    #[test]
    fn card_width_clamps_and_uses_measure() {
        let narrow = |s: &str| s.chars().count() as f32 * 7.0;
        assert_eq!(card_width(&["退出"], &narrow, 1.0), 224.0, "窄标签夹到下限");

        let wide = |s: &str| s.chars().count() as f32 * 20.0;
        assert_eq!(
            card_width(&["Show lyrics and main window settings"], &wide, 1.0),
            320.0,
            "超宽标签夹到上限"
        );

        let mid = |s: &str| s.chars().count() as f32 * 10.0;
        // 20 个字符 ×10 = 200；200 + 16 + 20 + 14 + 12 = 262，落在夹取区间内
        assert_eq!(
            card_width(&["12345678901234567890"], &mid, 1.0),
            262.0,
            "中间宽度必须由 measure 决定"
        );
        // 6 个中文 ×10 = 60；60 + 62 = 122 → 仍夹到 224
        assert_eq!(card_width(&["显示歌词"], &mid, 1.0), 224.0);
    }

    /// 四个任务栏方向都要贴边 + 夹进显示器；位置不能跑到屏幕外。
    #[test]
    fn placement_follows_taskbar_edge_and_clamps() {
        let m = MenuMetrics::new(224.0, 1.0);
        let bottom = geom(
            TaskbarEdge::Bottom,
            RECT {
                left: 0,
                top: 1040,
                right: 1920,
                bottom: 1080,
            },
        );
        let p = place_menu((500, 1030), &m, &bottom);
        // 卡高 197：1040 - 8 - 197 = 835；横向 500 - 224/2 = 388
        assert_eq!(p.card, (388, 835));
        assert_eq!(p.window, (378, 825));
        assert_eq!(p.slide, (0, 8));

        let top = geom(
            TaskbarEdge::Top,
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 40,
            },
        );
        let p = place_menu((500, 10), &m, &top);
        assert_eq!(p.card, (388, 48));
        assert_eq!(p.slide, (0, -8));

        let left = geom(
            TaskbarEdge::Left,
            RECT {
                left: 0,
                top: 0,
                right: 60,
                bottom: 1080,
            },
        );
        let p = place_menu((10, 500), &m, &left);
        assert_eq!(p.card, (68, 402));
        assert_eq!(p.slide, (-8, 0));

        let right = geom(
            TaskbarEdge::Right,
            RECT {
                left: 1860,
                top: 0,
                right: 1920,
                bottom: 1080,
            },
        );
        let p = place_menu((1900, 500), &m, &right);
        assert_eq!(p.card, (1628, 402));
        assert_eq!(p.slide, (8, 0));
    }

    #[test]
    fn placement_clamps_near_screen_corners() {
        let m = MenuMetrics::new(224.0, 1.0);
        let bottom = geom(
            TaskbarEdge::Bottom,
            RECT {
                left: 0,
                top: 1040,
                right: 1920,
                bottom: 1080,
            },
        );
        let p = place_menu((1910, 1030), &m, &bottom);
        assert_eq!(p.card.0, 1920 - 224 - 8, "右边缘必须夹回屏幕内");

        let p = place_menu((0, 1030), &m, &bottom);
        assert_eq!(p.card.0, 8, "左边缘必须夹回屏幕内");
    }

    #[test]
    fn hit_test_skips_disabled_and_separator() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = true;
        let items = menu_items(&cfg, Lang::Zh, "1.20.0");
        let m = MenuMetrics::new(224.0, 1.0);
        // 行高 36：各项 y 区间 4–40 / 49–85 / 85–121 / 121–157（版本）/ 157–193
        assert_eq!(hit_test(&m, &items, 20.0, 12.0), Some(0));
        assert_eq!(hit_test(&m, &items, 20.0, 60.0), Some(1));
        assert_eq!(hit_test(&m, &items, 20.0, 46.0), None, "分隔线不可点");
        assert_eq!(hit_test(&m, &items, 20.0, 130.0), None, "版本行禁用");
        assert_eq!(hit_test(&m, &items, 20.0, 160.0), Some(4));
        assert_eq!(hit_test(&m, &items, -1.0, 12.0), None, "阴影不可点");
    }

    #[test]
    fn keyboard_navigation_skips_disabled_and_wraps() {
        let mut cfg = Config::default();
        cfg.lyrics.enabled = true;
        let items = menu_items(&cfg, Lang::Zh, "1.20.0");
        assert_eq!(next_enabled(&items, None, 1), Some(0));
        assert_eq!(next_enabled(&items, Some(0), 1), Some(1));
        assert_eq!(next_enabled(&items, Some(1), 1), Some(2));
        // 2 → 3 是禁用的版本行，继续跳到 4
        assert_eq!(next_enabled(&items, Some(2), 1), Some(4));
        // 4 再向下回绕到 0
        assert_eq!(next_enabled(&items, Some(4), 1), Some(0));
        assert_eq!(next_enabled(&items, None, -1), Some(4));
        assert_eq!(next_enabled(&items, Some(0), -1), Some(4));
    }

    #[test]
    fn client_to_screen_adds_origin() {
        assert_eq!(client_to_screen((100, 200), (10, 5)), (110, 205));
    }

    /// v1.20.0（G5）真机验收：托盘菜单必须以**右键位置**为锚，按
    /// 「右下 > 右上 > 左下 > 左上」顺序挑第一个放得下的角。
    #[test]
    fn tray_placement_prefers_right_down_then_right_up_and_avoids_the_taskbar() {
        let m = MenuMetrics::new(224.0, 1.0); // 卡 224×197、阴影 10、gap 4
        let bottom = geom(
            TaskbarEdge::Bottom,
            RECT {
                left: 0,
                top: 1032,
                right: 1920,
                bottom: 1080,
            },
        );

        // ① 屏幕中间：右下放得下 → 右下。
        let p = place_menu_at_cursor((900, 500), &m, &bottom);
        assert_eq!(p.card, (904, 504), "右下角优先");

        // ② 下方不够（贴着任务栏）但上方够 → 右上。
        let p = place_menu_at_cursor((900, 1000), &m, &bottom);
        assert_eq!(p.card, (904, 1000 - 4 - 197), "下方放不下时改为右上");

        // ③ 右侧靠边、上下都不够 → 左下。
        let p = place_menu_at_cursor((1800, 100), &m, &bottom);
        assert_eq!(p.card, (1800 - 4 - 224, 104), "右上方也放不下时改为左下");

        // ④ 托盘图标的典型位置（光标落在任务栏条带里，屏幕右下角）：严格说四个角
        //    都差一点点放不下（左上只差 4px），于是退化成「夹进可用区」——贴屏幕
        //    右边、贴任务栏上沿。这正是 Windows 托盘菜单的观感。
        let p = place_menu_at_cursor((1900, 1040), &m, &bottom);
        assert_eq!(p.card, (1920 - 224, 1032 - 197), "夹进可用区右下");
        assert_eq!(p.card.0 + 224, 1920, "必须贴屏幕右边");
        assert_eq!(p.card.1 + 197, 1032, "必须贴任务栏上沿，不压任务栏");
    }

    /// 托盘菜单的入场方向与小组件一致：从下方 8px 升上来。
    #[test]
    fn tray_placement_slides_up_like_the_widget_menu() {
        let m = MenuMetrics::new(224.0, 1.0);
        let bottom = geom(
            TaskbarEdge::Bottom,
            RECT {
                left: 0,
                top: 1040,
                right: 1920,
                bottom: 1080,
            },
        );
        let p = place_menu_at_cursor((900, 1000), &m, &bottom);
        assert_eq!(p.slide, (0, 8));
        assert_eq!(p.window, (p.card.0 - 10, p.card.1 - 10));
    }

    /// 可用区 = 显示器减去任务栏条带（四条边都要对）。
    #[test]
    fn usable_rect_trims_the_taskbar_band() {
        let bottom = geom(
            TaskbarEdge::Bottom,
            RECT {
                left: 0,
                top: 1032,
                right: 1920,
                bottom: 1080,
            },
        );
        assert_eq!(usable_rect(&bottom).bottom, 1032);

        let top = geom(
            TaskbarEdge::Top,
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 48,
            },
        );
        assert_eq!(usable_rect(&top).top, 48);
    }

    #[test]
    fn command_names_are_stable() {
        assert_eq!(command_name(MenuCommand::Quit), "Quit");
    }
}
