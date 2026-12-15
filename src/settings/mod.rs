//! 设置页（`ARCHITECTURE.md` §13 / T13）。
//!
//! 结构：
//! ```text
//! mod.rs     设置窗口（Fluent 标题栏 / Mica / 圆角）+ SettingsService 句柄
//! webview.rs WebView2 环境 + controller + 消息回调（全异步，不堵消息泵）
//! bridge.rs  JSON 双向协议 + 配置白名单写入
//! assets.rs  内嵌的 index.html（include_str!，便携版单 exe）
//! ```
//!
//! ## 内存纪律
//!
//! 关窗 = `DestroyWindow` + drop WebView2（不是 Hide）：开关多次不增长。
//!
//! 实测（release，本机 2560×1440 / Win11）：
//! * 小组件常驻：9MB 私有 / 36MB 工作集；
//! * 设置页打开：整棵树（宿主 + 浏览器 + GPU + 渲染 + 工具进程）约 257MB 私有；
//! * 关窗后：宿主进程保留约 34MB（WebView2 运行时的一次性占用，基线版本一致），
//!   浏览器/GPU/渲染进程全部退出。
//!
//! 所以不做「隐藏窗口 + 挂起页面」的复用：那样会常驻 ~244MB 换 0.6s 打开速度，
//! 对常驻托盘的小组件不划算。

pub mod assets;
pub mod bridge;
pub mod webview;

use std::sync::atomic::{AtomicBool, Ordering};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, DeleteObject, FillRect, HDC, HGDIOBJ};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, GetWindowLongPtrW,
    GetWindowRect, IsIconic, IsWindow, IsZoomed, LoadIconW, RegisterClassW, SendMessageW,
    SetWindowLongPtrW, ShowWindow, GWLP_USERDATA, HTCAPTION, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, MINMAXINFO, NCCALCSIZE_PARAMS,
    SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SW_SHOW, WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_GETMINMAXINFO,
    WM_NCCALCSIZE, WM_NCHITTEST, WM_NCLBUTTONDOWN, WM_SIZE, WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

use crate::event::AppEvent;
use crate::platform::wake::EventSink;

/// 设置窗口类名。
pub const SETTINGS_CLASS: PCWSTR = w!("BarlineSettingsWnd");

/// 当前设置窗口该用的底色（浅色 / 深色）。
///
/// 只给 `WM_ERASEBKGND` 用：窗口出现时 WebView2 还没建好，这里把客户区涂成
/// 页面底色，避免闪一帧系统白。窗口只有一个，用静态量最省事。
static DARK: AtomicBool = AtomicBool::new(false);

/// 「窗口已存在」时该用哪个 `ShowWindow` 命令把它呈现给用户（v1.2.1 / G2 问题 4）。
///
/// 抽成枚举 + 纯函数 [`reveal_action`] 的唯一理由是**可测**：Win32 没法单测，
/// 但"最小化 vs 未最小化该调什么"这个决策可以。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reveal {
    /// 窗口被最小化（在任务栏里躺着）→ 必须 `SW_RESTORE` 才会还原
    Restore,
    /// 窗口正常但被别的窗口盖住 → `SW_SHOW` + 抢前台即可
    Show,
}

/// 决策：窗口最小化了吗？→ 该还原还是只显示。
///
/// **这是本模块唯一的判定逻辑**，真实调用点（[`SettingsService::open`]）必须用它，
/// 不允许再写一份 `if iconic { ... } else { ... }` 的并行分支。
///
/// 为什么重要：`SW_SHOW` 对一个**最小化**窗口是 no-op（不会 un-minimize），
/// 用户点「设置」看到的是"窗口还在任务栏躺着、什么也没发生"。
pub fn reveal_action(iconic: bool) -> Reveal {
    if iconic {
        Reveal::Restore
    } else {
        Reveal::Show
    }
}

/// DwmSetWindowAttribute 的属性号。
///
/// **windows crate 里这几个常量没有具名导出**（38/33/20 是新版 Windows 才加的），
/// 所以直接传字面量：`DWMWA_SYSTEMBACKDROP_TYPE` = 38、`DWMWA_WINDOW_CORNER_PREFERENCE` = 33、
/// `DWMWA_USE_IMMERSIVE_DARK_MODE` = 20。
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
/// `DWMSBT_MAINWINDOW`（Mica）。
const DWMSBT_MAINWINDOW: u32 = 2;
/// `DWMWCP_ROUND`。
const DWMWCP_ROUND: u32 = 2;

/// 默认窗口尺寸（逻辑像素，96 DPI 基准）。
const DEFAULT_SIZE: (i32, i32) = (880, 620);
/// 最小窗口尺寸（逻辑像素）——低于这个尺寸，左栏 + 内容区就挤不下了。
pub const MIN_SIZE: (i32, i32) = (720, 520);
/// 缩放边框最窄 4 物理像素（高 DPI 下按系统边框走）。
const MIN_RESIZE_BORDER: i32 = 4;

/// 逻辑像素 → 物理像素（`ptMinTrackSize` 与命中测试都用物理像素）。
fn scale_for_dpi(v: i32, dpi: u32) -> i32 {
    if dpi == 0 {
        v
    } else {
        (v as i64 * dpi as i64 / 96) as i32
    }
}

/// 可拖拽缩放边框的宽度（物理像素）。
fn resize_border(dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    // SAFETY: 两个 system-metric 查询都是纯读取。
    let frame = unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) };
    let pad = unsafe { GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
    (frame + pad).max(MIN_RESIZE_BORDER)
}

/// 命中测试（纯函数，便于单测）：返回 `HT*` 常量。
///
/// 去掉非客户区后，系统的缩放边框也跟着没了；这里按边带把四边与四角
/// 重新映射回 `HTLEFT` 等，鼠标才能拖动窗口边缘缩放。最大化时整窗不可缩放。
///
/// **标题栏不在这里返回 `HTCAPTION`**：WebView2 子窗口覆盖整个客户区，
/// 实测父窗口收不到标题栏的命中测试；拖动改由页面 mousedown → Rust
/// `begin_drag()`（`WM_NCLBUTTONDOWN / HTCAPTION`）触发，见 `begin_drag`。
pub fn hit_test(x: i32, y: i32, rect: RECT, border: i32, maximized: bool) -> u32 {
    if maximized {
        return HTCLIENT;
    }
    let left = x < rect.left + border;
    let right = x >= rect.right - border;
    let top = y < rect.top + border;
    let bottom = y >= rect.bottom - border;
    match (left, right, top, bottom) {
        (true, _, true, _) => HTTOPLEFT,
        (_, true, true, _) => HTTOPRIGHT,
        (true, _, _, true) => HTBOTTOMLEFT,
        (_, true, _, true) => HTBOTTOMRIGHT,
        (true, _, _, _) => HTLEFT,
        (_, true, _, _) => HTRIGHT,
        (_, _, true, _) => HTTOP,
        (_, _, _, true) => HTBOTTOM,
        _ => HTCLIENT,
    }
}

/// 页面缩放热区名 → `HT*` 命中码（纯函数，便于单测）。
///
/// 页面只能发这八个名字（四边 + 四角），其余一律丢弃。白名单化是必要的：
/// 这个值最终进 `WM_NCLBUTTONDOWN` 的 `wParam`，不能让页面自行指定命中码。
pub fn resize_hit(edge: &str) -> Option<u32> {
    Some(match edge {
        "left" => HTLEFT,
        "right" => HTRIGHT,
        "top" => HTTOP,
        "bottom" => HTBOTTOM,
        "top-left" => HTTOPLEFT,
        "top-right" => HTTOPRIGHT,
        "bottom-left" => HTBOTTOMLEFT,
        "bottom-right" => HTBOTTOMRIGHT,
        _ => return None,
    })
}

/// 设置页服务。
pub struct SettingsService {
    hwnd: Option<HWND>,
    slot: webview::Slot,
    /// 最近一次推给页面的状态（窗口重建后补推）
    last_state: Option<String>,
    /// 最近一次通知给页面的最大化状态（避免每次 `WM_SIZE` 都推）。
    last_maximized: Option<bool>,
}

impl SettingsService {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            slot: webview::slot(),
            last_state: None,
            last_maximized: None,
        }
    }

    pub fn hwnd(&self) -> Option<HWND> {
        self.hwnd
    }

    /// 打开（或前置）设置窗口。
    pub fn open(
        &mut self,
        hinstance: HINSTANCE,
        sink: EventSink<AppEvent>,
        state_json: String,
        dark: bool,
    ) {
        if let Some(h) = self.hwnd {
            if unsafe_is_window(h) {
                // 已经开着：只前置。
                //
                // v1.2.1（G2 问题 4）：`SW_SHOW` 对**最小化**窗口是 no-op（不会还原），
                // 用户点了「设置」看到的却是"窗口还躺在任务栏里"。所以先问一句
                // `IsIconic`，最小化时改用 `SW_RESTORE`；还原后系统会派发一条
                // `WM_SIZE`（带真实尺寸），WebView2 的 bounds 由 `on_settings_resize`
                // → `resize` 自动跟上，这里不需要额外处理。
                let iconic = unsafe_is_iconic(h);
                let reveal = reveal_action(iconic);
                // SAFETY: h 是有效的设置窗口。
                unsafe {
                    let _ = match reveal {
                        Reveal::Restore => ShowWindow(h, SW_RESTORE),
                        Reveal::Show => ShowWindow(h, SW_SHOW),
                    };
                }
                if iconic {
                    crate::log_debug!("设置窗口处于最小化，已用 SW_RESTORE 还原");
                }
                crate::platform::force_foreground(h);
                self.push(&state_json);
                return;
            }
        }
        self.last_state = Some(state_json.clone());

        let class = SETTINGS_CLASS;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(settings_proc),
            hInstance: hinstance,
            lpszClassName: class,
            // SAFETY: 取 exe 里的图标资源，进程存活期间有效。
            // v1.14.0：按**应用**明暗选字形（1 = 深色字形 / 2 = 浅色字形）——
            // 设置窗口是 Mica 标题栏，跟随 `AppsUseLightTheme` 而不是任务栏。
            hIcon: unsafe {
                LoadIconW(
                    Some(hinstance),
                    PCWSTR(
                        crate::ui::tray::icon_id_for(crate::platform::system_app_theme_dark())
                            as *const u16,
                    ),
                )
            }
            .unwrap_or_default(),
            ..Default::default()
        };
        // SAFETY: wc 是本地栈结构体、字段已填全；重复注册返回 0 不视为错误。
        unsafe {
            RegisterClassW(&wc);
        }

        let (w, h) = DEFAULT_SIZE;
        let (x, y) = centered(w, h);
        // SAFETY: 类已注册；父窗口 None = 顶层窗口；尺寸与位置都是有限值。
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class,
                w!("曲栏 Barline"),
                WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0),
                x,
                y,
                w,
                h,
                None,
                None,
                Some(hinstance),
                None,
            )
        };
        let Ok(hwnd) = hwnd else {
            crate::log_err!("设置窗口创建失败");
            return;
        };
        self.hwnd = Some(hwnd);

        // Fluent 观感：Mica 背景 + 圆角 + 跟随系统明暗
        apply_fluent(hwnd, dark);

        // 立刻显示窗口（点击即响应），背景由 WM_ERASEBKGND 涂成页面底色，
        // WebView2 首帧到来前不会再闪一帧系统白。
        DARK.store(dark, Ordering::Relaxed);
        // SAFETY: hwnd 刚创建且有效；SW_SHOW 只改可见性。
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        // 用户可能正在别的程序里操作：用 attach 线程输入队列的办法抢前台
        crate::platform::force_foreground(hwnd);

        // 异步建 WebView2（不阻塞消息泵）
        let html = assets::index_html();
        webview::create(hwnd, html, sink, self.slot.clone(), dark);
        crate::log_info!("设置窗口已创建（{}×{}），正在初始化 WebView2", w, h);
    }

    /// 同步原生窗口明暗（DWM 边框 / 深色 Mica）。
    ///
    /// 页面里的 CSS 由 `data-theme` 自己切换；这里只负责窗口外壳，
    /// 两者必须同源，否则浅色页面会拖一条深色边框。`Follow` 由调用方
    /// 先解析成实际明暗（见 `UiTheme::is_dark`）。
    pub fn set_dark_mode(&self, dark: bool) {
        if let Some(h) = self.hwnd {
            if unsafe_is_window(h) {
                apply_fluent(h, dark);
            }
        }
        if let Some(wv) = self.slot.borrow().as_ref() {
            wv.set_background(dark);
        }
    }

    /// 关窗（销毁窗口 + 释放 WebView2）。
    ///
    /// 幂等：`WM_CLOSE` 与 `WM_DESTROY` 都会调进来，只有第一次真正做事。
    ///
    /// **顺序是 QA-M4 缺陷 #2 的修复点**：必须**先**释放 WebView2（slot → None，
    /// 触发 `SettingsWebView::drop`：摘事件 → `controller.Close()` → 释放
    /// webview/env），**再** `DestroyWindow`。旧实现反过来——父窗口先于
    /// controller 消失，WebView2 的宿主侧关联资源回收不掉，实测私有内存恒定
    /// 停留在 ~44MB 不回落（3 轮开关无增长但不回落）。
    pub fn close(&mut self) {
        // 第一步：无条件先放掉 WebView2（borrow_mut 置 None 是幂等的）。
        *self.slot.borrow_mut() = None;
        // 第二步：销毁窗口。hwnd 已被 take，WM_DESTROY 里的二次 close() 走
        // `hwnd == None` 分支直接返回，不会递归 DestroyWindow。
        let Some(h) = self.hwnd.take() else {
            return;
        };
        if unsafe_is_window(h) {
            // SAFETY: h 有效且尚未开始销毁；WM_DESTROY 由本次调用同步触发。
            unsafe {
                let _ = DestroyWindow(h);
            }
        }
        crate::log_info!("设置窗口已关闭，WebView2 已释放");
    }

    /// 最小化（自绘标题栏的「—」按钮）。
    pub fn minimize(&self) {
        if let Some(h) = self.hwnd {
            // SAFETY: h 是有效的设置窗口。
            unsafe {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
        }
    }

    /// 最大化 / 还原（自绘标题栏的方框按钮）。
    pub fn toggle_maximize(&self) {
        if let Some(h) = self.hwnd {
            // SAFETY: h 有效；IsZoomed 只返回真假。
            let zoomed = unsafe { IsZoomed(h).as_bool() };
            // SAFETY: 同上。
            unsafe {
                let _ = ShowWindow(h, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
            }
        }
    }

    /// 启动系统原生标题栏拖拽（页面在标题栏 mousedown 时调用）。
    ///
    /// 为什么不在 `WM_NCHITTEST` 里返回 `HTCAPTION`：WebView2 子窗口覆盖整个
    /// 客户区，实测父窗口收不到标题栏的命中测试。页面 mousedown 一定能收到，
    /// 这里转成 `WM_NCLBUTTONDOWN / HTCAPTION`，拖动、Aero Snap、双击最大化
    /// 全部由系统原生移动循环处理。
    pub fn begin_drag(&self) {
        if let Some(h) = self.hwnd {
            // SAFETY: h 是有效的设置窗口；ReleaseCapture 失败也无害。
            unsafe {
                let _ = ReleaseCapture();
                SendMessageW(
                    h,
                    WM_NCLBUTTONDOWN,
                    Some(WPARAM(HTCAPTION as usize)),
                    Some(LPARAM(0)),
                );
            }
        }
    }

    /// 启动系统原生边框缩放（页面在八块缩放热区 mousedown 时调用）。
    ///
    /// 与 [`Self::begin_drag`] 同一条路：WebView2 子窗口覆盖整个客户区，
    /// 父窗口的 `WM_NCHITTEST` 收不到边缘命中，所以这里把页面的按下转成
    /// `WM_NCLBUTTONDOWN / HTLEFT…`，拖边缩放、Aero Snap 全由系统的原生
    /// 缩放循环处理。
    ///
    /// 命中点用**当前光标**位置而不是 `(0, 0)`：多显示器下坐标可能为负，
    /// 必须按 `lParam` 的有符号约定（低 16 位 x / 高 16 位 y）打包。
    pub fn begin_resize(&self, edge: &str) {
        let Some(hit) = resize_hit(edge) else {
            crate::log_debug!("设置页上报了未知的缩放方向：{edge}");
            return;
        };
        let Some(h) = self.hwnd else {
            return;
        };
        // 最大化态不可拖边：页面已隐藏热区，这里再兜一道。
        // SAFETY: 两个查询都只读。
        if !unsafe_is_window(h) || unsafe { IsZoomed(h).as_bool() } {
            return;
        }
        let mut pt = POINT::default();
        // SAFETY: pt 是本地栈变量；GetCursorPos 只写它，ReleaseCapture 失败也无害。
        unsafe {
            let _ = GetCursorPos(&mut pt);
        }
        let x = pt.x as i16 as u16 as usize;
        let y = pt.y as i16 as u16 as usize;
        // SAFETY: h 是有效窗口；wParam 只取白名单里的 HT*，lParam 是屏幕坐标。
        unsafe {
            let _ = ReleaseCapture();
            SendMessageW(
                h,
                WM_NCLBUTTONDOWN,
                Some(WPARAM(hit as usize)),
                Some(LPARAM(((y << 16) | x) as isize)),
            );
        }
    }

    /// 推一条 JSON 给页面（没开就记下来，下次打开补推）。
    pub fn push(&mut self, json: &str) {
        self.last_state = Some(json.to_string());
        if let Some(wv) = self.slot.borrow().as_ref() {
            wv.post(json);
        }
    }

    /// 推一条**一次性**消息给页面（v1.8.0 / R2）：只发出去，**不碰 `last_state`**。
    ///
    /// 为什么不能复用 [`Self::push`]：`push` 会把 `last_state` 覆写成刚推的内容。
    /// 拿它推 `cacheStats`，下一次窗口重建时 [`Self::push_last`] 补推的就是
    /// `cacheStats` 而不是 `state` → 页面收不到配置，**所有控件空白**。
    /// 而且这个缺陷只在「关掉设置窗口再打开」时复现（开着窗测永远全绿）。
    ///
    /// 语义上也有区别：`state` 是「配方的全量快照」，必须缓存重推；
    /// `cacheStats` 是「一次点查的结果」，重推会让扫描次数飘（A5 的数次会飘）。
    pub fn post(&mut self, json: &str) {
        if let Some(wv) = self.slot.borrow().as_ref() {
            wv.post(json);
        }
    }

    /// 把最近一次状态重推（WebView2 就绪时用）。
    pub fn push_last(&self) {
        if let (Some(json), Some(wv)) = (self.last_state.as_ref(), self.slot.borrow().as_ref()) {
            wv.post(json);
        }
    }

    /// 窗口尺寸变化 → 同步 WebView2 的 bounds。
    ///
    /// v1.2.1（G2 问题 4）：加了一道 `0×0` 守卫。最小化时系统会派发
    /// `WM_SIZE(SIZE_MINIMIZED)`，`GetClientRect` 拿到的是 `0×0`——直接传给
    /// `set_bounds` 会让 WebView2 白做一次"缩到零再长回来"的布局。还原时
    /// 系统会再派发一条带真实尺寸的 `WM_SIZE`，所以这里直接跳过没有副作用。
    pub fn resize(&mut self, hwnd: HWND) {
        let mut rc = RECT::default();
        // SAFETY: hwnd 有效；rc 是本地栈结构体。
        unsafe {
            let _ = GetClientRect(hwnd, &mut rc);
        }
        let (w, h) = (rc.right - rc.left, rc.bottom - rc.top);

        // 最大化状态变化 → 通知页面切换「最大化 / 还原」图标。
        // 只在 WebView2 已就绪时记录，否则会把 false 记下来、页面永远收不到。
        let maximized = unsafe { IsZoomed(hwnd).as_bool() };
        if self.last_maximized != Some(maximized) && self.slot.borrow().is_some() {
            self.last_maximized = Some(maximized);
            let json = crate::settings::bridge::window_state_json(maximized);
            if let Some(wv) = self.slot.borrow().as_ref() {
                wv.post(&json);
            }
        }

        if w <= 0 || h <= 0 {
            // 最小化 / 尚未完成布局：不把 0×0 传给 WebView2
            return;
        }
        if let Some(wv) = self.slot.borrow().as_ref() {
            wv.set_bounds(0, 0, w, h);
        }
    }

    /// WebView2 就绪：设 bounds + 聚焦 + 补推状态。
    pub fn on_webview_ready(&mut self) {
        // WebView2 刚就绪：强迫下一次 resize 重新推一次最大化状态
        // （此前槽为空，`resize` 里的状态变化被跳过了）。
        self.last_maximized = None;
        if let Some(h) = self.hwnd {
            self.resize(h);
            if let Some(wv) = self.slot.borrow().as_ref() {
                wv.focus();
            }
        }
        self.push_last();
    }
}

impl Default for SettingsService {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SettingsService {
    fn drop(&mut self) {
        self.close();
    }
}

/// 设置窗口过程：只做尺寸同步与关闭。
unsafe extern "system" fn settings_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                // SAFETY: HWND 有效；DPI 查询只读。
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                let dpi = if dpi == 0 { 96 } else { dpi };
                // SAFETY: mmi 指向系统提供的 MINMAXINFO，调用期间有效。
                unsafe {
                    (*mmi).ptMinTrackSize.x = scale_for_dpi(MIN_SIZE.0, dpi);
                    (*mmi).ptMinTrackSize.y = scale_for_dpi(MIN_SIZE.1, dpi);
                }
            }
            LRESULT(0)
        }
        WM_NCCALCSIZE => {
            // 去掉原生标题栏：客户端覆盖整个窗口矩形。最大化时按系统边框向内缩，
            // 否则内容会盖住任务栏、窗口边缘也会被裁掉。
            // SAFETY: IsZoomed / GetDpiForWindow 都是只读查询。
            let maximized = unsafe { IsZoomed(hwnd).as_bool() };
            if wparam.0 != 0 && maximized {
                // SAFETY: 同上。
                let dpi = unsafe { GetDpiForWindow(hwnd) };
                let dpi = if dpi == 0 { 96 } else { dpi };
                // SAFETY: 两个 system-metric 查询都是纯读取。
                let pad_x = unsafe { GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi) }
                    + unsafe { GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
                let pad_y = unsafe { GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) }
                    + unsafe { GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi) };
                let params = lparam.0 as *mut NCCALCSIZE_PARAMS;
                if !params.is_null() {
                    // SAFETY: params 指向系统提供的 NCCALCSIZE_PARAMS。
                    unsafe {
                        let r = &mut (*params).rgrc[0];
                        r.left += pad_x;
                        r.right -= pad_x;
                        r.top += pad_y;
                        r.bottom -= pad_y;
                    }
                }
            }
            // 返回 0：客户端区域已由本分支决定（不再走 DefWindowProc 的默认边框）。
            LRESULT(0)
        }
        WM_NCHITTEST => {
            let mut rect = RECT::default();
            // SAFETY: hwnd 有效；rect 是本地栈结构体。
            unsafe {
                let _ = GetWindowRect(hwnd, &mut rect);
            }
            // lParam 的低 16 位 / 高 16 位是屏幕坐标（有符号）。
            let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
            // SAFETY: 两个查询都是只读。
            let dpi = unsafe { GetDpiForWindow(hwnd) };
            let maximized = unsafe { IsZoomed(hwnd).as_bool() };
            // 标题栏返回 HTCLIENT：WebView2 子窗口覆盖整个客户区，页面的
            // mousedown 才能收到，再由 begin_drag() 走原生拖动。
            LRESULT(hit_test(x, y, rect, resize_border(dpi), maximized) as isize)
        }
        WM_SIZE => {
            let app = app_ptr(hwnd);
            if !app.is_null() {
                // SAFETY: 本函数在 UI 线程执行；app 由 App::bootstrap 的 Box 持有。
                unsafe { (*app).on_settings_resize(hwnd) };
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => {
            // WebView2 首帧前用页面底色擦背景（否则先露出系统白）。
            let (r, g, b) = webview::page_background(DARK.load(Ordering::Relaxed));
            let color = COLORREF(r as u32 | ((g as u32) << 8) | ((b as u32) << 16));
            // SAFETY: hdc 由系统传入；rc/brush 都是本地值，用完立刻删除。
            unsafe {
                let brush = CreateSolidBrush(color);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                FillRect(HDC(wparam.0 as *mut core::ffi::c_void), &rc, brush);
                let _ = DeleteObject(HGDIOBJ(brush.0));
            }
            LRESULT(1)
        }
        WM_CLOSE => {
            // 「关闭」= 销毁窗口（释放 WebView2），进程继续跑小组件
            let app = app_ptr(hwnd);
            if !app.is_null() {
                // SAFETY: 同上。
                unsafe { (*app).on_settings_close_request() };
            } else {
                // SAFETY: hwnd 有效。
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            let app = app_ptr(hwnd);
            if !app.is_null() {
                // SAFETY: 同上。
                unsafe { (*app).on_settings_destroyed() };
            }
            LRESULT(0)
        }
        _ => {
            // SAFETY: 未处理的消息交回系统。
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

fn app_ptr(hwnd: HWND) -> *mut crate::app::App {
    // SAFETY: 只读 GWLP_USERDATA 槽，不解引用空指针。
    unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut crate::app::App }
}

/// 把 App* 绑到设置窗口（App::bootstrap 里调用）。
pub fn bind_app(hwnd: HWND, app: *mut crate::app::App) {
    // SAFETY: hwnd 有效；只写一个指针值。
    unsafe {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, app as isize);
    }
}

fn unsafe_is_window(hwnd: HWND) -> bool {
    // SAFETY: IsWindow 对任意句柄都安全（只返回真假）。
    unsafe { IsWindow(Some(hwnd)).as_bool() }
}

/// 窗口是否处于最小化（在任务栏里）。
fn unsafe_is_iconic(hwnd: HWND) -> bool {
    // SAFETY: IsIconic 对任意句柄都安全（只返回真假）。
    unsafe { IsIconic(hwnd).as_bool() }
}

/// Mica + 圆角 + 明暗（失败不致命：老系统没有这些属性）。
fn apply_fluent(hwnd: HWND, dark: bool) {
    let backdrop = DWMSBT_MAINWINDOW;
    let corner = DWMWCP_ROUND;
    let dark_flag: i32 = if dark { 1 } else { 0 };
    // SAFETY: 四个调用都只读本地变量的地址；属性号与取值来自 DWMWA_* 文档。
    // 返回值在旧系统上可能是 E_INVALIDARG，忽略即可（窗口仍可用，只是没 Mica）。
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_SYSTEMBACKDROP_TYPE as i32),
            &backdrop as *const u32 as *const core::ffi::c_void,
            core::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_WINDOW_CORNER_PREFERENCE as i32),
            &corner as *const u32 as *const core::ffi::c_void,
            core::mem::size_of::<u32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(DWMWA_USE_IMMERSIVE_DARK_MODE as i32),
            &dark_flag as *const i32 as *const core::ffi::c_void,
            core::mem::size_of::<i32>() as u32,
        );
    }
}

/// 居中到主显示器。
fn centered(w: i32, h: i32) -> (i32, i32) {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    // SAFETY: 两个常量查询都是纯读取。
    let sw = unsafe { GetSystemMetrics(SM_CXSCREEN) };
    let sh = unsafe { GetSystemMetrics(SM_CYSCREEN) };
    ((sw - w) / 2, (sh - h) / 2)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.2.1（G2 问题 4）：最小化的设置窗口必须 `SW_RESTORE`——
    /// `SW_SHOW` 对最小化窗口是 no-op，用户会以为「点了设置没反应」。
    #[test]
    fn iconic_window_is_restored() {
        assert_eq!(reveal_action(true), Reveal::Restore);
    }

    /// 未最小化（只是被别的窗口盖住）→ `SW_SHOW` + 抢前台即可，不需要还原。
    #[test]
    fn visible_window_is_only_shown() {
        assert_eq!(reveal_action(false), Reveal::Show);
    }

    /// **v1.10.0 / G8-③（用户裁决 R3）**：设置窗口已经开着时，再请求打开
    /// **只前置、绝不建第二个窗口**。
    ///
    /// 为什么是源码结构断言而不是行为测试：`SettingsService::open` 需要
    /// `HINSTANCE` + 真窗口 + WebView2，单测里造不出来（同 `app.rs` 里
    /// `apply_fullscreen_occlusion` 的处理方式——那条也是盯委托出去的纯函数）。
    /// 「不开第二个窗口」的**唯一**机制是 `open()` 开头那个**提前 return**
    /// （`self.hwnd` 有效 → 还原/前置 + 补推 state → return），所以这里钉的是
    /// 结构本身：
    /// ① 复用分支必须存在，且**抢前台**（不是只 `SW_SHOW`，否则被别的窗口盖着
    ///    时用户会以为"点了没反应"）；
    /// ② 复用分支必须出现在 `CreateWindowExW` **之前**——只要它在前面，
    ///    "已经开着"的路径就不可能走到创建。
    #[test]
    fn second_open_reuses_the_existing_window() {
        const SRC: &str = include_str!("mod.rs");

        // 只在 `open()` 那一段里找（文件开头有 `use ... CreateWindowExW`、
        // 末尾有本用例自己的字面量，全文件 `find` 会找错地方）。
        // 下面的 needle 用 `concat!` 拼，避免"测试自己的字符串"被当成被测代码。
        let open = SRC.find("pub fn open(").expect("找不到 SettingsService::open");
        let seg = &SRC[open..];

        let reuse_needle = concat!("if let Some(h) = self.", "hwnd {");
        let create_needle = concat!("CreateWindow", "ExW(");

        let reuse = seg.find(reuse_needle).unwrap_or_else(|| {
            panic!("open() 里的复用分支不见了：「已开着 → 只前置」是 G8-③ R3 的唯一实现点")
        });
        let create = seg
            .find(create_needle)
            .expect("open() 里找不到创建窗口的调用");
        assert!(
            reuse < create,
            "复用分支必须在创建之前：否则第二次打开会建出第二个设置窗口"
        );

        // 复用分支里必须真的抢前台（R3 的原话是「置顶并聚焦」）
        let branch = &seg[reuse..create];
        assert!(
            branch.contains(concat!("force_foreground", "(h)")),
            "复用分支必须调用 force_foreground —— 只 ShowWindow 不会把窗口提到前台"
        );
        // 且必须把最新状态补推给页面（否则开关/配置停在旧值）
        assert!(
            branch.contains(concat!("self.", "push(&state_json)")),
            "复用分支必须补推最新 state，否则页面显示的是旧配置"
        );
    }

    /// **G1**：最小尺寸固定 720×520 逻辑像素，物理像素随 DPI 换算。
    #[test]
    fn min_size_scales_with_dpi() {
        assert_eq!(MIN_SIZE, (720, 520));
        assert_eq!(scale_for_dpi(720, 96), 720);
        assert_eq!(scale_for_dpi(720, 120), 900);
        assert_eq!(scale_for_dpi(520, 144), 780);
        assert_eq!(scale_for_dpi(520, 0), 520, "未知 DPI 按 96 处理");
    }

    /// **G1**：去掉非客户区后，四边 / 四角必须重新映射成可缩放区域。
    #[test]
    fn hit_test_maps_edges_and_corners_to_resize_codes() {
        let rect = RECT {
            left: 100,
            top: 50,
            right: 900,
            bottom: 650,
        };
        let b = 8;
        assert_eq!(hit_test(102, 52, rect, b, false), HTTOPLEFT);
        assert_eq!(hit_test(898, 52, rect, b, false), HTTOPRIGHT);
        assert_eq!(hit_test(102, 648, rect, b, false), HTBOTTOMLEFT);
        assert_eq!(hit_test(898, 648, rect, b, false), HTBOTTOMRIGHT);
        assert_eq!(hit_test(101, 300, rect, b, false), HTLEFT);
        assert_eq!(hit_test(899, 300, rect, b, false), HTRIGHT);
        assert_eq!(hit_test(500, 51, rect, b, false), HTTOP);
        assert_eq!(hit_test(500, 649, rect, b, false), HTBOTTOM);
        // 标题栏中部也返回 HTCLIENT：鼠标事件要交给 WebView2，再由页面触发拖动
        assert_eq!(hit_test(500, 60, rect, b, false), HTCLIENT);
        assert_eq!(hit_test(500, 300, rect, b, false), HTCLIENT);
        // 最大化时整窗不可拖边，否则会与系统最大化动画打架
        assert_eq!(hit_test(102, 52, rect, b, true), HTCLIENT);
    }

    /// **v2.4.0**：设置页八块缩放热区 → `HT*` 命中码的白名单。
    ///
    /// 这个值直接进 `WM_NCLBUTTONDOWN` 的 `wParam`，所以「页面发什么就转什么」
    /// 是不允许的；未知方向必须返回 `None`，由调用方丢弃。
    #[test]
    fn resize_hit_maps_page_edges_to_ht_codes() {
        for (edge, code) in [
            ("left", HTLEFT),
            ("right", HTRIGHT),
            ("top", HTTOP),
            ("bottom", HTBOTTOM),
            ("top-left", HTTOPLEFT),
            ("top-right", HTTOPRIGHT),
            ("bottom-left", HTBOTTOMLEFT),
            ("bottom-right", HTBOTTOMRIGHT),
        ] {
            assert_eq!(resize_hit(edge), Some(code), "方向 {edge} 映射错误");
        }
        for bad in ["", "center", "LEFT", "top left", "resize:left", "caption"] {
            assert_eq!(resize_hit(bad), None, "未知方向 {bad} 必须丢弃");
        }
    }

    /// **G1 源码锁**：三个窗口外壳消息与默认尺寸必须在 WndProc 里接上。
    ///
    /// 用 `concat!` 拆开 needle，避免测试自己的字符串把断言喂饱。
    #[test]
    fn chrome_messages_and_default_size_are_wired() {
        let src = include_str!("mod.rs");
        for needle in [
            concat!("WM_NCCAL", "CSIZE"),
            concat!("WM_NCHIT", "TEST"),
            concat!("WM_GETMIN", "MAXINFO"),
            concat!("HTCAP", "TION"),
        ] {
            assert!(src.contains(needle), "窗口外壳缺少 {needle}");
        }
        assert!(
            src.contains(concat!("let (w, h) = DEFAULT_", "SIZE;")),
            "默认尺寸必须走 DEFAULT_SIZE（880×620）"
        );
    }

    /// **G1 源码锁**：自绘标题栏的拖动与三个按钮必须有对应入口。
    #[test]
    fn window_controls_have_entry_points() {
        let src = include_str!("mod.rs");
        for needle in [
            concat!("pub fn mini", "mize"),
            concat!("pub fn toggle_", "maximize"),
            concat!("pub fn begin_", "drag"),
            concat!("pub fn begin_", "resize"),
            concat!("WM_NCLBUTTON", "DOWN"),
        ] {
            assert!(src.contains(needle), "缺少窗口控制入口 {needle}");
        }
    }
}
