//! 命中测试（`ARCHITECTURE.md` §10.7 / T08 第 1 条）。
//!
//! **纯函数**：给定布局与客户区坐标，返回语义化的 [`HitTarget`]。
//! 不碰任何句柄，可以单测——这也是「拖动进度条不误触按钮」这条验收的
//! 第一道保障（第二道是 `SetCapture`，第三道是 Seeking 态屏蔽）。
//!
//! ## 命中顺序（重要）
//!
//! 0. ~~**关闭 × 最先**~~（v1.5.0–v1.18.0）：**v1.19.0 / G4b 已删除**。用户裁决
//!    「本软件的用处就是小组件，不存在隐藏小组件的需求」，右上角 × 连同它的
//!    命中目标一起删掉，那 20*s 现在只是**空白**（`HitTarget::None`，双击按
//!    `general.widget_double_click` 处理）。
//! 1. **Seeking 态只返回 `Progress`**：拖动期间指针可能扫过按钮，
//!    此时任何按钮都必须是死区（PRD P0-10 的核心验收）。
//! 2. 平时按钮优先于进度条：进度条命中区是「整宽 + 底部 7~9px」，
//!    与按钮命中区在极端小的任务栏厚度下可能相接，按钮优先可以避免
//!    「想点下一首结果跳了进度」。

use crate::render::layout::WidgetLayout;

/// 命中目标。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HitTarget {
    /// 未命中任何可交互元素（空白区）
    None,
    Cover,
    Prev,
    Toggle,
    Next,
    Progress,
}

impl HitTarget {
    /// 是否是一个「按钮」类目标（用于按下态渲染与点击分发）。
    ///
    /// **语义固定为「媒体播控按钮」**（上一首 / 播放暂停 / 下一首）。
    /// 很多地方（按钮图标的启用/禁用配色、按下态绘制、`on_up` 的派发白名单）
    /// 都靠它；v1.19.0 起没有「可按下但不是按钮」的第二类目标了，
    /// [`Self::is_pressable`] 因此与它等价。
    pub fn is_button(self) -> bool {
        matches!(
            self,
            HitTarget::Prev | HitTarget::Toggle | HitTarget::Next
        )
    }

    /// 是否「可按下」（有按下反馈、mousedown 时进 `pressed`）。
    ///
    /// = 媒体播控按钮（v1.19.0 / G4b：原「关闭 ×」已删除，不存在第二个可按下目标）。
    /// 封面另有独立语义（不算按下态），由调用方单判。
    pub fn is_pressable(self) -> bool {
        self.is_button()
    }

    /// 播控三键在悬停动画数组里的下标（v2.4.0）：Prev=0 / Toggle=1 / Next=2。
    ///
    /// 顺序就是 `AppState::button_hover` 的顺序；非按钮目标返回 `None`，
    /// 调用方不要给它编一个 0——那会让封面/进度条误吃「上一首」的放大进度。
    pub fn button_slot(self) -> Option<usize> {
        match self {
            HitTarget::Prev => Some(0),
            HitTarget::Toggle => Some(1),
            HitTarget::Next => Some(2),
            _ => None,
        }
    }

    /// 日志友好名。
    pub fn as_str(self) -> &'static str {
        match self {
            HitTarget::None => "None",
            HitTarget::Cover => "Cover",
            HitTarget::Prev => "Prev",
            HitTarget::Toggle => "Toggle",
            HitTarget::Next => "Next",
            HitTarget::Progress => "Progress",
        }
    }
}

/// 命中测试。坐标是**客户区物理像素**。
///
/// `seeking == true` 时只可能返回 `Progress` / `None`（拖进度条期间按钮全部失活）。
pub fn hit_test(layout: &WidgetLayout, x: f32, y: f32, seeking: bool) -> HitTarget {
    if seeking {
        // 拖动期间把命中区纵向放宽到整个主行，避免指针轻微上移就"脱手"
        if x >= 0.0
            && x < layout.width as f32
            && y >= layout.hit_progress.y - layout.hit_progress.h
            && y < layout.main_row.bottom()
        {
            return HitTarget::Progress;
        }
        return HitTarget::None;
    }

    // 1) 按钮（视觉区 / 命中区都接受）
    if layout.hit_prev.contains(x, y) || layout.btn_prev.contains(x, y) {
        return HitTarget::Prev;
    }
    if layout.hit_toggle.contains(x, y) || layout.btn_toggle.contains(x, y) {
        return HitTarget::Toggle;
    }
    if layout.hit_next.contains(x, y) || layout.btn_next.contains(x, y) {
        return HitTarget::Next;
    }

    // 2) 封面
    if layout.hit_cover.contains(x, y) || layout.cover.contains(x, y) {
        return HitTarget::Cover;
    }

    // 3) 进度条（整宽、底部）
    if layout.hit_progress.contains(x, y) {
        return HitTarget::Progress;
    }

    HitTarget::None
}

/// 进度条命中区内的归一化位置（0.0..=1.0）。
///
/// 用整宽而不是 `progress` 的宽度：用户从最左端拖到最右端应该覆盖 0%..100%。
pub fn seek_fraction(layout: &WidgetLayout, x: f32) -> f32 {
    let w = layout.hit_progress.w.max(1.0);
    ((x - layout.hit_progress.x) / w).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::defaults::limits;
    use crate::render::layout::{compute_full, TaskbarEdge, WidgetForm};

    fn layout() -> WidgetLayout {
        compute_full(TaskbarEdge::Bottom, WidgetForm::Compact, 1.0, 48, 0.0, 0.0, WidgetForm::Compact.lyric_w())
    }

    #[test]
    fn buttons_hit_their_centres() {
        let l = layout();
        for (rect, expect) in [
            (l.btn_prev, HitTarget::Prev),
            (l.btn_toggle, HitTarget::Toggle),
            (l.btn_next, HitTarget::Next),
            (l.cover, HitTarget::Cover),
        ] {
            let (cx, cy) = rect.center();
            assert_eq!(hit_test(&l, cx, cy, false), expect);
        }
    }

    #[test]
    fn progress_hit_at_bottom_strip() {
        let l = layout();
        let y = l.hit_progress.y + l.hit_progress.h * 0.5;
        // 中间位置（不在按钮上）
        assert_eq!(hit_test(&l, l.width as f32 * 0.5, y, false), HitTarget::Progress);
    }

    #[test]
    fn blank_area_returns_none() {
        let l = layout();
        // 主行中部、按钮左侧的空白（文本区之上但不在任何控件上）
        assert_eq!(hit_test(&l, 2.0, 2.0, false), HitTarget::None);
    }

    /// PRD P0-10 的核心断言：Seeking 态下扫过按钮区不产生按钮命中。
    #[test]
    fn seeking_masks_every_button() {
        let l = layout();
        for rect in [l.btn_prev, l.btn_toggle, l.btn_next] {
            let (cx, cy) = rect.center();
            assert_eq!(
                hit_test(&l, cx, cy, true),
                HitTarget::None,
                "拖动期间按钮必须失活"
            );
        }
        // 但进度条区域仍然可拖
        let y = l.hit_progress.y + l.hit_progress.h * 0.5;
        assert_eq!(
            hit_test(&l, l.width as f32 * 0.5, y, true),
            HitTarget::Progress
        );
    }

    #[test]
    fn seek_fraction_spans_zero_to_one() {
        let l = layout();
        assert!((seek_fraction(&l, 0.0) - 0.0).abs() < 1e-6);
        assert!((seek_fraction(&l, l.width as f32) - 1.0).abs() < 1e-6);
        let mid = seek_fraction(&l, l.width as f32 * 0.5);
        assert!((mid - 0.5).abs() < 0.02, "mid = {mid}");
        // 越界钳位
        assert_eq!(seek_fraction(&l, -50.0), 0.0);
        assert_eq!(seek_fraction(&l, 9999.0), 1.0);
    }

    #[test]
    fn target_labels_are_stable() {
        assert_eq!(HitTarget::Prev.as_str(), "Prev");
        assert!(HitTarget::Toggle.is_button());
        assert!(!HitTarget::Progress.is_button());
    }

    // ------------------------------- v1.19.0（G4b）右侧留白（原 × 的位置）

    /// 右上角那 20*s 现在是**纯空白**：任何按钮命中区 / 字形都不许伸进去。
    ///
    /// 用户裁决「彻底删除隐藏小组件功能、空出来的空间不动保持空着」，
    /// 所以这块必须命中 `None`（双击它属于「空白双击」，按 `general.widget_double_click` 处理）。
    #[test]
    fn trailing_blank_area_is_none() {
        let l = layout(); // 100% DPI、最小窗宽 200
        let y = l.btn_next.center().1;
        // 留白列 = width − 20 .. width（100%: 180..200）
        for x in [180.5f32, 185.0, 190.0, 195.0, 199.0] {
            assert!(
                x >= l.width as f32 - limits::TRAILING_RESERVE,
                "测试前提：{x} 必须落在留白列里"
            );
            assert_eq!(
                hit_test(&l, x, y, false),
                HitTarget::None,
                "留白 ({x},{y}) 不得命中任何控件（× 已删除）"
            );
        }
        // 上沿同样空白（原来 × 贴右上角，现在整列都是空的）；
        // 下沿不进（底部那条整宽是进度条命中区，与留白无关）
        for y2 in [0.5f32, 6.0, 24.0, 36.0] {
            assert_eq!(hit_test(&l, 190.0, y2, false), HitTarget::None);
        }
    }

    /// 拖动进度条期间留白区不是 `Progress`（它不参与进度条的放宽命中区）。
    #[test]
    fn trailing_blank_is_not_progress_while_seeking() {
        let l = layout();
        let y = l.btn_next.center().1;
        // 按钮行中线远高于进度条上沿，seeking 的放宽命中区够不到这里 → 必须是 None
        assert_eq!(hit_test(&l, 190.0, y, true), HitTarget::None);
    }

    /// 2 形态 × 4 缩放 × 4 方位：留白列恒为 `None`，按钮中心恒为各自 target。
    #[test]
    fn trailing_blank_is_none_across_forms_scales_and_edges() {
        for form in [WidgetForm::Compact, WidgetForm::Lyric] {
            for scale in [1.0f32, 1.25, 1.5, 2.0] {
                for edge in [
                    TaskbarEdge::Bottom,
                    TaskbarEdge::Top,
                    TaskbarEdge::Left,
                    TaskbarEdge::Right,
                ] {
                    let bar = (48.0 * scale).round() as i32;
                    let l = compute_full(edge, form, scale, bar, 120.0, 40.0, form.lyric_w());
                    let s = l.effective_scale();
                    let reserve = limits::TRAILING_RESERVE * s;
                    let (bx, by) = l.btn_next.center();
                    let mid = (l.width as f32 - reserve * 0.5).max(0.0);
                    assert_eq!(
                        hit_test(&l, mid, by, false),
                        HitTarget::None,
                        "{form:?}@{scale}/{edge:?}: 留白中点 ({mid},{by}) 必须是空白"
                    );
                    assert_eq!(
                        hit_test(&l, bx, by, false),
                        HitTarget::Next,
                        "{form:?}@{scale}/{edge:?}: 「下一首」中心必须仍是 Next"
                    );
                }
            }
        }
    }
}
