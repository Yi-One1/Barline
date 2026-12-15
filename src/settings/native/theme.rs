//! 原生设置窗的 Fluent 调色板（与 `index.html` 的 CSS 变量逐值同源）。
//!
//! 纯函数、无 Win32 调用（`Follow` 除外），便于单测。颜色用 [`Rgba`]，
//! 渲染层直接拿去做 D2D 笔刷。

use crate::config::{UiAccent, UiTheme};
use crate::render::theme::Rgba;

/// 一套界面色。字段名对齐 CSS 变量，方便对照。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Palette {
    pub bg: Rgba,
    pub rail: Rgba,
    pub card: Rgba,
    pub border: Rgba,
    pub border_strong: Rgba,
    pub text: Rgba,
    pub text2: Rgba,
    pub text3: Rgba,
    pub nav_sel: Rgba,
    pub nav_hover: Rgba,
    pub track: Rgba,
    pub ctl: Rgba,
    pub ctl_border: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    /// 危险 / 冲突色（CSS 里写死的 `#C42B1C`，不随主题变）
    pub danger: Rgba,
}

const fn rgb(r: u8, g: u8, b: u8) -> Rgba {
    Rgba::new(r, g, b, 255)
}

/// 浅色底（light / follow 浅色 / custom 的公共部分）。
fn light_base() -> Palette {
    Palette {
        bg: rgb(0xF3, 0xF3, 0xF3),
        rail: rgb(0xF3, 0xF3, 0xF3),
        card: rgb(0xFF, 0xFF, 0xFF),
        border: rgb(0xE5, 0xE5, 0xE5),
        border_strong: rgb(0xD6, 0xD6, 0xD6),
        text: rgb(0x1A, 0x1A, 0x1A),
        text2: rgb(0x5C, 0x5C, 0x5C),
        text3: rgb(0x8A, 0x8A, 0x8A),
        nav_sel: rgb(0xFF, 0xFF, 0xFF),
        nav_hover: Rgba::new(0, 0, 0, 11),
        track: rgb(0xC9, 0xC9, 0xC9),
        ctl: rgb(0xFF, 0xFF, 0xFF),
        ctl_border: rgb(0xD6, 0xD6, 0xD6),
        accent: rgb(0x00, 0x67, 0xC0),
        accent_text: rgb(0x00, 0x67, 0xC0),
        danger: rgb(0xC4, 0x2B, 0x1C),
    }
}

/// 深色底（dark / follow 深色）。
fn dark_base() -> Palette {
    Palette {
        bg: rgb(0x20, 0x20, 0x20),
        rail: rgb(0x20, 0x20, 0x20),
        card: rgb(0x2B, 0x2B, 0x2B),
        border: rgb(0x3A, 0x3A, 0x3A),
        border_strong: rgb(0x4A, 0x4A, 0x4A),
        text: rgb(0xF0, 0xF0, 0xF0),
        text2: rgb(0xA8, 0xA8, 0xA8),
        text3: rgb(0x8F, 0x8F, 0x8F),
        nav_sel: rgb(0x33, 0x33, 0x33),
        nav_hover: Rgba::new(255, 255, 255, 14),
        track: rgb(0x4A, 0x4A, 0x4A),
        ctl: rgb(0x32, 0x32, 0x32),
        ctl_border: rgb(0x4A, 0x4A, 0x4A),
        accent: rgb(0x4C, 0xC2, 0xFF),
        accent_text: rgb(0x4C, 0xC2, 0xFF),
        danger: rgb(0xC4, 0x2B, 0x1C),
    }
}

/// 按主题与强调色解析调色板。`Follow` 读系统应用明暗。
pub fn palette(theme: UiTheme, accent: UiAccent) -> Palette {
    let dark = match theme {
        UiTheme::Dark => true,
        UiTheme::Light | UiTheme::Custom => false,
        UiTheme::Follow => crate::platform::system_app_theme_dark(),
    };
    if dark {
        return dark_base();
    }
    let mut p = light_base();
    if theme == UiTheme::Custom {
        // custom 固定浅色底，按强调色换 tint（底/侧栏/描边/强调色一起换）。
        let (bg, rail, border, strong, acc, acc_text, hover) = match accent {
            UiAccent::Orange => (
                rgb(0xFD, 0xF6, 0xEF), rgb(0xF8, 0xEF, 0xE4), rgb(0xEF, 0xE2, 0xD2),
                rgb(0xDD, 0xCB, 0xB6), rgb(0xE8, 0x73, 0x0C), rgb(0xB4, 0x53, 0x09),
                Rgba::new(0xE8, 0x73, 0x0C, 20),
            ),
            UiAccent::Pink => (
                rgb(0xFD, 0xF4, 0xF8), rgb(0xF9, 0xED, 0xF3), rgb(0xF0, 0xDC, 0xE7),
                rgb(0xE2, 0xC3, 0xD4), rgb(0xD6, 0x33, 0x6C), rgb(0xB0, 0x2A, 0x5B),
                Rgba::new(0xD6, 0x33, 0x6C, 20),
            ),
            UiAccent::Green => (
                rgb(0xF3, 0xF8, 0xF4), rgb(0xEA, 0xF3, 0xED), rgb(0xDB, 0xE9, 0xDF),
                rgb(0xC2, 0xD8, 0xC9), rgb(0x15, 0x80, 0x3D), rgb(0x16, 0x65, 0x34),
                Rgba::new(0x15, 0x80, 0x3D, 20),
            ),
            UiAccent::Blue => (
                rgb(0xF2, 0xF6, 0xFC), rgb(0xE9, 0xF0, 0xF9), rgb(0xDB, 0xE6, 0xF3),
                rgb(0xC3, 0xD5, 0xEA), rgb(0x25, 0x63, 0xEB), rgb(0x1D, 0x4E, 0xD8),
                Rgba::new(0x25, 0x63, 0xEB, 20),
            ),
            UiAccent::Purple => (
                rgb(0xF7, 0xF4, 0xFD), rgb(0xEF, 0xEA, 0xF9), rgb(0xE4, 0xDC, 0xF3),
                rgb(0xD0, 0xC3, 0xEA), rgb(0x7C, 0x5C, 0xD6), rgb(0x6D, 0x28, 0xD9),
                Rgba::new(0x7C, 0x5C, 0xD6, 20),
            ),
        };
        p.bg = bg;
        p.rail = rail;
        p.border = border;
        p.border_strong = strong;
        p.accent = acc;
        p.accent_text = acc_text;
        p.nav_hover = hover;
        p.track = strong;
        p.ctl_border = strong;
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_and_dark_match_css() {
        let l = palette(UiTheme::Light, UiAccent::Orange);
        assert_eq!(l.bg, rgb(0xF3, 0xF3, 0xF3));
        assert_eq!(l.card, rgb(0xFF, 0xFF, 0xFF));
        assert_eq!(l.text, rgb(0x1A, 0x1A, 0x1A));
        let d = palette(UiTheme::Dark, UiAccent::Orange);
        assert_eq!(d.bg, rgb(0x20, 0x20, 0x20));
        assert_eq!(d.card, rgb(0x2B, 0x2B, 0x2B));
        assert_eq!(d.text, rgb(0xF0, 0xF0, 0xF0));
    }

    #[test]
    fn custom_accents_match_css() {
        let o = palette(UiTheme::Custom, UiAccent::Orange);
        assert_eq!(o.bg, rgb(0xFD, 0xF6, 0xEF));
        assert_eq!(o.accent, rgb(0xE8, 0x73, 0x0C));
        assert_eq!(o.accent_text, rgb(0xB4, 0x53, 0x09));
        let p = palette(UiTheme::Custom, UiAccent::Purple);
        assert_eq!(p.bg, rgb(0xF7, 0xF4, 0xFD));
        assert_eq!(p.accent, rgb(0x7C, 0x5C, 0xD6));
        // custom 仍是浅色文字
        assert_eq!(p.text, rgb(0x1A, 0x1A, 0x1A));
    }

    #[test]
    fn follow_is_light_or_dark() {
        let f = palette(UiTheme::Follow, UiAccent::Orange);
        assert!(f.bg == rgb(0xF3, 0xF3, 0xF3) || f.bg == rgb(0x20, 0x20, 0x20));
    }
}