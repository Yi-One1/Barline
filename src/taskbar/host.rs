//! 分层窗口宿主（`ARCHITECTURE.md` §10.1 / §9.2）。
//!
//! ## 两种宿主模式（v1.15.0 / G3）
//!
//! 由环境变量 `BARLINE_WIDGET_HOST` 选择，默认 `taskbar`：
//!
//! * **`taskbar`**：`WS_CHILD` 子窗口，`SetParent` 到 `Shell_TrayWnd`。
//!   这是 v1.15.0 的新默认——「属于任务栏」而不是「任务栏上方的窗口」。
//! * **`popup`**：旧的 top-level `WS_POPUP` + `WS_EX_TOPMOST` 方案，
//!   保留作一键回退（出问题时 `set BARLINE_WIDGET_HOST=popup` 即恢复旧行为）。
//!
//! ## 为什么 child 能消掉那几个 bug
//!
//! 1. **被父窗口裁剪**：任务栏自动隐藏 / 其他窗口全屏时，子窗口随任务栏一起被裁掉，
//!    不需要靠 Z 序「躲」，也不会出现「有时仍露出来」；
//! 2. **不参与顶层 Z 序竞争**：点击桌面 / 切换窗口不会再把它抬到不该在的位置，
//!    也就不会再因为误判全屏而冻结（判定根因已在 G2 修掉，这里是第二道保险）；
//! 3. Windows 8+ 支持 `WS_EX_LAYERED` 子窗口，逐像素 alpha 与
//!    `UpdateLayeredWindow` 照常可用（微软文档明确允许 child）。
//!
//! ## child 的已知代价（G4 处理）
//!
//! * 收不到 `TaskbarCreated` / `WM_SETTINGCHANGE` 广播（只发给 top-level）→ 由顶层窗口转发；
//! * Explorer 重启会随父窗口一起销毁 → 需要重建；
//! * `ABM_NEW` 只接受 top-level → child 模式不注册 appbar，靠 1s 心跳对账。
//!
//! 为什么不是 deskband：deskband 是 IE 时代的 `IBandSite` COM 组件，Win11 已完全移除，
//! 且需要注册 COM、由 Explorer 加载 DLL。本方案零注册、零安装。

use windows::core::{w, Result, PCWSTR};
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, POINT, RECT, SIZE};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, BLENDFUNCTION, HDC, AC_SRC_ALPHA, AC_SRC_OVER,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowRect, IsWindow, SetParent, SetWindowPos, ShowWindow,
    UpdateLayeredWindow, HWND_BOTTOM, HWND_TOP, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE, ULW_ALPHA, WM_APP, WINDOW_EX_STYLE, WINDOW_STYLE,
    WS_CHILD, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

/// 小组件窗口类名。单实例唤起时会 `FindWindowW` 它（`platform::single_instance`）。
pub const WIDGET_CLASS_NAME: PCWSTR = w!("BarlineWidgetWnd");
/// 窗口标题（不出现在任务栏 / Alt+Tab，仅用于诊断）。
pub const WIDGET_TITLE: PCWSTR = w!("曲栏");

/// `WM_APP` 之后的第一个自定义消息，留给小组件窗口内部使用。
pub const WM_BARLINE_WIDGET_BASE: u32 = WM_APP + 16;

/// 按「全屏遮挡态」选 Z 序插入锚点（v1.5.6 / G3.5-A）——**纯函数**，可单测。
///
/// - `demoted = true` → `HWND_BOTTOM`：一次调用同时清除 `WS_EX_TOPMOST` 状态并落到
///   Z 序最底。绝不用 `HWND_NOTOPMOST`——它只是「置于所有**非** topmost 窗口之上」，
///   而 Chrome F11 / 电影和电视 / 无边框全屏游戏都是非 topmost，仍会被小组件盖住。
/// - `demoted = false` → `HWND_TOPMOST`：常态，恢复到与任务栏同层。
///
/// 返回 `*mut c_void` 的指针值（`isize`）而不是 `HWND`，是为了让这张真值表不依赖
/// 任何窗口 / 系统状态；调用方用 [`insert_after_hwnd`] 还原成 `HWND`。
fn z_insert_after(demoted: bool) -> isize {
    if demoted {
        HWND_BOTTOM.0 as isize
    } else {
        HWND_TOPMOST.0 as isize
    }
}

/// 把 [`z_insert_after`] 的指针值还原成 `SetWindowPos` 需要的 `HWND`。
fn insert_after_hwnd(demoted: bool) -> HWND {
    HWND(z_insert_after(demoted) as *mut core::ffi::c_void)
}

/// 宿主模式（v1.15.0 / G3）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostMode {
    /// 挂到 `Shell_TrayWnd` 下的子窗口（默认）。
    Taskbar,
    /// 旧的 top-level `WS_POPUP` 窗口（回退开关）。
    Popup,
}

impl HostMode {
    pub fn as_str(self) -> &'static str {
        match self {
            HostMode::Taskbar => "taskbar",
            HostMode::Popup => "popup",
        }
    }
}

/// 解析 `BARLINE_WIDGET_HOST` 的取值——**纯函数**，可单测。
///
/// * `popup` → 旧方案（回退）；
/// * `taskbar` / 空 → 新默认；
/// * 其它任何值 → 按默认处理（调用方负责记一条 warn）。
pub fn parse_host_mode(raw: &str) -> HostMode {
    match raw.trim().to_ascii_lowercase().as_str() {
        "popup" => HostMode::Popup,
        _ => HostMode::Taskbar,
    }
}

/// 从环境变量读宿主模式。无法识别的值按默认处理并记一条 warn。
pub fn host_mode() -> HostMode {
    let raw = std::env::var("BARLINE_WIDGET_HOST").unwrap_or_default();
    let trimmed = raw.trim();
    let mode = parse_host_mode(trimmed);
    if !trimmed.is_empty() && !trimmed.eq_ignore_ascii_case(mode.as_str()) {
        crate::log_warn!(
            "BARLINE_WIDGET_HOST={trimmed} 无法识别（可填 taskbar / popup），按默认 taskbar 处理"
        );
    }
    mode
}

/// 窗口样式（v1.15.0 / G3）：child 模式**必须**带 `WS_CHILD` 且不带 `WS_POPUP`。
pub fn widget_style(mode: HostMode) -> WINDOW_STYLE {
    match mode {
        HostMode::Taskbar => WS_CHILD,
        HostMode::Popup => WS_POPUP,
    }
}

/// 窗口扩展样式。
///
/// child 窗口没有 topmost 概念，`WS_EX_TOPMOST` 只用于 popup 回退模式；
/// 逐像素透明 / 不抢焦点 / 不进 Alt+Tab 两种模式一致。
pub fn widget_ex_style(mode: HostMode) -> WINDOW_EX_STYLE {
    let base = WS_EX_LAYERED // 逐像素 alpha + UpdateLayeredWindow
        | WS_EX_TOOLWINDOW // 不出现在 Alt+Tab / 任务视图
        | WS_EX_NOACTIVATE; // 点击不抢焦点
    match mode {
        HostMode::Popup => base | WS_EX_TOPMOST, // 与任务栏同层，保证在上
        HostMode::Taskbar => base,
    }
}

/// 把屏幕坐标矩形换算成父窗口客户区坐标——**纯函数**，可单测。
///
/// child 窗口的 `SetWindowPos` 坐标是**父客户区**坐标，而几何模块算出来的是
/// 屏幕坐标；任务栏贴着屏幕边时父客户区原点通常就是 `bar_rect` 左上角，
/// 但多显示器 / 高 DPI 下不能假设它一定等于 `(0,0)` 或任务栏的屏幕原点。
pub fn to_parent_client(target: RECT, parent_client_origin: POINT) -> RECT {
    RECT {
        left: target.left - parent_client_origin.x,
        top: target.top - parent_client_origin.y,
        right: target.right - parent_client_origin.x,
        bottom: target.bottom - parent_client_origin.y,
    }
}

/// 父窗口客户区原点（屏幕坐标）。查询失败按 `(0,0)` 处理——最坏只是坐标偏一点，
/// 下一次 1s 心跳的几何应用会纠正。
fn client_origin(parent: HWND) -> POINT {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: parent 是系统任务栏窗口；pt 是本地栈变量。
    let _ = unsafe { ClientToScreen(parent, &mut pt) };
    pt
}

/// 小组件窗口的宿主。
pub struct TaskbarHost {
    hwnd: HWND,
    /// 实际生效的宿主模式（请求 `taskbar` 但找不到任务栏时会退回 `Popup`）。
    mode: HostMode,
    /// child 模式的父窗口（`Shell_TrayWnd`）；popup 模式为 `None`。
    parent: Option<HWND>,
    visible: bool,
    /// 全屏遮挡态：窗口仍 visible，只是 Z 序被压到 `HWND_BOTTOM`（v1.5.6 / G3.5-A）。
    z_demoted: bool,
    /// child 模式最近一次应用的目标**客户区**矩形：`raise()` 用它纠回被外部改动的位置。
    last_client: RECT,
}

impl TaskbarHost {
    /// 创建窗口（初始隐藏）。`user_data` 会被写进 `GWLP_USERDATA`，供 WndProc 取回 `App*`。
    ///
    /// 默认挂到 `Shell_TrayWnd` 下；找不到任务栏（Explorer 重启中）时退回 popup，
    /// 保证「探测失败也不丢窗口」，下一次 `TaskbarCreated` 重建时会再试。
    pub fn attach(hinstance: HINSTANCE, target: RECT, user_data: isize) -> Result<Self> {
        let requested = host_mode();
        let mut mode = requested;
        let mut parent = None;
        if requested == HostMode::Taskbar {
            match crate::taskbar::geometry::shell_tray_hwnd() {
                Some(p) => parent = Some(p),
                None => {
                    crate::log_warn!("未找到 Shell_TrayWnd，本次退回 popup 宿主（TaskbarCreated 时会重建）");
                    mode = HostMode::Popup;
                }
            }
        }

        // child 的坐标是父客户区坐标；popup 是屏幕坐标。
        let origin = parent.map(client_origin).unwrap_or(POINT { x: 0, y: 0 });
        let client = to_parent_client(target, origin);
        let w = (client.right - client.left).max(1);
        let h = (client.bottom - client.top).max(1);

        // SAFETY: 类名已由 ui::widget_wnd::register_classes 注册；child 模式传入
        // `Shell_TrayWnd` 作父窗口 + `WS_CHILD`，popup 模式父窗口为 None + `WS_POPUP`；
        // lpparam 传 None，user_data 在创建后用 SetWindowLongPtrW 补写，
        // 避免依赖 WM_NCCREATE 的时序。
        let hwnd = unsafe {
            CreateWindowExW(
                widget_ex_style(mode),
                WIDGET_CLASS_NAME,
                WIDGET_TITLE,
                widget_style(mode),
                client.left,
                client.top,
                w,
                h,
                parent,
                None,
                Some(hinstance),
                None,
            )?
        };

        // 显式再 SetParent 一次：CreateWindowExW 传父窗口已经建立了父子关系，
        // 这里只是把意图写实（微软文档要求改父子关系必须先改 WS_CHILD 再 SetParent，
        // 我们创建时就已经是 WS_CHILD）。
        if let Some(p) = parent {
            // SAFETY: hwnd 刚创建且有效，p 是系统任务栏窗口；失败只记日志。
            if unsafe { SetParent(hwnd, Some(p)) }.is_err() {
                crate::log_warn!("SetParent(Shell_TrayWnd) 失败，窗口仍是 child 样式");
            }
        }

        let host = Self {
            hwnd,
            mode,
            parent,
            visible: false,
            z_demoted: false,
            last_client: client,
        };

        if user_data != 0 {
            // SAFETY: hwnd 刚创建且有效；GWLP_USERDATA 只存一个指针值，不解引用。
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    user_data,
                );
            }
        }

        crate::log_info!(
            "小组件窗口已创建：hwnd=0x{:X} 宿主={} parent=0x{:X} 位置=({},{}) 尺寸={w}×{h}",
            hwnd.0 as usize,
            mode.as_str(),
            parent.map(|p| p.0 as usize).unwrap_or(0),
            client.left,
            client.top
        );
        Ok(host)
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// 实际生效的宿主模式（可能因找不到任务栏而退回 popup）。
    pub fn mode(&self) -> HostMode {
        self.mode
    }

    /// 窗口是否仍然存在。
    ///
    /// child 窗口会随 `Shell_TrayWnd` 一起被 Explorer 销毁，而 App 里保存的
    /// `HWND` 只是个句柄值、不会自动变成 `None`——必须主动 `IsWindow` 探测，
    /// 否则重建逻辑永远不会触发（v1.15.0 / G4）。
    pub fn is_alive(&self) -> bool {
        // SAFETY: IsWindow 只查内核句柄表；对已销毁句柄返回 FALSE，不解引用。
        unsafe { IsWindow(Some(self.hwnd)).as_bool() }
    }

    /// 当前是否处于「Z 序已降级」的全屏遮挡态。
    pub fn z_demoted(&self) -> bool {
        self.z_demoted
    }

    /// 幂等地切换 Z 序（v1.5.6 / G3.5-A）。
    ///
    /// **永不隐藏窗口**：只调一次 `SetWindowPos`，`SWP_NOMOVE | SWP_NOSIZE |
    /// SWP_NOACTIVATE` 保证位置、尺寸、焦点都不变。状态相同直接返回 `Ok(())`，
    /// 因此 `App::apply_fullscreen_occlusion` 可以每帧重复调用而不产生重复副作用。
    pub fn set_z_demoted(&mut self, demoted: bool) -> Result<()> {
        if self.z_demoted == demoted {
            return Ok(());
        }
        // child 模式没有顶层 Z 序：全屏遮挡由「任务栏父窗口被系统裁剪 / 压住」天然完成，
        // 这里只同步状态位，不再调 SetWindowPos（`HWND_BOTTOM` / `HWND_TOPMOST`
        // 对子窗口无意义，调了反而可能破坏兄弟窗口次序）。
        if self.parent.is_some() {
            self.z_demoted = demoted;
            crate::log_info!(
                "小组件(child) 全屏遮挡状态 → {}（Z 序交给任务栏父窗口）",
                if demoted { "降级" } else { "恢复" }
            );
            return Ok(());
        }
        let target = insert_after_hwnd(demoted);
        // SAFETY: hwnd 有效且由本结构体独占；目标锚点是系统预定义常量
        // （HWND_BOTTOM / HWND_TOPMOST），三个 SWP_* 保证不移动、不改尺寸、不激活。
        let switched = unsafe {
            SetWindowPos(
                self.hwnd,
                Some(target),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )
        };
        // v1.5.6 补丁：**只有 SetWindowPos 成功后**才翻转 `self.z_demoted`。
        // 失败只记 debug 并保持旧值，留给 1s 只读 EXSTYLE 对账 / 下一次
        // `apply_fullscreen_occlusion` 重试——绝不出现「状态说已降级、窗口其实还在 topmost」。
        match switched {
            Ok(()) => {
                self.z_demoted = demoted;
                crate::log_info!(
                    "小组件 Z 序切换 → {}（hwnd=0x{:X}）",
                    if demoted { "BOTTOM" } else { "TOPMOST" },
                    self.hwnd.0 as usize
                );
                Ok(())
            }
            Err(e) => {
                crate::log_debug!(
                    "小组件 Z 序切换失败，保持旧值 z_demoted={}：{e}",
                    self.z_demoted
                );
                Err(e)
            }
        }
    }

    /// 无条件按当前 `z_demoted` **再发一次** Z 序（v1.5.6 / G3.5-A）。
    ///
    /// 供 Explorer 重启、appbar 的 `ABN_POSCHANGED` / `ABN_STATECHANGE`、
    /// 冻结期只读对账发现「被外部重新置顶」时使用。不做几何探测、不重绘。
    pub fn reassert_z_order(&self) -> Result<()> {
        // child 模式：只需在**兄弟窗口**里抬到最上（任务列表 / 托盘等子窗口不能压住我们），
        // 顺带把位置纠回目标——Explorer 若在布局时动过我们，这一秒就会拉回。
        if self.parent.is_some() {
            return self.place_child(HWND_TOP);
        }
        let target = insert_after_hwnd(self.z_demoted);
        // SAFETY: 同 set_z_demoted；只读 self 的布尔状态，不改变宿主内部状态。
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(target),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }

    /// 幂等地把窗口挪到新位置 / 新尺寸，并重新置顶。
    ///
    /// 用 `SWP_NOACTIVATE` 保证移动不会激活窗口（否则会打断用户当前输入）。
    pub fn apply_geometry(&mut self, target: RECT) -> Result<()> {
        // child 模式：屏幕坐标 → 父客户区坐标；同时在兄弟窗口里保持最上层。
        if let Some(p) = self.parent {
            self.last_client = to_parent_client(target, client_origin(p));
            return self.place_child(HWND_TOP);
        }
        let w = (target.right - target.left).max(1);
        let h = (target.bottom - target.top).max(1);
        // v1.5.6 / G3.5-A：所有 relayout / 可见性变更路径的 Z 序总闸——
        // 遮挡态下任何几何应用都必须继续用 HWND_BOTTOM，否则一次重排就会把小组件
        // 重新抬回全屏窗口上方。其余参数与 flags 一字不改。
        // SAFETY: hwnd 有效；选中锚点 + SWP_NOACTIVATE 的组合不会改变焦点。
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(insert_after_hwnd(self.z_demoted)),
                target.left,
                target.top,
                w,
                h,
                SWP_NOACTIVATE,
            )?;
        }
        Ok(())
    }

    /// child 模式：按 `last_client` 重新摆放（并保持兄弟窗口最上层）。
    fn place_child(&self, insert: HWND) -> Result<()> {
        let c = self.last_client;
        let w = (c.right - c.left).max(1);
        let h = (c.bottom - c.top).max(1);
        // SAFETY: hwnd 有效且是任务栏的子窗口；坐标是父客户区坐标；不激活。
        unsafe {
            SetWindowPos(self.hwnd, Some(insert), c.left, c.top, w, h, SWP_NOACTIVATE)?;
        }
        Ok(())
    }

    /// 读窗口**实际**的屏幕矩形（诊断用，v1.2.0）。
    ///
    /// 为什么需要它：`target_rect` 是我们「以为」窗口在哪，
    /// 而 `UpdateLayeredWindow` 的 `pptdst` 会改位置——两条路径一旦不一致，
    /// 小组件就会「莫名位移」。G5 的「截图时左移」就是靠对比这两个矩形定位的。
    pub fn window_rect(&self) -> Option<RECT> {
        let mut r = RECT::default();
        // SAFETY: hwnd 有效；r 是本地栈变量，GetWindowRect 只写它。
        match unsafe { GetWindowRect(self.hwnd, &mut r) } {
            Ok(()) => Some(r),
            Err(_) => None,
        }
    }

    /// 仅重新置顶（z-order 维持，§10.5）。
    pub fn raise(&self) -> Result<()> {
        // child 模式：保持在任务栏兄弟窗口的最上层，并顺带纠回目标矩形
        // （Explorer 重排任务栏子窗口时可能动过我们）。子窗口没有 topmost 概念。
        if self.parent.is_some() {
            return self.place_child(HWND_TOP);
        }
        // v1.5.6 / G3.5-A：遮挡态下绝不把小组件抬回 topmost 带（双保险，
        // App::ensure_on_top 里另有一层门控）。
        if self.z_demoted {
            return Ok(());
        }
        // SAFETY: 同上；尺寸位置都不变，只调整 z-order。
        unsafe {
            SetWindowPos(
                self.hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOACTIVATE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                    | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE,
            )?;
        }
        Ok(())
    }

    /// 呈现一帧。
    ///
    /// `hdc` 里的内容必须是**预乘 alpha 的 BGRA**，且与 `(w, h)` 一致。
    /// `crkey` 在 `ULW_ALPHA` 模式下被忽略，但签名要求传值（不是 `Option`）。
    pub fn present(&self, hdc: HDC, x: i32, y: i32, w: i32, h: i32) -> Result<()> {
        // child 模式：位置完全交给 `SetWindowPos`（apply_geometry / raise），
        // `pptDst` 传 NULL 表示「位置不变」（微软文档允许）。这样避免
        // 「屏幕坐标 vs 父客户区坐标」两套语义在同一窗口上互相打架。
        let pos = POINT { x, y };
        let dst: Option<*const POINT> = if self.parent.is_some() {
            None
        } else {
            Some(&pos)
        };
        let size = SIZE { cx: w, cy: h };
        let src = POINT { x: 0, y: 0 };
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };

        // SAFETY: hdcdst 传 None + pptdst 传 Some → popup 模式窗口位置由 pptdst 决定；
        // child 模式 pptdst 传 None，位置由 SetWindowPos 维护。hdcsrc 是有效的内存 DC。
        unsafe {
            UpdateLayeredWindow(
                self.hwnd,
                None,
                dst,
                Some(&size),
                Some(hdc),
                Some(&src),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            )
        }
    }

    /// 显示 / 隐藏。显示用 `SW_SHOWNOACTIVATE`，绝不激活窗口。
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible == visible {
            return;
        }
        // SAFETY: hwnd 有效；两个 show 命令都不改变焦点。
        unsafe {
            let _ = ShowWindow(
                self.hwnd,
                if visible { SW_SHOWNOACTIVATE } else { SW_HIDE },
            );
        }
        self.visible = visible;
        // v1.5.6 / G3.5-A：遮挡态下 ShowWindow 之后补一次 Z 序对账（防御性、幂等）。
        // 绝不在这里 SW_HIDE 全屏遮挡——「只调 Z 序、永不隐藏」是本轮铁律。
        if visible && self.z_demoted {
            let _ = self.reassert_z_order();
        }
        crate::log_debug!("小组件窗口可见性 → {visible}");
    }

    /// 销毁窗口（退出路径）。`Drop` 里不自动做，避免和 `PostQuitMessage` 抢时序。
    pub fn destroy(self) {
        // SAFETY: hwnd 由本结构体独占；DestroyWindow 后句柄失效，self 随即被消耗。
        unsafe {
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hwnd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.5.6 / G3.5-A：Z 序锚点常量映射真值表。
    /// 关键回归：**降级必须是 `HWND_BOTTOM` 而不是 `HWND_NOTOPMOST`**——
    /// 后者仍会盖在「非 topmost 的全屏窗口」上方。
    #[test]
    fn z_insert_after_maps_demoted_to_bottom_and_normal_to_topmost() {
        assert_eq!(z_insert_after(false), HWND_TOPMOST.0 as isize);
        assert_eq!(z_insert_after(true), HWND_BOTTOM.0 as isize);
        assert_ne!(z_insert_after(true), z_insert_after(false));

        // 常量本身的取值（windows 0.62.2）：BOTTOM=1 / TOPMOST=-1 / NOTOPMOST=-2。
        assert_eq!(HWND_BOTTOM.0 as isize, 1);
        assert_eq!(HWND_TOPMOST.0 as isize, -1);
        assert_eq!(
            windows::Win32::UI::WindowsAndMessaging::HWND_NOTOPMOST.0 as isize,
            -2
        );
        assert_ne!(
            z_insert_after(true),
            windows::Win32::UI::WindowsAndMessaging::HWND_NOTOPMOST.0 as isize,
            "HWND_NOTOPMOST 不能用于降级"
        );

        // 往返还原成 HWND 后必须逐位一致。
        assert_eq!(insert_after_hwnd(false), HWND_TOPMOST);
        assert_eq!(insert_after_hwnd(true), HWND_BOTTOM);
    }

    /// 幂等性：同一个 want 反复调用得到同一个锚点，不会漂移。
    #[test]
    fn z_insert_after_is_stable_under_repeated_calls() {
        for want in [false, true, true, false, false] {
            let first = z_insert_after(want);
            for _ in 0..8 {
                assert_eq!(z_insert_after(want), first);
                assert_eq!(insert_after_hwnd(want), HWND(first as *mut core::ffi::c_void));
            }
        }
    }

    // ------------------------------------------- v1.15.0 / G3：宿主模式

    /// 环境变量解析：只认 `popup`，其余（含空 / 大小写 / 空白）一律默认 taskbar。
    #[test]
    fn parse_host_mode_defaults_to_taskbar() {
        assert_eq!(parse_host_mode(""), HostMode::Taskbar);
        assert_eq!(parse_host_mode("   "), HostMode::Taskbar);
        assert_eq!(parse_host_mode("taskbar"), HostMode::Taskbar);
        assert_eq!(parse_host_mode("TASKBAR"), HostMode::Taskbar);
        assert_eq!(parse_host_mode(" popup "), HostMode::Popup);
        assert_eq!(parse_host_mode("Popup"), HostMode::Popup);
        assert_eq!(
            parse_host_mode("garbage"),
            HostMode::Taskbar,
            "无法识别的值按默认处理"
        );
    }

    /// 两种模式必须是**互斥**的窗口样式：child 不许带 WS_POPUP，popup 不许带 WS_CHILD。
    #[test]
    fn widget_style_is_exclusive_per_mode() {
        let child = widget_style(HostMode::Taskbar);
        assert_eq!(child.0 & WS_CHILD.0, WS_CHILD.0, "taskbar 模式必须是 WS_CHILD");
        assert_eq!(child.0 & WS_POPUP.0, 0, "child 模式绝不能带 WS_POPUP");

        let popup = widget_style(HostMode::Popup);
        assert_eq!(popup.0 & WS_POPUP.0, WS_POPUP.0, "popup 模式必须是 WS_POPUP");
        assert_eq!(popup.0 & WS_CHILD.0, 0, "popup 模式绝不能带 WS_CHILD");
    }

    /// 公共扩展样式一致；只有 popup 带 TOPMOST（child 没有 topmost 概念）。
    #[test]
    fn widget_ex_style_drops_topmost_for_child() {
        for mode in [HostMode::Taskbar, HostMode::Popup] {
            let ex = widget_ex_style(mode);
            assert_eq!(ex.0 & WS_EX_LAYERED.0, WS_EX_LAYERED.0, "{mode:?} 必须分层");
            assert_eq!(ex.0 & WS_EX_NOACTIVATE.0, WS_EX_NOACTIVATE.0);
            assert_eq!(ex.0 & WS_EX_TOOLWINDOW.0, WS_EX_TOOLWINDOW.0);
        }
        assert_eq!(
            widget_ex_style(HostMode::Taskbar).0 & WS_EX_TOPMOST.0,
            0,
            "child 模式不该带 WS_EX_TOPMOST"
        );
        assert_eq!(
            widget_ex_style(HostMode::Popup).0 & WS_EX_TOPMOST.0,
            WS_EX_TOPMOST.0,
            "popup 回退模式必须保持 TOPMOST"
        );
    }

    /// 屏幕坐标 → 父客户区坐标：偏移必须整体平移，宽高不变（含负偏移 / 副屏）。
    #[test]
    fn to_parent_client_translates_without_resizing() {
        let target = RECT {
            left: 2180,
            top: 1392,
            right: 2560,
            bottom: 1440,
        };
        let client = to_parent_client(target, POINT { x: 0, y: 1392 });
        assert_eq!(
            client,
            RECT {
                left: 2180,
                top: 0,
                right: 2560,
                bottom: 48
            }
        );
        assert_eq!(client.right - client.left, target.right - target.left);
        assert_eq!(client.bottom - client.top, target.bottom - target.top);

        // 副屏（负坐标）/ 客户区原点不在 0：只做平移
        let target = RECT {
            left: -1920,
            top: -100,
            right: -1700,
            bottom: -52,
        };
        let client = to_parent_client(target, POINT { x: -1920, y: -148 });
        assert_eq!(client.left, 0);
        assert_eq!(client.top, 48);
        assert_eq!(client.right, 220);
        assert_eq!(client.bottom, 96);
    }
}
