//! 原生设置窗的 D2D 绘制（立即模式：边画边记录命中区）。
//!
//! 渲染目标用 `ID2D1HwndRenderTarget`，DPI 设成窗口 DPI 后**逻辑坐标自动缩放**，
//! 所以这里一律按 96 DPI 基准的逻辑像素绘制。文本走 DirectWrite（Segoe UI）。
//! hover 用 [`HitKind`] 比对（与命中区在 Vec 里的顺序无关）。

use std::collections::BTreeMap;

use windows::core::{w, Result};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, ID2D1SolidColorBrush, D2D1_DRAW_TEXT_OPTIONS_NONE, D2D1_ELLIPSE,
    D2D1_ROUNDED_RECT, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_WEIGHT_SEMI_BOLD,
    DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING,
};

use crate::config::{Config, FilterMode, LangSerde, LyricDirKind, UiAccent, UiTheme};
use crate::i18n::Lang;
use crate::render::d2d::{color_f, d2d_rect, rounded};
use crate::render::theme::{BackgroundMode, Rgba};

use super::layout::{self, Section};
use super::strings::t;
use super::theme::Palette;
use super::{DetectedApp, Hit, HitKind, ModalKind, UpdateUi};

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
    /// 正在拖拽的滑条（路径, 预览值 1..=100）；渲染时覆盖配置值。
    pub drag: Option<(&'static str, f32)>,
    /// 当前展开的下拉路径；Some 时在该控件下方画弹出列表。
    pub dropdown: Option<&'static str>,
    /// 当前居中确认弹窗；Some 时画遮罩 + 居中对话框（屏蔽底层命中）。
    pub modal: Option<ModalKind>,
    /// 正在录制的热键动作（`Some` 时该行 kbd 显示「请按组合键…」）。
    pub recording: Option<&'static str>,
    /// 与其它程序冲突的动作名。
    pub conflicts: &'a [&'static str],
    /// 关于页「更新」状态。
    pub update: &'a UpdateUi,
    /// 当前是否安装版（决定「立即更新」还是「打开发布页」）。
    pub installed: bool,
    /// 窗口当前是否最大化（自绘标题栏切「最大化 / 还原」图标）。
    pub maximized: bool,
    /// 缓存占用文案（通用分区显示）。
    pub cache_usage: &'a str,
    /// 缓存目录路径（通用分区显示）。
    pub cache_dir: &'a str,
    /// 检测到的应用（媒体筛选分区）。
    pub detected: &'a [DetectedApp],
    /// 是否已完成至少一次枚举。
    pub detected_loaded: bool,
    /// 上次枚举时间（epoch 毫秒）。
    pub detected_at: u64,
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

    /// 水平 + 垂直居中文本（按钮 / 磁贴标签用）。
    #[allow(clippy::too_many_arguments)]
    fn text_c(&self, s: &str, fmt: &IDWriteTextFormat, x: f32, y: f32, w: f32, h: f32, c: Rgba) -> Result<()> {
        let b = self.brush(c)?;
        let wide: Vec<u16> = s.encode_utf16().collect();
        let r = d2d_rect(x, y, w, h);
        // SAFETY: wide 本调用期间存活。
        unsafe {
            fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
            self.rt.DrawText(&wide, fmt, &r, &b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        }
        Ok(())
    }

    fn fill_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba) -> Result<()> {
        let b = self.brush(c)?;
        let e = D2D1_ELLIPSE { point: windows_numerics::Vector2 { X: cx, Y: cy }, radiusX: rx, radiusY: ry };
        // SAFETY: e 栈上。
        unsafe { self.rt.FillEllipse(&e, &b) };
        Ok(())
    }

    fn stroke_ellipse(&self, cx: f32, cy: f32, rx: f32, ry: f32, c: Rgba, w: f32) -> Result<()> {
        let b = self.brush(c)?;
        let e = D2D1_ELLIPSE { point: windows_numerics::Vector2 { X: cx, Y: cy }, radiusX: rx, radiusY: ry };
        // SAFETY: e 栈上。
        unsafe { self.rt.DrawEllipse(&e, &b, w, None) };
        Ok(())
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
    draw_modal(ctx)?;

    // SAFETY: EndDraw 呈现。
    unsafe { rt.EndDraw(None, None) }?;
    Ok(content_h)
}

/// 自绘标题栏：品牌 + 版本 + 最小化 / 最大化 / 关闭。
/// 拖动与双击最大化交给 `WM_NCHITTEST`（返回 HTCAPTION），按钮区返回 HTCLIENT。
fn draw_title(ctx: &mut Ctx) -> Result<()> {
    let total_w = ctx.view.2 + layout::NAV_W;
    let th = ctx.title_h;
    ctx.fill_rect(d2d_rect(0.0, 0.0, total_w, th), ctx.pal.rail)?;
    ctx.fill_rect(d2d_rect(0.0, th - 1.0, total_w, 1.0), ctx.pal.border)?;

    // 品牌标记：强调色圆角块 + 两道白条（对应 logo 的三条弧线的极简形）
    let logo = 18.0;
    let lx = 14.0;
    let ly = (th - logo) / 2.0;
    ctx.fill_round(rounded(lx, ly, logo, logo, 5.0), ctx.pal.accent)?;
    for i in 0..2 {
        let by = ly + 5.0 + i as f32 * 5.0;
        ctx.fill_round(rounded(lx + 4.5, by, 9.0, 2.0, 1.0), Rgba::new(255, 255, 255, 255))?;
    }

    let name = t(ctx.lang, "app.name");
    let name_w = 96.0;
    ctx.text(name, &ctx.fmt.body, lx + logo + 8.0, 0.0, name_w, th, ctx.pal.text, true)?;
    ctx.text(
        env!("CARGO_PKG_VERSION"),
        &ctx.fmt.desc,
        lx + logo + 8.0 + name_w,
        0.0,
        64.0,
        th,
        ctx.pal.text3,
        true,
    )?;

    // 右侧窗口按钮：最小化 / 最大化-还原 / 关闭（图标用字形，和正文同一套字体）
    let bw = 46.0;
    let labels = ["—", if ctx.maximized { "❐" } else { "□" }, "✕"];
    let kinds = [HitKind::WinMin, HitKind::WinMax, HitKind::Close];
    for (i, (kind, label)) in kinds.into_iter().zip(labels).enumerate() {
        let bx = total_w - bw * (3 - i) as f32;
        let close = matches!(kind, HitKind::Close);
        let hovered = ctx.hovered(&kind);
        if hovered {
            let bg = if close { ctx.pal.danger } else { ctx.pal.nav_hover };
            ctx.fill_rect(d2d_rect(bx, 0.0, bw, th), bg)?;
        }
        let cc = if hovered && close { Rgba::new(255, 255, 255, 255) } else { ctx.pal.text2 };
        ctx.text_c(label, &ctx.fmt.body, bx, 0.0, bw, th, cc)?;
        ctx.push_hit(bx, 0.0, bw, th, kind);
    }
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
        Section::Appearance => draw_appearance(ctx, cx, cw, &mut y)?,
        Section::Lyrics => draw_lyrics(ctx, cx, cw, &mut y)?,
        Section::General => draw_general(ctx, cx, cw, &mut y)?,
        Section::Blacklist => draw_blacklist(ctx, cx, cw, &mut y)?,
        Section::Hotkeys => draw_hotkeys(ctx, cx, cw, &mut y)?,
        Section::About => draw_about(ctx, cx, cw, &mut y)?,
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

/// 一行控件的文案与配置路径（几何另传）。`enabled=false` 时置灰且不响应点击。
struct Row<'a> {
    label: &'a str,
    desc: Option<&'a str>,
    path: &'static str,
    enabled: bool,
}

/// 开关行（卡片背景已先画）。返回行高。
fn row_toggle(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, on: bool) -> Result<f32> {
    let desc = row.desc;
    let h = if desc.is_some() { layout::ROW_H + 14.0 } else { layout::ROW_H };
    let label_c = if row.enabled { ctx.pal.text } else { ctx.pal.text2 };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 120.0, if desc.is_some() { 24.0 } else { h }, label_c, desc.is_none())?;
    if let Some(d) = desc {
        ctx.text(d, &ctx.fmt.desc, cx + 16.0, y + 26.0, cw - 120.0, 18.0, ctx.pal.text2, false)?;
    }
    let tw = 40.0;
    let th = 20.0;
    let tx = cx + cw - tw - 16.0;
    let ty = y + (h - th) / 2.0;
    let track = if !row.enabled { ctx.pal.ctl } else if on { ctx.pal.accent } else { ctx.pal.track };
    ctx.fill_round(rounded(tx, ty, tw, th, th / 2.0), track)?;
    let knob_x = if on { tx + tw - th + 2.0 } else { tx + 2.0 };
    ctx.fill_round(rounded(knob_x, ty + 2.0, th - 4.0, th - 4.0, (th - 4.0) / 2.0), Rgba::new(255, 255, 255, 255))?;
    if row.enabled {
        ctx.push_hit(tx - 8.0, ty - 8.0, tw + 16.0, th + 16.0, HitKind::Toggle(row.path));
    }
    Ok(h)
}

/// 分段选择行（卡片背景已先画）。`opts` = (显示文案, 序列化值)。
fn row_seg(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, opts: &[(&str, &str)], current: &str) -> Result<f32> {
    let desc = row.desc;
    let h = if desc.is_some() { layout::ROW_H + 14.0 } else { layout::ROW_H };
    let label_c = if row.enabled { ctx.pal.text } else { ctx.pal.text2 };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 320.0, if desc.is_some() { 24.0 } else { h }, label_c, desc.is_none())?;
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
            let sel_c = if row.enabled { ctx.pal.accent } else { ctx.pal.track };
            ctx.fill_round(rounded(ox + 2.0, sy + 2.0, opt_w - 4.0, seg_h - 4.0, layout::CTL_R - 2.0), sel_c)?;
        } else if row.enabled && ctx.hovered(&kind) {
            ctx.fill_round(rounded(ox + 2.0, sy + 2.0, opt_w - 4.0, seg_h - 4.0, layout::CTL_R - 2.0), ctx.pal.nav_hover)?;
        }
        let tc = if selected { Rgba::new(255, 255, 255, 255) } else { label_c };
        ctx.text(label, &ctx.fmt.body, ox, sy, opt_w, seg_h, tc, true)?;
        if row.enabled {
            ctx.push_hit(ox, sy, opt_w, seg_h, kind);
        }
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
    let h1 = row_toggle(ctx, cx, cw, card_y, Row { label: t(ctx.lang, "volume.wheel"), desc: None, path: "volume.wheel_enabled", enabled: true }, ctx.cfg.volume.wheel_enabled)?;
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
    row_seg(ctx, cx, cw, card_y2, Row { label: t(ctx.lang, "volume.scope"), desc: Some(t(ctx.lang, "volume.scope.desc")), path: "volume.scope", enabled: true },
        &[(t(ctx.lang, "volume.scope.system"), "system"), (t(ctx.lang, "volume.scope.current"), "current_player")], scope_cur)?;
    row_seg(ctx, cx, cw, card_y2 + scope_h, Row { label: t(ctx.lang, "volume.step"), desc: None, path: "volume.step", enabled: true },
        &[("1%", "0.01"), ("2%", "0.02"), ("5%", "0.05"), ("10%", "0.1")], &step_cur)?;
    *y = card_y2 + scope_h + step_h + 16.0;

    Ok(*y - start)
}

/// 外观分区：主题（磁贴 + 主题色）与小组件背景（模式 / 不透明度 / 显示器）。
fn draw_appearance(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.appearance", "appearance.sub", HitKind::Reset("group-appearance"))?;

    // ---- 主题组 ----
    group_head(ctx, cx, cw, y, "appearance.group.theme")?;
    let card_y = *y;
    let tile_h = 84.0;
    let accent_row_h = 56.0;
    let card_h = 16.0 + tile_h + 12.0 + accent_row_h + 8.0;
    card_bg(ctx, cx, cw, card_y, card_h)?;
    let inner_x = cx + 16.0;
    let inner_w = cw - 32.0;
    let gap = 12.0;
    let tw = (inner_w - gap * 3.0) / 4.0;
    let ty = card_y + 16.0;
    let cur_theme = theme_str(ctx.cfg.ui.theme);
    for (i, (val, key)) in [
        ("follow", "appearance.theme.follow"),
        ("light", "appearance.theme.light"),
        ("dark", "appearance.theme.dark"),
        ("custom", "appearance.theme.custom"),
    ]
    .iter()
    .enumerate()
    {
        let tx = inner_x + (tw + gap) * i as f32;
        draw_theme_tile(ctx, tx, ty, tw, tile_h, val, t(ctx.lang, key), *val == cur_theme)?;
    }
    // 主题色（仅自定义主题可用）
    let ay = ty + tile_h + 12.0;
    ctx.text(t(ctx.lang, "appearance.accent"), &ctx.fmt.body, inner_x, ay, 200.0, accent_row_h, ctx.pal.text, true)?;
    let custom = matches!(ctx.cfg.ui.theme, UiTheme::Custom);
    let cur_accent = accent_str(ctx.cfg.ui.accent);
    let d = 22.0;
    let agap = 12.0;
    let total = d * 5.0 + agap * 4.0;
    let ax0 = cx + cw - 16.0 - total;
    for (i, name) in ["orange", "pink", "green", "blue", "purple"].iter().enumerate() {
        let ccx = ax0 + d / 2.0 + (d + agap) * i as f32;
        let ccy = ay + accent_row_h / 2.0;
        let raw = accent_raw(name);
        let col = if custom { raw } else { Rgba::new(raw.r, raw.g, raw.b, 89) };
        ctx.fill_ellipse(ccx, ccy, d / 2.0, d / 2.0, col)?;
        if custom && *name == cur_accent {
            ctx.stroke_ellipse(ccx, ccy, d / 2.0 + 3.0, d / 2.0 + 3.0, ctx.pal.text, 2.0)?;
        }
        if custom {
            ctx.push_hit(ccx - d / 2.0 - 4.0, ccy - d / 2.0 - 4.0, d + 8.0, d + 8.0, HitKind::Accent(name.to_string()));
        }
    }
    *y = card_y + card_h + 16.0;

    // ---- 小组件背景组 ----
    group_head(ctx, cx, cw, y, "appearance.group.widget")?;
    let card_y2 = *y;
    let rh = layout::ROW_H;
    card_bg(ctx, cx, cw, card_y2, rh * 5.0)?;
    let bg_opts = [
        (t(ctx.lang, "appearance.bg.transparent"), "transparent"),
        (t(ctx.lang, "appearance.bg.translucent"), "translucent"),
    ];
    let idle_cur = bg_str(ctx.cfg.appearance.idle_mode);
    let hover_cur = bg_str(ctx.cfg.appearance.background_mode);
    row_seg(ctx, cx, cw, card_y2, Row { label: t(ctx.lang, "appearance.bg.idle"), desc: None, path: "appearance.idle_mode", enabled: true }, &bg_opts, idle_cur)?;
    row_slider(ctx, cx, cw, card_y2 + rh, Row { label: t(ctx.lang, "appearance.bg.idle.alpha"), desc: None, path: "appearance.idle_alpha", enabled: true }, ctx.cfg.appearance.idle_alpha)?;
    row_seg(ctx, cx, cw, card_y2 + rh * 2.0, Row { label: t(ctx.lang, "appearance.bg.hover"), desc: None, path: "appearance.background_mode", enabled: true }, &bg_opts, hover_cur)?;
    row_slider(ctx, cx, cw, card_y2 + rh * 3.0, Row { label: t(ctx.lang, "appearance.bg.hover.alpha"), desc: None, path: "appearance.hover_alpha", enabled: true }, ctx.cfg.appearance.hover_alpha)?;
    row_dropdown(ctx, cx, cw, card_y2 + rh * 4.0, Row { label: t(ctx.lang, "appearance.monitor"), desc: None, path: "appearance.monitor_index", enabled: true }, t(ctx.lang, "appearance.monitor.primary"))?;
    *y = card_y2 + rh * 5.0 + 16.0;

    Ok(*y - start)
}

/// 主题预览磁贴。
#[allow(clippy::too_many_arguments)]
fn draw_theme_tile(ctx: &mut Ctx, x: f32, y: f32, w: f32, h: f32, val: &str, name: &str, selected: bool) -> Result<()> {
    ctx.fill_round(rounded(x, y, w, h, 8.0), ctx.pal.card)?;
    let border = if selected { ctx.pal.accent } else { ctx.pal.border };
    ctx.stroke_round(rounded(x, y, w, h, 8.0), border, if selected { 2.0 } else { 1.0 })?;
    let px = x + 8.0;
    let py = y + 8.0;
    let pw = w - 16.0;
    let ph = h - 34.0;
    draw_theme_preview(ctx, px, py, pw, ph, val)?;
    ctx.text_c(name, &ctx.fmt.body, x, y + h - 26.0, w, 22.0, ctx.pal.text)?;
    ctx.push_hit(x, y, w, h, HitKind::Theme(val.to_string()));
    Ok(())
}

/// 磁贴内的迷你主题预览（背景 + 卡片 + 强调点）。
fn draw_theme_preview(ctx: &Ctx, x: f32, y: f32, w: f32, h: f32, val: &str) -> Result<()> {
    let light_bg = Rgba::new(0xF3, 0xF3, 0xF3, 255);
    let dark_bg = Rgba::new(0x20, 0x20, 0x20, 255);
    let (bg, card, dot) = match val {
        "light" => (light_bg, Rgba::new(255, 255, 255, 255), Rgba::new(0x00, 0x67, 0xC0, 255)),
        "dark" => (dark_bg, Rgba::new(0x2B, 0x2B, 0x2B, 255), Rgba::new(0x4C, 0xC2, 0xFF, 255)),
        "custom" => (
            Rgba::new(0xFD, 0xF6, 0xEF, 255),
            Rgba::new(255, 255, 255, 255),
            accent_raw(accent_str(ctx.cfg.ui.accent)),
        ),
        // follow：左浅右深
        _ => (light_bg, Rgba::new(255, 255, 255, 255), Rgba::new(0x00, 0x67, 0xC0, 255)),
    };
    ctx.fill_round(rounded(x, y, w, h, 4.0), bg)?;
    if val == "follow" {
        ctx.fill_rect(d2d_rect(x + w / 2.0, y, w / 2.0, h), dark_bg)?;
    }
    // 迷你卡片
    let cw = w * 0.62;
    let ch = h * 0.5;
    let cx = x + (w - cw) / 2.0;
    let cy = y + (h - ch) / 2.0;
    ctx.fill_round(rounded(cx, cy, cw, ch, 3.0), card)?;
    // 强调点
    ctx.fill_ellipse(cx + cw - 6.0, cy + ch / 2.0, 3.0, 3.0, dot)?;
    Ok(())
}

/// 滑条行（不透明度 1..=100）。拖拽预览值来自 `ctx.drag`。
fn row_slider(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, value: u8) -> Result<f32> {
    let h = layout::ROW_H;
    let label_c = if row.enabled { ctx.pal.text } else { ctx.pal.text2 };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 320.0, h, label_c, true)?;
    let val = match ctx.drag {
        Some((p, v)) if p == row.path => v,
        _ => value as f32,
    };
    let track_w = 180.0;
    let track_h = 4.0;
    let vx_w = 48.0;
    let right = cx + cw - 16.0;
    let vx_x = right - vx_w;
    let track_x = vx_x - 12.0 - track_w;
    let ty = y + h / 2.0 - track_h / 2.0;
    ctx.fill_round(rounded(track_x, ty, track_w, track_h, track_h / 2.0), ctx.pal.track)?;
    let frac = ((val - 1.0) / 99.0).clamp(0.0, 1.0);
    let fill_w = (track_w * frac).max(track_h);
    let fill_c = if row.enabled { ctx.pal.accent } else { ctx.pal.track };
    ctx.fill_round(rounded(track_x, ty, fill_w, track_h, track_h / 2.0), fill_c)?;
    let kx = track_x + track_w * frac;
    let ky = y + h / 2.0;
    ctx.fill_ellipse(kx, ky, 8.0, 8.0, Rgba::new(255, 255, 255, 255))?;
    ctx.stroke_ellipse(kx, ky, 8.0, 8.0, fill_c, 2.0)?;
    ctx.text(&format!("{}%", val.round() as u32), &ctx.fmt.body, vx_x, y, vx_w, h, ctx.pal.text2, true)?;
    // 命中区即轨道（拖拽时按 hit.x / hit.w 反算值）
    if row.enabled {
        ctx.push_hit(track_x, y + 8.0, track_w, h - 16.0, HitKind::Slider(row.path));
    }
    Ok(h)
}

/// 下拉行。展开时在按钮下方画弹出列表。
fn row_dropdown(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, row: Row<'_>, current_label: &str) -> Result<f32> {
    let h = layout::ROW_H;
    let label_c = if row.enabled { ctx.pal.text } else { ctx.pal.text2 };
    ctx.text(row.label, &ctx.fmt.body, cx + 16.0, y, cw - 320.0, h, label_c, true)?;
    let bw = 180.0;
    let bh = 32.0;
    let bx = cx + cw - 16.0 - bw;
    let by = y + (h - bh) / 2.0;
    let open = row.enabled && ctx.dropdown == Some(row.path);
    let fill = if open || (row.enabled && ctx.hovered(&HitKind::Dropdown(row.path))) { ctx.pal.nav_hover } else { ctx.pal.ctl };
    ctx.fill_round(rounded(bx, by, bw, bh, layout::CTL_R), fill)?;
    ctx.stroke_round(rounded(bx, by, bw, bh, layout::CTL_R), ctx.pal.ctl_border, 1.0)?;
    ctx.text(current_label, &ctx.fmt.body, bx + 12.0, by, bw - 36.0, bh, label_c, true)?;
    ctx.text_c("▾", &ctx.fmt.body, bx + bw - 24.0, by, 16.0, bh, ctx.pal.text2)?;
    if row.enabled {
        ctx.push_hit(bx, by, bw, bh, HitKind::Dropdown(row.path));
    }
    if open {
        let opts = dropdown_opts(ctx.lang, row.path);
        let item_h = 32.0;
        let ph = opts.len() as f32 * item_h + 8.0;
        let py = by + bh + 4.0;
        ctx.fill_round(rounded(bx, py, bw, ph, layout::CTL_R), ctx.pal.card)?;
        ctx.stroke_round(rounded(bx, py, bw, ph, layout::CTL_R), ctx.pal.border, 1.0)?;
        for (i, (label, val)) in opts.iter().enumerate() {
            let iy = py + 4.0 + item_h * i as f32;
            let kind = HitKind::DropItem(row.path, val.clone());
            if ctx.hovered(&kind) {
                ctx.fill_round(rounded(bx + 4.0, iy, bw - 8.0, item_h, 4.0), ctx.pal.nav_hover)?;
            }
            ctx.text(label, &ctx.fmt.body, bx + 12.0, iy, bw - 24.0, item_h, ctx.pal.text, true)?;
            ctx.push_hit(bx + 4.0, iy, bw - 8.0, item_h, kind);
        }
    }
    Ok(h)
}

/// 下拉选项（目前仅显示器：单一「主显示器」）。
fn dropdown_opts(lang: Lang, path: &str) -> Vec<(String, String)> {
    match path {
        "appearance.monitor_index" => vec![(t(lang, "appearance.monitor.primary").to_string(), "0".to_string())],
        _ => Vec::new(),
    }
}

/// 主题色原始色（与 CSS `--raw-*` 同源）。
fn accent_raw(name: &str) -> Rgba {
    match name {
        "pink" => Rgba::new(0xFF, 0x99, 0xFF, 255),
        "green" => Rgba::new(0x00, 0xFF, 0x00, 255),
        "blue" => Rgba::new(0x00, 0xFF, 0xFF, 255),
        "purple" => Rgba::new(0xB2, 0x66, 0xFF, 255),
        _ => Rgba::new(0xFF, 0x80, 0x00, 255),
    }
}

fn theme_str(t: UiTheme) -> &'static str {
    match t {
        UiTheme::Light => "light",
        UiTheme::Dark => "dark",
        UiTheme::Custom => "custom",
        UiTheme::Follow => "follow",
    }
}

fn accent_str(a: UiAccent) -> &'static str {
    match a {
        UiAccent::Pink => "pink",
        UiAccent::Green => "green",
        UiAccent::Blue => "blue",
        UiAccent::Purple => "purple",
        UiAccent::Orange => "orange",
    }
}

fn bg_str(m: BackgroundMode) -> &'static str {
    match m {
        BackgroundMode::Translucent => "translucent",
        BackgroundMode::Transparent => "transparent",
    }
}

/// 歌词分区：总开关、歌词显示（依赖总开关置灰）、歌词目录列表。
fn draw_lyrics(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.lyrics", "lyrics.sub", HitKind::Reset("group-lyrics"))?;
    let on = ctx.cfg.lyrics.enabled;

    // ---- 总开关 ----
    group_head(ctx, cx, cw, y, "common.master")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, layout::ROW_H)?;
    row_toggle(ctx, cx, cw, cy, Row { label: t(ctx.lang, "lyrics.enabled"), desc: None, path: "lyrics.enabled", enabled: true }, on)?;
    *y = cy + layout::ROW_H + 16.0;

    // ---- 歌词显示 ----
    group_head(ctx, cx, cw, y, "lyrics.group.display")?;
    let cy2 = *y;
    let h_sweep = layout::ROW_H;
    let h_desc = layout::ROW_H + 14.0;
    card_bg(ctx, cx, cw, cy2, h_sweep + h_desc * 3.0)?;
    row_toggle(ctx, cx, cw, cy2, Row { label: t(ctx.lang, "lyrics.sweep"), desc: None, path: "lyrics.karaoke_sweep", enabled: on }, ctx.cfg.lyrics.karaoke_sweep)?;
    row_toggle(ctx, cx, cw, cy2 + h_sweep, Row { label: t(ctx.lang, "lyrics.online"), desc: Some(t(ctx.lang, "lyrics.online.desc")), path: "lyrics.online_enabled", enabled: on }, ctx.cfg.lyrics.online_enabled)?;
    let dl = download_dir_path(ctx.cfg);
    let wb_desc = t(ctx.lang, "lyrics.writeback.desc").replace("{path}", &dl);
    row_toggle(ctx, cx, cw, cy2 + h_sweep + h_desc, Row { label: t(ctx.lang, "lyrics.writeback"), desc: Some(&wb_desc), path: "lyrics.write_back", enabled: on }, ctx.cfg.lyrics.write_back)?;
    let order_cur = if ctx.cfg.lyrics.local_first { "local" } else { "cache" };
    row_seg(ctx, cx, cw, cy2 + h_sweep + h_desc * 2.0,
        Row { label: t(ctx.lang, "lyrics.read_order"), desc: Some(t(ctx.lang, "lyrics.read_order.desc")), path: "lyrics.local_first", enabled: on },
        &[(t(ctx.lang, "lyrics.read_order.cache"), "cache"), (t(ctx.lang, "lyrics.read_order.local"), "local")], order_cur)?;
    *y = cy2 + h_sweep + h_desc * 3.0 + 16.0;

    // ---- 歌词目录 ----
    group_head_action(ctx, cx, cw, y, "lyrics.dirs", HitKind::Action("addLyricsDirBrowse".into()), t(ctx.lang, "lyrics.dirs.add"), on)?;
    let cy3 = *y;
    // 先收集目录数据，避免持有 ctx 借用期间再可变调用
    let dirs: Vec<(String, bool, bool)> = ctx
        .cfg
        .lyrics
        .dirs
        .iter()
        .map(|d| (d.resolved().to_string_lossy().to_string(), matches!(d.kind, LyricDirKind::Download), !d.path.trim().is_empty()))
        .collect();
    let n = dirs.len();
    let row_h = 48.0;
    let card_h = row_h * n.max(1) as f32;
    card_bg(ctx, cx, cw, cy3, card_h)?;
    if n == 0 {
        ctx.text(t(ctx.lang, "lyrics.dirs.empty"), &ctx.fmt.body, cx + 16.0, cy3, cw - 32.0, row_h, ctx.pal.text2, true)?;
    } else {
        for (i, (path, is_dl, custom)) in dirs.iter().enumerate() {
            draw_dir_row(ctx, cx, cw, cy3 + row_h * i as f32, row_h, i, path, *is_dl, *custom, n, on)?;
        }
    }
    *y = cy3 + card_h + 16.0;

    Ok(*y - start)
}

/// 歌词目录行：路径（点击打开）+ 类型徽标 + 上移 / 下移 + 更改 + 删除 / 恢复默认。
#[allow(clippy::too_many_arguments)]
fn draw_dir_row(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, h: f32, idx: usize, path: &str, is_dl: bool, custom: bool, n: usize, enabled: bool) -> Result<()> {
    let gap = 8.0;
    let bh = 28.0;
    let by = y + (h - bh) / 2.0;
    let mut rx = cx + cw - 16.0;
    // 末位：本地 → 删除 ×；下载且自定义 → 恢复默认
    if !is_dl {
        let bw = 32.0;
        rx -= bw;
        button(ctx, rx, by, bw, bh, "×", true, enabled, HitKind::DirRemove(path.to_string()))?;
        rx -= gap;
    } else if custom {
        let bw = 64.0;
        rx -= bw;
        button(ctx, rx, by, bw, bh, t(ctx.lang, "lyrics.dirs.reset"), false, enabled, HitKind::DirReset)?;
        rx -= gap;
    }
    // 更改
    let change_w = 56.0;
    rx -= change_w;
    button(ctx, rx, by, change_w, bh, t(ctx.lang, "lyrics.dirs.change"), false, enabled, HitKind::Action(format!("browseLyricsDir:{idx}")))?;
    rx -= gap;
    // 下移 / 上移
    let mw = 26.0;
    rx -= mw;
    button(ctx, rx, by, mw, bh, "↓", false, enabled && idx + 1 < n, HitKind::DirMove(idx, 1))?;
    rx -= 4.0;
    rx -= mw;
    button(ctx, rx, by, mw, bh, "↑", false, enabled && idx > 0, HitKind::DirMove(idx, -1))?;
    rx -= gap;
    // 类型徽标
    let tag_w = 48.0;
    rx -= tag_w;
    dir_tag(ctx, rx, y + (h - 22.0) / 2.0, tag_w, 22.0, is_dl)?;
    rx -= gap;
    // 路径（点击打开目录）
    let path_x = cx + 16.0;
    let path_w = (rx - path_x - 8.0).max(40.0);
    let link_c = if enabled { ctx.pal.accent_text } else { ctx.pal.text2 };
    ctx.text(path, &ctx.fmt.body, path_x, y, path_w, h, link_c, true)?;
    if enabled {
        ctx.push_hit(path_x, y, path_w, h, HitKind::Action(format!("openLyricsDir:{idx}")));
    }
    Ok(())
}

/// 通用小按钮（圆角 + 居中文案）。`danger` 红底；`enabled=false` 置灰且无命中。
#[allow(clippy::too_many_arguments)]
fn button(ctx: &mut Ctx, x: f32, y: f32, w: f32, h: f32, label: &str, danger: bool, enabled: bool, kind: HitKind) -> Result<()> {
    let hovered = enabled && ctx.hovered(&kind);
    let fill = if !enabled {
        ctx.pal.ctl
    } else if danger {
        Rgba::new(0xC4, 0x2B, 0x1C, 255)
    } else if hovered {
        ctx.pal.nav_hover
    } else {
        ctx.pal.ctl
    };
    ctx.fill_round(rounded(x, y, w, h, layout::CTL_R), fill)?;
    ctx.stroke_round(rounded(x, y, w, h, layout::CTL_R), ctx.pal.ctl_border, 1.0)?;
    let tc = if !enabled {
        ctx.pal.text2
    } else if danger {
        Rgba::new(255, 255, 255, 255)
    } else {
        ctx.pal.text
    };
    ctx.text_c(label, &ctx.fmt.body, x, y, w, h, tc)?;
    if enabled {
        ctx.push_hit(x, y, w, h, kind);
    }
    Ok(())
}

/// 目录类型徽标（本地 / 下载）。
fn dir_tag(ctx: &Ctx, x: f32, y: f32, w: f32, h: f32, is_dl: bool) -> Result<()> {
    let (bg, fg, key) = if is_dl {
        (ctx.pal.nav_sel, ctx.pal.accent_text, "lyrics.dirs.download")
    } else {
        (ctx.pal.ctl, ctx.pal.text2, "lyrics.dirs.local")
    };
    ctx.fill_round(rounded(x, y, w, h, 4.0), bg)?;
    ctx.text_c(t(ctx.lang, key), &ctx.fmt.desc, x, y, w, h, fg)?;
    Ok(())
}

/// 带右侧动作按钮的分组标题。
#[allow(clippy::too_many_arguments)]
fn group_head_action(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32, key: &'static str, kind: HitKind, label: &str, enabled: bool) -> Result<()> {
    ctx.text(t(ctx.lang, key), &ctx.fmt.group, cx, *y, cw - 100.0, layout::GROUP_HEAD_H, ctx.pal.text2, true)?;
    let bw = 64.0;
    let bh = 28.0;
    let bx = cx + cw - bw;
    let by = *y + (layout::GROUP_HEAD_H - bh) / 2.0;
    button(ctx, bx, by, bw, bh, label, false, enabled, kind)?;
    *y += layout::GROUP_HEAD_H;
    Ok(())
}

/// 当前下载目录的解析后绝对路径（用于「自动下载歌词」小字）。
fn download_dir_path(cfg: &Config) -> String {
    cfg.lyrics
        .dirs
        .iter()
        .find(|d| matches!(d.kind, LyricDirKind::Download))
        .map(|d| d.resolved().to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 通用分区：启动与显示（自启 / 最小化 / 关闭行为 / 语言 / 三个点击行为）+ 数据与缓存。
fn draw_general(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.general", "general.sub", HitKind::Reset("group-general"))?;

    // ---- 启动与显示 ----
    group_head(ctx, cx, cw, y, "general.group")?;
    let cy = *y;
    let rh = layout::ROW_H;
    let dh = layout::ROW_H + 14.0;
    let card_h = rh * 6.0 + dh;
    card_bg(ctx, cx, cw, cy, card_h)?;
    let g = &ctx.cfg.general;
    row_toggle(ctx, cx, cw, cy, Row { label: t(ctx.lang, "general.autostart"), desc: None, path: "general.autostart", enabled: true }, g.autostart)?;
    row_toggle(ctx, cx, cw, cy + rh, Row { label: t(ctx.lang, "general.start_minimized"), desc: Some(t(ctx.lang, "general.start_minimized.desc")), path: "general.start_minimized", enabled: true }, g.start_minimized)?;
    let mut ry = cy + rh + dh;
    row_seg(ctx, cx, cw, ry, Row { label: t(ctx.lang, "general.close_action"), desc: None, path: "general.close_action", enabled: true },
        &[(t(ctx.lang, "general.close_action.hide"), "hide"), (t(ctx.lang, "general.close_action.quit"), "quit")], g.close_action.as_str())?;
    ry += rh;
    let lang_cur = match g.language { LangSerde::Zh => "zh", LangSerde::En => "en", LangSerde::System => "system" };
    row_seg(ctx, cx, cw, ry, Row { label: t(ctx.lang, "general.language"), desc: None, path: "general.language", enabled: true },
        &[(t(ctx.lang, "general.lang.system"), "system"), ("中文", "zh"), ("English", "en")], lang_cur)?;
    ry += rh;
    let click_opts = [(t(ctx.lang, "general.click.none"), "none"), (t(ctx.lang, "general.click.open_app"), "open_app")];
    row_seg(ctx, cx, cw, ry, Row { label: t(ctx.lang, "general.tray_single_click"), desc: None, path: "general.tray_single_click", enabled: true }, &click_opts, g.tray_single_click.as_str())?;
    ry += rh;
    row_seg(ctx, cx, cw, ry, Row { label: t(ctx.lang, "general.tray_double_click"), desc: None, path: "general.tray_double_click", enabled: true }, &click_opts, g.tray_double_click.as_str())?;
    ry += rh;
    row_seg(ctx, cx, cw, ry, Row { label: t(ctx.lang, "general.widget_double_click"), desc: None, path: "general.widget_double_click", enabled: true }, &click_opts, g.widget_double_click.as_str())?;
    *y = cy + card_h + 16.0;

    // ---- 数据与缓存 ----
    group_head(ctx, cx, cw, y, "general.group.storage")?;
    let cy2 = *y;
    let storage_h = 84.0;
    let cache_h = 104.0;
    card_bg(ctx, cx, cw, cy2, storage_h + cache_h)?;
    draw_storage_row(ctx, cx, cw, cy2, storage_h)?;
    draw_cache_row(ctx, cx, cw, cy2 + storage_h, cache_h)?;
    *y = cy2 + storage_h + cache_h + 16.0;

    Ok(*y - start)
}

/// 数据目录行：标签 + 可点路径 + 小字；右侧「更改 / 恢复默认」。
fn draw_storage_row(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, h: f32) -> Result<()> {
    let by = y + (h - 32.0) / 2.0;
    let right = cx + cw - 16.0;
    let reset_w = 88.0;
    let rx = right - reset_w;
    button(ctx, rx, by, reset_w, 32.0, t(ctx.lang, "storage.reset"), false, true, HitKind::Action("resetStorageDir".into()))?;
    let change_w = 72.0;
    let chx = rx - 12.0 - change_w;
    button(ctx, chx, by, change_w, 32.0, t(ctx.lang, "storage.browse"), false, true, HitKind::Action("browseStorageDir".into()))?;
    let left_w = (chx - 16.0 - (cx + 16.0)).max(80.0);
    ctx.text(t(ctx.lang, "storage.dir"), &ctx.fmt.body, cx + 16.0, y + 10.0, left_w, 20.0, ctx.pal.text, false)?;
    let dir = crate::platform::data_dir().to_string_lossy().to_string();
    path_link(ctx, cx + 16.0, y + 32.0, left_w, 20.0, &dir, "openLogDir".into())?;
    ctx.text(t(ctx.lang, "storage.dir.desc"), &ctx.fmt.desc, cx + 16.0, y + 54.0, left_w, 18.0, ctx.pal.text2, false)?;
    Ok(())
}

/// 缓存占用行：标签 + 可点路径 + 占用统计 + 说明；右侧「清空」（居中确认）。
fn draw_cache_row(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, h: f32) -> Result<()> {
    let by = y + (h - 32.0) / 2.0;
    let clear_w = 64.0;
    let bx = cx + cw - 16.0 - clear_w;
    button(ctx, bx, by, clear_w, 32.0, t(ctx.lang, "lyrics.cache.clear"), true, true, HitKind::CacheClear)?;
    let left_w = (bx - 16.0 - (cx + 16.0)).max(80.0);
    ctx.text(t(ctx.lang, "lyrics.cache"), &ctx.fmt.body, cx + 16.0, y + 10.0, left_w, 20.0, ctx.pal.text, false)?;
    path_link(ctx, cx + 16.0, y + 32.0, left_w, 20.0, ctx.cache_dir, "openLyricsCacheDir".into())?;
    let usage = if ctx.cache_usage.is_empty() { t(ctx.lang, "lyrics.cache.scanning") } else { ctx.cache_usage };
    ctx.text(usage, &ctx.fmt.desc, cx + 16.0, y + 54.0, left_w, 18.0, ctx.pal.text2, false)?;
    ctx.text(t(ctx.lang, "lyrics.cache.detail"), &ctx.fmt.desc, cx + 16.0, y + 74.0, left_w, 30.0, ctx.pal.text2, false)?;
    Ok(())
}

// ---- 媒体筛选（G5） ----

/// 卡片内分段标题高度。
const SEC_HEAD_H: f32 = 38.0;
/// 名单条目行高。
const ITEM_H: f32 = 40.0;
/// 检测条目行高（两行文字）。
const DET_H: f32 = 50.0;
/// 空态占位行高。
const EMPTY_H: f32 = 40.0;

/// 显示名：别名 > 内置播放器表 > 原值。
fn app_label(cfg: &Config, names: &BTreeMap<String, String>, entry: &str) -> String {
    cfg.media
        .aliases
        .get(entry)
        .or_else(|| names.get(entry))
        .cloned()
        .unwrap_or_else(|| entry.to_string())
}

/// 与 Rust 侧 `matches_entry` 同口径：去掉 `.exe` 后小写全等。
fn same_app(a: &str, b: &str) -> bool {
    fn strip(v: &str) -> String {
        let s = v.trim().to_lowercase();
        match s.strip_suffix(".exe") {
            Some(x) => x.to_string(),
            None => s,
        }
    }
    let (x, y) = (strip(a), strip(b));
    !x.is_empty() && x == y
}

/// 卡片内分段标题（左标题 + 极轻分隔线）。
fn sec_head(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, label: &str) -> Result<()> {
    ctx.text(label, &ctx.fmt.group, cx + 16.0, y, cw - 32.0, SEC_HEAD_H, ctx.pal.text2, true)?;
    Ok(())
}

/// 分段标题 + 右侧按钮（清空 / 刷新）。
#[allow(clippy::too_many_arguments)]
fn sec_head_action(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, label: &str, kind: HitKind, btn: &str, enabled: bool) -> Result<()> {
    let bw = 64.0;
    let bh = 26.0;
    let bx = cx + cw - 16.0 - bw;
    let by = y + (SEC_HEAD_H - bh) / 2.0;
    let tw = (bx - 8.0 - (cx + 16.0)).max(40.0);
    ctx.text(label, &ctx.fmt.group, cx + 16.0, y, tw, SEC_HEAD_H, ctx.pal.text2, true)?;
    button(ctx, bx, by, bw, bh, btn, true, enabled, kind)?;
    Ok(())
}

/// 媒体筛选分区：总开关 + 筛选设置（筛选方式 / 名单 / 检测到的应用）。
fn draw_blacklist(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.blacklist", "filter.sub", HitKind::Reset("group-blacklist"))?;

    let cfg = ctx.cfg;
    let on = cfg.media.enabled;

    // ---- 总开关 ----
    group_head(ctx, cx, cw, y, "common.master")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, layout::ROW_H)?;
    row_toggle(ctx, cx, cw, cy, Row { label: t(ctx.lang, "filter.enabled"), desc: None, path: "media.enabled", enabled: true }, on)?;
    *y = cy + layout::ROW_H + 16.0;

    // ---- 筛选设置（三段合一卡） ----
    group_head(ctx, cx, cw, y, "filter.group.settings")?;
    let white = matches!(cfg.media.mode, FilterMode::Whitelist);
    // 名单/检测都是小表（几条到几十条），拷一份免去与 &mut ctx 的借用冲突
    let list: Vec<String> = if white { cfg.media.whitelist.clone() } else { cfg.media.blacklist.clone() };
    let detected: Vec<DetectedApp> = ctx.detected.to_vec();
    let names = crate::media::player_map::display_names();
    let list_h = if list.is_empty() { EMPTY_H } else { list.len() as f32 * ITEM_H };
    let det_h = if !ctx.detected_loaded || detected.is_empty() { EMPTY_H } else { detected.len() as f32 * DET_H };
    let card_top = *y;
    let card_h = SEC_HEAD_H + layout::ROW_H + SEC_HEAD_H + list_h + SEC_HEAD_H + det_h;
    card_bg(ctx, cx, cw, card_top, card_h)?;
    let mut ry = card_top;

    // 段一：筛选方式
    sec_head(ctx, cx, cw, ry, t(ctx.lang, "filter.group.mode"))?;
    ry += SEC_HEAD_H;
    row_seg(
        ctx,
        cx,
        cw,
        ry,
        Row { label: t(ctx.lang, "filter.mode.current"), desc: None, path: "media.mode", enabled: on },
        &[(t(ctx.lang, "filter.mode.blacklist"), "blacklist"), (t(ctx.lang, "filter.mode.whitelist"), "whitelist")],
        cfg.media.mode.as_str(),
    )?;
    ry += layout::ROW_H;
    ctx.fill_rect(d2d_rect(cx + 16.0, ry, cw - 32.0, 1.0), ctx.pal.border)?;

    // 段二：当前名单
    let title_key = match (white, list.is_empty()) {
        (false, false) => "filter.title.blacklist",
        (false, true) => "filter.title.blacklist.empty",
        (true, false) => "filter.title.whitelist",
        (true, true) => "filter.title.whitelist.empty",
    };
    let title = t(ctx.lang, title_key).replace("{n}", &list.len().to_string());
    let remove_path: &'static str = if white { "media.whitelist_remove" } else { "media.blacklist_remove" };
    sec_head_action(ctx, cx, cw, ry, &title, HitKind::FilterClear, t(ctx.lang, "filter.clear"), on && !list.is_empty())?;
    ry += SEC_HEAD_H;
    if list.is_empty() {
        let key = if white { "filter.empty.whitelist" } else { "filter.empty.blacklist" };
        ctx.text(t(ctx.lang, key), &ctx.fmt.desc, cx + 16.0, ry, cw - 32.0, EMPTY_H, ctx.pal.text2, true)?;
        ry += EMPTY_H;
    } else {
        for entry in &list {
            let name = app_label(cfg, &names, entry);
            let bw = 32.0;
            let bh = 24.0;
            let bx = cx + cw - 16.0 - bw;
            let by = ry + (ITEM_H - bh) / 2.0;
            let left_w = (bx - 12.0 - (cx + 16.0)).max(60.0);
            ctx.text(&name, &ctx.fmt.body, cx + 16.0, ry, left_w, ITEM_H, ctx.pal.text, true)?;
            button(ctx, bx, by, bw, bh, "×", true, on, HitKind::SetStr(remove_path, entry.clone()))?;
            ry += ITEM_H;
        }
    }
    ctx.fill_rect(d2d_rect(cx + 16.0, ry, cw - 32.0, 1.0), ctx.pal.border)?;

    // 段三：检测到的应用
    let at = if !ctx.detected_loaded {
        t(ctx.lang, "blacklist.detected.never").to_string()
    } else if ctx.detected_at == 0 {
        String::new()
    } else {
        format!("{}{}", t(ctx.lang, "blacklist.detected.at"), super::format_hhmm(ctx.detected_at))
    };
    let refresh_kind = HitKind::Action("blacklistEnumerate".into());
    let bw = 64.0;
    let bh = 26.0;
    let bx = cx + cw - 16.0 - bw;
    let by = ry + (SEC_HEAD_H - bh) / 2.0;
    let tw = (bx - 8.0 - (cx + 16.0)).max(40.0);
    ctx.text(t(ctx.lang, "blacklist.detected.title"), &ctx.fmt.group, cx + 16.0, ry, tw - 150.0, SEC_HEAD_H, ctx.pal.text2, true)?;
    let at_w = (tw - 8.0).min(150.0);
    ctx.text_c(&at, &ctx.fmt.desc, bx - 8.0 - at_w, ry + (SEC_HEAD_H - 18.0) / 2.0, at_w, 18.0, ctx.pal.text2)?;
    button(ctx, bx, by, bw, bh, t(ctx.lang, "blacklist.detected.refresh"), false, on, refresh_kind)?;
    ry += SEC_HEAD_H;

    if !ctx.detected_loaded {
        let key = "blacklist.detected.never";
        ctx.text(t(ctx.lang, key), &ctx.fmt.desc, cx + 16.0, ry, cw - 32.0, EMPTY_H, ctx.pal.text2, true)?;
    } else if detected.is_empty() {
        let key = "blacklist.detected.empty";
        ctx.text(t(ctx.lang, key), &ctx.fmt.desc, cx + 16.0, ry, cw - 32.0, EMPTY_H, ctx.pal.text2, true)?;
    } else {
        let add_path: &'static str = if white { "media.whitelist_add" } else { "media.blacklist_add" };
        let add_label = t(ctx.lang, if white { "filter.detected.toWhitelist" } else { "filter.detected.toBlacklist" });
        let in_list_label = t(ctx.lang, "filter.detected.inList");
        for a in &detected {
            let in_list = !a.process.is_empty() && list.iter().any(|e| same_app(e, &a.process));
            let name = if a.process.is_empty() {
                t(ctx.lang, "blacklist.detected.unknown").to_string()
            } else {
                app_label(cfg, &names, &a.process)
            };
            let mut sub = if a.process.is_empty() {
                t(ctx.lang, "blacklist.detected.unparsed").to_string()
            } else {
                a.process.clone()
            };
            if a.playable && !a.resolved {
                sub = format!("{sub} · {}", t(ctx.lang, "blacklist.detected.unverified"));
            }
            let bw = 96.0;
            let bh = 28.0;
            let bx = cx + cw - 16.0 - bw;
            let by2 = ry + (DET_H - bh) / 2.0;
            let left_w = (bx - 12.0 - (cx + 16.0)).max(60.0);
            let label_c = if a.playable { ctx.pal.text } else { ctx.pal.text2 };
            ctx.text(&name, &ctx.fmt.body, cx + 16.0, ry + 5.0, left_w, 20.0, label_c, false)?;
            ctx.text(&sub, &ctx.fmt.desc, cx + 16.0, ry + 26.0, left_w, 18.0, ctx.pal.text2, false)?;
            let (lbl, kind, can_add) = if in_list {
                (in_list_label, HitKind::Action(String::new()), false)
            } else {
                (add_label, HitKind::SetStr(add_path, a.process.clone()), true)
            };
            button(ctx, bx, by2, bw, bh, lbl, false, on && can_add && a.playable && !a.process.is_empty(), kind)?;
            ry += DET_H;
        }
    }

    *y = card_top + card_h + 16.0;
    Ok(*y - start)
}

/// 可点击的路径链接（强调色，点击发 action 打开目录）。
fn path_link(ctx: &mut Ctx, x: f32, y: f32, w: f32, h: f32, path: &str, action: String) -> Result<()> {
    ctx.text(path, &ctx.fmt.body, x, y, w, h, ctx.pal.accent_text, true)?;
    ctx.push_hit(x, y, w, h, HitKind::Action(action));
    Ok(())
}

// ---- 快捷键（G6） ----

/// 动作 → 显示名文案键。
fn hk_label_key(a: crate::event::HotkeyAction) -> &'static str {
    use crate::event::HotkeyAction as A;
    match a {
        A::PlayPause => "hk.play_pause",
        A::Prev => "hk.prev",
        A::Next => "hk.next",
        A::ToggleLyrics => "hk.toggle_lyrics",
        A::Mute => "hk.mute",
    }
}

/// 快捷键分区：总开关 + 5 组绑定（更改 / 单行恢复默认 / 冲突提示）。
fn draw_hotkeys(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.hotkeys", "hotkeys.sub", HitKind::Reset("group-hotkeys"))?;
    let on = ctx.cfg.hotkeys.enabled;

    group_head(ctx, cx, cw, y, "common.master")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, layout::ROW_H)?;
    row_toggle(ctx, cx, cw, cy, Row { label: t(ctx.lang, "hotkeys.enabled"), desc: None, path: "hotkeys.enabled", enabled: true }, on)?;
    *y = cy + layout::ROW_H + 16.0;

    group_head(ctx, cx, cw, y, "hotkeys.list")?;
    let card_top = *y;
    let rows: Vec<(crate::event::HotkeyAction, crate::config::HotkeyBinding)> = crate::hotkey::bindings(&ctx.cfg.hotkeys)
        .iter()
        .map(|(a, b)| (*a, **b))
        .collect();
    let row_h = |conflict: bool, recording: bool| layout::ROW_H + if conflict && !recording { 14.0 } else { 0.0 };
    let mut total = 0.0;
    for (a, _) in &rows {
        total += row_h(ctx.conflicts.contains(&a.as_str()), ctx.recording == Some(a.as_str()));
    }
    let note_h = 26.0;
    card_bg(ctx, cx, cw, card_top, total + note_h)?;

    let mut ry = card_top;
    for (a, binding) in &rows {
        let name = a.as_str();
        let recording = ctx.recording == Some(name);
        let conflict = !recording && ctx.conflicts.contains(&name);
        let h = row_h(conflict, recording);
        let label_c = if on { ctx.pal.text } else { ctx.pal.text2 };
        ctx.text(t(ctx.lang, hk_label_key(*a)), &ctx.fmt.body, cx + 16.0, ry, cw - 380.0, if conflict { 24.0 } else { h }, label_c, !conflict)?;
        if conflict {
            ctx.text(t(ctx.lang, "hotkeys.conflict"), &ctx.fmt.desc, cx + 16.0, ry + 26.0, cw - 380.0, 18.0, ctx.pal.danger, false)?;
        }

        // 右侧：kbd + 更改 + ↺
        let reset_w = 32.0;
        let rec_w = 64.0;
        let kbd_w = 150.0;
        let bh = 28.0;
        let gap = 8.0;
        let by = ry + (h - bh) / 2.0;
        let reset_x = cx + cw - 16.0 - reset_w;
        let rec_x = reset_x - gap - rec_w;
        let kbd_x = rec_x - gap - kbd_w;

        let (kbd_text, kbd_color) = if recording {
            (t(ctx.lang, "hotkeys.recording").to_string(), ctx.pal.accent_text)
        } else if binding.is_bound() {
            (crate::hotkey::describe(*binding), if conflict { ctx.pal.danger } else { ctx.pal.text })
        } else {
            ("—".to_string(), ctx.pal.text2)
        };
        let border_c = if recording {
            ctx.pal.accent
        } else if conflict {
            ctx.pal.danger
        } else {
            ctx.pal.ctl_border
        };
        ctx.fill_round(rounded(kbd_x, by, kbd_w, bh, layout::CTL_R), ctx.pal.ctl)?;
        ctx.stroke_round(rounded(kbd_x, by, kbd_w, bh, layout::CTL_R), border_c, 1.0)?;
        ctx.text_c(&kbd_text, &ctx.fmt.body, kbd_x, by, kbd_w, bh, kbd_color)?;

        button(ctx, rec_x, by, rec_w, bh, t(ctx.lang, "hotkeys.record"), false, on, HitKind::HotkeyRecord(name))?;
        button(ctx, reset_x, by, reset_w, bh, "↺", false, on, HitKind::HotkeyReset(name))?;
        ry += h;
    }

    // 底部说明：冲突项不会生效
    ctx.text(t(ctx.lang, "hotkeys.hint"), &ctx.fmt.desc, cx + 16.0, ry + 4.0, cw - 32.0, 20.0, ctx.pal.text2, false)?;
    *y = card_top + total + note_h + 16.0;
    Ok(*y - start)
}

// ---- 关于（G6） ----

/// 关于页一行的高度。
const ABOUT_H: f32 = 44.0;

fn about_key(ctx: &Ctx, cx: f32, y: f32, h: f32, key: &'static str) -> Result<()> {
    ctx.text(t(ctx.lang, key), &ctx.fmt.body, cx + 16.0, y, 132.0, h, ctx.pal.text2, true)
}

/// 纯文本行。
fn about_line(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, key: &'static str, value: &str) -> Result<()> {
    about_key(ctx, cx, y, ABOUT_H, key)?;
    ctx.text(value, &ctx.fmt.body, cx + 156.0, y, cw - 172.0, ABOUT_H, ctx.pal.text, true)?;
    Ok(())
}

/// 带右按钮的链接行（文字与按钮都能点，同一个动作）。
#[allow(clippy::too_many_arguments)]
fn about_link(ctx: &mut Ctx, cx: f32, cw: f32, y: f32, key: &'static str, value: &str, btn: &str, action: &str) -> Result<()> {
    about_key(ctx, cx, y, ABOUT_H, key)?;
    let bw = 104.0;
    let bh = 26.0;
    let bx = cx + cw - 16.0 - bw;
    let by = y + (ABOUT_H - bh) / 2.0;
    button(ctx, bx, by, bw, bh, btn, false, true, HitKind::Action(action.to_string()))?;
    let vw = (bx - 8.0 - (cx + 156.0)).max(60.0);
    ctx.text(value, &ctx.fmt.body, cx + 156.0, y, vw, ABOUT_H, ctx.pal.accent_text, true)?;
    ctx.push_hit(cx + 156.0, y, vw, ABOUT_H, HitKind::Action(action.to_string()));
    Ok(())
}

/// 关于分区：版本与作者 / 仓库与许可 / 歌词来源 / 更新。
fn draw_about(ctx: &mut Ctx, cx: f32, cw: f32, y: &mut f32) -> Result<f32> {
    let start = *y;
    page_head(ctx, cx, cw, y, "nav.about", "about.sub", HitKind::Reset("group-about"))?;

    // ---- 版本与作者 ----
    group_head(ctx, cx, cw, y, "about.group.info")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, ABOUT_H * 3.0)?;
    let kind_key = if ctx.installed { "about.product.kind.installed" } else { "about.product.kind.portable" };
    let product = format!("{}{}", t(ctx.lang, "about.product.name"), t(ctx.lang, kind_key));
    about_line(ctx, cx, cw, cy, "about.product", &product)?;
    about_line(ctx, cx, cw, cy + ABOUT_H, "about.version", env!("CARGO_PKG_VERSION"))?;
    about_line(ctx, cx, cw, cy + ABOUT_H * 2.0, "about.author", t(ctx.lang, "about.author.name"))?;
    *y = cy + ABOUT_H * 3.0 + 16.0;

    // ---- 仓库与许可 ----
    group_head(ctx, cx, cw, y, "about.group.repo")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, ABOUT_H * 3.0)?;
    about_link(ctx, cx, cw, cy, "about.repo", "github.com/Yi-One1/Barline", t(ctx.lang, "about.openRepo"), "openRepo")?;
    about_link(ctx, cx, cw, cy + ABOUT_H, "about.issues", "github.com/Yi-One1/Barline/issues", t(ctx.lang, "about.openRepo"), "openIssues")?;
    about_line(ctx, cx, cw, cy + ABOUT_H * 2.0, "about.license", "MIT License")?;
    *y = cy + ABOUT_H * 3.0 + 16.0;

    // ---- 歌词来源 ----
    group_head(ctx, cx, cw, y, "about.group.lyrics")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, ABOUT_H * 2.0)?;
    about_link(ctx, cx, cw, cy, "about.repo", "lrclib.net", t(ctx.lang, "about.openRepo"), "openLrclib")?;
    about_link(ctx, cx, cw, cy + ABOUT_H, "about.lyrics.netease", "music.163.com", t(ctx.lang, "about.openRepo"), "openNetease")?;
    *y = cy + ABOUT_H * 2.0 + 16.0;

    // ---- 更新 ----
    group_head(ctx, cx, cw, y, "about.group.update")?;
    let cy = *y;
    card_bg(ctx, cx, cw, cy, ABOUT_H)?;
    about_key(ctx, cx, cy, ABOUT_H, "about.update.status")?;
    let (status, btn, kind) = update_row(ctx);
    let bw = 132.0;
    let bh = 26.0;
    let bx = cx + cw - 16.0 - bw;
    let by = cy + (ABOUT_H - bh) / 2.0;
    let sw = (bx - 8.0 - (cx + 156.0)).max(60.0);
    ctx.text(&status, &ctx.fmt.body, cx + 156.0, cy, sw, ABOUT_H, ctx.pal.text, true)?;
    if let Some((label, kind)) = btn.zip(kind) {
        button(ctx, bx, by, bw, bh, label, false, true, kind)?;
    }
    *y = cy + ABOUT_H + 16.0;

    Ok(*y - start)
}

/// 更新卡片的状态文案与按钮（按钮动作由状态决定）。
fn update_row(ctx: &Ctx) -> (String, Option<&'static str>, Option<HitKind>) {
    let status = update_status_text(ctx.lang, ctx.update);
    let btn = update_button(ctx.lang, ctx.update, ctx.installed);
    let kind = btn.map(|(_, install)| {
        if install {
            HitKind::UpdateInstall
        } else {
            update_button_kind(ctx.update)
        }
    });
    (status, btn.map(|(label, _)| label), kind)
}

/// 「立即更新」之外，按钮动作只可能是「检查更新」或「打开发布页」。
fn update_button_kind(u: &UpdateUi) -> HitKind {
    match u {
        UpdateUi::Available(_) => HitKind::Action("openReleases".into()),
        _ => HitKind::UpdateCheck,
    }
}

/// 状态文案（纯函数，便于单测）。
fn update_status_text(lang: Lang, u: &UpdateUi) -> String {
    match u {
        UpdateUi::Idle => t(lang, "update.idle").to_string(),
        UpdateUi::Checking => t(lang, "update.checking").to_string(),
        UpdateUi::Available(latest) => t(lang, "update.available").replace("{version}", &latest.version),
        UpdateUi::Latest(_) => t(lang, "update.latest").to_string(),
        UpdateUi::Stage(state) => {
            let key = match state.as_str() {
                "verifying" => "update.verifying",
                "installing" => "update.installing",
                _ => "update.downloading",
            };
            t(lang, key).to_string()
        }
        UpdateUi::Failed(detail) => {
            if detail.is_empty() {
                t(lang, "update.failed.plain").to_string()
            } else {
                t(lang, "update.failed").replace("{detail}", detail)
            }
        }
    }
}

/// 按钮文案 + 是否「立即更新」（便携版/检查/重试时为 false）。
fn update_button(lang: Lang, u: &UpdateUi, installed: bool) -> Option<(&'static str, bool)> {
    match u {
        UpdateUi::Idle | UpdateUi::Latest(_) => Some((t(lang, "update.check"), false)),
        UpdateUi::Available(_) if installed => Some((t(lang, "update.install"), true)),
        UpdateUi::Available(_) => Some((t(lang, "update.openRelease"), false)),
        UpdateUi::Failed(_) => Some((t(lang, "update.retry"), false)),
        UpdateUi::Checking | UpdateUi::Stage(_) => None,
    }
}

/// 居中确认弹窗：半透明遮罩 + 居中卡片（标题 / 说明 / 取消 / 确定）。
/// 遮罩命中区铺满整窗并压在底层命中区之上 → 弹窗打开时屏蔽底层交互。
fn draw_modal(ctx: &mut Ctx) -> Result<()> {
    let Some(kind) = ctx.modal.clone() else { return Ok(()) };
    let tw = layout::NAV_W + ctx.view.2;
    let th = ctx.title_h + ctx.view.3;
    ctx.fill_rect(d2d_rect(0.0, 0.0, tw, th), Rgba::new(0, 0, 0, 120))?;
    ctx.push_hit(0.0, 0.0, tw, th, HitKind::ModalCancel);
    let bw = 440.0;
    let bh = 190.0;
    let bx = (tw - bw) / 2.0;
    let by = (th - bh) / 2.0;
    ctx.fill_round(rounded(bx, by, bw, bh, 12.0), ctx.pal.card)?;
    ctx.stroke_round(rounded(bx, by, bw, bh, 12.0), ctx.pal.border, 1.0)?;
    let (title, msg, ok_key) = match &kind {
        ModalKind::Reset(sec) => {
            let nav = Section::from_id(sec).map(|s| t(ctx.lang, s.nav_key())).unwrap_or("");
            (
                t(ctx.lang, "reset.title").replace("{section}", nav),
                t(ctx.lang, reset_msg_key(sec)).to_string(),
                "common.reset.confirm",
            )
        }
        ModalKind::CacheClear => (
            t(ctx.lang, "lyrics.cache.clear.title").to_string(),
            t(ctx.lang, "lyrics.cache.clear.confirm").to_string(),
            "lyrics.cache.clear",
        ),
        ModalKind::Quit => (
            t(ctx.lang, "quit.confirm.title").to_string(),
            t(ctx.lang, "quit.confirm.message").to_string(),
            "quit.confirm.ok",
        ),
        ModalKind::FilterClear => (
            t(ctx.lang, "filter.clear").to_string(),
            t(ctx.lang, "filter.clear.confirm").to_string(),
            "filter.clear",
        ),
    };
    ctx.text(&title, &ctx.fmt.body, bx + 24.0, by + 20.0, bw - 48.0, 26.0, ctx.pal.text, false)?;
    ctx.text(&msg, &ctx.fmt.desc, bx + 24.0, by + 54.0, bw - 48.0, 70.0, ctx.pal.text2, false)?;
    let btn_h = 32.0;
    let ok_w = 96.0;
    let cancel_w = 80.0;
    let ok_x = bx + bw - 24.0 - ok_w;
    let cancel_x = ok_x - 12.0 - cancel_w;
    let btn_y = by + bh - 24.0 - btn_h;
    button(ctx, cancel_x, btn_y, cancel_w, btn_h, t(ctx.lang, "common.cancel"), false, true, HitKind::ModalCancel)?;
    button(ctx, ok_x, btn_y, ok_w, btn_h, t(ctx.lang, ok_key), true, true, HitKind::ModalOk)?;
    Ok(())
}

/// 分区 id → 恢复默认确认文案键。
fn reset_msg_key(sec: &str) -> &'static str {
    match sec {
        "group-appearance" => "reset.msg.appearance",
        "group-lyrics" => "reset.msg.lyrics",
        "group-blacklist" => "reset.msg.blacklist",
        "group-hotkeys" => "reset.msg.hotkeys",
        "group-general" => "reset.msg.general",
        _ => "reset.msg.default",
    }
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

    #[test]
    fn appearance_enum_strings_match_bridge_values() {
        assert_eq!(theme_str(UiTheme::Follow), "follow");
        assert_eq!(theme_str(UiTheme::Light), "light");
        assert_eq!(theme_str(UiTheme::Dark), "dark");
        assert_eq!(theme_str(UiTheme::Custom), "custom");
        assert_eq!(accent_str(UiAccent::Orange), "orange");
        assert_eq!(accent_str(UiAccent::Purple), "purple");
        assert_eq!(bg_str(BackgroundMode::Transparent), "transparent");
        assert_eq!(bg_str(BackgroundMode::Translucent), "translucent");
    }

    #[test]
    fn accent_raw_matches_css_raw_colors() {
        assert_eq!(accent_raw("orange").packed(), Rgba::new(0xFF, 0x80, 0x00, 255).packed());
        assert_eq!(accent_raw("pink").packed(), Rgba::new(0xFF, 0x99, 0xFF, 255).packed());
        assert_eq!(accent_raw("green").packed(), Rgba::new(0x00, 0xFF, 0x00, 255).packed());
        assert_eq!(accent_raw("blue").packed(), Rgba::new(0x00, 0xFF, 0xFF, 255).packed());
        assert_eq!(accent_raw("purple").packed(), Rgba::new(0xB2, 0x66, 0xFF, 255).packed());
    }

    #[test]
    fn monitor_dropdown_has_single_primary_option() {
        let zh = dropdown_opts(Lang::Zh, "appearance.monitor_index");
        assert_eq!(zh.len(), 1);
        assert_eq!(zh[0].1, "0");
        assert_eq!(zh[0].0, "主显示器");
        assert!(dropdown_opts(Lang::En, "unknown.path").is_empty());
    }

    #[test]
    fn download_dir_path_resolves_for_default_config() {
        let c = Config::default();
        let p = download_dir_path(&c);
        assert!(!p.is_empty());
        assert!(p.to_lowercase().contains("lyrics"));
    }

    #[test]
    fn reset_msg_key_maps_sections() {
        assert_eq!(reset_msg_key("group-appearance"), "reset.msg.appearance");
        assert_eq!(reset_msg_key("group-lyrics"), "reset.msg.lyrics");
        assert_eq!(reset_msg_key("group-general"), "reset.msg.general");
        assert_eq!(reset_msg_key("group-volume"), "reset.msg.default");
        assert_eq!(reset_msg_key("unknown"), "reset.msg.default");
    }

    #[test]
    fn same_app_ignores_case_and_exe_suffix() {
        assert!(same_app("Spotify.exe", "spotify"));
        assert!(same_app("spotify", "Spotify.EXE"));
        assert!(!same_app("spotify", "qqmusic.exe"));
        // 空串永不算命中（无法解析的进程不能误标「已在名单内」）
        assert!(!same_app("", ""));
        assert!(!same_app("", "spotify"));
    }

    #[test]
    fn app_label_prefers_alias_then_table_then_raw() {
        let mut c = Config::default();
        let mut names = BTreeMap::new();
        names.insert("spotify.exe".to_string(), "Spotify".to_string());
        // 表里没有 → 原值
        assert_eq!(app_label(&c, &names, "weird.exe"), "weird.exe");
        // 表里命中 → 品牌名
        assert_eq!(app_label(&c, &names, "spotify.exe"), "Spotify");
        // 用户别名优先级最高
        c.media.aliases.insert("spotify.exe".to_string(), "我的音乐".to_string());
        assert_eq!(app_label(&c, &names, "spotify.exe"), "我的音乐");
    }

    #[test]
    fn fmt_clock_renders_hh_mm() {
        let s = super::super::format_hhmm(1_700_000_000_000);
        // 转换失败返回空串（不 panic）；成功则必须是 HH:MM
        assert!(s.is_empty() || (s.len() == 5 && s.as_bytes()[2] == b':'), "unexpected: {s}");
    }

    #[test]
    fn hk_label_keys_cover_all_actions() {
        use crate::event::HotkeyAction as A;
        let keys: Vec<&'static str> = [A::PlayPause, A::Prev, A::Next, A::ToggleLyrics, A::Mute]
            .into_iter()
            .map(hk_label_key)
            .collect();
        assert_eq!(keys.len(), 5);
        for k in &keys {
            assert_ne!(t(Lang::Zh, k), *k, "zh 缺 {k}");
            assert_ne!(t(Lang::En, k), *k, "en 缺 {k}");
        }
        // 五个动作的名字互不相同
        let mut uniq = keys.clone();
        uniq.sort_unstable();
        uniq.dedup();
        assert_eq!(uniq.len(), 5);
    }

    #[test]
    fn update_states_map_to_status_and_button() {
        let idle = UpdateUi::Idle;
        assert_eq!(update_status_text(Lang::Zh, &idle), "尚未检查。");
        assert_eq!(update_button(Lang::Zh, &idle, true), Some(("检查更新", false)));

        // 下载中：只有状态，没有按钮
        let stage = UpdateUi::Stage("verifying".into());
        assert_eq!(update_status_text(Lang::Zh, &stage), "正在校验安装包…");
        assert_eq!(update_button(Lang::Zh, &stage, true), None);

        // 有新版本：安装版给「立即更新」，便携版给「打开发布页」
        let avail = UpdateUi::Available(crate::update::LatestRelease {
            version: "9.9.9".into(),
            setup_url: String::new(),
            digest: String::new(),
            sha_url: String::new(),
        });
        assert_eq!(update_status_text(Lang::Zh, &avail), "发现新版本 v9.9.9");
        assert_eq!(update_button(Lang::Zh, &avail, true), Some(("立即更新", true)));
        assert_eq!(update_button(Lang::Zh, &avail, false), Some(("打开发布页", false)));

        // 失败：带 detail 时拼进去，空的用兜底文案 + 「重试」
        let failed = UpdateUi::Failed("网络不可用".into());
        assert_eq!(update_status_text(Lang::Zh, &failed), "更新失败：网络不可用");
        assert_eq!(update_status_text(Lang::Zh, &UpdateUi::Failed(String::new())), "更新失败，请稍后重试。");
        assert_eq!(update_button(Lang::Zh, &failed, true), Some(("重试", false)));
    }
}