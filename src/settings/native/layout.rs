//! 原生设置窗的布局常量与纯几何helper（逻辑像素，96 DPI 基准；渲染期按 DPI 缩放）。
//!
//! 这里只放可单测的纯逻辑；真正的绘制在 `paint.rs`，窗口/输入在 `mod.rs`。

/// 左侧导航栏宽度。
pub const NAV_W: f32 = 200.0;
/// 自绘标题栏高度。
pub const TITLE_H: f32 = 40.0;
/// 内容区左右留白。
pub const PAD: f32 = 24.0;
/// 单行控件行高（无小字时）。
pub const ROW_H: f32 = 56.0;
/// 卡片圆角。
pub const CARD_R: f32 = 12.0;
/// 控件圆角。
pub const CTL_R: f32 = 6.0;
/// 分组标题高度。
pub const GROUP_HEAD_H: f32 = 36.0;
/// 页头高度（标题 + 副标题）。
pub const PAGE_HEAD_H: f32 = 72.0;

/// 设置分区。导航顺序与 HTML 一致：主导航三项 + 设置导航四项。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Section {
    Lyrics,
    Volume,
    Blacklist,
    General,
    Appearance,
    Hotkeys,
    About,
}

impl Section {
    /// 导航文案 key。
    pub fn nav_key(self) -> &'static str {
        match self {
            Self::Lyrics => "nav.lyrics",
            Self::Volume => "nav.volume",
            Self::Blacklist => "nav.blacklist",
            Self::General => "nav.general",
            Self::Appearance => "nav.appearance",
            Self::Hotkeys => "nav.hotkeys",
            Self::About => "nav.about",
        }
    }

    /// 由分区 DOM id（`group-volume` 等）反查；未知返回 None。
    pub fn from_id(id: &str) -> Option<Self> {
        Some(match id {
            "group-lyrics" => Self::Lyrics,
            "group-volume" => Self::Volume,
            "group-blacklist" => Self::Blacklist,
            "group-general" => Self::General,
            "group-appearance" => Self::Appearance,
            "group-hotkeys" => Self::Hotkeys,
            "group-about" => Self::About,
            _ => return None,
        })
    }
}

/// 主导航（歌词 / 音量 / 媒体筛选）。
pub const NAV_MAIN: [Section; 3] = [Section::Lyrics, Section::Volume, Section::Blacklist];
/// 设置导航（通用 / 外观 / 快捷键 / 关于）。
pub const NAV_SETTINGS: [Section; 4] = [
    Section::General,
    Section::Appearance,
    Section::Hotkeys,
    Section::About,
];

/// 滚动限幅：内容不超高时恒为 0，否则夹在 `[0, content - viewport]`。
pub fn scroll_clamp(scroll: f32, content_h: f32, viewport_h: f32) -> f32 {
    let max = (content_h - viewport_h).max(0.0);
    if scroll.is_nan() {
        return 0.0;
    }
    scroll.clamp(0.0, max)
}

/// 点是否落在矩形 `(x, y, w, h)` 内（含左/上边，不含右/下边）。
pub fn in_rect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32) -> bool {
    px >= x && px < x + w && py >= y && py < y + h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scroll_clamps_to_content() {
        assert_eq!(scroll_clamp(50.0, 100.0, 200.0), 0.0, "内容不超高恒为 0");
        assert_eq!(scroll_clamp(-10.0, 500.0, 200.0), 0.0);
        assert_eq!(scroll_clamp(999.0, 500.0, 200.0), 300.0);
        assert_eq!(scroll_clamp(120.0, 500.0, 200.0), 120.0);
        assert_eq!(scroll_clamp(f32::NAN, 500.0, 200.0), 0.0);
    }

    #[test]
    fn in_rect_edges() {
        assert!(in_rect(0.0, 0.0, 0.0, 0.0, 10.0, 10.0));
        assert!(in_rect(9.9, 9.9, 0.0, 0.0, 10.0, 10.0));
        assert!(!in_rect(10.0, 5.0, 0.0, 0.0, 10.0, 10.0));
        assert!(!in_rect(-0.1, 5.0, 0.0, 0.0, 10.0, 10.0));
    }

    #[test]
    fn nav_order_matches_html() {
        assert_eq!(NAV_MAIN, [Section::Lyrics, Section::Volume, Section::Blacklist]);
        assert_eq!(
            NAV_SETTINGS,
            [Section::General, Section::Appearance, Section::Hotkeys, Section::About]
        );
        assert_eq!(Section::Volume.nav_key(), "nav.volume");
    }
}