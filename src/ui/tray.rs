//! 托盘图标（`TASKS.md` T14 / PRD P0-12）。
//!
//! ## 为什么托盘要自己的窗口
//!
//! `Shell_NotifyIconW` 的回调消息发给我们指定的 `HWND`，而「点别处自动消失」需要
//! 一个能前台化的窗口来持有捕获/焦点。小组件窗口是 `WS_EX_NOACTIVATE`
//! （**按设计不抢焦点**），消息窗是 `HWND_MESSAGE`（没有 Z 序，无法前台化）。
//! 所以托盘自己建一个**隐藏的普通顶层窗口**，专管图标与菜单。
//!
//! v1.20.0（G5）起托盘右键菜单**不再用系统原生 `TrackPopupMenuEx`**，而是复用
//! [`super::menu`] / [`super::flyout`] 的那一套自绘 Win11 jump list 菜单——两处
//! 右键菜单逐项一致，只有弹出锚点不同（这里贴托盘图标）。
//!
//! ## Explorer 重启
//!
//! `TaskbarCreated` 广播之后图标会消失，必须重新 `NIM_ADD`。广播由小组件窗口
//! 收到（`App::on_taskbar_created`），那里会回调 [`Tray::add`] 重加图标。

use windows::core::{w, PCWSTR, Result};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, DestroyWindow, GetSystemMetrics, GetWindowLongPtrW, LoadImageW, RegisterClassW,
    GWLP_USERDATA, IMAGE_ICON, LR_DEFAULTCOLOR, SM_CXSMICON, WM_DISPLAYCHANGE, WM_LBUTTONDBLCLK,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_THEMECHANGED, WM_TIMER,
    WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use crate::i18n::{self, Lang};
use crate::platform::wide::to_wide;

/// 托盘窗口类名。
pub const TRAY_CLASS_NAME: PCWSTR = w!("BarlineTrayWnd");
/// 托盘图标 id（`Shell_NotifyIconW` 的 `uID`）。
const TRAY_UID: u32 = 1;
/// 托盘窗口上的单击判定定时器 id。
pub const TIMER_SINGLE_CLICK: usize = 1;
/// 图标资源 id（`assets/barline.rc`）：**1 = 深色字形**（给浅色任务栏），
/// **2 = 浅色字形**（给深色任务栏）。两个 ICO 都由 `build.rs` 用同一份
/// `render::icon_geom` 生成，所以托盘上的双音符与小组件里的逐像素同源。
const ICON_DARK_ID: usize = 1;
const ICON_LIGHT_ID: usize = 2;
/// 按「任务栏是否深色」选图标资源 id。
///
/// 纯函数：深色任务栏必须配**浅色字形**，否则黑色图标在深色托盘上等于隐形。
/// 单测锁住这条映射，避免以后又变成「只有一个图标、谁都不换」。
pub fn icon_id_for(dark_taskbar: bool) -> usize {
    if dark_taskbar {
        ICON_LIGHT_ID
    } else {
        ICON_DARK_ID
    }
}

/// 按任务栏明暗与当前 DPI 加载托盘图标。
///
/// 尺寸取 `SM_CXSMICON`（100% DPI 是 16，150% 是 24）。旧代码写死 16×16，
/// 高 DPI 下 Windows 只能把 16px 位图拉大 → 托盘里的双音符发虚。
fn load_icon(hinstance: HINSTANCE, dark: bool) -> isize {
    // SAFETY: GetSystemMetrics 无参数副作用，返回当前 DPI 下的小图标边长。
    let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
    // SAFETY: 图标资源由本模块的 exe 持有，进程存活期间一直有效；
    // 资源 id 由 `icon_id_for` 决定，恒为 1 或 2。
    unsafe {
        LoadImageW(
            Some(hinstance),
            PCWSTR(icon_id_for(dark) as *const u16),
            IMAGE_ICON,
            size,
            size,
            LR_DEFAULTCOLOR,
        )
    }
    .map(|h| h.0 as isize)
    .unwrap_or(0)
}

/// 托盘图标句柄 + 宿主窗口。
pub struct Tray {
    hwnd: HWND,
    icon: isize,
    added: bool,
    /// 实例句柄：主题切换时要重新 `LoadImageW`。
    hinstance: HINSTANCE,
    /// 当前图标是按「深色任务栏」选的（即用的是浅色字形）。
    dark: bool,
}

impl Tray {
    /// 注册窗口类并创建一个隐藏的顶层窗口。
    ///
    /// `user_data` 会在创建后写进 `GWLP_USERDATA`（与小组件窗口同样的约定）。
    pub fn install(hinstance: HINSTANCE, user_data: isize) -> Result<Self> {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_proc),
            hInstance: hinstance,
            lpszClassName: TRAY_CLASS_NAME,
            ..Default::default()
        };
        // SAFETY: wc 是本地栈结构体、字段已填全；重复注册返回 0 不视为错误。
        unsafe {
            RegisterClassW(&wc);
        }
        // SAFETY: 类已注册；父窗口为 None 保证是 top-level（前台化菜单需要）；
        // 尺寸为 0 且不 Show 出来——它只用来收消息。
        let hwnd = unsafe {
            windows::Win32::UI::WindowsAndMessaging::CreateWindowExW(
                WS_EX_TOOLWINDOW,
                TRAY_CLASS_NAME,
                w!("BarlineTray"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )?
        };
        if user_data != 0 {
            // SAFETY: hwnd 刚创建且有效；只写一个指针值到 GWLP_USERDATA。
            unsafe {
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    GWLP_USERDATA,
                    user_data,
                );
            }
        }
        // 图标按任务栏明暗二选一（v1.14.0）：深色任务栏用浅色字形，反之用深色。
        let dark = crate::platform::system_taskbar_theme_dark();
        let icon = load_icon(hinstance, dark);

        crate::log_debug!("托盘窗口已创建：hwnd=0x{:X} icon={icon}", hwnd.0 as usize);
        Ok(Self {
            hwnd,
            icon,
            added: false,
            hinstance,
            dark,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    /// `NIM_ADD`：常驻通知区。Explorer 重启后要再调一次。
    pub fn add(&mut self, lang: Lang) {
        let mut d = self.data(lang);
        // SAFETY: d 是本地结构体且 cbSize 已填；Shell_NotifyIconW 只读它。
        let ok = unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
        self.added = ok.as_bool();
        if self.added {
            crate::log_info!("托盘图标已添加（tip={}）", i18n::t(lang, "tray.tip"));
        } else {
            crate::log_warn!("托盘图标添加失败（Explorer 可能未就绪）");
        }
        let _ = &mut d;
    }

    /// `NIM_MODIFY`：语言 / tooltip 变化后刷新。
    pub fn refresh(&mut self, lang: Lang) {
        if !self.added {
            self.add(lang);
            return;
        }
        let d = self.data(lang);
        // SAFETY: 同上。
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool() {
            crate::log_debug!("托盘图标已刷新");
        } else {
            // 图标可能因为 Explorer 重启掉了，重新加一次
            self.added = false;
            self.add(lang);
        }
    }

    /// 系统 / 任务栏明暗变化后重挑图标（v1.14.0）。
    ///
    /// 由 `WM_SETTINGCHANGE` 调用：用户在系统设置里切「浅色 / 深色」后，
    /// 托盘里的双音符必须在 1 秒内换到对比色那一版，否则黑图标贴在深色
    /// 托盘上就是一团看不见的方块。明暗没变时零动作（不重建、不刷新）。
    pub fn sync_theme(&mut self, lang: Lang) {
        let dark = crate::platform::system_taskbar_theme_dark();
        if dark == self.dark {
            return;
        }
        let icon = load_icon(self.hinstance, dark);
        if icon == 0 {
            crate::log_warn!("主题切换后重新加载托盘图标失败，保持原图");
            return;
        }
        self.dark = dark;
        self.icon = icon;
        crate::log_info!(
            "任务栏明暗变化 → 托盘图标换成{}字形",
            if dark { "浅色" } else { "深色" }
        );
        self.refresh(lang);
    }

    /// `NIM_DELETE`：退出前必须调，否则通知区留一个死图标。
    pub fn delete(&mut self) {
        if !self.added {
            return;
        }
        let d = self.data(Lang::Zh);
        // SAFETY: 同上。
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &d) };
        self.added = false;
        crate::log_debug!("托盘图标已移除");
    }

    /// 弹一次气泡提示（`NIF_INFO`）。
    ///
    /// 用途：首启发现快捷键被占用时提示用户改绑（不弹 MessageBox 打断操作）。
    /// `warning == true` 用黄色感叹号图标。
    pub fn show_balloon(&self, lang: Lang, title: &str, text: &str, warning: bool) {
        if !self.added {
            return;
        }
        let mut d = self.data(lang);
        d.uFlags = NIF_INFO;
        d.dwInfoFlags = if warning { NIIF_WARNING } else { NIIF_INFO };
        copy_into(&mut d.szInfoTitle, title);
        copy_into(&mut d.szInfo, text);
        // SAFETY: d 是本地结构体且 cbSize 已填；NIM_MODIFY + NIF_INFO 是文档规定的气泡用法。
        if unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool() {
            crate::log_info!("托盘气泡已弹出：{title} / {text}");
        } else {
            crate::log_warn!("托盘气泡弹出失败");
        }
    }
}

impl Tray {
/// 组装 `NOTIFYICONDATAW`。
    fn data(&self, lang: Lang) -> NOTIFYICONDATAW {
        let mut d = NOTIFYICONDATAW {
            cbSize: core::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: TRAY_UID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: crate::platform::wake::WM_BARLINE_TRAY,
            hIcon: windows::Win32::UI::WindowsAndMessaging::HICON(self.icon as *mut core::ffi::c_void),
            ..Default::default()
        };
        copy_into(&mut d.szTip, i18n::t(lang, "tray.tip"));
        d
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.delete();
        if !self.hwnd.is_invalid() {
            // SAFETY: hwnd 由本结构体独占；DestroyWindow 后句柄失效，结构体随即丢弃。
            unsafe {
                let _ = DestroyWindow(self.hwnd);
            }
        }
    }
}

/// 把 `&str` 拷进定长 UTF-16 缓冲（截断而不是 panic）。
fn copy_into(dst: &mut [u16], src: &str) {
    let wide = to_wide(src);
    let n = wide.len().min(dst.len());
    dst[..n].copy_from_slice(&wide[..n]);
}

/// child 宿主需要由顶层窗口代收的广播（v1.15.0 / G4）。
///
/// `HWND_BROADCAST` 只投递给 **top-level** 窗口；小组件挂进任务栏后变成 child，
/// 自己收不到这些消息，所以由托盘窗口（隐藏的 top-level）代收再转给 `App`。
///
/// * popup 模式下小组件自己就能收到，`child_host == false` 时**不转发**，
///   否则同一条广播会被处理两次；
/// * 消息 id 必须用注册后的 `TaskbarCreated`（不是固定常量），所以由调用方传入。
///
/// 纯函数，可单测。
pub fn should_forward_broadcast(msg: u32, taskbar_created: u32, child_host: bool) -> bool {
    if !child_host {
        return false;
    }
    msg == taskbar_created
        || msg == WM_SETTINGCHANGE
        || msg == WM_THEMECHANGED
        || msg == WM_DISPLAYCHANGE
}

/// 托盘窗口过程：只处理回调消息，其余交回系统。
unsafe extern "system" fn tray_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == crate::platform::wake::WM_BARLINE_TRAY {
        // SAFETY: 只读 GWLP_USERDATA 槽（存的是 App* 或 0），不解引用空指针。
        let app = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut crate::app::App };
        if !app.is_null() {
            // SAFETY: 本函数在 UI 线程执行，app 由 App::bootstrap 的 Box 持有，
            // 生命周期覆盖整个消息泵，不存在并发别名。
            if let Some(r) = unsafe { (*app).on_tray_message(lparam) } {
                return r;
            }
        }
        return LRESULT(0);
    }

    // 左键单击判定定时器到点：App 侧确认不是双击后执行单击动作。
    if msg == WM_TIMER && wparam.0 == TIMER_SINGLE_CLICK {
        // SAFETY: 同 WM_BARLINE_TRAY 分支，只读 GWLP_USERDATA。
        let app = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut crate::app::App };
        if !app.is_null() {
            // SAFETY: UI 线程内独占访问，App 生命周期覆盖整个消息泵。
            unsafe {
                (*app).on_tray_single_click_timeout();
            }
        }
        return LRESULT(0);
    }

    // v1.15.0 / G4：child 宿主的广播转发（TaskbarCreated / 设置 / 主题 / 显示配置）。
    // SAFETY: 同 WM_BARLINE_TRAY 分支，只读 GWLP_USERDATA，不解引用空指针。
    let app = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut crate::app::App };
    if !app.is_null() {
        let created = crate::ui::widget_wnd::taskbar_created_message();
        // SAFETY: 同上，UI 线程内独占访问。
        let child_host = unsafe { (*app).widget_is_child_host() };
        if should_forward_broadcast(msg, created, child_host) {
            // SAFETY: 同上；三个入口都只做内存态更新 / SetTimer，不弹模态框。
            unsafe {
                if msg == created {
                    (*app).on_taskbar_created();
                } else if msg == WM_DISPLAYCHANGE {
                    (*app).on_display_changed();
                } else {
                    (*app).on_setting_changed();
                }
            }
            return LRESULT(0);
        }
    }

    // SAFETY: 未处理的消息交回系统默认处理。
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// 从回调的 `lparam` 解析鼠标事件（`LOWORD(lparam)`）。
pub fn mouse_event_of(lparam: LPARAM) -> u32 {
    (lparam.0 as u32) & 0xFFFF
}

/// 是否是「右键抬起」（弹菜单）。
pub fn is_right_up(lparam: LPARAM) -> bool {
    mouse_event_of(lparam) == WM_RBUTTONUP
}

/// 是否是「左键单击抬起」（单击动作）。
pub fn is_left_up(lparam: LPARAM) -> bool {
    mouse_event_of(lparam) == WM_LBUTTONUP
}

/// 是否是「左键按下」（用于清掉上一轮双击的吞抬起标记）。
pub fn is_left_down(lparam: LPARAM) -> bool {
    mouse_event_of(lparam) == WM_LBUTTONDOWN
}

/// 是否是「左键双击」。
pub fn is_double_click(lparam: LPARAM) -> bool {
    mouse_event_of(lparam) == WM_LBUTTONDBLCLK
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.20.0（G5）：托盘右键菜单不再自带一套模型，而是与小组件**共用**
    /// `ui::menu::menu_items`（逐项一致，只有弹出锚点不同）。
    ///
    /// 锁两件事：① 托盘源码里不许再出现系统原生菜单 API（那会绕过自绘 flyout，
    /// 也会让菜单多出第二份外观/行为）；② 共用模型的五项与顺序保持稳定。
    /// 历史：v1.3.1 → v1.19.0 的「显示 / 隐藏小组件」已整项删除；G2 又把
    /// 「拉黑 / 恢复当前应用」移出菜单——媒体筛选只留设置页入口。
    #[test]
    fn tray_menu_shares_the_widget_model() {
        let src = include_str!("tray.rs");
        let body = &src[..src.find("#[cfg(test)]").expect("必须有测试模块")];
        // 注释里会解释「为什么不用 TrackPopupMenuEx」，判据只看代码行。
        let code: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for gone in ["CreatePopupMenu", "TrackPopupMenuEx", "AppendMenuW"] {
            assert!(!code.contains(gone), "托盘不许再用系统原生菜单：{gone}");
        }
        let items = super::super::menu::menu_items(
            &crate::config::Config::default(),
            Lang::Zh,
            "1.20.0",
        );
        assert_eq!(items.len(), 5, "两处共用的菜单是五项");
        assert_eq!(items[0].label, "显示歌词");
        assert_eq!(items[1].label, "主界面");
        assert_eq!(items[2].label, "设置");
        assert_eq!(items[3].label, "版本 v1.20.0");
        assert_eq!(items[4].label, "退出");
        for gone in ["拉黑当前应用", "恢复当前应用", "显示小组件", "隐藏小组件"] {
            assert!(
                !items.iter().any(|i| i.label == gone),
                "菜单仍残留旧项：{gone}"
            );
        }
    }

    #[test]
    fn lparam_low_word_is_the_mouse_event() {
        // 回调消息的 lParam 低 16 位是鼠标事件，高位是图标 id
        let lp = LPARAM(((TRAY_UID as isize) << 16) | WM_RBUTTONUP as isize);
        assert!(is_right_up(lp));
        assert!(!is_double_click(lp));
        let lp2 = LPARAM(((TRAY_UID as isize) << 16) | WM_LBUTTONDBLCLK as isize);
        assert!(is_double_click(lp2));
        assert!(!is_right_up(lp2));
        let lp3 = LPARAM(((TRAY_UID as isize) << 16) | WM_LBUTTONUP as isize);
        assert!(is_left_up(lp3));
        assert!(!is_double_click(lp3));
        let lp4 = LPARAM(((TRAY_UID as isize) << 16) | WM_LBUTTONDOWN as isize);
        assert!(is_left_down(lp4));
        assert!(!is_left_up(lp4));
    }

    // --------------------------------- v1.15.0（G4）：广播转发闸门

    /// child 模式：四类广播必须转发（小组件自己收不到）。
    #[test]
    fn child_host_forwards_all_forwardable_broadcasts() {
        let created = 0xC0DE;
        for msg in [created, WM_SETTINGCHANGE, WM_THEMECHANGED, WM_DISPLAYCHANGE] {
            assert!(
                should_forward_broadcast(msg, created, true),
                "child 必须转发 msg=0x{msg:X}"
            );
        }
        // 无关消息一律不转发
        assert!(!should_forward_broadcast(WM_LBUTTONDBLCLK, created, true));
        assert!(!should_forward_broadcast(0, created, true));
    }

    /// popup 模式：小组件自己是 top-level，广播直接到达，托盘不许重复处理。
    #[test]
    fn popup_host_never_forwards() {
        let created = 0xC0DE;
        for msg in [created, WM_SETTINGCHANGE, WM_THEMECHANGED, WM_DISPLAYCHANGE] {
            assert!(
                !should_forward_broadcast(msg, created, false),
                "popup 模式不许重复处理 msg=0x{msg:X}"
            );
        }
    }
}
