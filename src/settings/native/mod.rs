//! 原生设置窗（纯手绘 D2D，零 WebView2）。
//!
//! 迁移期与 WebView2 并存：`BARLINE_NATIVE_SETTINGS=1` 时走本模块，默认仍走旧
//! WebView2 界面；功能对齐后在 G8 一并删除 WebView2 与本开关。
//!
//! 视图只读 `App.config` 渲染，交互复用旧协议——把 `{type:"set"/"resetSection"}`
//! JSON 交给 `App::dispatch_settings_message`，所有副作用（落盘/重绑/对账）都走
//! 既有 `reduce_settings_message`，不另写一套。

pub mod layout;
pub mod paint;
pub mod strings;
pub mod theme;

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D1_ALPHA_MODE_IGNORE, D2D1_PIXEL_FORMAT, D2D_SIZE_U,
};
use windows::Win32::Graphics::Direct2D::{
    ID2D1HwndRenderTarget, D2D1_FEATURE_LEVEL_DEFAULT, D2D1_HWND_RENDER_TARGET_PROPERTIES,
    D2D1_PRESENT_OPTIONS_NONE, D2D1_RENDER_TARGET_PROPERTIES, D2D1_RENDER_TARGET_TYPE_DEFAULT,
    D2D1_RENDER_TARGET_USAGE_NONE,
};
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, MonitorFromWindow, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, IsWindow, IsZoomed, LoadCursorW, RegisterClassW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWLP_USERDATA, HTCAPTION, HTCLIENT, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT, HTLEFT, HTRIGHT, HTTOP,
    HTTOPLEFT, HTTOPRIGHT, IDC_ARROW, MINMAXINFO, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, WA_INACTIVE, WINDOW_EX_STYLE,
    WINDOW_STYLE, WM_ACTIVATE, WM_CAPTURECHANGED, WM_CLOSE, WM_DESTROY, WM_DPICHANGED,
    WM_ERASEBKGND, WM_GETMINMAXINFO, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCALCSIZE, WM_NCHITTEST, WM_NCMOUSEMOVE, WM_PAINT, WM_SIZE, WM_SYSKEYDOWN, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};

use crate::app::App;
use crate::render::d2d::D2d;
use layout::Section;

/// 原生设置窗类名。
const NATIVE_CLASS: PCWSTR = w!("BarlineNativeSettingsWnd");
/// 默认尺寸（逻辑像素）。
const DEFAULT_SIZE: (i32, i32) = (880, 620);
/// 最小尺寸（逻辑像素）。
const MIN_SIZE: (i32, i32) = (720, 520);

/// 命中区类型。`PartialEq` 用于 hover 比对。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HitKind {
    Nav(Section),
    Toggle(&'static str),
    Seg(&'static str, String),
    Reset(&'static str),
    Close,
    /// 主题预览磁贴（follow/light/dark/custom）。
    Theme(String),
    /// 主题色色板（orange/pink/...）。
    Accent(String),
    /// 滑条轨道（按路径区分）。
    Slider(&'static str),
    /// 下拉按钮（按路径区分）。
    Dropdown(&'static str),
    /// 下拉弹出项（路径, 序列化值）。
    DropItem(&'static str, String),
    /// 通用动作按钮（payload 原样下发，如 `addLyricsDirBrowse` / `openLyricsDir:0`）。
    Action(String),
    /// 删除一条本地歌词目录（按解析后路径）。
    DirRemove(String),
    /// 下载目录恢复默认。
    DirReset,
    /// 歌词目录排序（行下标, 方向 -1 上 / +1 下）。
    DirMove(usize, i32),
    /// 打开「清空缓存」确认弹窗。
    CacheClear,
    /// 确认弹窗：确定。
    ModalOk,
    /// 确认弹窗：取消 / 点遮罩。
    ModalCancel,
    /// 通用字符串 set（媒体名单增删等，路径 + 值）。
    SetStr(&'static str, String),
    /// 打开「清空当前名单」确认弹窗。
    FilterClear,
    /// 开始录制某个动作的热键（动作名，如 `play_pause`）。
    HotkeyRecord(&'static str),
    /// 单个热键恢复默认。
    HotkeyReset(&'static str),
    /// 关于页「检查更新 / 重试」。
    UpdateCheck,
    /// 关于页「立即更新」（安装版）。
    UpdateInstall,
    /// 自绘标题栏：最小化。
    WinMin,
    /// 自绘标题栏：最大化 / 还原。
    WinMax,
}

/// 关于页「更新」卡片的状态。
#[derive(Debug, Clone, PartialEq)]
pub enum UpdateUi {
    /// 尚未检查（或检查失败但未重试）
    Idle,
    Checking,
    /// 有新版本（含下载所需信息）
    Available(crate::update::LatestRelease),
    /// 已是最新
    Latest(String),
    /// 后台下载 / 校验 / 安装阶段（`updateState` 消息里的 state）
    Stage(String),
    /// 失败原因
    Failed(String),
}

/// 居中确认弹窗的种类。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModalKind {
    /// 恢复某分区默认（分区 DOM id）。
    Reset(&'static str),
    /// 清空歌词缓存。
    CacheClear,
    /// 「关闭窗口时」选退出程序前的确认。
    Quit,
    /// 清空当前媒体名单。
    FilterClear,
}

/// 检测到的应用（原生窗自有副本，来自媒体线程枚举快照）。
#[derive(Debug, Clone)]
pub struct DetectedApp {
    pub process: String,
    pub display_name: String,
    pub playable: bool,
    pub resolved: bool,
}

/// 一个命中区（逻辑像素坐标，已含滚动偏移）。
#[derive(Debug, Clone)]
pub struct Hit {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub kind: HitKind,
}

/// 原生设置窗服务。只在 UI 线程使用。
pub struct NativeSettings {
    hwnd: Option<HWND>,
    d2d: Option<D2d>,
    rt: Option<ID2D1HwndRenderTarget>,
    fmt: Option<paint::Formats>,
    app: *mut App,
    section: Section,
    scroll: f32,
    hover: Option<HitKind>,
    hits: Vec<Hit>,
    content_h: f32,
    client: (u32, u32),
    dpi: u32,
    /// 正在拖拽的滑条（路径, 预览值）。
    drag: Option<(&'static str, f32)>,
    /// 当前展开的下拉路径。
    dropdown: Option<&'static str>,
    /// 当前居中确认弹窗。
    modal: Option<ModalKind>,
    /// 缓存占用文案（进入通用分区 / 清空后刷新）。
    cache_usage: String,
    /// 缓存目录路径（显示用）。
    cache_dir: String,
    /// 检测到的应用（媒体筛选分区）。
    detected: Vec<DetectedApp>,
    /// 是否已完成至少一次枚举。
    detected_loaded: bool,
    /// 上次枚举时间（epoch 毫秒）。
    detected_at: u64,
    /// 正在录制的热键动作（`Some` 时全局热键已挂起）。
    recording: Option<&'static str>,
    /// 关于页「更新」状态。
    update: UpdateUi,
}

// SAFETY: 与 HdcBuf 同理——只在 UI 线程创建/使用，COM 与 GDI 资源不跨线程；
// 显式 Send 只为让含本字段的 App 能放进 Box 取裸指针。
unsafe impl Send for NativeSettings {}

impl Default for NativeSettings {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeSettings {
    pub fn new() -> Self {
        Self {
            hwnd: None,
            d2d: None,
            rt: None,
            fmt: None,
            app: core::ptr::null_mut(),
            section: Section::Volume,
            scroll: 0.0,
            hover: None,
            hits: Vec::new(),
            content_h: 0.0,
            client: (0, 0),
            dpi: 96,
            drag: None,
            dropdown: None,
            modal: None,
            cache_usage: String::new(),
            cache_dir: String::new(),
            detected: Vec::new(),
            detected_loaded: false,
            detected_at: 0,
            recording: None,
            update: UpdateUi::Idle,
        }
    }

    pub fn hwnd(&self) -> Option<HWND> {
        self.hwnd
    }

    /// 打开（或前置）原生设置窗。
    pub fn open(&mut self, app: *mut App, hinstance: windows::Win32::Foundation::HINSTANCE, section: Section) {
        self.app = app;
        self.section = section;
        if section == Section::General {
            self.refresh_cache_usage();
        }
        if section == Section::Blacklist {
            self.dispatch_action("blacklistEnumerate");
        }
        if let Some(h) = self.hwnd {
            // SAFETY: IsWindow 只读。
            if unsafe { IsWindow(Some(h)).as_bool() } {
                // SAFETY: 前置。
                unsafe {
                    let _ = ShowWindow(h, SW_SHOW);
                }
                crate::platform::force_foreground(h);
                self.invalidate();
                return;
            }
        }
        self.scroll = 0.0;

        let wc = WNDCLASSW {
            lpfnWndProc: Some(native_proc),
            hInstance: hinstance,
            lpszClassName: NATIVE_CLASS,
            // SAFETY: 系统箭头光标。
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).unwrap_or_default() },
            ..Default::default()
        };
        // SAFETY: wc 栈上；重复注册返回 0 不视为错误。
        unsafe {
            RegisterClassW(&wc);
        }
        let (sw, sh) = DEFAULT_SIZE;
        // 自绘标题栏：保留 WS_OVERLAPPEDWINDOW（任务栏/动画/贴边都在），
        // 靠 WM_NCCALCSIZE 把非客户区吃掉，WM_NCHITTEST 自己给拖拽与缩放。
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                NATIVE_CLASS,
                w!("曲栏 Barline"),
                WINDOW_STYLE(WS_OVERLAPPEDWINDOW.0),
                120,
                80,
                sw,
                sh,
                None,
                None,
                Some(hinstance),
                None,
            )
        };
        let Ok(hwnd) = hwnd else {
            crate::log_err!("原生设置窗创建失败");
            return;
        };
        self.hwnd = Some(hwnd);
        // SAFETY: 把自身指针绑到窗口（WndProc 用）。
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, self as *mut Self as isize);
        }
        // SAFETY: DPI 查询只读。
        self.dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
        self.ensure_device();
        // SAFETY: 显示。
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        crate::platform::force_foreground(hwnd);
        crate::log_info!("原生设置窗已创建（D2D，section={:?}）", self.section);
    }

    /// 建 D2D 工厂 / 渲染目标 / 文本格式（按需）。
    fn ensure_device(&mut self) {
        if self.d2d.is_none() {
            match D2d::new() {
                Ok(d) => self.d2d = Some(d),
                Err(e) => {
                    crate::log_err!("原生设置窗 D2D 工厂创建失败：{e}");
                    return;
                }
            }
        }
        let Some(d2d) = self.d2d.as_ref() else { return };
        if self.fmt.is_none() {
            match paint::Formats::new(&d2d.dwrite) {
                Ok(f) => self.fmt = Some(f),
                Err(e) => crate::log_err!("文本格式创建失败：{e}"),
            }
        }
        let Some(h) = self.hwnd else { return };
        let (w, hgt) = self.client_size(h);
        self.client = (w.max(1), hgt.max(1));
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_DEFAULT,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_IGNORE,
            },
            dpiX: self.dpi as f32,
            dpiY: self.dpi as f32,
            usage: D2D1_RENDER_TARGET_USAGE_NONE,
            minLevel: D2D1_FEATURE_LEVEL_DEFAULT,
        };
        let hp = D2D1_HWND_RENDER_TARGET_PROPERTIES {
            hwnd: h,
            pixelSize: D2D_SIZE_U {
                width: self.client.0,
                height: self.client.1,
            },
            presentOptions: D2D1_PRESENT_OPTIONS_NONE,
        };
        // SAFETY: props/hp 栈上；hwnd 有效。
        match unsafe { d2d.factory.CreateHwndRenderTarget(&props, &hp) } {
            Ok(rt) => self.rt = Some(rt),
            Err(e) => crate::log_err!("HWND 渲染目标创建失败：{e}"),
        }
    }

    fn client_size(&self, h: HWND) -> (u32, u32) {
        let mut rc = RECT::default();
        // SAFETY: rc 栈上。
        unsafe {
            let _ = GetClientRect(h, &mut rc);
        }
        ((rc.right - rc.left).max(0) as u32, (rc.bottom - rc.top).max(0) as u32)
    }

    /// 物理像素 → 逻辑像素。
    fn to_logical(&self, v: i32) -> f32 {
        v as f32 * 96.0 / self.dpi as f32
    }

    fn invalidate(&self) {
        if let Some(h) = self.hwnd {
            // SAFETY: 整窗失效。
            unsafe {
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(Some(h), None, false);
            }
        }
    }

    /// 外部（App 派发设置消息后）请求重绘。
    pub fn refresh(&self) {
        self.invalidate();
    }

    /// 鼠标走进非客户区：清 hover。
    fn clear_hover(&mut self) {
        if self.hover.take().is_some() {
            self.invalidate();
        }
    }

    /// DPI 变化：换渲染目标 DPI（排版按逻辑像素，DP 会自动跟着缩放）。
    fn on_dpi_changed(&mut self, dpi: u32) {
        self.dpi = dpi.max(96);
        self.rt = None;
        if let Some(h) = self.hwnd {
            self.client = self.client_size(h);
        }
        self.ensure_device();
        self.invalidate();
    }

    /// 统计歌词缓存占用并格式化文案（进入通用分区 / 清空后调用）。
    fn refresh_cache_usage(&mut self) {
        let lang = if self.app.is_null() {
            crate::i18n::Lang::Zh
        } else {
            // SAFETY: app 有效。
            unsafe { (*self.app).ui_lang() }
        };
        let st = crate::lyric::cache::stats();
        self.cache_dir = st.dir.to_string_lossy().to_string();
        let key = if st.truncated { "lyrics.cache.usage.more" } else { "lyrics.cache.usage" };
        self.cache_usage = strings::t(lang, key)
            .replace("{size}", &human_size(st.bytes))
            .replace("{files}", &st.files.to_string());
    }

    /// 媒体线程枚举结果落地（由 `App::reduce_media_apps` 调用）。
    pub fn set_detected(&mut self, snap: &crate::media::MediaAppsSnapshot) {
        self.detected = snap
            .apps
            .iter()
            .map(|a| DetectedApp {
                process: a.process.clone(),
                display_name: a.display_name.clone(),
                playable: a.playable,
                resolved: a.resolved,
            })
            .collect();
        self.detected_loaded = true;
        self.detected_at = snap.at_ms;
        self.invalidate();
    }

    /// 枚举命令未能投递：也解除「尚未检测」态（沿用已有结果）。
    pub fn note_detect_done(&mut self) {
        self.detected_loaded = true;
        self.invalidate();
    }

    /// 「检查更新」返回（后台线程 → `UpdateEvent::Checked`）。
    pub fn set_update_checked(&mut self, r: Result<Option<crate::update::LatestRelease>, String>) {
        self.update = match r {
            Ok(Some(latest)) => UpdateUi::Available(latest),
            Ok(None) => UpdateUi::Latest(env!("CARGO_PKG_VERSION").to_string()),
            Err(e) => UpdateUi::Failed(e),
        };
        self.invalidate();
    }

    /// 下载 / 校验 / 安装阶段（`App::push_update_state`）。
    pub fn set_update_state(&mut self, state: &str, detail: &str) {
        if state == "failed" {
            self.update = UpdateUi::Failed(detail.to_string());
        } else {
            self.update = UpdateUi::Stage(state.to_string());
        }
        self.invalidate();
    }

    /// 点「更改」：挂起全局热键并进入录制。
    fn start_record(&mut self, action: &'static str) {
        if self.recording == Some(action) {
            return;
        }
        self.stop_record();
        self.recording = Some(action);
        let msg = serde_json::json!({ "type": "record", "payload": "start" }).to_string();
        self.dispatch(&msg);
        self.invalidate();
    }

    /// 结束录制（Esc / 录到组合键 / 切分区 / 失焦 / 关窗都要调，否则热键会一直挂着）。
    fn stop_record(&mut self) {
        if self.recording.take().is_some() {
            let msg = serde_json::json!({ "type": "record", "payload": "stop" }).to_string();
            self.dispatch(&msg);
            self.invalidate();
        }
    }

    /// 录制态收到按键：`Ok(())` = 已消费本消息。
    fn on_key(&mut self, vk: u32, mods: u32) -> bool {
        let Some(action) = self.recording else { return false };
        // Esc 取消；纯修饰键继续等真正的键
        if vk == 0x1B {
            self.stop_record();
            return true;
        }
        if matches!(vk, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C) {
            return true;
        }
        if mods == 0 {
            // 与旧页一致：至少一个修饰键，否则继续等（不退出录制）
            return true;
        }
        self.recording = None;
        let stop = serde_json::json!({ "type": "record", "payload": "stop" }).to_string();
        self.dispatch(&stop);
        self.dispatch_set(&format!("hotkeys.{action}"), serde_json::json!({ "modifiers": mods, "vk": vk }));
        self.invalidate();
        true
    }

    /// 重绘（WM_PAINT 调用）。
    fn repaint(&mut self) {
        if self.app.is_null() {
            return;
        }
        if self.rt.is_none() {
            self.ensure_device();
        }
        let (Some(rt), Some(fmt)) = (self.rt.as_ref(), self.fmt.as_ref()) else {
            return;
        };
        // SAFETY: app 指针在窗口存活期间有效（App 拥有本服务）。
        let app = unsafe { &*self.app };
        let pal = theme::palette(app.config.ui.theme, app.config.ui.accent);
        let (cw, ch) = self.client;
        let lw = self.to_logical(cw as i32);
        let lh = self.to_logical(ch as i32);
        let title_h = layout::TITLE_H; // G7：自绘标题栏
        let view = (layout::NAV_W, title_h, (lw - layout::NAV_W).max(1.0), (lh - title_h).max(1.0));
        let conflicts = app.hotkey_conflict_actions();
        let installed = crate::update::is_installed();
        // SAFETY: hwnd 可能为空；IsZoomed 只读。
        let maximized = self.hwnd.map(|h| unsafe { IsZoomed(h).as_bool() }).unwrap_or(false);
        let mut ctx = paint::Ctx {
            rt,
            fmt,
            pal: &pal,
            lang: app.ui_lang(),
            cfg: &app.config,
            section: self.section,
            hover: self.hover.clone(),
            hits: Vec::new(),
            view,
            scroll: self.scroll,
            title_h,
            drag: self.drag,
            dropdown: self.dropdown,
            modal: self.modal.clone(),
            cache_usage: &self.cache_usage,
            cache_dir: &self.cache_dir,
            detected: &self.detected,
            detected_loaded: self.detected_loaded,
            detected_at: self.detected_at,
            recording: self.recording,
            conflicts: &conflicts,
            update: &self.update,
            installed,
            maximized,
        };
        match paint::paint(&mut ctx) {
            Ok(content_h) => {
                self.content_h = content_h;
                self.hits = ctx.hits;
                let new_scroll = layout::scroll_clamp(self.scroll, content_h, view.3);
                if (new_scroll - self.scroll).abs() > 0.01 {
                    self.scroll = new_scroll;
                    self.invalidate();
                }
            }
            Err(e) => {
                crate::log_err!("原生设置窗绘制失败：{e}");
                // 渲染目标丢失（设备移除等）→ 重建
                self.rt = None;
            }
        }
    }

    /// 命中测试（逻辑坐标）。
    fn hit_at(&self, x: f32, y: f32) -> Option<HitKind> {
        self.hits
            .iter()
            .rev()
            .find(|h| layout::in_rect(x, y, h.x, h.y, h.w, h.h))
            .map(|h| h.kind.clone())
    }

    fn on_mouse_move(&mut self, x: f32, y: f32) {
        if let Some((path, _)) = self.drag {
            if let Some(v) = self.slider_value_at(path, x) {
                self.drag = Some((path, v));
                self.invalidate();
            }
            return;
        }
        let kind = self.hit_at(x, y);
        if kind != self.hover {
            self.hover = kind;
            self.invalidate();
        }
    }

    /// 按滑条轨道命中区把逻辑 x 反算成 1..=100 的值。
    fn slider_value_at(&self, path: &str, x: f32) -> Option<f32> {
        let h = self.hits.iter().find(|h| matches!(&h.kind, HitKind::Slider(p) if *p == path))?;
        if h.w <= 0.0 {
            return None;
        }
        Some((1.0 + (x - h.x) / h.w * 99.0).clamp(1.0, 100.0))
    }

    fn on_click(&mut self, x: f32, y: f32) {
        let kind = self.hit_at(x, y);
        // 点到下拉以外的地方 → 收起已展开的下拉
        let keeps_dropdown = matches!(kind, Some(HitKind::Dropdown(_)) | Some(HitKind::DropItem(_, _)));
        if self.dropdown.is_some() && !keeps_dropdown {
            self.dropdown = None;
            self.invalidate();
        }
        let Some(kind) = kind else { return };
        match kind {
            HitKind::Nav(sec) => {
                if sec != self.section {
                    self.stop_record();
                    self.section = sec;
                    self.scroll = 0.0;
                    self.hover = None;
                    if sec == Section::General {
                        self.refresh_cache_usage();
                    }
                    if sec == Section::Blacklist {
                        self.dispatch_action("blacklistEnumerate");
                    }
                    self.invalidate();
                }
            }
            HitKind::Toggle(path) => {
                // 关掉总开关时先收掉录制，否则全局热键会一直挂在挂起态
                if path == "hotkeys.enabled" {
                    self.stop_record();
                }
                // SAFETY: app 有效。
                let app = unsafe { &*self.app };
                let cur = read_bool(&app.config, path);
                self.dispatch_set(path, serde_json::Value::Bool(!cur));
            }
            HitKind::Seg(path, val) => {
                // 「关闭窗口时」选退出 → 先弹居中确认，确认后才写配置
                if path == "general.close_action" && val == "quit" {
                    self.modal = Some(ModalKind::Quit);
                    self.invalidate();
                    return;
                }
                let value = if path == "volume.step" {
                    serde_json::json!(val.parse::<f64>().unwrap_or(0.05))
                } else if path == "lyrics.local_first" {
                    serde_json::json!(val == "local")
                } else {
                    serde_json::Value::String(val.clone())
                };
                self.dispatch_set(path, value);
            }
            HitKind::Reset(section) => {
                self.modal = Some(ModalKind::Reset(section));
                self.invalidate();
            }
            HitKind::Close => {
                if let Some(h) = self.hwnd {
                    // SAFETY: 关窗。
                    unsafe {
                        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
            }
            HitKind::WinMin => {
                if let Some(h) = self.hwnd {
                    // SAFETY: 最小化。
                    unsafe {
                        let _ = ShowWindow(h, SW_MINIMIZE);
                    }
                }
            }
            HitKind::WinMax => {
                if let Some(h) = self.hwnd {
                    // SAFETY: IsZoomed/ShowWindow 只读状态 + 切换。
                    unsafe {
                        let zoomed = IsZoomed(h).as_bool();
                        let _ = ShowWindow(h, if zoomed { SW_RESTORE } else { SW_MAXIMIZE });
                    }
                    self.invalidate();
                }
            }
            HitKind::Theme(val) => self.dispatch_set("ui.theme", serde_json::Value::String(val)),
            HitKind::Accent(val) => self.dispatch_set("ui.accent", serde_json::Value::String(val)),
            HitKind::Slider(path) => {
                if let Some(v) = self.slider_value_at(path, x) {
                    self.drag = Some((path, v));
                    if let Some(h) = self.hwnd {
                        // SAFETY: 捕获鼠标以便拖出窗口仍能跟踪。
                        unsafe { SetCapture(h) };
                    }
                    self.invalidate();
                }
            }
            HitKind::Dropdown(path) => {
                self.dropdown = if self.dropdown == Some(path) { None } else { Some(path) };
                self.invalidate();
            }
            HitKind::DropItem(path, val) => {
                self.dropdown = None;
                let value = serde_json::json!(val.parse::<u64>().unwrap_or(0));
                self.dispatch_set(path, value);
            }
            HitKind::Action(payload) => self.dispatch_action(&payload),
            HitKind::DirRemove(path) => self.dispatch_set("lyrics.dirs_remove", serde_json::Value::String(path)),
            HitKind::DirReset => self.dispatch_set("lyrics.download_reset", serde_json::json!(true)),
            HitKind::DirMove(idx, delta) => self.move_dir(idx, delta),
            HitKind::CacheClear => {
                self.modal = Some(ModalKind::CacheClear);
                self.invalidate();
            }
            HitKind::SetStr(path, val) => self.dispatch_set(path, serde_json::Value::String(val)),
            HitKind::FilterClear => {
                self.modal = Some(ModalKind::FilterClear);
                self.invalidate();
            }
            HitKind::HotkeyRecord(action) => self.start_record(action),
            HitKind::HotkeyReset(action) => {
                self.stop_record();
                self.dispatch_set(&format!("hotkeys.reset.{action}"), serde_json::json!(true));
            }
            HitKind::UpdateCheck => {
                self.update = UpdateUi::Checking;
                self.invalidate();
                self.dispatch_action("checkUpdate");
            }
            HitKind::UpdateInstall => {
                let UpdateUi::Available(latest) = self.update.clone() else { return };
                let msg = serde_json::json!({
                    "type": "installUpdate",
                    "payload": {
                        "version": latest.version,
                        "setupUrl": latest.setup_url,
                        "digest": latest.digest,
                        "shaUrl": latest.sha_url,
                    },
                })
                .to_string();
                self.dispatch(&msg);
            }
            HitKind::ModalCancel => {
                self.modal = None;
                self.invalidate();
            }
            HitKind::ModalOk => {
                let Some(kind) = self.modal.take() else { return };
                match kind {
                    ModalKind::Reset(section) => {
                        let msg = serde_json::json!({ "type": "resetSection", "payload": section }).to_string();
                        self.dispatch(&msg);
                    }
                    ModalKind::CacheClear => {
                        self.dispatch_action("lyricsCacheClear");
                        self.refresh_cache_usage();
                    }
                    ModalKind::Quit => self.dispatch_set("general.close_action", serde_json::json!("quit")),
                    ModalKind::FilterClear => {
                        // SAFETY: app 有效。
                        let mode = unsafe { (*self.app).config.media.mode.as_str() };
                        let path = if mode == "whitelist" { "media.whitelist_clear" } else { "media.blacklist_clear" };
                        self.dispatch_set(path, serde_json::json!(true));
                    }
                }
                self.invalidate();
            }
        }
    }

    /// 下发一个 action 消息（打开目录 / 浏览目录 / 添加目录等）。
    fn dispatch_action(&mut self, payload: &str) {
        let msg = serde_json::json!({ "type": "action", "payload": payload }).to_string();
        self.dispatch(&msg);
    }

    /// 歌词目录上移 / 下移：按当前顺序交换相邻两项后整表重排。
    fn move_dir(&mut self, idx: usize, delta: i32) {
        if self.app.is_null() {
            return;
        }
        // SAFETY: app 有效。
        let app = unsafe { &*self.app };
        let mut paths: Vec<String> = app
            .config
            .lyrics
            .dirs
            .iter()
            .map(|d| d.resolved().to_string_lossy().to_string())
            .collect();
        let n = paths.len();
        let target = idx as i32 + delta;
        if idx >= n || target < 0 || target as usize >= n {
            return;
        }
        paths.swap(idx, target as usize);
        self.dispatch_set("lyrics.dirs_reorder", serde_json::json!(paths));
    }

    /// 松开左键：结束滑条拖拽并落盘一次。
    fn on_mouse_up(&mut self) {
        if let Some((path, val)) = self.drag.take() {
            // SAFETY: 释放捕获。
            unsafe {
                let _ = ReleaseCapture();
            }
            self.dispatch_set(path, serde_json::json!(val.round()));
            self.invalidate();
        }
    }

    /// 捕获意外丢失（如系统菜单）→ 放弃拖拽。
    fn on_capture_changed(&mut self) {
        if self.drag.take().is_some() {
            self.invalidate();
        }
    }

    fn dispatch_set(&mut self, path: &str, value: serde_json::Value) {
        let msg = serde_json::json!({ "type": "set", "payload": { "path": path, "value": value } }).to_string();
        self.dispatch(&msg);
    }

    fn dispatch(&mut self, msg: &str) {
        if self.app.is_null() {
            return;
        }
        // SAFETY: app 有效；dispatch 内部会重绘本窗。
        unsafe {
            (*self.app).dispatch_settings_message(msg);
        }
    }

    fn on_wheel(&mut self, delta: i32) {
        self.scroll = layout::scroll_clamp(self.scroll - delta as f32 * 0.5, self.content_h, self.view_h());
        self.invalidate();
    }

    fn view_h(&self) -> f32 {
        self.to_logical(self.client.1 as i32)
    }

    fn on_size(&mut self) {
        if let Some(h) = self.hwnd {
            self.client = {
                let (w, hh) = self.client_size(h);
                (w.max(1), hh.max(1))
            };
        }
        if let Some(rt) = self.rt.as_ref() {
            let size = D2D_SIZE_U {
                width: self.client.0,
                height: self.client.1,
            };
            // SAFETY: size 栈上。
            unsafe {
                let _ = rt.Resize(&size);
            }
        }
        self.invalidate();
    }

    /// 关窗（销毁 + 释放设备）。
    pub fn close(&mut self) {
        self.stop_record();
        self.rt = None;
        self.fmt = None;
        self.d2d = None;
        self.hits.clear();
        self.hover = None;
        self.drag = None;
        self.dropdown = None;
        self.modal = None;
        let Some(h) = self.hwnd.take() else { return };
        // SAFETY: IsWindow / DestroyWindow。
        unsafe {
            if IsWindow(Some(h)).as_bool() {
                let _ = DestroyWindow(h);
            }
        }
        crate::log_info!("原生设置窗已关闭");
    }
}

impl Drop for NativeSettings {
    fn drop(&mut self) {
        self.close();
    }
}

/// 读布尔配置（总开关用）。
fn read_bool(cfg: &crate::config::Config, path: &str) -> bool {
    match path {
        "volume.wheel_enabled" => cfg.volume.wheel_enabled,
        "lyrics.enabled" => cfg.lyrics.enabled,
        "general.autostart" => cfg.general.autostart,
        "general.start_minimized" => cfg.general.start_minimized,
        "media.enabled" => cfg.media.enabled,
        _ => false,
    }
}

/// 字节数 → 人类可读（B / KB / MB）。
fn human_size(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.1} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

/// Unix epoch 毫秒 → Windows FILETIME（自 1601-01-01 起的 100ns 计数）。
fn filetime_100ns(epoch_ms: u64) -> u64 {
    epoch_ms.saturating_mul(10_000).saturating_add(116_444_736_000_000_000)
}

/// 枚举时间戳 → 本地 HH:MM（失败返回空串）。
pub(super) fn format_hhmm(epoch_ms: u64) -> String {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
    let v = filetime_100ns(epoch_ms);
    let ft = FILETIME {
        dwLowDateTime: (v & 0xFFFF_FFFF) as u32,
        dwHighDateTime: (v >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    // SAFETY: ft 与 utc 均为栈上有效结构。
    if unsafe { FileTimeToSystemTime(&ft, &mut utc) }.is_err() {
        return String::new();
    }
    let mut local = SYSTEMTIME::default();
    // SAFETY: None = 当前时区；utc/local 栈上有效。
    if unsafe { SystemTimeToTzSpecificLocalTime(None, &utc, &mut local) }.is_err() {
        return String::new();
    }
    format!("{:02}:{:02}", local.wHour, local.wMinute)
}

/// 窗口过程。
unsafe extern "system" fn native_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    // SAFETY: 读 GWLP_USERDATA。
    let ns = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut NativeSettings };
    match msg {
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            // SAFETY: BeginPaint/EndPaint 配对。
            unsafe {
                BeginPaint(hwnd, &mut ps);
            }
            if !ns.is_null() {
                // SAFETY: ns 有效。
                unsafe { (*ns).repaint() };
            }
            // SAFETY: EndPaint。
            unsafe {
                let _ = EndPaint(hwnd, &ps);
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1), // D2D 自己清屏，避免 GDI 闪烁
        WM_SIZE => {
            if !ns.is_null() {
                // SAFETY: ns 有效。
                unsafe { (*ns).on_size() };
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            if !ns.is_null() {
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // SAFETY: ns 有效。
                unsafe {
                    let lx = (*ns).to_logical(x);
                    let ly = (*ns).to_logical(y);
                    (*ns).on_mouse_move(lx, ly);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            if !ns.is_null() {
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // SAFETY: ns 有效。
                unsafe {
                    let lx = (*ns).to_logical(x);
                    let ly = (*ns).to_logical(y);
                    (*ns).on_click(lx, ly);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if !ns.is_null() {
                // SAFETY: ns 有效。
                unsafe { (*ns).on_mouse_up() };
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED => {
            if !ns.is_null() {
                // SAFETY: ns 有效。
                unsafe { (*ns).on_capture_changed() };
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            if !ns.is_null() {
                let delta = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // SAFETY: ns 有效。
                unsafe { (*ns).on_wheel(delta) };
            }
            LRESULT(0)
        }
        // 录制热键：按下组合键即写绑定（Esc 取消，纯修饰键继续等）
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if !ns.is_null() {
                // SAFETY: ns 有效；GetKeyState 只读当前键盘状态。
                unsafe {
                    let vk = wparam.0 as u32;
                    let mut mods = 0u32;
                    let down = |k| GetKeyState(k) < 0;
                    if down(VK_CONTROL.0 as i32) {
                        mods |= crate::config::defaults::mods::CONTROL;
                    }
                    if down(VK_MENU.0 as i32) {
                        mods |= crate::config::defaults::mods::ALT;
                    }
                    if down(VK_SHIFT.0 as i32) {
                        mods |= crate::config::defaults::mods::SHIFT;
                    }
                    if down(VK_LWIN.0 as i32) || down(VK_RWIN.0 as i32) {
                        mods |= crate::config::defaults::mods::WIN;
                    }
                    if (*ns).on_key(vk, mods) {
                        return LRESULT(0);
                    }
                }
            }
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
        // 窗口失活 / 切走时收干净录制，别让全局热键一直挂起
        WM_ACTIVATE => {
            if !ns.is_null() && (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                // SAFETY: ns 有效。
                unsafe { (*ns).stop_record() };
            }
            LRESULT(0)
        }
        // 走进非客户区（标题栏拖动等）时清掉客户区 hover，避免按钮高亮卡住
        WM_NCMOUSEMOVE => {
            if !ns.is_null() {
                // SAFETY: ns 有效。
                unsafe { (*ns).clear_hover() };
            }
            LRESULT(0)
        }
        WM_GETMINMAXINFO => {
            let mmi = lparam.0 as *mut MINMAXINFO;
            if !mmi.is_null() {
                // SAFETY: DPI 查询只读；mmi 系统提供。
                let dpi = unsafe { GetDpiForWindow(hwnd) }.max(96);
                let s = |v: i32| (v as i64 * dpi as i64 / 96) as i32;
                // SAFETY: 写尺寸与最大化边界。
                unsafe {
                    (*mmi).ptMinTrackSize.x = s(MIN_SIZE.0);
                    (*mmi).ptMinTrackSize.y = s(MIN_SIZE.1);
                    // 自绘标题栏后非客户区为 0，最大化要自己让出任务栏
                    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                    let mut mi = MONITORINFO {
                        cbSize: core::mem::size_of::<MONITORINFO>() as u32,
                        ..Default::default()
                    };
                    if GetMonitorInfoW(mon, &mut mi).as_bool() {
                        let (wa, m) = (mi.rcWork, mi.rcMonitor);
                        (*mmi).ptMaxPosition.x = wa.left - m.left;
                        (*mmi).ptMaxPosition.y = wa.top - m.top;
                        (*mmi).ptMaxSize.x = wa.right - wa.left;
                        (*mmi).ptMaxSize.y = wa.bottom - wa.top;
                    }
                }
            }
            LRESULT(0)
        }
        // 自绘标题栏：非客户区全部让给客户区（保留 WS_OVERLAPPEDWINDOW 的系统动画/贴边）
        WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0),
        // 拖动 / 缩放命中：标题栏给 HTCAPTION（双击最大化、贴边由系统处理），
        // 窗口按钮返回 HTCLIENT（走普通鼠标消息），四边 8px 给缩放边框
        WM_NCHITTEST => {
            // SAFETY: 只读窗口矩形与 DPI。
            unsafe {
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_err() {
                    return DefWindowProcW(hwnd, msg, wparam, lparam);
                }
                let dpi = GetDpiForWindow(hwnd).max(96);
                let s = |v: i32| (v as i64 * dpi as i64 / 96) as i32;
                let x = (lparam.0 & 0xFFFF) as u16 as i16 as i32;
                let y = ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                let zoomed = IsZoomed(hwnd).as_bool();
                let edge = s(8);
                if !zoomed {
                    let left = x < rc.left + edge;
                    let right = x >= rc.right - edge;
                    let top = y < rc.top + edge;
                    let bottom = y >= rc.bottom - edge;
                    let hit = match (left, right, top, bottom) {
                        (true, _, true, _) => HTTOPLEFT,
                        (_, true, true, _) => HTTOPRIGHT,
                        (true, _, _, true) => HTBOTTOMLEFT,
                        (_, true, _, true) => HTBOTTOMRIGHT,
                        (true, _, _, _) => HTLEFT,
                        (_, true, _, _) => HTRIGHT,
                        (_, _, true, _) => HTTOP,
                        (_, _, _, true) => HTBOTTOM,
                        _ => HTCLIENT,
                    };
                    if hit != HTCLIENT {
                        return LRESULT(hit as isize);
                    }
                }
                // 标题栏（除右侧三个窗口按钮）
                let title_px = s(layout::TITLE_H as i32);
                let buttons_px = s(46 * 3);
                if y < rc.top + title_px && x < rc.right - buttons_px {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        // 跨屏 / 缩放变化：按建议矩形重排，渲染目标按新 DPI 重建
        WM_DPICHANGED => {
            if !ns.is_null() {
                let dpi = (wparam.0 & 0xFFFF) as u32;
                let prc = lparam.0 as *const RECT;
                // SAFETY: prc 由系统提供；SetWindowPos 只作用于本窗。
                unsafe {
                    if !prc.is_null() {
                        let r = *prc;
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            r.left,
                            r.top,
                            r.right - r.left,
                            r.bottom - r.top,
                            SWP_NOZORDER | SWP_NOACTIVATE,
                        );
                    }
                    (*ns).on_dpi_changed(dpi);
                }
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            if !ns.is_null() {
                // SAFETY: ns 有效；交给 App 按「关闭窗口时」分流。
                unsafe { (*ns).request_close() };
            } else {
                // SAFETY: 销毁。
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            if !ns.is_null() {
                // SAFETY: 清窗口句柄，避免二次销毁。
                unsafe { (*ns).hwnd = None };
            }
            LRESULT(0)
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

impl NativeSettings {
    /// WM_CLOSE：按配置「关闭窗口时」分流（隐藏到托盘 / 退出程序）。
    fn request_close(&mut self) {
        if self.app.is_null() {
            self.close();
            return;
        }
        // SAFETY: app 有效。
        let quit = unsafe { matches!((*self.app).config.general.close_action, crate::config::CloseAction::Quit) };
        self.close();
        if quit {
            // SAFETY: app 有效。
            unsafe { (*self.app).apply(vec![crate::event::Effect::Quit]) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_kind_equality_for_hover() {
        assert_eq!(HitKind::Nav(Section::Volume), HitKind::Nav(Section::Volume));
        assert_ne!(HitKind::Nav(Section::Volume), HitKind::Nav(Section::Lyrics));
        assert_eq!(HitKind::Seg("volume.step", "0.05".into()), HitKind::Seg("volume.step", "0.05".into()));
        assert_ne!(HitKind::Seg("volume.step", "0.05".into()), HitKind::Seg("volume.step", "0.1".into()));
    }

    #[test]
    fn read_bool_maps_master_paths() {
        let mut c = crate::config::Config::default();
        c.volume.wheel_enabled = true;
        assert!(read_bool(&c, "volume.wheel_enabled"));
        c.volume.wheel_enabled = false;
        assert!(!read_bool(&c, "volume.wheel_enabled"));
        assert!(!read_bool(&c, "unknown.path"));
    }

    #[test]
    fn slider_value_maps_and_clamps() {
        let mut ns = NativeSettings::new();
        ns.hits.push(Hit { x: 100.0, y: 0.0, w: 200.0, h: 40.0, kind: HitKind::Slider("appearance.idle_alpha") });
        assert_eq!(ns.slider_value_at("appearance.idle_alpha", 100.0), Some(1.0));
        assert_eq!(ns.slider_value_at("appearance.idle_alpha", 300.0), Some(100.0));
        assert_eq!(ns.slider_value_at("appearance.idle_alpha", 200.0), Some(50.5));
        assert_eq!(ns.slider_value_at("appearance.idle_alpha", 0.0), Some(1.0));
        assert_eq!(ns.slider_value_at("appearance.idle_alpha", 400.0), Some(100.0));
        assert_eq!(ns.slider_value_at("other.path", 200.0), None);
    }

    #[test]
    fn human_size_scales_units() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(2048), "2.0 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
    }

    #[test]
    fn read_bool_covers_media_master() {
        let mut c = crate::config::Config::default();
        c.media.enabled = true;
        assert!(read_bool(&c, "media.enabled"));
        c.media.enabled = false;
        assert!(!read_bool(&c, "media.enabled"));
    }

    #[test]
    fn set_detected_fills_rows_and_marks_loaded() {
        let mut ns = NativeSettings::new();
        assert!(!ns.detected_loaded);
        let snap = crate::media::MediaAppsSnapshot {
            apps: vec![crate::media::smtc::MediaAppEntry {
                process: "spotify.exe".into(),
                display_name: "Spotify".into(),
                playable: true,
                resolved: true,
                source: "table",
            }],
            at_ms: 1_700_000_000_000,
            learned: Vec::new(),
            over_budget: false,
        };
        ns.set_detected(&snap);
        assert!(ns.detected_loaded);
        assert_eq!(ns.detected_at, 1_700_000_000_000);
        assert_eq!(ns.detected.len(), 1);
        assert_eq!(ns.detected[0].process, "spotify.exe");
        assert!(ns.detected[0].playable);
    }

    #[test]
    fn note_detect_done_unblocks_empty_state() {
        let mut ns = NativeSettings::new();
        ns.note_detect_done();
        assert!(ns.detected_loaded);
        assert!(ns.detected.is_empty());
    }

    #[test]
    fn filter_clear_modal_is_its_own_kind() {
        assert_ne!(ModalKind::FilterClear, ModalKind::CacheClear);
        assert_ne!(ModalKind::FilterClear, ModalKind::Quit);
        assert_eq!(ModalKind::FilterClear, ModalKind::FilterClear);
    }

    #[test]
    fn titlebar_buttons_are_distinct_hit_kinds() {
        // 三个窗口按钮必须是不同命中区，否则 hover 会一起亮
        let kinds = [HitKind::WinMin, HitKind::WinMax, HitKind::Close];
        for i in 0..kinds.len() {
            for j in (i + 1)..kinds.len() {
                assert_ne!(kinds[i], kinds[j]);
            }
        }
        // 标题栏高度与绘制、命中测试共用同一个常量
        assert_eq!(layout::TITLE_H, 40.0);
        assert!(layout::TITLE_H > 0.0);
    }
}