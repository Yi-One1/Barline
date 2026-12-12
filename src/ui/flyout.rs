//! Win11 任务栏风格的小组件右键 flyout（v1.20.0 / G4）。
//!
//! 这是一个**自绘分层窗口**：系统原生 `TrackPopupMenuEx` 只能给你一块方角、
//! 无图标、瞬间出现的旧式菜单，做不出任务栏 jump list 那种「圆角卡片 + 图标行 +
//! 淡入上滑」的观感，所以外观必须自己画。
//!
//! - 外观：8px 圆角、任务栏菜单同款浅/深中性色（v1.20.0 修正为 jump list 尺寸：
//!   36px 行高、16px 图标列、贴边极淡阴影）、1px 边框、hover 圆角高亮；
//! - 动画：180ms `ease-out-cubic` 从任务栏方向滑入 8px，收起 110ms 往任务栏方向
//!   滑回 + 淡出；帧在弹出 / 收起那次消息处理里**同步跑完**（见下），不依赖
//!   `WM_TIMER`，也不依赖消息泵「有空时」来推帧；
//! - 交互：鼠标 hover / 按下 / 点选，点菜单外、失焦、Esc、右键都关闭；
//! - 键盘：↑/↓ 跳过禁用项并循环，Enter/Space 选中，Home/End 到首尾。
//!
//! ## 为什么是**非模态**
//!
//! 第一版在 `WM_RBUTTONUP` 之后跑一个自建模态消息循环，真机验收时整个界面会卡住：
//! 任务栏宿主模式下小组件是 `Shell_TrayWnd` 的 child，Explorer 的 UI 线程在等我们
//! 处理完右键，而我们又在自己的处理里跑循环，两边互相拖。
//!
//! 现在菜单由 `WM_BARLINE_MENU` 这条**后续投递消息**创建、显示并跑完动画，右键那次
//! 消息早就已经返回给 Explorer 了，所以不存在互相等；选中结果用
//! `WM_BARLINE_MENU_DONE` 投递回小组件。
//!
//! ## 为什么动画是「同步跑完」而不是等计时器/消息泵
//!
//! v1.20.0 第五次修正的实证：静置态下 `SetTimer` + `WM_TIMER` 的首帧迟到
//! 0.6–1.2 秒（日志里首帧 `t` 直接是 1.000，180ms 动画整段被吃掉）；
//! 改成消息泵空闲时推帧（`PeekMessage` 取空 → 睡 8ms → 发 TICK）**仍然只有 2 帧 /
//! 670ms**——因为线程上还有 600ms 级的活（主题采样、心跳、`UpdateLayeredWindow`），
//! 只要帧是「靠别人来喊我」，就一定会被挤掉。
//!
//! 所以入场 / 收起各在自己的消息处理里跑一个**有硬上限**的同步帧循环：
//! 约 22 帧、180ms（入场）与约 13 帧、110ms（收起），每帧 `sleep(8ms)`。这段时间
//! 只占住我们自己的 UI 线程，Explorer 不在这条路径上等我们，因此不会复现第一版的
//! 死卡；而 180ms 的占用换来了「一定看得见、一定连续」的动画。
//!
//! ## 为什么是分层窗口
//!
//! Win11 的亚克力（Acrylic）对 `UpdateLayeredWindow` 分层窗口无效（ARCH H2），
//! 所以这里用「接近不透明的 Win11 菜单色 + 贴边轻阴影」模拟任务栏菜单的观感，
//! 而不是调用 DWM 的 Mica——Mica 在分层窗口上会直接失效，反而变成一块死黑。

use std::time::{Duration, Instant};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM,
};
use windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F;
use windows::Win32::Graphics::Direct2D::{ID2D1RenderTarget, D2D1_DRAW_TEXT_OPTIONS_CLIP};
use windows::Win32::Graphics::DirectWrite::{
    IDWriteFactory, IDWriteTextFormat, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT_NORMAL, DWRITE_MEASURING_MODE_NATURAL, DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_METRICS,
    DWRITE_WORD_WRAPPING_NO_WRAP,
};
use windows::Win32::Graphics::Gdi::{ValidateRect, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetFocus, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_END,
    VK_ESCAPE, VK_HOME, VK_RETURN, VK_SPACE, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetForegroundWindow, GetWindowLongPtrW,
    IsWindow, LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, UpdateLayeredWindow, CREATESTRUCTW, GWLP_USERDATA, HTCLIENT,
    HTTRANSPARENT,
    HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_SHOW, ULW_ALPHA, WA_INACTIVE,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCCREATE, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT,
    WM_RBUTTONDOWN, WM_RBUTTONUP, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_POPUP,
};

use crate::media::Rgb;
use crate::render::d2d::{d2d_rect, rounded, D2d, Frame, HdcBuf};
use crate::render::text::{
    FONT_FAMILY, FONT_FAMILY_FALLBACK, ICON_FONT, ICON_FONT_FALLBACK, LOCALE,
};
use crate::render::theme::Rgba;
use crate::taskbar::geometry::TaskbarGeometry;
use crate::ui::menu::{
    card_width, hit_test, next_enabled, place_menu, place_menu_at_cursor, MenuCommand, MenuItem,
    MenuMetrics, MenuOrigin, MenuStyle, Placement,
};

/// 窗口类名。
const CLASS_NAME: PCWSTR = w!("BarlineMenuFlyout");
/// 动画帧间隔（毫秒）。8ms ≈ 125fps，靠合成器自然合帧；再慢（16ms）在 180ms 里
/// 只剩 11 帧，滑入会看出台阶。
const FRAME_MS: u32 = 8;
/// 勾选态字形：Segoe Fluent Icons / MDL2 的 CheckMark（E73E）。
/// **不要**用 U+2713：这两个字体里没有该码位，会画成豆腐块（v1.20.0 真机验收问题）。
const ICON_CHECK: &str = "\u{E73E}";
/// 入场动画时长（毫秒）：滑入 8px，ease-out-cubic。
const ANIM_MS: f32 = 180.0;
/// 收起动画时长（毫秒）：快速淡出，比系统菜单略短，避免点完还挡着。
const CLOSE_MS: f32 = 110.0;
/// 第一帧的透明度。**不从 0 开始**：全透明的分层窗口在真机上会被 DWM 当成空窗口
/// 不合成，要等下一次输入才刷出来——表现为「右键没反应，鼠标一动菜单才瞬间出现」。
/// 所以第一帧就画成不透明，入场靠滑入 + 浅浅的透明度微调。
const ALPHA_OPEN: u8 = 255;

/// 一次弹出所需的全部状态。所有权归窗口过程，`WM_NCDESTROY` 里 `Box::from_raw` 释放。
struct PopupState {
    /// 工厂只需活到 `frame` / 文本格式建好；字段留着保证 COM 对象生命周期。
    _d2d: D2d,
    frame: Frame,
    buf: HdcBuf,
    items: Vec<MenuItem>,
    metrics: MenuMetrics,
    placement: Placement,
    hwnd: HWND,
    /// 结果投递目标（小组件窗口）。
    notify: HWND,
    dark: bool,
    accent: Rgb,
    normal: IDWriteTextFormat,
    icon: IDWriteTextFormat,
    hover: Option<usize>,
    pressed: Option<usize>,
    /// 按在菜单外面：松开时关闭（不把这次点击传给下层的其它程序）。
    press_outside: bool,
    /// 已在收尾：防止 `WM_ACTIVATE` 重入。
    closing: bool,
    /// 已经跑完入场：`open()` 收尾前收到的关闭消息一律忽略。
    ///
    /// v1.20.0 G5 第二版真机崩溃的根因就在这：窗口创建后、`begin()` 之前如果
    /// 同步收到一条「关」（旧版是 `WM_CAPTURECHANGED`），`finish` 会在窗口过程里
    /// `DestroyWindow` → `WM_NCDESTROY` 把状态 `Box` 释放掉，而 `open()` 手里还
    /// 攥着那个裸指针继续 `begin()` —— 直接 use-after-free，进程无声退出。
    ready: bool,
    start: Instant,
    anim_done: bool,
    /// 已跑过的动画帧数（诊断用：区分「计时器没跑」和「跑了但没合成」）。
    ticks: u32,
    current: (i32, i32),
    alpha: u8,
}

/// 一套中性色。只跟随应用明暗，不跟随壁纸——与 Win11 任务栏菜单一致。
#[derive(Debug, Clone, Copy)]
struct Palette {
    card: Rgba,
    border: Rgba,
    text: Rgba,
    /// 图标列比正文略淡一档，和 jump list 里的小图标观感一致。
    icon: Rgba,
    text_disabled: Rgba,
    hover: Rgba,
    separator: Rgba,
    shadow: Rgba,
}

impl Palette {
    fn for_dark(dark: bool) -> Self {
        if dark {
            Self {
                card: Rgba::new(32, 32, 32, 240),
                border: Rgba::new(255, 255, 255, 24),
                text: Rgba::new(255, 255, 255, 255),
                icon: Rgba::new(255, 255, 255, 220),
                text_disabled: Rgba::new(255, 255, 255, 112),
                hover: Rgba::new(255, 255, 255, 24),
                separator: Rgba::new(255, 255, 255, 18),
                shadow: Rgba::new(0, 0, 0, 255),
            }
        } else {
            Self {
                card: Rgba::new(245, 245, 245, 247),
                border: Rgba::new(0, 0, 0, 20),
                text: Rgba::new(26, 26, 26, 255),
                icon: Rgba::new(70, 70, 70, 255),
                text_disabled: Rgba::new(26, 26, 26, 105),
                hover: Rgba::new(0, 0, 0, 12),
                separator: Rgba::new(0, 0, 0, 16),
                shadow: Rgba::new(0, 0, 0, 255),
            }
        }
    }
}

impl PopupState {
    fn new(
        items: Vec<MenuItem>,
        style: MenuStyle,
        geom: &TaskbarGeometry,
        cursor: (i32, i32),
        notify: HWND,
        origin: MenuOrigin,
    ) -> windows::core::Result<Self> {
        let scale = crate::platform::dpi::scale_for(geom.dpi);
        let d2d = D2d::new()?;
        let normal = make_format(&d2d.dwrite, FONT_FAMILY, 14.0 * scale).or_else(|_| {
            make_format(&d2d.dwrite, FONT_FAMILY_FALLBACK, 14.0 * scale)
        })?;
        // 图标字体缺失时退回 Win10 的 MDL2，码位一致；不再保留第三套符号字体。
        let icon = make_format(&d2d.dwrite, ICON_FONT, 15.0 * scale)
            .or_else(|_| make_format(&d2d.dwrite, ICON_FONT_FALLBACK, 15.0 * scale))?;

        let labels: Vec<&str> = items.iter().map(|i| i.label.as_str()).collect();
        let measure = |s: &str| measure_text(&d2d.dwrite, &normal, s, scale);
        let card_w = card_width(&labels, &measure, scale);
        let metrics = MenuMetrics::new(card_w, scale);
        // 两种锚点：小组件贴任务栏四方位（系统原生手感）；托盘按「右下>右上>左下>
        // 左上」在右键点周围找空位（v1.20.0 / G5 真机验收要求）。
        let placement = match origin {
            MenuOrigin::Widget => place_menu(cursor, &metrics, geom),
            MenuOrigin::Tray => place_menu_at_cursor(cursor, &metrics, geom),
        };

        let w = metrics.window_w.round() as u32;
        let h = metrics.window_h.round() as u32;
        let frame = d2d.create_frame(w, h, geom.dpi as f32)?;
        let buf = HdcBuf::new(w, h)?;

        Ok(Self {
            _d2d: d2d,
            frame,
            buf,
            items,
            metrics,
            placement,
            hwnd: HWND::default(),
            notify,
            dark: style.dark,
            accent: style.accent,
            normal,
            icon,
            hover: None,
            pressed: None,
            press_outside: false,
            closing: false,
            ready: false,
            start: Instant::now(),
            anim_done: false,
            ticks: 0,
            current: placement.window,
            alpha: 0,
        })
    }

    fn palette(&self) -> Palette {
        Palette::for_dark(self.dark)
    }

    fn begin(&mut self) {
        self.start = Instant::now();
        self.anim_done = false;
        // 第一帧就是**不透明**的：分层窗口若先呈现一帧全透明内容，真机上会被当作
        // 空窗口延后合成（要等下一次输入才刷出来）。入场感由 8px 滑入提供。
        self.alpha = ALPHA_OPEN;
        self.current = self.target_offset_start();
        self.render();
        self.set_window_pos();
        self.present();
        // 第一帧提交后等 DWM 合成一次：分层窗口若在「还没被合成」时连续更新，
        // 部分机型上会把中间帧全丢掉，直到下一次输入才刷出来。
        // SAFETY: DwmFlush 无前置条件，最多等一帧（约 16ms），只在弹出时调一次。
        unsafe {
            let _ = windows::Win32::Graphics::Dwm::DwmFlush();
        }
        crate::log_debug!("菜单首帧已呈现：{}x{} @ ({}, {})", self.buf.width(), self.buf.height(), self.current.0, self.current.1);
        self.run_open_animation();
        // 入场跑完才算「可以关」：此后任何关闭消息都是安全的。
        self.ready = true;
    }

    /// 入场动画：**在本次消息处理里同步跑完**，约 180ms。
    ///
    /// 不交给计时器 / 消息泵的理由见文件头：真要命的问题是「帧要靠别人来喊」时，
    /// 线程上任何 600ms 级的活都会把帧挤掉，最后只剩首帧和尾帧两帧，看起来就是
    /// 「瞬间出现，然后等一下才跳到位」。
    fn run_open_animation(&mut self) {
        let mut frames = 0u32;
        let mut worst = 0u128;
        // 硬上限：任何情况下都不让 UI 线程被这条动画占住超过 3 倍时长。
        let guard = Duration::from_millis((ANIM_MS * 3.0) as u64);
        loop {
            let t0 = Instant::now();
            let done = self.step_open();
            worst = worst.max(t0.elapsed().as_millis());
            frames += 1;
            if done || self.start.elapsed() >= guard {
                break;
            }
            std::thread::sleep(Duration::from_millis(FRAME_MS as u64));
        }
        // 收尾一定落在终态（万一被 guard 提前打断）。
        self.current = self.placement.window;
        self.alpha = ALPHA_OPEN;
        self.set_window_pos();
        self.present();
        self.anim_done = true;
        crate::log_debug!(
            "菜单入场动画结束：{} 帧 / {}ms（单帧最慢 {}ms）",
            frames,
            self.start.elapsed().as_millis(),
            worst
        );
    }

    /// 收起动画：同步淡出，到点由调用方销毁窗口。
    fn run_close_animation(&mut self) {
        let mut frames = 0u32;
        let guard = Duration::from_millis((CLOSE_MS * 3.0) as u64);
        loop {
            let done = self.step_close();
            frames += 1;
            if done || self.start.elapsed() >= guard {
                break;
            }
            std::thread::sleep(Duration::from_millis(FRAME_MS as u64));
        }
        crate::log_debug!("菜单收起动画结束：{} 帧 / {}ms", frames, self.start.elapsed().as_millis());
    }

    fn target_offset_start(&self) -> (i32, i32) {
        (
            self.placement.window.0 + self.placement.slide.0,
            self.placement.window.1 + self.placement.slide.1,
        )
    }

    /// 入场的一帧；返回 true 表示已到终态。
    fn step_open(&mut self) -> bool {
        let t = (self.start.elapsed().as_secs_f32() * 1000.0 / ANIM_MS).clamp(0.0, 1.0);
        if self.ticks == 0 {
            crate::log_debug!("菜单动画首帧：t={:.3}", t);
        }
        self.ticks = self.ticks.saturating_add(1);
        let eased = ease_out_cubic(t);
        let inv = 1.0 - eased;
        self.current = (
            self.placement.window.0 + (self.placement.slide.0 as f32 * inv).round() as i32,
            self.placement.window.1 + (self.placement.slide.1 as f32 * inv).round() as i32,
        );
        // 每帧只调一次 `UpdateLayeredWindow`：它自带 `pptDst`，位置和内容一起提交。
        // 不要再叠一次 `SetWindowPos` 重新置顶——窗口已是 topmost，每帧重排 Z 序
        // 会把帧的成本翻倍，而真机上我们连 20ms 的余量都紧张。
        self.present();
        t >= 1.0
    }

    /// 收起的一帧：**向任务栏方向滑回 + 淡出**（与系统的下滑收起一致）。
    /// 返回 true 表示已经收完（全透明且回到起点）。
    fn step_close(&mut self) -> bool {
        let t = (self.start.elapsed().as_secs_f32() * 1000.0 / CLOSE_MS).clamp(0.0, 1.0);
        let eased = ease_out_cubic(t);
        self.alpha = ((1.0 - eased) * 255.0).round() as u8;
        // 反向滑回：入场是从 `window+slide` 滑到 `window`，收起就滑回去，
        // 视觉上就是「往任务栏方向沉下去」消失。
        let back = eased;
        self.current = (
            self.placement.window.0 + (self.placement.slide.0 as f32 * back).round() as i32,
            self.placement.window.1 + (self.placement.slide.1 as f32 * back).round() as i32,
        );
        // 同 `step_open`：一帧只提交一次，位置随 `pptDst` 一起走。
        self.present();
        t >= 1.0
    }

    fn set_window_pos(&self) {
        if self.hwnd.0.is_null() {
            return;
        }
        // SAFETY: hwnd 是本状态绑定的有效顶层窗口。
        //
        // 这里**带尺寸**、并且真的重新置顶（不传 SWP_NOZORDER）：早期版本只挪位置、
        // 不改 Z 序，真机上出现过分层窗口内容已经更新、却要等下一次输入才被 DWM
        // 合成出来的现象（「右键没反应，鼠标一动才出现」）。每帧一次完整的
        // SetWindowPos 会强制合成器刷新这一块。
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                self.current.0,
                self.current.1,
                self.buf.width() as i32,
                self.buf.height() as i32,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }

    fn present(&self) {
        if self.hwnd.0.is_null() {
            return;
        }
        let pos = POINT {
            x: self.current.0,
            y: self.current.1,
        };
        let size = SIZE {
            cx: self.buf.width() as i32,
            cy: self.buf.height() as i32,
        };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: self.alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        // SAFETY: hdc 是 HdcBuf 的内存 DC；pos/size/src/blend 都是栈上值，覆盖调用。
        let r = unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&pos),
                Some(&size),
                Some(self.buf.hdc()),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        };
        // 失败不致命（菜单仍可关闭），但这是「菜单不显示」的第一嫌疑，必须留痕。
        if let Err(e) = r {
            crate::log_debug!("菜单 UpdateLayeredWindow 失败：{e}");
        }
    }

    fn render(&mut self) {
        let rt = self.frame.rt.clone();
        // SAFETY: rt 是 self.frame 的渲染目标；Clear/BeginDraw/EndDraw 是同一线程调用。
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));
        }
        self.draw_shadow(&rt);
        self.draw_card(&rt);
        self.draw_separator(&rt);
        self.draw_items(&rt);
        // SAFETY: 与 BeginDraw 配对；错误只记日志，菜单仍可关闭。
        unsafe {
            if let Err(e) = rt.EndDraw(None, None) {
                crate::log_debug!("菜单 EndDraw 失败：{e}");
            }
        }
        if let Err(e) = self.buf.upload(&self.frame) {
            crate::log_debug!("菜单像素上传失败：{e}");
        }
    }

    fn draw_shadow(&mut self, rt: &ID2D1RenderTarget) {
        let pal = self.palette();
        let steps = 7;
        let scale = self.metrics.scale;
        // 与 Win11 原生 flyout 对齐：只留一圈很淡的贴边阴影（近边合计约 7% 黑），
        // 不再用大范围深色光晕。原生菜单的投影由 DWM 画，视觉上就是薄薄一层。
        for i in (0..steps).rev() {
            let t = i as f32 / (steps - 1) as f32;
            let grow = 1.0 * scale + (self.metrics.shadow - 1.0 * scale) * t;
            let alpha = (1.0 + 3.0 * (1.0 - t)) as u8;
            let color = Rgba::new(pal.shadow.r, pal.shadow.g, pal.shadow.b, alpha);
            let Ok(brush) = self.frame.brush(color) else {
                continue;
            };
            let card = self.metrics.card_rect();
            // SAFETY: 栈上圆角矩形，尺寸都在窗口内。
            unsafe {
                rt.FillRoundedRectangle(
                    &rounded(
                        card.0 - grow,
                        card.1 - grow,
                        card.2 + 2.0 * grow,
                        card.3 + 2.0 * grow,
                        self.metrics.radius + grow,
                    ),
                    &brush,
                );
            }
        }
    }

    fn draw_card(&mut self, rt: &ID2D1RenderTarget) {
        let pal = self.palette();
        let card = self.metrics.card_rect();
        let Ok(fill) = self.frame.brush(pal.card) else {
            return;
        };
        let Ok(border) = self.frame.brush(pal.border) else {
            return;
        };
        // SAFETY: 圆角矩形尺寸来自 metrics，落在帧内。
        unsafe {
            rt.FillRoundedRectangle(
                &rounded(card.0, card.1, card.2, card.3, self.metrics.radius),
                &fill,
            );
            rt.DrawRoundedRectangle(
                &rounded(card.0, card.1, card.2, card.3, self.metrics.radius),
                &border,
                1.0,
                None,
            );
        }
    }

    fn draw_separator(&mut self, rt: &ID2D1RenderTarget) {
        let pal = self.palette();
        let scale = self.metrics.scale;
        let x = self.metrics.shadow + self.metrics.pad_x;
        let w = self.metrics.card_w - 2.0 * self.metrics.pad_x;
        let y = self.metrics.shadow + self.metrics.sep_y;
        let Ok(brush) = self.frame.brush(pal.separator) else {
            return;
        };
        // SAFETY: 1px 线在卡片内。
        unsafe {
            rt.FillRectangle(&d2d_rect(x, y, w, 1.0 * scale), &brush);
        }
    }

    fn draw_items(&mut self, rt: &ID2D1RenderTarget) {
        let pal = self.palette();
        let card_x = self.metrics.shadow;
        let card_y = self.metrics.shadow;
        let scale = self.metrics.scale;

        if let Some(i) = self.hover {
            if let Some(item) = self.items.get(i) {
                if item.enabled {
                    let top = card_y + self.metrics.item_top(i);
                    let Ok(brush) = self.frame.brush(pal.hover) else {
                        return;
                    };
                    // SAFETY: hover 背景在卡片内，圆角 4。
                    unsafe {
                        rt.FillRoundedRectangle(
                            &rounded(
                                card_x + 4.0 * scale,
                                top + 2.0 * scale,
                                self.metrics.card_w - 8.0 * scale,
                                self.metrics.item_h - 4.0 * scale,
                                4.0 * scale,
                            ),
                            &brush,
                        );
                    }
                }
            }
        }

        for i in 0..self.items.len() {
            let enabled = self.items[i].enabled;
            let checked = self.items[i].checked;
            let label = self.items[i].label.clone();
            let glyph = self.items[i].glyph.clone();
            let top = card_y + self.metrics.item_top(i);
            let icon_x = card_x + self.metrics.pad_x;
            let text_x = card_x + self.metrics.text_x();
            let text_w = self.metrics.card_w - self.metrics.text_x() - self.metrics.pad_x;
            let color = if !enabled {
                pal.text_disabled
            } else {
                pal.text
            };

            // 图标列：勾选项画 ✓（强调色），其余画命令自己的图标（中性色）。
            // ✓ 必须用图标字体里的 CheckMark 码位（E73E）；U+2713 在这个字体里没有，
            // 会渲染成豆腐块——v1.20.0 真机验收抓到的就是这个。
            if checked {
                let check_color = if enabled {
                    Rgba::from_rgb(self.accent, 255)
                } else {
                    pal.text_disabled
                };
                self.draw_glyph(
                    rt,
                    ICON_CHECK,
                    (icon_x, top, self.metrics.icon_w, self.metrics.item_h),
                    check_color,
                );
            } else if !glyph.is_empty() {
                let icon_color = if enabled {
                    pal.icon
                } else {
                    pal.text_disabled
                };
                self.draw_glyph(
                    rt,
                    &glyph,
                    (icon_x, top, self.metrics.icon_w, self.metrics.item_h),
                    icon_color,
                );
            }

            self.draw_text(rt, &label, (text_x, top, text_w, self.metrics.item_h), color);
        }
    }

    fn draw_text(
        &mut self,
        rt: &ID2D1RenderTarget,
        text: &str,
        rect: (f32, f32, f32, f32),
        color: Rgba,
    ) {
        if text.is_empty() {
            return;
        }
        self.draw_with(rt, &self.normal.clone(), text, rect, color, false);
    }

    fn draw_glyph(
        &mut self,
        rt: &ID2D1RenderTarget,
        text: &str,
        rect: (f32, f32, f32, f32),
        color: Rgba,
    ) {
        self.draw_with(rt, &self.icon.clone(), text, rect, color, true);
    }

    fn draw_with(
        &mut self,
        rt: &ID2D1RenderTarget,
        format: &IDWriteTextFormat,
        text: &str,
        rect: (f32, f32, f32, f32),
        color: Rgba,
        centered: bool,
    ) {
        let Ok(brush) = self.frame.brush(color) else {
            return;
        };
        let utf16 = crate::platform::wide::to_utf16(text);
        let rect = d2d_rect(rect.0, rect.1, rect.2, rect.3);
        if centered {
            // SAFETY: 只改本格式对象的对齐方式；错误不致命。
            unsafe {
                let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
            }
        }
        // SAFETY: utf16 生命周期覆盖调用；format 由 self 持有；brush 由当前帧缓存持有。
        unsafe {
            rt.DrawText(
                &utf16,
                format,
                &rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }

    fn hit_at(&self, lparam: LPARAM) -> Option<usize> {
        let (x, y) = lparam_xy(lparam);
        let card_x = x - self.metrics.shadow as i32;
        let card_y = y - self.metrics.shadow as i32;
        hit_test(&self.metrics, &self.items, card_x as f32, card_y as f32)
    }

    fn on_mouse_move(&mut self, lparam: LPARAM) {
        if self.closing {
            return;
        }
        let hit = self.hit_at(lparam);
        if hit != self.hover {
            self.hover = hit;
            self.render();
            self.present();
        }
    }

    fn on_lbutton_down(&mut self, lparam: LPARAM) {
        if self.closing {
            return;
        }
        self.pressed = self.hit_at(lparam);
        self.press_outside = self.pressed.is_none();
        // 点在卡片外：立刻关掉，别让这次点击穿透到下面的程序。
        if self.press_outside {
            self.finish(None);
            return;
        }
        self.render();
        self.present();
    }

    fn on_lbutton_up(&mut self, lparam: LPARAM) {
        if self.closing {
            return;
        }
        let hit = self.hit_at(lparam);
        if let (Some(pressed), Some(hit)) = (self.pressed, hit) {
            if pressed == hit {
                if let Some(item) = self.items.get(hit) {
                    if item.enabled {
                        self.finish(Some(item.cmd));
                        return;
                    }
                }
            }
        }
        self.pressed = None;
        self.press_outside = false;
        self.render();
        self.present();
    }

    fn on_key(&mut self, vk: u16) {
        if self.closing {
            return;
        }
        match vk {
            v if v == VK_ESCAPE.0 => self.finish(None),
            v if v == VK_UP.0 => {
                self.hover = next_enabled(&self.items, self.hover, -1);
                self.render();
                self.present();
            }
            v if v == VK_DOWN.0 => {
                self.hover = next_enabled(&self.items, self.hover, 1);
                self.render();
                self.present();
            }
            v if v == VK_HOME.0 => {
                self.hover = next_enabled(&self.items, None, 1);
                self.render();
                self.present();
            }
            v if v == VK_END.0 => {
                self.hover = next_enabled(&self.items, None, -1);
                self.render();
                self.present();
            }
            v if v == VK_RETURN.0 || v == VK_SPACE.0 => {
                if let Some(i) = self.hover {
                    if let Some(item) = self.items.get(i) {
                        if item.enabled {
                            self.finish(Some(item.cmd));
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// 收起：**先把结果投递回小组件**，再同步跑一段淡出，最后销毁窗口。
    ///
    /// 命令绝不能被收起动画拖延——结果先发出去，动画再慢慢收。
    fn finish(&mut self, cmd: Option<MenuCommand>) {
        if self.closing || !self.ready {
            return;
        }
        self.closing = true;
        let id = cmd.map_or(0, |c| c.id());
        // SAFETY: notify 是小组件窗口，存活到本消息被处理；投递不阻塞。
        //
        // `lparam` 带上本窗口句柄：菜单被 App 直接销毁（连按右键换位置）时，
        // 旧菜单那条「已关闭」还会排在队列里，App 靠它对不上新句柄就整条忽略。
        unsafe {
            if !self.notify.0.is_null() {
                let _ = PostMessageW(
                    Some(self.notify),
                    crate::platform::wake::WM_BARLINE_MENU_DONE,
                    WPARAM(id),
                    LPARAM(self.hwnd.0 as isize),
                );
            }
        }
        // 退出程序不必再等淡出：窗口随进程一起消失，等反而让「退出」变慢。
        if self.hwnd.0.is_null() || cmd == Some(MenuCommand::Quit) {
            self.teardown();
            return;
        }
        self.start = Instant::now();
        self.run_close_animation();
        self.teardown();
    }

    /// 窗口相对卡片的矩形（窗口坐标）：阴影环在外，卡片在里。
    fn card_window_rect(&self) -> (i32, i32, i32, i32) {
        let shadow = self.metrics.shadow.round() as i32;
        (
            shadow,
            shadow,
            self.metrics.card_w.round() as i32,
            self.metrics.card_h.round() as i32,
        )
    }

    /// 该点（客户区坐标）是否落在卡片上。
    fn card_contains(&self, x: i32, y: i32) -> bool {
        let (cx, cy, cw, ch) = self.card_window_rect();
        x >= cx && y >= cy && x < cx + cw && y < cy + ch
    }

    /// 真正拆掉窗口。`finish` 里淡出走完就调它。
    fn teardown(&mut self) {
        // SAFETY: 窗口是我们自己创建的。本版不再 `SetCapture`，这里的
        // `ReleaseCapture` 只是兜底（没持有捕获时它是空操作）。
        unsafe {
            let _ = ReleaseCapture();
            if !self.hwnd.0.is_null() {
                let _ = DestroyWindow(self.hwnd);
                self.hwnd = HWND::default();
            }
        }
    }
}

/// 立刻拆掉一份菜单（**不跑动画**）：给「菜单开着时又右键换位置」用。
///
/// 能直接 `DestroyWindow` 是因为调用方是 App 的消息循环、和菜单窗口同线程，且不在
/// 菜单窗口的消息处理栈里，所以 `WM_NCDESTROY` 释放状态时栈上没人攥着指针。
pub(crate) fn close_now(hwnd: HWND) {
    if hwnd.0.is_null() {
        return;
    }
    // SAFETY: 句柄由 App 从 `open()` 的返回值保存；先确认还活着再销毁——菜单
    // 自己已经关掉、App 还没处理那条「已关闭」时就会走到这个 false。
    unsafe {
        if IsWindow(Some(hwnd)).as_bool() {
            let _ = DestroyWindow(hwnd);
        }
    }
}

/// 读 `LPARAM` 里的客户区坐标（等价 GET_X_LPARAM / GET_Y_LPARAM）。
fn lparam_xy(l: LPARAM) -> (i32, i32) {
    let x = (l.0 as u32 & 0xffff) as i16 as i32;
    let y = ((l.0 >> 16) as u32 & 0xffff) as i16 as i32;
    (x, y)
}

fn make_format(
    dwrite: &IDWriteFactory,
    family: PCWSTR,
    size: f32,
) -> windows::core::Result<IDWriteTextFormat> {
    // SAFETY: 字符串/枚举参数均来自静态常量；返回的格式由调用方持有。
    let format = unsafe {
        dwrite.CreateTextFormat(
            family,
            None,
            DWRITE_FONT_WEIGHT_NORMAL,
            DWRITE_FONT_STYLE_NORMAL,
            DWRITE_FONT_STRETCH_NORMAL,
            size,
            LOCALE,
        )?
    };
    // SAFETY: 设置的都是本格式对象的属性；错误不致命。
    unsafe {
        let _ = format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
        let _ = format.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
        let _ = format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
    }
    Ok(format)
}

fn measure_text(
    dwrite: &IDWriteFactory,
    format: &IDWriteTextFormat,
    text: &str,
    scale: f32,
) -> f32 {
    let utf16 = crate::platform::wide::to_utf16(text);
    // SAFETY: utf16 生命周期覆盖调用；format 由 PopupState 持有。
    let layout = unsafe { dwrite.CreateTextLayout(&utf16, format, 1000.0 * scale, 100.0 * scale) };
    let Ok(layout) = layout else {
        return 0.0;
    };
    let mut m = DWRITE_TEXT_METRICS::default();
    // SAFETY: m 是本地栈结构体，GetMetrics 只写出它。
    let _ = unsafe { layout.GetMetrics(&mut m) };
    if m.widthIncludingTrailingWhitespace.is_finite() {
        m.widthIncludingTrailingWhitespace
    } else {
        0.0
    }
}

fn ease_out_cubic(t: f32) -> f32 {
    let inv = 1.0 - t;
    1.0 - inv * inv * inv
}

/// 弹出菜单（非模态）：创建窗口、显示、跑完入场动画后**立即返回**。
///
/// 返回弹出窗口的句柄：App 存下来，用于「菜单开着时再右键 → 立刻关旧开新」。
/// 结果通过 [`crate::platform::wake::WM_BARLINE_MENU_DONE`] 投递给 `notify`
/// （小组件窗口），`wparam` 是 `MenuCommand::id`（取消为 0），`lparam` 是窗口句柄。
pub(crate) fn open(
    owner: HWND,
    notify: HWND,
    cursor: (i32, i32),
    items: Vec<MenuItem>,
    style: MenuStyle,
    geom: &TaskbarGeometry,
    origin: MenuOrigin,
) -> Option<HWND> {
    let hinstance = unsafe { windows::Win32::System::LibraryLoader::GetModuleHandleW(None) }
        .map(|h| HINSTANCE(h.0))
        .unwrap_or_default();
    // SAFETY: 只读系统光标资源，进程生命周期内始终有效。
    let arrow = unsafe { LoadCursorW(None, IDC_ARROW) }.ok();
    let class = WNDCLASSW {
        lpfnWndProc: Some(wndproc),
        hInstance: hinstance,
        hCursor: arrow.unwrap_or_default(),
        lpszClassName: CLASS_NAME,
        ..Default::default()
    };
    // SAFETY: 类名/过程/实例都是有效静态值；重复注册返回 0 不算错误。
    unsafe {
        RegisterClassW(&class);
    }

    let state = match PopupState::new(items, style, geom, cursor, notify, origin) {
        Ok(s) => s,
        Err(e) => {
            crate::log_err!("菜单资源创建失败：{e}");
            return None;
        }
    };
    let w = state.buf.width() as i32;
    let h = state.buf.height() as i32;
    let (x, y) = (
        state.placement.window.0 + state.placement.slide.0,
        state.placement.window.1 + state.placement.slide.1,
    );
    let state_ptr = Box::into_raw(Box::new(state));
    // SAFETY: 所有参数都是有效值；lpParam 传状态指针给 WM_NCCREATE。
    //
    // 创建时就用**最终尺寸 + 入场起点位置**，不要先建 1×1 再靠 UpdateLayeredWindow
    // 改大小：真机上那样会让第一帧的合成延后到下一次输入才出现。
    let hwnd = unsafe {
        CreateWindowExW(
            WINDOW_EX_STYLE(WS_EX_LAYERED.0 | WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0),
            CLASS_NAME,
            w!("曲栏菜单"),
            WINDOW_STYLE(WS_POPUP.0),
            x,
            y,
            w,
            h,
            Some(owner),
            None,
            Some(hinstance),
            Some(state_ptr as *const core::ffi::c_void),
        )
    };
    let Ok(hwnd) = hwnd else {
        // SAFETY: CreateWindow 失败时窗口过程不会接管指针。
        unsafe { drop(Box::from_raw(state_ptr)) };
        crate::log_err!("菜单窗口创建失败");
        return None;
    };

    // SAFETY: 指针在窗口销毁前一直有效。顺序很重要：先挂 hwnd、显示、抢焦点，
    // 最后才开动画——建 D2D 资源与抢前台都有开销，计时若从这之前开始，180ms
    // 动画会被吃掉，表现为「菜单直接跳到终态」。
    //
    // 这里**不调** `platform::force_foreground`：任务栏 child 模式下它收尾的
    // AttachThreadInput / 连续 SetWindowPos 会和 Explorer 互相等。右键刚落在我们
    // 的窗口上，进程本来就有前台权限，一次 SetForegroundWindow 足够。
    unsafe {
        (*state_ptr).hwnd = hwnd;
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = SetFocus(Some(hwnd));
        // 这里**绝对不要** `SetCapture`（v1.20.0 / G5 两个真机问题的同一个根因）：
        //
        // 1. 捕获会把整机鼠标消息都交给本窗口——菜单开着时任务栏的悬停高亮与点击
        //    全部失灵，用户必须先点一下把菜单关掉才能用任务栏。
        // 2. 托盘 / 任务栏上还开着 Explorer 自己的原生菜单时，抢它的捕获会让它当场
        //    抢回去，于是我们在 `SetCapture` 这一行**同步**收到 `WM_CAPTURECHANGED`
        //    → 关闭 → `DestroyWindow` → `WM_NCDESTROY` 释放状态 → 紧接着下面那句
        //    `begin()` 就在已释放的内存上跑，进程无声退出。
        //
        // 关闭改由 `WM_ACTIVATE`（失焦）+ `WM_NCHITTEST`（阴影环穿透）负责。
        (*state_ptr).begin();
    }
    // 抢前台没成功的话，Esc / ↑↓ 收不到键、「点别处关闭」也不会触发，得留痕。
    if unsafe { GetForegroundWindow() } != hwnd {
        crate::log_warn!("菜单未取得前台：Esc / 点别处关闭可能失效");
    }
    crate::log_info!("菜单弹出（非模态）：锚点=({}, {})", cursor.0, cursor.1);
    // `begin()` 里已经把 180ms 入场动画同步跑完，窗口此刻就在终态。
    // 结果由 WM_BARLINE_MENU_DONE 送回小组件，并带上本窗口句柄。
    Some(hwnd)
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // WM_NCCREATE：把 CREATESTRUCTW.lpCreateParams 里传进来的 Box 指针挂到窗口。
    if msg == WM_NCCREATE {
        let cs = &*(lparam.0 as *const CREATESTRUCTW);
        let ptr = cs.lpCreateParams as *mut PopupState;
        if !ptr.is_null() {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, ptr as isize);
                (*ptr).hwnd = hwnd;
            }
        }
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PopupState;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    match msg {
        WM_MOUSEMOVE => {
            unsafe {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                let _ = TrackMouseEvent(&mut tme);
                (*ptr).on_mouse_move(lparam);
            }
            LRESULT(0)
        }
        crate::ui::widget_wnd::WM_MOUSELEAVE => {
            unsafe {
                if (*ptr).hover.take().is_some() {
                    (*ptr).render();
                    (*ptr).present();
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            unsafe { (*ptr).on_lbutton_down(lparam) };
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            unsafe { (*ptr).on_lbutton_up(lparam) };
            LRESULT(0)
        }
        // 右键按下不动作，抬起就关（系统原生菜单同理）。
        //
        // 「在别处右键、菜单跟着换位置」不再由这里负责：本版不再 `SetCapture`，
        // 那次右键会正常投给小组件 / 托盘图标，由 App 关旧开新（见 `close_now`）。
        WM_RBUTTONDOWN => LRESULT(0),
        WM_RBUTTONUP => {
            unsafe { (*ptr).finish(None) };
            LRESULT(0)
        }
        WM_KEYDOWN => {
            unsafe { (*ptr).on_key(wparam.0 as u16) };
            LRESULT(0)
        }
        // 失焦 = 「用户点别处了」：关。这是**唯一的「点外面关闭」触发源**。
        //
        // 换成它是因为鼠标捕获会把整机鼠标都交给本窗口：任务栏的悬停高亮与点击
        // 全部失灵（v1.20.0 / G5 真机验收）；还会和 Explorer 自己的菜单抢捕获，
        // 对方抢回去时同步回一条 `WM_CAPTURECHANGED`，在 `open()` 收尾前就把窗口
        // 销毁掉，进程无声退出（同轮真机崩溃）。
        WM_ACTIVATE => {
            if (wparam.0 as u32 & 0xffff) as u16 == WA_INACTIVE as u16 {
                unsafe { (*ptr).finish(None) };
            }
            LRESULT(0)
        }
        // 阴影环（卡片外那 10px）不参与命中：返回 `HTTRANSPARENT`，点击直接落到
        // 下面的窗口（任务栏），于是卡片压着任务栏边缘时也能点任务栏图标。
        WM_NCHITTEST => {
            let (x, y) = lparam_xy(lparam);
            let (wx, wy) = unsafe { (*ptr).current };
            // SAFETY: 指针在窗口销毁前有效；只读两个 i32。
            let inside = unsafe { (*ptr).card_contains(x - wx, y - wy) };
            LRESULT(if inside { HTCLIENT as isize } else { HTTRANSPARENT as isize })
        }
        WM_PAINT => {
            // 分层窗口由 UpdateLayeredWindow 呈现，不参与 GDI 绘制；验证空区域防死循环。
            unsafe {
                let _ = ValidateRect(Some(hwnd), None);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_NCDESTROY => {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                drop(Box::from_raw(ptr));
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.20.0 / G4 修正：菜单必须是**非模态**的，不许在自己的窗口过程里跑
    /// `PeekMessage`/`GetMessage` 循环——那就是前两版卡住任务栏的原因。
    ///
    /// 第五次修正：帧既不能走 `SetTimer` / `WM_TIMER`（低优先级消息，实测迟到
    /// 0.6–1.2 秒），也不能靠消息泵空闲时来喊（实测仍只有 2 帧 / 670ms）。
    /// 唯一稳的做法是入场 / 收起都在自己的消息处理里**同步跑完**。
    #[test]
    fn menu_animates_synchronously_without_timer_or_pump() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        let code: String = head
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            code.contains("fn run_open_animation("),
            "入场动画必须自己逐帧跑完"
        );
        assert!(
            code.contains("fn run_close_animation("),
            "收起动画必须自己逐帧跑完"
        );
        assert!(
            code.contains("thread::sleep(Duration::from_millis(FRAME_MS"),
            "逐帧循环必须按 FRAME_MS 节流，否则会瞬间跳到终态"
        );
        assert!(!code.contains("SetTimer"), "不许再用 SetTimer 驱动动画");
        assert!(
            !code.contains("pump_frame"),
            "不许再依赖消息泵推帧：实测会被线程上其它长任务挤掉"
        );
        assert!(
            code.contains("WM_BARLINE_MENU_DONE"),
            "结果必须投递回小组件，而不是返回值"
        );
        assert!(!code.contains("GetMessageW"), "不许在菜单里跑阻塞消息循环");
        assert!(!code.contains("PeekMessageW"), "不许在菜单里跑自建消息循环");
    }

    /// 关闭语义：失焦就关、右键就关。
    ///
    /// **不再有 `WM_CAPTURECHANGED`**（v1.20.0 / G5 第三版）：菜单不抢捕获了。
    #[test]
    fn menu_closes_on_focus_loss_and_right_click() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        for need in ["WM_ACTIVATE", "WM_RBUTTONUP"] {
            assert!(head.contains(need), "缺少关闭路径：{need}");
        }
    }

    /// **v1.20.0（G5）真机两个问题的同一个根因**：菜单绝不能 `SetCapture`。
    ///
    /// 捕获把整机鼠标消息都交给菜单窗口 → 菜单开着时任务栏的悬停与点击全部失灵
    /// （「任务栏被锁定了」）；抢走 Explorer 原生菜单的捕获时，对方当场抢回来，
    /// 我们在 `SetCapture` 那一行同步收到 `WM_CAPTURECHANGED` → 关窗 → 释放状态，
    /// 而 `open()` 手里还攥着裸指针继续 `begin()`，进程无声退出。
    ///
    /// 所以：不许 `SetCapture`；关闭靠 `WM_ACTIVATE`；阴影环用 `HTTRANSPARENT`
    /// 让点击穿到任务栏；`finish` 必须等入场跑完才认（`ready`）。
    #[test]
    fn menu_never_takes_mouse_capture_and_closes_by_activation() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        let code: String = head
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !code.contains("SetCapture"),
            "menu must never capture the mouse"
        );
        assert!(
            !code.contains("WM_CAPTURECHANGED"),
            "no capture means no capture-changed handler"
        );
        assert!(
            code.contains("WA_INACTIVE") && code.contains("WM_ACTIVATE"),
            "失去前台必须关"
        );
        assert!(
            code.contains("HTTRANSPARENT") && code.contains("WM_NCHITTEST"),
            "阴影环必须穿透，否则会挡住任务栏边缘"
        );
        assert!(
            code.contains("self.closing || !self.ready"),
            "入场没跑完之前不许接受关闭（否则 open() 会 use-after-free）"
        );
    }

    #[test]
    fn easing_starts_fast_and_ends_exactly() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        // 前 1/3 时间走完过半位移，才是「先快后慢」的观感。
        assert!(ease_out_cubic(1.0 / 3.0) > 0.6);
    }

    /// v2.3.0 字体统一：菜单正文 14px，图标 15px，图标只保留 Fluent → MDL2
    /// 两级回退，不再带第三套 `Segoe UI Symbol`。
    #[test]
    fn menu_type_and_icon_chain_are_fluent() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        assert!(head.contains("FONT_FAMILY, 14.0 * scale"), "菜单正文必须 14px");
        assert!(head.contains("ICON_FONT, 15.0 * scale"), "菜单图标必须 15px");
        assert!(
            head.contains("ICON_FONT_FALLBACK, 15.0 * scale"),
            "图标回退必须保持 15px"
        );
        assert!(
            !head.contains("Segoe UI Symbol"),
            "图标字体不允许第三级回退"
        );
    }

    /// v1.20.0 真机修正：勾选态必须用图标字体自带的 CheckMark 码位（E73E）。
    /// U+2713 在 Segoe Fluent Icons / Segoe MDL2 Assets 里都没有，会画成豆腐块。
    #[test]
    fn check_mark_uses_the_icon_font_codepoint() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        assert!(head.contains(r"\u{E73E}"), "勾选态必须用 E73E");
        assert!(!head.contains("\"✓\""), "不许用 U+2713 画勾（字体里没有）");
    }

    /// v1.20.0 真机修正：首帧不能是全透明的——全透明的分层窗口会被 DWM 当成
    /// 空窗口延后合成，表现成「右键没反应，鼠标一动菜单才瞬间出现」。
    /// 收起必须有淡出，且结果消息要先于动画发出。
    #[test]
    fn first_frame_is_opaque_and_close_hands_the_result_first() {
        let full = include_str!("flyout.rs");
        let head = &full[..full.find("#[cfg(test)]").expect("必须有测试模块")];
        assert!(
            head.contains("const ALPHA_OPEN: u8 = 255"),
            "首帧必须不透明"
        );
        assert!(head.contains("const CLOSE_MS"), "必须有收起动画时长");
        let finish = head
            .split("fn finish(")
            .nth(1)
            .and_then(|s| s.split("fn teardown(").next())
            .expect("必须是 finish 实现");
        let post = finish.find("PostMessageW").expect("finish 必须先投递结果");
        let fade = finish.find("self.start = Instant::now()").expect("要有淡出起点");
        assert!(post < fade, "结果消息必须早于收起动画，命令不能被动画拖延");
        assert!(
            head.contains("fn teardown("),
            "收起动画结束后必须有独立的销毁函数"
        );
    }
}
