//! 原生设置窗的 D2D 绘制（立即模式：边画边记录命中区）。
//!
//! 渲染目标用 `ID2D1HwndRenderTarget`，DPI 设成窗口 DPI 后**逻辑坐标自动缩放**，
//! 所以这里一律按 96 DPI 基准的逻辑像素绘制。文本走 DirectWrite（Segoe UI）。
//! hover 用 [`HitKind`] 比对（与命中区在 Vec 里的顺序无关）。

use windows::core::{w, Result};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ROUNDED_RECT,
    D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_LEADING,
};

use crate::config::Config;
use crate::i18n::Lang;
use crate::render::d2d::{color_f, d2d_rect, rounded};
use crate::render::theme::Rgba;

use super::layout::{self, Section};
use super::strings::t;
use super::theme::Palette;
use super::{Hit, HitKind};

/// 缓存的文本格式（字号为 DIP，RT 按 DPI 缩放）。
pub struct Formats {
    title: IDWriteTextFormat,
    h1: IDWriteTextFormat,
    body: IDWriteTextFormat,
    desc: IDWriteTextFormat,
    nav: IDWriteTextFormat,
    group: IDWriteTextFormat,
}

impl Formats {
    pub fn new(dw: &IDWriteFactory) -> Result<Self> {
        let mk = |size: f32, weight: DWRITE_FONT_WEIGHT| unsafe {
            dw.CreateTextFormat(
                w!("Segoe UI"),
                None,
                weight,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                size,
                w!("zh-cn"),
            )
        };
        Ok(Self {
            title: mk(13.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            h1: mk(22.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
            body: mk(14.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            desc: mk(12.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            nav: mk(14.0, DWRITE_FONT_WEIGHT_NORMAL)?,
            group: mk(13.0, DWRITE_FONT_WEIGHT_SEMI_BOLD)?,
        })
    }
}

/// 一帧的绘制上下文。
pub struct Ctx<'a> {
    pub rt: &'a ID2D1HwndRenderTarget,
    pub fmt: &'a Formats,
    pub pal: &'a Palette,
    pub lang: Lang,
    pub cfg: &'a Config,
    pub section: Section,
    pub hover: Option<HitKind>,
    pub hits: Vec<Hit>,
    /// 内容区视口（逻辑像素）：左上角 + 宽高。
    pub view: (f32, f32, f32, f32),
    pub scroll: f32,
    /// 自绘标题栏高度；0 = 用系统标题栏（G1），>0 = 自绘（G7）。
    pub title_h: f32,
}

impl Ctx<'_> {
    fn brush(&self, c: Rgba) -> Result<ID2D1SolidColorBrush> {
        // SAFETY: color 栈上值；rt 存活。
        unsafe { self.rt.CreateSolidColorBrush(&color_f(c.r, c.g, c.b, c.a), None) }
    }

    fn fill_rect(&self, r: D2D_RECT_F, c: Rgba) -> Result<()> {
        let b = self.brush(c)?;
        // SAFETY: rect 栈上；brush 刚建。
        unsafe { self.rt.FillRectangle(&r, &b) };
        Ok(())
    }

    fn fill_round(&self, rr: D2D1_ROUNDED_RECT, c: Rgba) -> Result<()> {
        let b = self.brush(c)?;
        // SAFETY: 同上。
        unsafe { self.rt.FillRoundedRectangle(&rr, &b) };
        Ok(())
    }

    fn stroke_round(&self, rr: D2D1_ROUNDED_RECT, c: Rgba, w: f32) -> Result<()> {
        let b = self.brush(c)?;
        // SAFETY: 同上。
        unsafe { self.rt.DrawRoundedRectangle(&rr, &b, w, None) };
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn text(
        &self,
        s: &str,
        fmt: &IDWriteTextFormat,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        c: Rgba,
        center_v: bool,
    ) -> Result<()> {
        let b = self.brush(c)?;
        let wide: Vec<u16> = s.encode_utf16().collect();
        let r = d2d_rect(x, y, w, h);
        // SAFETY: wide 本调用期间存活；fmt/brush 有效。
        unsafe {
            fmt.SetParagraphAlignment(if center_v {
                DWRITE_PARAGRAPH_ALIGNMENT_CENTER
            } else {
                DWRITE_PARAGRAPH_ALIGNMENT_NEAR
            })?;
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING)?;
            self.rt.DrawText(
                &wide,
                fmt,
                &r,
                &b,
                D2D1_DRAW_TEXT_OPTIONS_NONE,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
        Ok(())
    }

    fn hovered(&self, kind: &HitKind) -> bool {
        self.hover.as_ref() == Some(kind)
    }

    fn push_hit(&mut self, x: f32, y: f32, w: f32, h: f32, kind: HitKind) {
        self.hits.push(Hit { x, y, w, h, kind });
    }
}

/// 画整窗。返回内容总高（逻辑像素，用于滚动限幅）。
pub fn paint(ctx: &mut Ctx) -> Result<f32> {
    let rt = ctx.rt.clone();
    // SAFETY: rt 有效。
    unsafe { rt.BeginDraw() };
    // SAFETY: 清屏色栈上。
    unsafe { rt.Clear(Some(&color_f(ctx.pal.bg.r, ctx.pal.bg.g, ctx.pal.bg.b, 255))) };

    if ctx.title_h > 0.0 {
        draw_title(ctx)?;
    }
    draw_nav(ctx)?;
    let content_h = draw_content(ctx)?;

    // SAFETY: EndDraw 呈现。
    unsafe { rt.EndDraw(None, None) }?;
    Ok(content_h)
}

/// 自绘标题栏（G1：标题 + 关闭按钮；拖拽/最小化/最大化在 G7 完善）。
fn draw_title(ctx: &mut Ctx) -> Result<()> {
    let total_w = ctx.view.2 + layout::NAV_W;
    let th = ctx.title_h;
    ctx.fill_rect(d2d_rect(0.0, 0.0, total_w, th), ctx.pal.rail)?;
    ctx.text(
        "曲栏 Barline",
        &ctx.fmt.title,
        14.0,
        0.0,
        200.0,
        th,
        ctx.pal.text2,
        true,
    )?;
    let bw = 46.0;
    let bx = total_w - bw;
    let kind = HitKind::Close;
    let hovered = ctx.hovered(&kind);
    if hovered {
        ctx.fill_rect(d2d_rect(bx, 0.0, bw, th), Rgba::new(0xC4, 0x2B, 0x1C, 255))?;
    }
    let cc = if hovered { Rgba::new(255, 255, 255, 255) } else { ctx.pal.text2 };
    ctx.text("✕", &ctx.fmt.body, bx, 0.0, bw, th, cc, true)?;
    ctx.push_hit(bx, 0.0, bw, th, kind);
    Ok(())
}

/// 左侧导航栏。
fn draw_nav(ctx: &mut Ctx) -> Result<()> {
    let y0 = ctx.title_h;
    let h = ctx.view.3;
    ctx.fill_rect(d2d_rect(0.0, y0, layout::NAV_W, h), ctx.pal.rail)?;
    ctx.fill_rect(d2d_rect(layout::NAV_W - 1.0, y0, 1.0, h), ctx.pal.border)?;

    let mut y = y0 + 12.0;
    let item_h = 36.0;
    for group in [layout::NAV_MAIN.as_slice(), layout::NAV_SETTINGS.as_slice()] {
        for &sec in group {
            let kind = HitKind::Nav(sec);
            let selected = sec == ctx.section;
            let rx = 8.0;
            let rw = layout::NAV_W - 16.0;
            if selected {
                ctx.fill_round(rounded(rx, y, rw, item_h, layout::CTL_R), ctx.pal.nav_sel)?;
                ctx.fill_round(rounded(rx, y + 8.0, 3.0, item_h - 16.0, 1.5), ctx.pal.accent)?;
            } else if ctx.hovered(&kind) {
                ctx.fill_round(rounded(rx, y, rw, item_h, layout::CTL_R), ctx.pal.nav_hover)?;
            }
            let tc = if selected { ctx.pal.text } else { ctx.pal.text2 };
            ctx.text(t(ctx.lang, sec.nav_key()), &ctx.fmt.nav, rx + 16.0, y, rw - 24.0, item_h, tc, true)?;
            ctx.push_hit(rx, y, rw, item_h, kind);
            y += item_h + 2.0;
        }
        y += 10.0;
    }
    Ok(())
}

/// 内容区。返回内容总高。
fn draw_content(ctx: &mut Ctx) -> Result<f32> {
    let (vx, vy, vw, vh) = ctx.view;
    let rt = ctx.rt.clone();
    // SAFETY: 裁剪矩形栈上。
    unsafe { rt.PushAxisAlignedClip(&d2d_rect(vx, vy, vw, vh), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE) };
    let top = vy - ctx.scroll;
    let mut y = top + 8.0;
    let cx = vx + layout::PAD;
    let cw = vw - layout::PAD * 2.0;

    let content_h = match ctx.section {
        Section::Volume => draw_volume(ctx, cx, cw, &mut y)?,
        other => {
            ctx.text(t(ctx.lang, other.nav_key()), &ctx.fmt.h1, cx, y, cw, 32.0, ctx.pal.text, false)?;
            y += 44.0;
            ctx.text(t(ctx.lang, "native.pending"), &ctx.fmt.body, cx, y, cw, 24.0, ctx.pal.text2, false)?;
            y += 24.0;
            y - top
        }
    };

    // SAFETY: 弹出裁剪。
    unsafe { rt.PopAxisAlignedClip() };
    Ok(content_h + 16.0)
}

/// 页头（标题 + 副标题 + 恢复默认按钮）。
fn page_head(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32, title_key: &'static str, sub_key: &'static str, reset: HitKind) -> Result<()> {
    ctx.text(t(ctx.lang, title_key), &ctx.fmt.h1, cx, *y, cw - 160.0, 30.0, ctx.pal.text, false)?;
    let bw = 130.0;
    let bh = 32.0;
    let bx = cx + cw - bw;
    let by = *y;
    let hovered = ctx.hovered(&reset);
    let fill = if hovered { ctx.pal.nav_hover } else { ctx.pal.ctl };
    ctx.fill_round(rounded(bx, by, bw, bh, layout::CTL_R), fill)?;
    ctx.stroke_round(rounded(bx, by, bw, bh, layout::CTL_R), ctx.pal.ctl_border, 1.0)?;
    ctx.text(t(ctx.lang, "common.reset"), &ctx.fmt.body, bx, by, bw, bh, ctx.pal.text, true)?;
    ctx.push_hit(bx, by, bw, bh, reset);
    *y += 34.0;
    ctx.text(t(ctx.lang, sub_key), &ctx.fmt.desc, cx, *y, cw, 20.0, ctx.pal.text2, false)?;
    *y += 30.0;
    Ok(())
}

fn group_head(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32, key: &'static str) -> Result<()> {
    ctx.text(t(ctx.lang, key), &ctx.fmt.group, cx, *y, cw, layout::GROUP_HEAD_H, ctx.pal.text2, true)?;
    *y += layout::GROUP_HEAD_H;
    Ok(())
}

fn card_bg(ctx: &Ctx, cx: f32, cw: f32, y: f32, h: f32) -> Result<()> {
    ctx.fill_round(rounded(cx, y, cw, h, layout::CARD_R), ctx.pal.card)?;
    ctx.stroke_round(rounded(cx, y, cw, h, layout::CARD_R), ctx.pal.border, 1.0)?;
    Ok(())
}

/// 一行控件的文案与配置路径（几何另传）。
struct Row<'a> {
    label: &'a str,
    desc: Option<&'a str>,
    path: &'static str,
}

/// 开关行（卡片背景已先画）。返回行高。
fn row_toggle(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, on: bool) -> Result<f32> {
    let desc = row.desc;
    let h = if desc.is_some() { layout::ROW_H + 14.0 } else { layout::ROW_H };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 120.0, if desc.is_some() { 24.0 } else { h }, ctx.pal.text, desc.is_none())?;
    if let Some(d) = desc {
        ctx.text(d, &ctx.fmt.desc, cx + 16.0, y + 26.0, cw - 120.0, 18.0, ctx.pal.text2, false)?;
    }
    let tw = 40.0;
    let th = 20.0;
    let tx = cx + cw - tw - 16.0;
    let ty = y + (h - th) / 2.0;
    let track = if on { ctx.pal.accent } else { ctx.pal.track };
    ctx.fill_round(rounded(tx, ty, tw, th, th / 2.0), track)?;
    let knob_x = if on { tx + tw - th + 2.0 } else { tx + 2.0 };
    ctx.fill_round(rounded(knob_x, ty + 2.0, th - 4.0, th - 4.0, (th - 4.0) / 2.0), Rgba::new(255, 255, 255, 255))?;
    ctx.push_hit(tx - 8.0, ty - 8.0, tw + 16.0, th + 16.0, HitKind::Toggle(row.path));
    Ok(h)
}

/// 分段选择行（卡片背景已先画）。`opts` = (显示文案, 序列化值)。
fn row_seg(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, opts: &[(&str, &str)], current: &str) -> Result<f32> {
    let desc = row.desc;
    let h = if desc.is_some() { layout::ROW_H + 14.0 } else { layout::ROW_H };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 320.0, if desc.is_some() { 24.0 } else { h }, ctx.pal.text, desc.is_none())?;
    if let Some(d) = desc {
        ctx.text(d, &ctx.fmt.desc, cx + 16.0, y + 26.0, cw - 320.0, 18.0, ctx.pal.text2, false)?;
    }
    let seg_h = 30.0;
    let opt_w = 92.0;
    let total = opt_w * opts.len() as f32;
    let sx = cx + cw - total - 16.0;
    let sy = y + (h - seg_h) / 2.0;
    ctx.fill_round(rounded(sx, sy, total, seg_h, layout::CTL_R), ctx.pal.ctl)?;
    ctx.stroke_round(rounded(sx, sy, total, seg_h, layout::CTL_R), ctx.pal.ctl_border, 1.0)?;
    for (i, (label, val)) in opts.iter().enumerate() {
        let ox = sx + opt_w * i as f32;
        let kind = HitKind::Seg(row.path, val.to_string());
        let selected = *val == current;
        if selected {
            ctx.fill_round(rounded(ox + 2.0, sy + 2.0, opt_w - 4.0, seg_h - 4.0, layout::CTL_R - 2.0), ctx.pal.accent)?;
        } else if ctx.hovered(&kind) {
            ctx.fill_round(rounded(ox + 2.0, sy + 2.0, opt_w - 4.0, seg_h - 4.0, layout::CTL_R - 2.0), ctx.pal.nav_hover)?;
        }
        let tc = if selected { Rgba::new(255, 255, 255, 255) } else { ctx.pal.text };
        ctx.text(label, &ctx.fmt.body, ox, sy, opt_w, seg_h, tc, true)?;
        ctx.push_hit(ox, sy, opt_w, seg_h, kind);
    }
    Ok(h)
}

/// 音量分区。卡片背景先画，再画行内容。
fn draw_volume(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.volume", "volume.sub", HitKind::Reset("group-volume"))?;

    // 总开关组（单行无小字 = ROW_H）
    group_head(ctx, cx, cw, y, "common.master")?;
    let card_y = *y;
    card_bg(ctx, cx, cw, card_y, layout::ROW_H)?;
    let h1 = row_toggle(ctx, cx, cw, card_y, Row { label: t(ctx.lang, "volume.wheel"), desc: None, path: "volume.wheel_enabled" }, ctx.cfg.volume.wheel_enabled)?;
    *y = card_y + h1 + 16.0;

    // 滚轮与步进组（scope 带小字 = ROW_H+14，step 无小字 = ROW_H）
    group_head(ctx, cx, cw, y, "volume.group")?;
    let card_y2 = *y;
    let scope_h = layout::ROW_H + 14.0;
    let step_h = layout::ROW_H;
    card_bg(ctx, cx, cw, card_y2, scope_h + step_h)?;
    let scope_cur = match ctx.cfg.volume.scope {
        crate::config::VolumeScope::System => "system",
        crate::config::VolumeScope::CurrentPlayer => "current_player",
    };
    let step_cur = format_step(ctx.cfg.volume.step);
    row_seg(ctx, cx, cw, card_y2, Row { label: t(ctx.lang, "volume.scope"), desc: Some(t(ctx.lang, "volume.scope.desc")), path: "volume.scope" },
        &[(t(ctx.lang, "volume.scope.system"), "system"), (t(ctx.lang, "volume.scope.current"), "current_player")], scope_cur)?;
    row_seg(ctx, cx, cw, card_y2 + scope_h, Row { label: t(ctx.lang, "volume.step"), desc: None, path: "volume.step" },
        &[("1%", "0.01"), ("2%", "0.02"), ("5%", "0.05"), ("10%", "0.1")], &step_cur)?;
    *y = card_y2 + scope_h + step_h + 16.0;

    Ok(*y - start)
}

/// 把 step 浮点映回分段值字符串（与 HTML data-value 一致）。
fn format_step(step: f32) -> String {
    let v = if (step - 0.01).abs() < 1e-4 {
        "0.01"
    } else if (step - 0.02).abs() < 1e-4 {
        "0.02"
    } else if (step - 0.1).abs() < 1e-4 {
        "0.1"
    } else {
        "0.05"
    };
    v.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn step_maps_back_to_seg_values() {
        assert_eq!(format_step(0.01), "0.01");
        assert_eq!(format_step(0.02), "0.02");
        assert_eq!(format_step(0.05), "0.05");
        assert_eq!(format_step(0.1), "0.1");
        // 非标准值落到默认 5%
        assert_eq!(format_step(0.07), "0.05");
    }
}