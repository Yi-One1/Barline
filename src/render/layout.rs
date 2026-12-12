//! 布局（`ARCHITECTURE.md` §7.3 / PRD §4.1 尺寸规范）。
//!
//! **纯函数**：输入（边缘 / 形态 / 缩放 / 任务栏厚度 / 文本自然宽度），输出
//! `WidgetLayout`，不碰任何 Win32 句柄，因此可以单测。
//!
//! ## 坐标系
//!
//! 所有坐标都是**窗口客户区物理像素**。因为进程是 PER_MONITOR_AWARE_V2，
//! 1 逻辑像素 = 1 物理像素，所以「逻辑像素 × scale」直接就是客户区坐标。
//!
//! 当任务栏在左右两侧时，逻辑坐标仍是「水平布局」，由渲染层施加旋转变换
//! （§10.4，M4/T18 实现）；本模块只负责水平语义的长边/短边。
//!
//! ## v2.3.0：两行文字块与封面同高
//!
//! 32px 封面的上下沿就是两行文字块的上下沿：上行（歌名+歌手）16px，
//! 下行（歌词）16px，合计 32px，整体在条带里垂直居中。歌词不再上移，
//! 封面、文字块、三键的中心线统一落在条带高度的一半。
//!
//! ## v1.1.2：紧凑排列
//!
//! 歌名/歌手**紧凑排列**（歌手左缘 = 歌名右缘 + 固定间隔，不再从右端锚定；
//! 只有紧凑总宽超出信息区上限才截断）。长歌词滚动（跑马灯）的时间状态机在
//! `painter` 侧，布局只提供视口矩形。
//!
//! ## v1.1.1：两行歌词 + 歌手名右侧
//!
//! 小组件**高度恒等于任务栏条带厚度**（歌词开/关都不变）。信息区分两行：
//! **上行 = 歌名 + 歌手名（同排横向，歌手紧跟歌名右侧）**，
//! **下行 = 单行歌词**（只画当前行，逐字扫光，v2.3.0 起统一 12px）。
//! 信息区宽 = max(歌名+歌手自然宽, 歌词最小宽 160px)，随开关动画插值；
//! v1.1 的「右侧 160px 歌词块 + 双行压缩」方案自 v1.1.1 起作废。
//!
//! ## 省略号缓存（M1 报告 §5.9）
//!
//! `title_text` / `artist_text` 是**已经截断好**的字符串，由
//! [`crate::render::Renderer::prepare_text`] 在「文本或宽度变化」时填一次。
//! `text_key` 是这次填充的指纹；painter 只读字符串，不建 `IDWriteTextLayout`。

use crate::config::defaults::limits;

/// 浮点矩形（窗口客户区坐标）。
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    /// 空矩形（宽高为 0）。
    pub const EMPTY: RectF = RectF::new(0.0, 0.0, 0.0, 0.0);

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w * 0.5, self.y + self.h * 0.5)
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }

    /// 以自身中心为基准，向外扩展到至少 `side × side`。
    pub fn expanded_to(&self, side: f32) -> Self {
        let w = self.w.max(side);
        let h = self.h.max(side);
        let (cx, cy) = self.center();
        Self::new(cx - w * 0.5, cy - h * 0.5, w, h)
    }
}

/// 任务栏贴在屏幕的哪条边。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskbarEdge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

impl TaskbarEdge {
    /// 日志友好名。
    pub fn as_str(self) -> &'static str {
        match self {
            TaskbarEdge::Bottom => "Bottom",
            TaskbarEdge::Top => "Top",
            TaskbarEdge::Left => "Left",
            TaskbarEdge::Right => "Right",
        }
    }

    /// 左右方位时内容需要旋转 90°。
    pub fn is_vertical(self) -> bool {
        matches!(self, TaskbarEdge::Left | TaskbarEdge::Right)
    }

    /// 从 `SHAppBarMessage(ABM_GETTASKBARPOS)` 的 `uEdge` 映射。
    /// `ABE_LEFT=0 / ABE_TOP=1 / ABE_RIGHT=2 / ABE_BOTTOM=3`（注意不是 `ABS_*`）。
    pub fn from_appbar_edge(u_edge: u32) -> Self {
        match u_edge {
            0 => TaskbarEdge::Left,
            1 => TaskbarEdge::Top,
            2 => TaskbarEdge::Right,
            _ => TaskbarEdge::Bottom,
        }
    }
}

/// 小组件形态：决定**信息区最小宽度**（v1.1 起不再决定高度——高度恒为条带厚度；
/// v1.1.1 起行数固定单行，歌词区不再区分单/双行）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidgetForm {
    /// 无歌词：信息区宽 = 歌名+歌手自然宽（不加长）
    #[default]
    Compact,
    /// 歌词开启：信息区宽至少 160 * scale，下行显示当前行歌词
    Lyric,
    /// 图标态（v1.14.0）：**完全没有媒体会话**时，整条小组件收成一个 34px 小方块，
    /// 里面只有双音符图标。除图标与悬停底板外，所有矩形都是空矩形——
    /// 于是命中测试天然返回「空白区」，右键菜单 / 双击开设置 / 悬停背景
    /// 全部复用既有逻辑，不需要任何「图标态专用」分支。
    Icon,
}

impl WidgetForm {
    /// 是否图标态。**唯一判定入口**：绘制、布局、命中、可见性都从这里分流，
    /// 不要在各处写 `form == WidgetForm::Icon`（历史上分散判定栽过跟头）。
    pub fn is_icon(self) -> bool {
        matches!(self, WidgetForm::Icon)
    }

    /// 信息区最小宽度（逻辑像素，未乘 scale）。`Compact`（歌词关闭）为 0。
    pub fn lyric_w(self) -> f32 {
        match self {
            WidgetForm::Compact => 0.0,
            WidgetForm::Lyric => limits::LYRIC_W,
            WidgetForm::Icon => 0.0,
        }
    }

    /// 由「歌词是否启用」映射。
    pub fn from_lyric_enabled(enabled: bool) -> Self {
        if enabled {
            WidgetForm::Lyric
        } else {
            WidgetForm::Compact
        }
    }
}

/// 布局结果。所有坐标都是**窗口客户区坐标**（物理像素，已乘 scale）。
#[derive(Debug, Clone, Default)]
pub struct WidgetLayout {
    pub form: WidgetForm,
    pub edge: TaskbarEdge,
    pub scale: f32,
    /// 逻辑宽高（已含 scale）
    pub width: i32,
    pub height: i32,
    /// 主行区域（封面 + 文本 + 按钮）
    pub main_row: RectF,
    pub cover: RectF,
    /// 上行歌名（歌手名在其右侧，见 [`WidgetLayout::artist`]）
    pub title: RectF,
    /// 上行歌手名（紧跟歌名右侧；自然宽超过信息区一半时截断省略）
    pub artist: RectF,
    pub btn_prev: RectF,
    pub btn_toggle: RectF,
    pub btn_next: RectF,
    /// 进度条（悬停 4px，否则 2px；这里给的是悬停态完整矩形）
    pub progress: RectF,
    /// 下行单行歌词（`form == Compact` 或宽度动画尚未展开时为空矩形）
    pub lyric_cur: RectF,
    /// 命中区（比视觉区大，保证 ≥ 28×28 * scale）
    pub hit_prev: RectF,
    pub hit_toggle: RectF,
    pub hit_next: RectF,
    pub hit_progress: RectF,
    pub hit_cover: RectF,
    /// 图标态的双音符矩形（边长 [`limits::ICON_SIDE`] * scale，居中于小方块）。
    /// 非图标态为空矩形。
    pub icon: RectF,
    /// 图标态的悬停底板矩形（[`limits::ICON_BOX_W`] 见方，垂直居中）。
    /// 非图标态为空矩形。
    pub icon_plate: RectF,

    // ---- 文本缓存（M1 报告 §5.9：截断结果缓存进布局，避免每帧建 TextLayout）----
    /// 已截断的歌名（含省略号）
    pub title_text: String,
    /// 已截断的歌手名
    pub artist_text: String,
    /// 文本缓存指纹。0 表示「还没算过」。
    pub text_key: u64,
}

impl WidgetLayout {
    /// 进度条在当前交互态下的实际高度（静止 2px / 悬停 4px）。
    pub fn progress_height(&self, hovering: bool) -> f32 {
        let s = self.effective_scale();
        if hovering {
            limits::PROGRESS_H_HOVER * s
        } else {
            limits::PROGRESS_H_IDLE * s
        }
    }

    /// 进度条在给定高度下的矩形（底部对齐，居中对齐到 `progress` 的中线）。
    pub fn progress_rect(&self, h: f32) -> RectF {
        let bottom = self.progress.bottom();
        RectF::new(self.progress.x, bottom - h, self.progress.w, h)
    }

    pub fn effective_scale(&self) -> f32 {
        if self.scale > 0.0 {
            self.scale
        } else {
            1.0
        }
    }

    /// 内容自然宽度（不含宽度钳位，含歌词最小宽），用于日志与调试。
    ///
    /// v1.5.2：左侧仍只有一份 `CONTENT_PAD`（右边距改由
    /// [`limits::TRAILING_RESERVE`] 承担）。
    /// v1.5.4：右侧留白列 = 4 + 14 + 2 = **20**（固定件 174 = v1.4.4 的 162 + 12）。
    /// v1.19.0（G4b）：× 整个删除，但那 20px 按用户要求**原地空着**，
    /// 所以数值与固定件宽度一个字没变（`TRAILING_RESERVE` 直接写 20）。
    /// 这里必须与 [`compute_full`] 的 `fixed` 严格同源，否则日志里的调试宽度会
    /// 与真实窗口对不上。
    pub fn fixed_width(&self) -> f32 {
        let s = self.effective_scale();
        if self.form.is_icon() {
            // 图标态没有封面/文本/按钮/右侧留白，整条就是一个小方块。
            return limits::ICON_BOX_W * s;
        }
        limits::CONTENT_PAD * s
            + limits::COVER_SIDE * s
            + limits::COVER_TEXT_GAP * s
            + limits::TEXT_BTN_GAP * s
            + (limits::BTN_HIT * 3.0 + limits::BTN_GAP * 2.0) * s
            + limits::TRAILING_RESERVE * s
            + self.form.lyric_w() * s
    }
}

/// 图标态布局：34px 小方块 + 居中的 24px 双音符 + 横向贴满的悬停底板。
///
/// 三条硬约束（都有单测）：
/// 1. 宽度**只**由 [`limits::ICON_BOX_W`] 决定，与文本、歌词开关、任务栏厚度无关；
/// 2. 双音符在小方块里**水平与垂直都居中**（视觉居中由 `icon_geom` 的质量重心负责，
///    这里只负责把它摆到方块中心）；
/// 3. 除 `main_row` / `icon` / `icon_plate` 外，所有矩形必须是空矩形——
///    否则图标态会突然冒出可点的按钮。
fn icon_layout(edge: TaskbarEdge, s: f32, bar_thickness: i32) -> WidgetLayout {
    let mh = bar_thickness.max(1);
    let h = mh as f32;
    let w = (limits::ICON_BOX_W * s).round().max(1.0);
    let plate_h = (limits::ICON_BOX_W * s).min(h);
    let side = limits::ICON_SIDE * s;

    WidgetLayout {
        form: WidgetForm::Icon,
        edge,
        scale: s,
        width: w as i32,
        height: mh,
        main_row: RectF::new(0.0, 0.0, w, h),
        icon_plate: RectF::new(0.0, ((h - plate_h) * 0.5).max(0.0), w, plate_h),
        icon: RectF::new(
            ((w - side) * 0.5).max(0.0),
            ((h - side) * 0.5).max(0.0),
            side.min(w),
            side.min(h),
        ),
        ..Default::default()
    }
}

/// 计算布局，并**显式指定信息区最小宽**（逻辑像素，未乘 scale）。
///
/// 这是**唯一**的布局入口（v1.8.1 / G6 清理）：过去另有 `compute`（4 参数）与
/// `compute_ex`（6 参数）两个便利包装，但它们的调用点在生产代码里已经归零
/// （`app.rs` 直接调本函数），只剩单测在用——等于给测试开了一条与线上不同的
/// 入口。两个包装层删除后，单测显式传「文本宽 0/实测宽 + 形态默认信息区宽」，
/// 与线上走**同一条**路径。
///
/// `lyric_w_logical` 之所以要显式传：歌词开关有 200ms 宽度缓动，动画期间每帧的
/// 信息区最小宽是插值出来的中间值，不等于任何 `WidgetForm` 的默认值
/// （`WidgetForm::lyric_w()`）。
pub fn compute_full(
    edge: TaskbarEdge,
    form: WidgetForm,
    scale: f32,
    bar_thickness: i32,
    title_w: f32,
    artist_w: f32,
    lyric_w_logical: f32,
) -> WidgetLayout {
    let s = if scale > 0.0 { scale } else { 1.0 };

    // ---- 图标态（v1.14.0）：整条收成 34px 小方块，其余矩形全部留空 ----
    //
    // 早返回是**故意**的：图标态没有封面/文本/按钮/右侧留白/进度条，
    // 让下面那套排版逻辑跑一遍只会产出一堆互相矛盾的中间值。
    // 留空的矩形使 `hit_test` 天然落到 `HitTarget::None`，
    // 「空白区双击开设置 / 右键菜单 / 悬停背景」因此无需任何新分支。
    if form.is_icon() {
        return icon_layout(edge, s, bar_thickness);
    }

    let pad = limits::CONTENT_PAD * s;
    let cover_side = limits::COVER_SIDE * s;
    let gap_ct = limits::COVER_TEXT_GAP * s;
    let gap_tb = limits::TEXT_BTN_GAP * s;
    let btn = limits::BTN_HIT * s;
    let bgap = limits::BTN_GAP * s;
    let btn_group = btn * 3.0 + bgap * 2.0;
    let ta_gap = limits::TITLE_ARTIST_GAP * s;

    // 信息区最小宽（歌词开关动画的插值中间值），物理像素
    let lyric_w_px = (lyric_w_logical.max(0.0) * s).round();

    // v1.1.2 紧凑排列：歌名自然宽 + 固定间隔 + 歌手自然宽，歌手**不从右侧锚定**。
    // 信息区宽 = max(紧凑总宽, 信息区最小宽)，钳到 340*s 上限；
    // 只有紧凑总宽超出上限（放不下）时才截断：歌手钳到一半、歌名占其余并省略。
    // v1.1.11（问题 10）：**ceil 而不是 round**——矩形宽必须 ≥ 实测自然宽，
    // 否则 prepare_text 的省略判定（measure ≤ max_w）会被 0.x px 的取整损失
    // 误判为「放不下」，把放得下的歌名截成「主…」。
    let title_nat = (title_w.max(0.0) * s).ceil();
    let artist_nat = (artist_w.max(0.0) * s).ceil();
    let text_nat = title_nat + if artist_nat > 0.5 { ta_gap + artist_nat } else { 0.0 };
    let info_w = text_nat
        .max(lyric_w_px)
        .round()
        .clamp(0.0, (limits::WIDGET_MAX_W * s).round());

    // 右侧留白列（v1.5.0 起是关闭 × 的专属列；v1.19.0 / G4b 删掉 × 后
    // 按用户要求「空出来的空间不动、保持空着」原样保留 20*s）：
    //   * 窗口被 `WIDGET_MIN_W` 钳住时（无文本 / 极短文本）：窗口宽度不变；
    //   * 正常有文本时：窗口宽度含这一列，三键绝对位置不动。
    let trailing = limits::TRAILING_RESERVE * s;
    let fixed = pad + cover_side + gap_ct + gap_tb + btn_group + trailing;
    let width = (((fixed + info_w) as i32).max((limits::WIDGET_MIN_W * s).round() as i32)).max(1);

    // v1.1：高度恒为任务栏条带厚度，主行与客户区完全重合。
    let main_h = bar_thickness.max(1);
    let height = main_h;

    let w = width as f32;
    let mh = main_h as f32;

    // 主行：整条任务栏高度，左右各留 pad
    let main_row = RectF::new(pad, 0.0, (w - pad * 2.0).max(1.0), mh);

    // 封面 32×32（×scale），在主行内垂直居中
    let cover = RectF::new(pad, ((mh - cover_side) * 0.5).max(0.0), cover_side, cover_side);

    // 按钮组：右对齐，但**右边缘让出右侧留白列**（v1.5.0 起是 × 的整列；
    // v1.19.0 / G4b 删 × 后那块空着，所以三键位置一个字不动）
    let btn_y = ((mh - btn) * 0.5).max(0.0);
    let btn_next = RectF::new(w - trailing - btn, btn_y, btn, btn);
    let btn_toggle = RectF::new(btn_next.x - bgap - btn, btn_y, btn, btn);
    let btn_prev = RectF::new(btn_toggle.x - bgap - btn, btn_y, btn, btn);

    // 进度条：主行底部，留 2*s 的内边距
    let ph = limits::PROGRESS_H_HOVER * s;
    let progress = RectF::new(pad, (mh - ph - 2.0 * s).max(0.0), (w - pad * 2.0).max(1.0), ph);

    // ---- 两行结构（48px = 8 + 16 + 16 + 8 @100% DPI）----
    // 上行：歌名 + 歌手名（同排横向）；下行：单行歌词。
    // 两行合计 32px = 封面高度，行块上下沿与封面上下沿对齐；行高随条带厚度自适应收缩。
    let row_h = (limits::LYRIC_LINE_H * s).min((mh * 0.5).max(1.0));
    let row1_y = ((mh - row_h * 2.0) * 0.5).max(0.0);
    let row2_y = row1_y + row_h;

    // 文本区横向范围：封面右侧 → 上一首按钮左侧
    let text_x = cover.right() + gap_ct;
    let text_right = (btn_prev.x - gap_tb).max(text_x + 1.0);
    let info_avail = (text_right - text_x).max(1.0);
    let info = info_w.min(info_avail).max(1.0);

    // v1.1.2 紧凑排列：放得下时歌名/歌手各取自然宽，歌手紧跟歌名右侧（无锚定空隙）；
    // 只有放不下才截断——歌手钳到信息区一半（保证可见），歌名占其余并省略。
    let (title_w_px, artist_w_px) = if text_nat <= info {
        (title_nat.max(1.0), artist_nat)
    } else {
        let a = if artist_nat > 0.5 { artist_nat.min(info * 0.5) } else { 0.0 };
        let t = (info - a - if a > 0.5 { ta_gap } else { 0.0 }).max(1.0);
        (t, a)
    };
    let title = RectF::new(text_x, row1_y, title_w_px, row_h);
    let artist = RectF::new(
        if artist_w_px > 0.5 {
            (text_x + title_w_px + ta_gap).min(text_right)
        } else {
            text_x
        },
        row1_y,
        artist_w_px,
        row_h,
    );

    // 下行单行歌词（v1.1.1：不再有下一行预览）。
    // v2.3.0：歌词行紧接上行，底边与封面底边对齐，不再上移。
    let lyric_cur = if form == WidgetForm::Compact || lyric_w_px < 1.0 {
        RectF::EMPTY
    } else {
        RectF::new(text_x, row2_y, info, row_h)
    };

    // 命中区：按钮本身就是 28×28（≥ HIT_MIN），封面可能只有 32（也 ≥ 28），
    // 但为了 DPI 缩放下也不低于门槛，统一过一次 expanded_to。
    let hit_min = limits::HIT_MIN * s;
    let hit_cover = cover.expanded_to(hit_min);
    // 进度条命中区：整宽，从「按钮命中区下沿 + 1」到主行底部（避免抢按钮的点击）
    let main_bottom = mh;
    let prog_hit_top = (btn_y + btn + 1.0)
        .max(progress.y - 1.0)
        .min((main_bottom - 2.0).max(0.0));
    let hit_progress = RectF::new(0.0, prog_hit_top, w, (main_bottom - prog_hit_top).max(2.0));

    // v1.19.0（G4b）：右上角关闭 × 已整块删除（用户裁决「本软件的用处就是
    // 小组件，不存在隐藏小组件的需求」）。那块 20*s 保持空白，无字形、无命中目标。

    WidgetLayout {
        form,
        edge,
        scale: s,
        width,
        height,
        main_row,
        cover,
        title,
        artist,
        btn_prev,
        btn_toggle,
        btn_next,
        progress,
        lyric_cur,
        hit_prev: btn_prev.expanded_to(hit_min),
        hit_toggle: btn_toggle.expanded_to(hit_min),
        hit_next: btn_next.expanded_to(hit_min),
        hit_progress,
        hit_cover,
        // 图标态专用字段：正常形态下必须是空矩形（图标态的早返回分支已经填好）
        icon: RectF::EMPTY,
        icon_plate: RectF::EMPTY,
        title_text: String::new(),
        artist_text: String::new(),
        text_key: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_scales_with_dpi() {
        let a = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        let b = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.25, 60, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(a.width, 200);
        assert_eq!(b.width, 250);
    }

    #[test]
    fn compact_height_equals_bar_thickness() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(l.height, 48);
    }

    #[test]
    fn height_is_constant_across_all_forms() {
        // v1.1 裁决：高度恒定 = 任务栏条带厚度，歌词开/关不变
        for form in [WidgetForm::Compact, WidgetForm::Lyric] {
            for bar in [40i32, 48, 60] {
                let l = compute_full(TaskbarEdge::Bottom, form, 1.0, bar, 0.0, 0.0, form.lyric_w());
                assert_eq!(l.height, bar, "{form:?}@{bar}");
            }
        }
    }

    #[test]
    fn lyric_form_widens_info_area_to_min_160() {
        // 歌名+歌手自然宽 0（下限 200 生效）：关 → 200；开 → 固定件 174 + 信息区 160 = 334
        // （固定件 174 = v1.4.4 的 162 + 12：v1.5.4 的 ×「右距 4 + 命中 14 + 净距 2」）
        let off = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        let on = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 0.0, 0.0, WidgetForm::Lyric.lyric_w());
        assert_eq!(off.width, 200);
        assert_eq!(on.width, 334);
        // 文本自然宽 200 > 最小宽 160：信息区 = 200 → 宽 = 174 + 200 = 374；
        // 文本自然宽顶到信息区上限 340：宽 = 174 + 340 = 514
        let mid = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 200.0, 0.0, WidgetForm::Lyric.lyric_w());
        assert_eq!(mid.width, 174 + 200);
        let wide = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 4000.0, 0.0, WidgetForm::Lyric.lyric_w());
        assert_eq!(wide.width, 174 + 340);
    }

    // ---------------------------------------------------------------- 图标态（v1.14.0）

    fn icon_layout_at(scale: f32, bar: i32) -> WidgetLayout {
        compute_full(TaskbarEdge::Bottom, WidgetForm::Icon, scale, bar, 0.0, 0.0, 0.0)
    }

    /// 图标态宽度只由 `ICON_BOX_W` 决定：与文本自然宽、歌词最小宽**完全无关**，
    /// 而且必须绕过 `WIDGET_MIN_W = 200`（否则会得到一条 200px 的空白条）。
    #[test]
    fn icon_form_width_is_34px_whatever_the_content() {
        let a = compute_full(TaskbarEdge::Bottom, WidgetForm::Icon, 1.0, 48, 0.0, 0.0, 0.0);
        let b = compute_full(TaskbarEdge::Bottom, WidgetForm::Icon, 1.0, 48, 4000.0, 3000.0, 160.0);
        assert_eq!(a.width, 34, "图标态宽度必须是 34");
        assert_eq!(b.width, 34, "文本/歌词宽不得影响图标态宽度");
        assert_eq!(a.height, 48);
        assert_eq!(a.form, WidgetForm::Icon);
        assert!(a.form.is_icon());
    }

    /// 图标态除主行 / 图标 / 底板外，**所有矩形必须为空**。
    ///
    /// 这条挡的是「图标态突然冒出可点按钮 / 可拖进度条」——那会让空白区双击、
    /// 悬停判定全部错位。
    #[test]
    fn icon_form_has_no_interactive_rects() {
        let l = icon_layout_at(1.0, 48);
        for (name, r) in [
            ("cover", l.cover),
            ("title", l.title),
            ("artist", l.artist),
            ("btn_prev", l.btn_prev),
            ("btn_toggle", l.btn_toggle),
            ("btn_next", l.btn_next),
            ("progress", l.progress),
            ("lyric_cur", l.lyric_cur),
            ("hit_prev", l.hit_prev),
            ("hit_toggle", l.hit_toggle),
            ("hit_next", l.hit_next),
            ("hit_progress", l.hit_progress),
            ("hit_cover", l.hit_cover),
        ] {
            assert!(r.is_empty(), "{name} 在图标态必须是空矩形，实际 {r:?}");
        }
        // 主行铺满整个客户区（悬停 / 双击都靠它）
        assert_eq!(l.main_row, RectF::new(0.0, 0.0, 34.0, 48.0));
    }

    /// 双音符在 34×48 的方块里必须**水平垂直都居中**。
    #[test]
    fn icon_glyph_is_centred_in_the_box() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let l = icon_layout_at(scale, 48);
            let (gx, gy) = l.icon.center();
            assert!(
                (gx - l.width as f32 * 0.5).abs() < 0.01,
                "scale={scale}: 图标中心 x={gx}，方块中心={}",
                l.width as f32 * 0.5
            );
            assert!(
                (gy - l.height as f32 * 0.5).abs() < 0.01,
                "scale={scale}: 图标中心 y={gy}，方块中心={}",
                l.height as f32 * 0.5
            );
            assert!(
                (l.icon.w - 24.0 * scale).abs() < 0.01,
                "scale={scale}: 图标边长应为 24*scale"
            );
        }
    }

    /// 悬停底板：横向贴满小方块、纵向居中、边长 = 34*scale（超过条带厚度时收敛到厚度）。
    #[test]
    fn icon_plate_fills_width_and_is_vertically_centred() {
        let l = icon_layout_at(1.0, 48);
        assert_eq!(l.icon_plate.x, 0.0);
        assert!((l.icon_plate.w - 34.0).abs() < 0.01);
        assert!((l.icon_plate.h - 34.0).abs() < 0.01);
        assert!((l.icon_plate.y - 7.0).abs() < 0.01, "底板 y 应为 (48−34)/2 = 7");

        // 薄任务栏（30px）：底板收敛到 30，仍然垂直居中
        let thin = icon_layout_at(1.0, 30);
        assert!((thin.icon_plate.h - 30.0).abs() < 0.01, "薄任务栏底板应收到 30");
        assert!(thin.icon_plate.y.abs() < 0.01);
    }

    /// 竖排任务栏：布局按 (height, width) 转置，图标态仍是「厚度 × 34」一格。
    #[test]
    fn icon_form_works_on_vertical_taskbars() {
        let l = compute_full(TaskbarEdge::Left, WidgetForm::Icon, 1.0, 48, 0.0, 0.0, 0.0);
        assert_eq!(l.width, 34);
        assert_eq!(l.height, 48);
        // 转置后窗口宽 = 48、高 = 34（由调用方按 edge 决定）
        assert!(l.edge.is_vertical());
    }


    #[test]
    fn cover_inside_main_row_and_vertically_centered() {
        let l = compute_full(TaskbarEdge::Top, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert!(l.cover.x >= l.main_row.x);
        assert!(l.cover.right() <= l.main_row.right());
        assert!(l.cover.bottom() <= l.main_row.bottom());
        let (_, cy) = l.cover.center();
        assert!((cy - 24.0).abs() < 0.001);
    }

    #[test]
    fn title_starts_right_of_cover() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert!(l.title.x > l.cover.right());
        assert!(l.title.right() <= l.btn_prev.x + 0.001);
    }

    #[test]
    fn zero_scale_falls_back_to_one() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 0.0, 40, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(l.scale, 1.0);
        assert_eq!(l.width, 200);
    }

    #[test]
    fn appbar_edge_mapping() {
        assert_eq!(TaskbarEdge::from_appbar_edge(0), TaskbarEdge::Left);
        assert_eq!(TaskbarEdge::from_appbar_edge(1), TaskbarEdge::Top);
        assert_eq!(TaskbarEdge::from_appbar_edge(2), TaskbarEdge::Right);
        assert_eq!(TaskbarEdge::from_appbar_edge(3), TaskbarEdge::Bottom);
        assert_eq!(TaskbarEdge::from_appbar_edge(99), TaskbarEdge::Bottom);
    }

    /// 宽度自适应：极短文本取下限 200，信息区不超过 340（总宽 ≤ 174+340）。
    #[test]
    fn width_clamps_between_min_and_max() {
        let short = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(short.width, 200);
        let long = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 4000.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(long.width, 174 + 340);
        let mid = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 60.0, 0.0, WidgetForm::Compact.lyric_w());
        assert!(mid.width > 200 && mid.width < 340, "mid.width = {}", mid.width);
    }

    /// T06 要求的纯函数单测：两种形态 × 四档 DPI 下，
    /// 视觉元素互不重叠、命中区 ≥ 28*scale。
    #[test]
    fn rects_do_not_overlap_and_hits_meet_minimum() {
        for form in [WidgetForm::Compact, WidgetForm::Lyric] {
            for (scale, bar) in [(1.0f32, 48i32), (1.25, 60), (1.5, 72), (2.0, 96)] {
                let l = compute_full(TaskbarEdge::Bottom, form, scale, bar, 120.0, 40.0, form.lyric_w());
                let hit_min = limits::HIT_MIN * scale;

                // 命中区尺寸
                for (name, r) in [
                    ("hit_prev", l.hit_prev),
                    ("hit_toggle", l.hit_toggle),
                    ("hit_next", l.hit_next),
                    ("hit_cover", l.hit_cover),
                ] {
                    assert!(
                        r.w >= hit_min - 0.01 && r.h >= hit_min - 0.01,
                        "{form:?}@{scale} {name} = {}×{} < {hit_min}",
                        r.w,
                        r.h
                    );
                }
                assert!(l.hit_progress.h >= 2.0);

                // 三个按钮互不重叠
                assert!(l.btn_prev.right() <= l.btn_toggle.x + 0.01);
                assert!(l.btn_toggle.right() <= l.btn_next.x + 0.01);

                // 封面不与文本、按钮重叠
                assert!(l.cover.right() <= l.title.x + 0.01);
                assert!(l.title.right() <= l.btn_prev.x + 0.01);

                // v1.1.1：歌手名在歌名右侧（同排），不与按钮重叠
                assert!(l.artist.x >= l.title.right() - 0.01, "歌手必须在歌名右侧");
                assert!(l.artist.right() <= l.btn_prev.x + 0.01);

                // 文本不与进度条重叠（两行都在进度条上方）
                assert!(l.title.bottom() <= l.progress.y + 0.01);
                assert!(l.artist.bottom() <= l.progress.y + 0.01);

                // 进度条在主行内
                assert!(l.progress.bottom() <= l.main_row.bottom() + 0.01);

                // v2.3.0：歌词行紧接歌名/歌手行下方，不与上行重叠，也不出条带
                if form == WidgetForm::Lyric {
                    assert!(l.lyric_cur.w > 0.0, "歌词行必须有宽度");
                    assert!(
                        (l.lyric_cur.y - l.title.bottom()).abs() < 0.01,
                        "歌词行必须紧接上行（y={}, title.bottom={}）",
                        l.lyric_cur.y,
                        l.title.bottom()
                    );
                    assert!(
                        l.lyric_cur.bottom() <= l.main_row.bottom() + 0.01,
                        "歌词行不得超出任务栏条带（bottom = {} > {}）",
                        l.lyric_cur.bottom(),
                        l.main_row.bottom()
                    );
                } else {
                    assert!(l.lyric_cur.is_empty());
                }

                // 命中区不出窗口
                assert!(l.hit_next.right() <= l.width as f32 + 0.01);
                assert!(l.hit_progress.bottom() <= l.main_row.bottom() + 0.01);

                // v1.19.0（G4b）：右上角关闭 × 已整块删除，原来那 20*s 只作留白；
                // 「下一首」的命中区必须仍在右侧留白之内，不与窗口右缘贴死。
                assert!(
                    l.hit_next.right() <= l.width as f32 - limits::TRAILING_RESERVE * scale + 0.01,
                    "{form:?}@{scale} hit_next.right 越过了右侧留白"
                );
            }
        }
    }

    /// v2.3.0 两行结构：文字块 32px，上下沿与 32px 封面齐平，
    /// 高度恒为条带厚度，歌词行压在条带内。
    #[test]
    fn bottom_edge_keeps_main_row_on_the_taskbar_strip() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 0.0, 0.0, WidgetForm::Lyric.lyric_w());
        assert_eq!(l.height, 48);
        assert!(l.main_row.y.abs() < 0.001, "main_row.y = {}", l.main_row.y);
        assert!((l.main_row.bottom() - 48.0).abs() < 0.001);
        assert!(l.cover.y >= 0.0 && l.cover.bottom() <= 48.0, "封面必须落在任务栏条带内");
        assert!(l.btn_toggle.y >= 0.0 && l.btn_toggle.bottom() <= 48.0, "按钮必须落在任务栏条带内");
        assert!(l.progress.y >= 0.0 && l.progress.bottom() <= 48.0, "进度条必须落在任务栏条带内");
        // 48px = 8 + 16 + 16 + 8：标题上沿 = 封面上沿，歌词下沿 = 封面下沿
        assert!((l.title.y - l.cover.y).abs() < 0.001, "title.y = {}", l.title.y);
        assert!((l.artist.y - l.cover.y).abs() < 0.001, "artist.y = {}", l.artist.y);
        assert!((l.lyric_cur.y - 24.0).abs() < 0.001, "lyric_cur.y = {}", l.lyric_cur.y);
        assert!((l.lyric_cur.bottom() - l.cover.bottom()).abs() < 0.001);
        assert!((l.lyric_cur.w - 160.0).abs() < 0.001, "lyric_cur.w = {}", l.lyric_cur.w);
    }

    /// 顶部任务栏：主行同样从 0 开始（歌词不向桌面方向扩展）。
    #[test]
    fn top_edge_keeps_main_row_on_the_taskbar_strip() {
        let l = compute_full(TaskbarEdge::Top, WidgetForm::Lyric, 1.0, 48, 0.0, 0.0, WidgetForm::Lyric.lyric_w());
        assert!(l.main_row.y.abs() < 0.001);
        assert!((l.main_row.bottom() - 48.0).abs() < 0.001);
        assert!((l.lyric_cur.y - 24.0).abs() < 0.001);
        assert!((l.lyric_cur.bottom() - l.cover.bottom()).abs() < 0.001);
        assert!(l.lyric_cur.bottom() <= 48.0, "歌词行不得超出条带");
    }

    /// v1.1.2 核心修复：短歌名 + 短歌手时**紧凑排列**——歌手左缘 = 歌名右缘 +
    /// 固定间隔，不再锚定到信息区右端（4145b89/v1.1.1 的大空隙根因）。
    #[test]
    fn compact_spacing_artist_follows_title() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 50.0, 40.0, WidgetForm::Lyric.lyric_w());
        let gap = limits::TITLE_ARTIST_GAP;
        assert!(
            (l.artist.x - (l.title.x + l.title.w + gap)).abs() < 0.01,
            "歌手左缘必须 = 歌名右缘 + {gap}px：artist.x={} title.right={} gap={gap}",
            l.artist.x,
            l.title.right()
        );
        // 各自自然宽，不被拉伸/锚定
        assert!((l.title.w - 50.0).abs() < 0.01, "title.w = {}", l.title.w);
        assert!((l.artist.w - 40.0).abs() < 0.01, "artist.w = {}", l.artist.w);
        // 信息区宽 = 紧凑总宽与最小宽取大者：50+6+40=96 < 160 → 160
        assert!((l.lyric_cur.w - 160.0).abs() < 0.001);
    }

    /// 紧凑总宽超过信息区上限 340 时才截断：歌手钳到一半，歌名占其余（歌手仍可见）。
    #[test]
    fn overflow_truncates_but_keeps_artist_visible() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 4000.0, 200.0, WidgetForm::Lyric.lyric_w());
        assert!(l.artist.w > 0.0 && l.artist.w <= 170.0 + 0.01, "artist.w = {}", l.artist.w);
        assert!(l.artist.x >= l.title.right() - 0.01);
        assert!(l.title.w < l.artist.w * 4.0, "歌名仍占主导");
        assert!(l.title.right() <= l.btn_prev.x + 0.01);
    }

    /// v1.1.11（问题 10）：带小数的自然宽必须 ceil 而不是 round——
    /// 矩形宽一旦小于实测自然宽，`prepare_text` 的省略判定会把
    /// 放得下的歌名误截成「主…」（歌名"主动"+歌手"加木"的实际案例）。
    #[test]
    fn fractional_natural_width_is_not_truncated() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 60.4, 40.3, WidgetForm::Lyric.lyric_w());
        assert!((l.title.w - 61.0).abs() < 0.001, "title.w = {}", l.title.w);
        assert!((l.artist.w - 41.0).abs() < 0.001, "artist.w = {}", l.artist.w);
        // 矩形宽 ≥ 实测自然宽 → 省略判定（measure ≤ max_w）必然通过
        assert!(l.title.w >= 60.4);
        assert!(l.artist.w >= 40.3);
    }

    /// v2.3.0：封面、两行文字块、三键共用同一条垂直中心线；
    /// 文字块上下沿与封面上下沿对齐，歌词紧接上行。
    #[test]
    fn cover_text_block_and_buttons_share_the_centerline() {
        for (scale, bar) in [(1.0f32, 48i32), (1.25, 60), (1.5, 72), (2.0, 96)] {
            let l = compute_full(
                TaskbarEdge::Bottom,
                WidgetForm::Lyric,
                scale,
                bar,
                120.0,
                60.0,
                WidgetForm::Lyric.lyric_w(),
            );
            let mid = l.height as f32 / 2.0;
            let (_, cover_cy) = l.cover.center();
            let (_, btn_cy) = l.btn_toggle.center();
            let text_cy = (l.title.y + l.lyric_cur.bottom()) / 2.0;

            assert!((cover_cy - mid).abs() < 0.01, "scale={scale}: 封面中心 {cover_cy} ≠ {mid}");
            assert!((btn_cy - mid).abs() < 0.01, "scale={scale}: 按钮中心 {btn_cy} ≠ {mid}");
            assert!((text_cy - mid).abs() < 0.01, "scale={scale}: 文字块中心 {text_cy} ≠ {mid}");
            assert!((l.title.y - l.cover.y).abs() < 0.01, "scale={scale}: 歌名上沿未对齐封面上沿");
            assert!(
                (l.lyric_cur.bottom() - l.cover.bottom()).abs() < 0.01,
                "scale={scale}: 歌词下沿未对齐封面下沿"
            );
            assert!((l.lyric_cur.y - l.title.bottom()).abs() < 0.01, "scale={scale}: 歌词未紧接上行");
        }
    }

    /// 紧凑形态（无歌词）两种方位下主行都从 0 开始，高度 = 任务栏厚度。
    #[test]
    fn compact_form_has_no_vertical_offset() {
        for edge in [TaskbarEdge::Bottom, TaskbarEdge::Top] {
            let l = compute_full(edge, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
            assert!((l.main_row.y).abs() < 0.001);
            assert_eq!(l.height, 48);
            assert!((l.hit_progress.bottom() - 48.0).abs() < 0.001);
        }
    }

    /// 进度条高度切换（PRD：静止 2px，悬停 4px）。
    #[test]
    fn progress_height_toggles() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(l.progress_height(false), 2.0);
        assert_eq!(l.progress_height(true), 4.0);
        let idle = l.progress_rect(l.progress_height(false));
        let hover = l.progress_rect(l.progress_height(true));
        // 底部对齐
        assert!((idle.bottom() - hover.bottom()).abs() < 0.01);
        assert!(hover.y < idle.y);
    }

    #[test]
    fn lyric_enabled_maps_to_form() {
        assert_eq!(WidgetForm::from_lyric_enabled(false), WidgetForm::Compact);
        assert_eq!(WidgetForm::from_lyric_enabled(true), WidgetForm::Lyric);
    }

    /// 歌词开关的 200ms 宽度过渡：中间宽度下两行结构仍然互不越界，
    /// 且高度保持条带厚度不变（宽度动画取代旧的高度动画）。
    #[test]
    fn width_animation_intermediate_stays_inside_strip() {
        for w_logical in [0.0f32, 20.0, 80.0, 120.0, 160.0] {
            let l = compute_full(
                TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 60.0, 30.0, w_logical,
            );
            assert_eq!(l.height, 48, "宽度动画期间高度不得变化");
            assert!(l.artist.x >= l.title.right() - 0.01, "歌手不得压住歌名（w={w_logical}）");
            assert!(l.artist.right() <= l.btn_prev.x + 0.01, "歌手不得压住按钮（w={w_logical}）");
            assert!(l.lyric_cur.bottom() <= 48.0, "歌词行不得出条带（w={w_logical}）");
        }
        // 起点 / 终点：0 = 完全收合（空歌词行），160 = 信息区最小宽完全展开
        let closed = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 0.0, 0.0, 0.0);
        assert!(closed.lyric_cur.is_empty());
        let open = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 0.0, 0.0, 160.0);
        assert!((open.lyric_cur.w - 160.0).abs() < 0.001);
    }

    /// v2.3.0 布局：上行 = 歌名 + 歌手（歌名右侧），下行 = 单行歌词，无下一行。
    #[test]
    fn lyric_row_sits_below_title_and_artist_row() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 120.0, 60.0, WidgetForm::Lyric.lyric_w());
        // 歌手紧跟歌名右侧（v1.1.2 紧凑排列）
        assert!(l.artist.x >= l.title.right(), "歌手必须在歌名右侧");
        assert!(l.artist.w > 0.0, "有歌手名时歌手区必须有宽度");
        // 歌词行紧接上行，不重叠
        assert!((l.lyric_cur.y - l.title.bottom()).abs() < 0.01);
        assert!((l.lyric_cur.y - l.artist.bottom()).abs() < 0.01);
        assert!(!l.lyric_cur.is_empty());
    }

    /// 歌名过长时歌手名仍可见（钳到信息区一半），且两者不重叠。
    #[test]
    fn long_title_keeps_artist_visible_on_same_row() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Lyric, 1.0, 48, 4000.0, 80.0, WidgetForm::Lyric.lyric_w());
        assert!(l.artist.w > 0.0, "歌名再长歌手区也不能被挤没了");
        assert!(l.artist.w <= l.title.w + 0.01, "歌手区不得超过歌名区（歌名主导）");
        assert!(l.artist.x >= l.title.right() - 0.01);
        assert!(l.title.right() <= l.artist.x + 0.01);
    }

    /// 歌词关闭时歌词行完全收合。
    #[test]
    fn off_form_has_no_lyric_rect() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert!(l.lyric_cur.is_empty());
        assert_eq!(l.width, 200);
    }

    // ------------------------------- v1.19.0（G4b）右侧留白（原 × 的位置）
    //
    // 用户裁决：彻底删除「隐藏小组件」功能，右上角 × 一起删；「空出来的空间
    // 不动、保持空着」。所以这一列只剩宽度预算（`limits::TRAILING_RESERVE = 20`），
    // 既没有字形也没有命中区 —— 下面的断言只锁「窗口宽度与三键位置一个像素都没变」。

    /// 回归：右侧留白不改变高度不变量（高度恒等于条带厚度）。
    #[test]
    fn trailing_reserve_does_not_change_height() {
        for form in [WidgetForm::Compact, WidgetForm::Lyric] {
            for bar in [40i32, 48, 60, 72] {
                let l = compute_full(TaskbarEdge::Bottom, form, 1.0, bar, 0.0, 0.0, form.lyric_w());
                assert_eq!(l.height, bar, "{form:?}@{bar}");
            }
        }
    }

    /// `fixed_width()` 必须与 `compute_full` 的固定件同源（+20*s）。
    #[test]
    fn fixed_width_matches_computed_width() {
        // 162（v1.4.4 固定件，含**左右两份** CONTENT_PAD 8+8）
        // − 8（右侧那份 pad 自 v1.5.2 起由右侧留白列承担）
        // + 20（留白列：右距 4 + 原命中 14 + 净距 2，v1.19.0 起整列空着）= 174
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        let want = 162.0 - 8.0 + limits::TRAILING_RESERVE;
        assert!(
            (l.fixed_width() - want).abs() < 0.001,
            "fixed_width() = {}，应为 {}（162 − 8 + 留白 20）",
            l.fixed_width(),
            want
        );
        // 且必须 ≤ 总宽（信息区宽 ≥ 0）
        assert!(l.fixed_width() <= l.width as f32 + 0.001);
    }

    /// 右侧 20*s 空着：窗口宽度与三键位置跟删 × 之前**逐像素一致**。
    #[test]
    fn trailing_reserve_keeps_buttons_and_width_intact() {
        let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
        assert_eq!(l.width, 200, "最小窗宽仍是 200（右下限没被留白列吃掉）");
        assert!(
            (l.btn_next.x - 152.0).abs() < 0.001,
            "btn_next.x = {}，应为 152（200 − 留白 20 − 按钮 28）",
            l.btn_next.x
        );
        // 「下一首」的命中区不得伸进留白列（留白必须是死区）
        assert!(
            l.hit_next.right() <= 180.0 + 0.01,
            "hit_next.right = {} 伸进了右侧留白",
            l.hit_next.right()
        );
        // 窗口右缘之外 20px 没有任何可交互矩形
        assert!(l.btn_next.right() <= 200.0 - limits::TRAILING_RESERVE + 0.01);
    }

    /// 各 DPI 下留白恒为 20*s：宽度预算不许被顺手吃掉或加长。
    #[test]
    fn trailing_reserve_is_20px_at_all_scales() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let l = compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, scale, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w());
            let fixed = l.fixed_width();
            let base = (162.0 - 8.0 + limits::TRAILING_RESERVE) * scale;
            assert!(
                (fixed - base).abs() < 0.001,
                "scale={scale}: fixed_width() = {fixed}，应为 {base}"
            );
            assert!(
                ((limits::TRAILING_RESERVE - 20.0) * scale).abs() < 0.001,
                "留白列应为 20*s，实为 {}",
                limits::TRAILING_RESERVE * scale
            );
        }
    }
}