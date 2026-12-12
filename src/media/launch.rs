//! 点击封面 → 激活播放器主窗口（`ARCHITECTURE.md` §14.5 / R3 拍板 / T09 第 3 条）。
//!
//! ## 两级策略（按序尝试，通常 ≤ 1.5s，最坏 ~3s；v1.1.16 起**没有网页回退**）
//!
//! ```text
//! a. 拿 PID（候选列表）：
//!      ① session.process_id（WASAPI 兜底时直接有）
//!      ② 枚举音频会话，IAudioSessionControl2::GetProcessId，
//!         按「进程名 / AUMID 关键字」匹配（SMTC 不给 PID 时的主路径）
//!      ③ CreateToolhelp32Snapshot 按进程名反查
//!    → EnumWindows 找该 PID 的「最像主窗口」的顶层窗口——
//!      **隐藏窗口也参与**（托盘最小化 = 窗口被 Hide），可见窗口优先打分
//!    → 可见窗口：SW_RESTORE + SetForegroundWindow（AttachThreadInput 重试 3 次）
//!    → 托盘隐藏窗口：**不直接 ShowWindow**——Electron/CEF 的输入管线会留在
//!      隐藏态，窗口能显示但整窗点不动。按序让应用自己恢复：
//!        ① Electron：向 `Electron_NotifyIconHostWindow` 发 `WM_APP+1` /
//!           `WM_LBUTTONDOWN`（`wParam` = 图标 id）——等价于点托盘图标，
//!           零鼠标、毫秒级；
//!        ② 通用：点它自己的托盘图标（一次 SendInput 原子批次，光标立即回位）；
//!        ③ 最后兜底：再启动自身 exe，由 `second-instance` 回调 show()
//!           （慢，只在 ①② 都失败时走）。
//! b. 找不到窗口 → IApplicationActivationManager::ActivateApplication(aumid)
//!      （打包应用 / UWP 的正规激活通道）
//! ```
//!
//! v1.1.16（问题 7）：**网页回退（打开官网 / Bing 搜索）已删除**——用户实测
//! 网易云托盘最小化时被带到 music.163.com、汽水被带到「未知播放器 官网」搜索页，
//! 都是回退路径干的。找不到窗口就如实记日志并放弃，绝不打开浏览器。
//!
//! ## 为什么 `SetForegroundWindow` 会失败
//!
//! Windows 限制「非前台进程不能抢前台」。我们是被用户点击触发的，通常有前台权限，
//! 但播放器自己刚被点过、或前台锁被别的程序持有时仍会失败。
//! 标准绕过办法：`AttachThreadInput(当前线程, 目标线程, true)` → `SetForegroundWindow`
//! → `AttachThreadInput(..., false)`。这是本模块 `force_foreground()` 做的事。
//!
//! ## 线程
//!
//! 全部调用都在 UI 线程（T0）同步执行：没有 `IAsyncOperation::join()`，
//! WASAPI 的 `Activate` 是同步 COM 调用，`EnumWindows` 也是同步的。
//! 可见窗口的成功路径 5–40ms；托盘隐藏态的托盘消息成功路径通常 <100ms，
//! 失败才依次等托盘点击 / second-instance（各最长 1.5s，只在失败路径发生）。

use windows::core::{Interface, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, MAX_PATH, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
    TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, CreateProcessW, OpenProcess, QueryFullProcessImageNameW, CREATE_NO_WINDOW,
    PROCESS_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows::Win32::UI::Shell::{
    ApplicationActivationManager, IApplicationActivationManager, ACTIVATEOPTIONS,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, IsWindowEnabled, SetActiveWindow, SetFocus,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    keybd_event, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect,
    GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, PostMessageW,
    SetForegroundWindow, ShowWindow, SwitchToThisWindow, GWL_EXSTYLE, GW_OWNER, SW_RESTORE,
    WM_APP, WM_LBUTTONDOWN, WS_EX_TOOLWINDOW,
};

use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator,
};

use crate::media::MediaSessionInfo;
use core::time::Duration;
use std::collections::HashMap;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// Electron `NotifyIconHost` 的宿主窗口类名（`notify_icon_host.cc`）。
const ELECTRON_TRAY_HOST_CLASS: &str = "Electron_NotifyIconHostWindow";
/// `NotifyIconHost::kNotifyIconMessage`：托盘回调消息号。
const ELECTRON_TRAY_MESSAGE: u32 = WM_APP + 1;
/// Electron 的 `WndProc` 只把 `WM_LBUTTONDOWN` 当左键点击。
const ELECTRON_TRAY_CLICK: u32 = WM_LBUTTONDOWN;

/// 类名是否 Electron 托盘宿主（大小写不敏感）。
fn is_electron_tray_host(class: &str) -> bool {
    class.eq_ignore_ascii_case(ELECTRON_TRAY_HOST_CLASS)
}

/// 激活结果（用于日志与验收）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Activation {
    /// 找到了可见主窗口并成功置前
    Window,
    /// 托盘隐藏态：直接发 Electron 托盘宿主消息（零鼠标、毫秒级）
    TrayMessage,
    /// 托盘隐藏态：再启动自身 exe，由应用的单实例回调恢复
    SecondInstance,
    /// 托盘隐藏态：点击应用自己的托盘图标恢复
    Tray,
    /// 走了 AUMID 激活
    Aumid,
    /// 全部失败
    Failed,
}

impl Activation {
    pub fn as_str(self) -> &'static str {
        match self {
            Activation::Window => "window",
            Activation::TrayMessage => "tray-message",
            Activation::SecondInstance => "second-instance",
            Activation::Tray => "tray",
            Activation::Aumid => "aumid",
            Activation::Failed => "failed",
        }
    }
}

/// 点击封面：把当前播放器拉到前台。永不 panic、永不返回错误。
///
/// v1.1.16（问题 7）：**没有网页回退**——找不到窗口就记日志放弃，
/// 绝不打开浏览器（旧回退会把网易云带去官网、未知播放器带去 Bing 搜索）。
pub fn activate_player(session: &MediaSessionInfo) -> Activation {
    let pids = resolve_pids(session);
    crate::log_info!(
        "激活播放器：app={} aumid={} process={} pids={:?}",
        session.app_name,
        session.aumid,
        session.process_name,
        pids
    );

    // ---- a. 按候选 PID 逐个找主窗口（含托盘最小化的隐藏窗口）----
    for pid in &pids {
        let Some(hwnd) = find_main_window(*pid) else {
            continue;
        };
        // SAFETY: 标准窗口查询。
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };

        if visible {
            if show_and_foreground(hwnd) {
                crate::log_info!("已激活播放器窗口 hwnd=0x{:X} pid={pid}", hwnd.0 as usize);
                return Activation::Window;
            }
            crate::log_debug!("pid={pid} 找到可见窗口但置前失败，继续下一个候选");
            continue;
        }

        // 托盘隐藏态：外部 ShowWindow 会让 Electron/CEF 的输入管线留在隐藏态
        // （窗口能显示，但整窗点不动）。必须让应用自己走 show()。
        crate::log_info!("pid={pid} 主窗口处于托盘隐藏态，走应用自身恢复通道");

        // ① 最快：Electron 托盘宿主消息（等价于点托盘图标，但不动鼠标）。
        if let Some(main) = tray_message_activate(*pid) {
            crate::log_info!(
                "已通过托盘消息恢复播放器 hwnd=0x{:X} pid={pid}",
                main.0 as usize
            );
            return Activation::TrayMessage;
        }

        // ② 通用：点它自己的托盘图标（原子批次，光标立即回位）。
        if let Some(main) = tray_click_activate(*pid) {
            crate::log_info!(
                "已通过托盘图标点击恢复播放器 hwnd=0x{:X} pid={pid}",
                main.0 as usize
            );
            return Activation::Tray;
        }

        // ③ 最后兜底：再启动自身 exe（慢，但零鼠标；只在 ①② 都失败时走）。
        if should_try_second_instance(*pid) && second_instance_activate(*pid) {
            crate::log_info!("已通过 second-instance 唤起播放器 pid={pid}");
            return Activation::SecondInstance;
        }

        // 非 Electron 应用保留旧的 ShowWindow 路径：多数 Win32 应用没有
        // Chromium 的输入管线问题，隐藏窗口也能正常恢复。
        if !is_electron_process(*pid) && show_and_foreground(hwnd) {
            crate::log_info!(
                "已通过 ShowWindow 恢复非 Electron 播放器 hwnd=0x{:X} pid={pid}",
                hwnd.0 as usize
            );
            return Activation::Window;
        }

        crate::log_warn!(
            "pid={pid} 隐藏窗口的应用自身通道与 ShowWindow 均未恢复，继续下一个候选"
        );
    }
    crate::log_debug!("候选进程都没有可激活的主窗口，继续尝试 AUMID");

    // ---- b. AUMID 激活（打包应用 / UWP 的正规通道）----
    if !session.aumid.is_empty() && activate_by_aumid(&session.aumid) {
        crate::log_info!("已通过 AUMID 激活：{}", session.aumid);
        return Activation::Aumid;
    }

    crate::log_warn!(
        "未能激活播放器（找不到窗口，AUMID 激活也不可用）；不再打开网页回退"
    );
    Activation::Failed
}

// ---------------------------------------------------------------- PID 解析

/// 解析播放器候选进程 id 列表（v1.1.15 问题 7：多进程应用友好）。
///
/// 三级来源按序合并去重：会话自带 → 音频会话枚举 → Toolhelp 进程快照。
/// 顺序即优先级：SMTC 自带的 PID 最可信，音频会话次之，快照兜底。
fn resolve_pids(session: &MediaSessionInfo) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    let push = |pid: u32, out: &mut Vec<u32>| {
        if pid != 0 && pid != std::process::id() && !out.contains(&pid) {
            out.push(pid);
        }
    };
    push(session.process_id, &mut out);
    for pid in pids_from_audio_sessions(&session.process_name, &session.aumid) {
        push(pid, &mut out);
    }
    if !session.process_name.is_empty() {
        for pid in pids_from_snapshot(&session.process_name) {
            push(pid, &mut out);
        }
    }
    out
}

/// 枚举音频会话，返回与进程名 / AUMID 匹配的**全部** PID。
///
/// 这是 T09 指定的主路径：`IAudioSessionControl2::GetProcessId`。
/// v1.1.15：改用 [`crate::media::session_matches`]（含 player_map 反查），
/// 并收集全部命中——浏览器/多进程播放器的音频会话不止一个。
fn pids_from_audio_sessions(want_process: &str, want_aumid: &str) -> Vec<u32> {
    let mut out = Vec::new();
    if want_process.trim().is_empty() && want_aumid.trim().is_empty() {
        return out;
    }

    // SAFETY: 所有 COM 对象都在本函数作用域内释放；CLSID 是系统注册的进程内组件。
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(e) => {
                    crate::log_debug!("IMMDeviceEnumerator 创建失败：{e}");
                    return out;
                }
            };
        let device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
            Ok(d) => d,
            Err(e) => {
                crate::log_debug!("默认渲染设备不可用：{e}");
                return out;
            }
        };
        let mgr: IAudioSessionManager2 = match device.Activate(CLSCTX_ALL, None) {
            Ok(m) => m,
            Err(e) => {
                crate::log_debug!("IAudioSessionManager2 激活失败：{e}");
                return out;
            }
        };
        let sessions = match mgr.GetSessionEnumerator() {
            Ok(s) => s,
            Err(e) => {
                crate::log_debug!("会话枚举器获取失败：{e}");
                return out;
            }
        };
        let count = sessions.GetCount().unwrap_or(0);

        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = ctrl2.GetProcessId() else {
                continue;
            };
            if pid == 0 || pid == std::process::id() {
                continue;
            }
            let name = process_image_name(pid);
            if crate::media::session_matches(&name, want_process, want_aumid) {
                crate::log_debug!("音频会话命中：pid={pid} name={name}");
                out.push(pid);
            }
        }
    }
    out
}

/// 取进程可执行文件完整路径（UTF-16 → String）。失败返回 `None`。
fn process_image_path(pid: u32) -> Option<String> {
    // SAFETY: OpenProcess 失败返回 Err；句柄在作用域结束前关闭。
    unsafe {
        let handle: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize];
        let mut size = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
        .is_ok();
        let _ = CloseHandle(handle);
        if !ok {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..size as usize]))
    }
}

/// 取进程可执行文件名（小写）。v1.1.15 起 `wasapi` 的会话音量路径共用。
pub(crate) fn process_image_name(pid: u32) -> String {
    process_image_path(pid)
        .map(|full| {
            full.rsplit(['\\', '/'])
                .next()
                .unwrap_or("")
                .to_ascii_lowercase()
        })
        .unwrap_or_default()
}

/// Toolhelp 快照按进程名反查**全部** PID（最后一道兜底；v1.1.15 多进程应用友好）。
fn pids_from_snapshot(name: &str) -> Vec<u32> {
    let want = name.to_ascii_lowercase();
    let mut out = Vec::new();
    // SAFETY: 快照句柄在函数末尾关闭；PROCESSENTRY32W.dwSize 必须先填。
    unsafe {
        let snap = match CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            Ok(h) => h,
            Err(e) => {
                crate::log_debug!("CreateToolhelp32Snapshot 失败：{e}");
                return out;
            }
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: core::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let exe = String::from_utf16_lossy(
                    &entry.szExeFile[..entry
                        .szExeFile
                        .iter()
                        .position(|c| *c == 0)
                        .unwrap_or(entry.szExeFile.len())],
                );
                if exe.to_ascii_lowercase() == want {
                    out.push(entry.th32ProcessID);
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

// ---------------------------------------------------------------- Electron 自身恢复

/// Electron 应用的 `resources` 目录：`app.asar` 或未打包的 `app\package.json`。
fn electron_resources_dir(exe: &Path) -> Option<PathBuf> {
    let dir = exe.parent()?.join("resources");
    if dir.join("app.asar").is_file() {
        return Some(dir);
    }
    if dir.join("app").join("package.json").is_file() {
        return Some(dir);
    }
    None
}

/// 进程是不是 Electron 应用（exe 旁的 resources 布局是稳定特征）。
fn is_electron_process(pid: u32) -> bool {
    process_image_path(pid)
        .map(|exe| electron_resources_dir(Path::new(&exe)).is_some())
        .unwrap_or(false)
}

/// 该 Electron 应用是否声明了 `second-instance`（单实例恢复）。
///
/// 不只看扩展名：`app.asar` 里没有这个事件名的应用，重复启动可能开出第二个
/// 实例，所以只对确认声明过的应用走这条通道。
fn should_try_second_instance(pid: u32) -> bool {
    let Some(exe) = process_image_path(pid) else {
        return false;
    };
    let Some(resources) = electron_resources_dir(Path::new(&exe)) else {
        return false;
    };
    let asar = resources.join("app.asar");
    if !asar.is_file() {
        return false;
    }
    let hit = cached_asar_has_second_instance(&asar);
    crate::log_info!(
        "second-instance 探测：pid={pid} asar={} 命中={hit}",
        asar.display()
    );
    hit
}

static ASAR_SECOND_INSTANCE_CACHE: OnceLock<Mutex<HashMap<PathBuf, bool>>> = OnceLock::new();

fn cached_asar_has_second_instance(path: &Path) -> bool {
    let cache = ASAR_SECOND_INSTANCE_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(&hit) = map.get(path) {
            return hit;
        }
    }
    let hit = file_contains(path, b"second-instance").unwrap_or(false);
    if let Ok(mut map) = cache.lock() {
        map.insert(path.to_path_buf(), hit);
    }
    hit
}

/// 在文件里找一段字节（分块读，处理跨块边界）；找不到返回 false。
fn file_contains(path: &Path, needle: &[u8]) -> std::io::Result<bool> {
    if needle.is_empty() {
        return Ok(true);
    }
    let mut file = File::open(path)?;
    let mut buf = [0u8; 64 * 1024];
    let mut carry: Vec<u8> = Vec::new();
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(false);
        }
        let mut window = Vec::with_capacity(carry.len() + n);
        window.extend_from_slice(&carry);
        window.extend_from_slice(&buf[..n]);
        if window.windows(needle.len()).any(|w| w == needle) {
            return Ok(true);
        }
        let keep = needle.len().saturating_sub(1).min(window.len());
        carry.clear();
        carry.extend_from_slice(&window[window.len() - keep..]);
    }
}

/// 再启动一次应用自己的 exe，让它的 `second-instance` 回调把窗口 `show()` 出来。
///
/// 这是托盘隐藏态的**零鼠标**通道；`--hidden` 之类参数故意不复制（复制会把
/// 窗口又藏回去）。新进程通常几百毫秒内发现已有实例并退出。
fn second_instance_activate(pid: u32) -> bool {
    let Some(exe) = process_image_path(pid) else {
        return false;
    };
    let exe_path = Path::new(&exe);
    let Some(dir) = exe_path.parent() else {
        return false;
    };

    let exe_wide = crate::platform::wide::to_wide(&exe);
    let mut cmd_wide = crate::platform::wide::to_wide(&format!("\"{exe}\""));
    let dir_wide = crate::platform::wide::to_wide(&dir.to_string_lossy());

    let si = STARTUPINFOW {
        cb: core::mem::size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();

    crate::log_info!("托盘隐藏态：再启动自身 exe 触发 second-instance，pid={pid} exe={exe}");
    // SAFETY: 所有宽字符串在调用期间有效；句柄在函数返回前关闭。
    let launched = unsafe {
        CreateProcessW(
            PCWSTR(exe_wide.as_ptr()),
            Some(PWSTR(cmd_wide.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_NO_WINDOW,
            None,
            PCWSTR(dir_wide.as_ptr()),
            &si,
            &mut pi,
        )
        .is_ok()
    };
    if !launched {
        crate::log_warn!("second-instance 启动失败 pid={pid}");
        return false;
    }
    // SAFETY: CreateProcessW 成功时两个句柄都有效。
    unsafe {
        let _ = CloseHandle(pi.hThread);
    }

    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(100));
        if let Some(main) = find_main_window(pid) {
            if unsafe { IsWindowVisible(main).as_bool() } {
                let _ = try_foreground(main);
                // SAFETY: 句柄由 CreateProcessW 填充，关闭一次。
                unsafe {
                    let _ = CloseHandle(pi.hProcess);
                }
                crate::log_info!(
                    "second-instance 恢复成功 hwnd=0x{:X} pid={pid}",
                    main.0 as usize
                );
                return true;
            }
        }
    }
    // SAFETY: 同上。
    unsafe {
        let _ = CloseHandle(pi.hProcess);
    }
    crate::log_warn!("second-instance 后 1.5s 内主窗口仍未显示 pid={pid}");
    false
}

// ---------------------------------------------------------------- 托盘消息通道

/// 取窗口类名（UTF-16 → String）；失败返回空串。
fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: 标准 Win32 查询，buf 在调用期间有效。
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if n <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..n as usize])
}

/// 直接给 Electron 的托盘宿主窗口发 `WM_APP+1`，等价于点击托盘图标。
///
/// Electron 的 `NotifyIconHost` 用 `WM_APP+1` 接收托盘事件：`wParam` 是图标 id，
/// `lParam` 是鼠标消息；它的 `WndProc` 只把 `WM_LBUTTONDOWN` 当左键点击。
/// 这条通道在应用进程内执行，不启动新进程、不移动鼠标，通常几十毫秒就能
/// 让应用自己的 tray click handler 把窗口 `show()` 出来。
///
/// 只对确认是 `Electron_NotifyIconHostWindow` 的窗口发；最多等 600ms。
fn tray_message_activate(pid: u32) -> Option<HWND> {
    use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};

    for hwnd in top_level_windows_of(pid) {
        if !is_electron_tray_host(&window_class_name(hwnd)) {
            continue;
        }

        // Electron 的图标 id 从 2 开始（kBaseIconId），最多 64 个。
        // 优先用 Shell_NotifyIconGetRect 确认图标存在；托盘溢出时 rect 可能
        // 查不到，但仍可试第一个图标 id（2），让应用的 WndProc 自己去匹配。
        let mut uids: Vec<u32> = Vec::new();
        for uid in 2..64u32 {
            let ni = NOTIFYICONIDENTIFIER {
                cbSize: core::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: hwnd,
                uID: uid,
                guidItem: windows::core::GUID::zeroed(),
            };
            // SAFETY: 标准 Shell API 查询，ni 在调用期间有效。
            if unsafe { Shell_NotifyIconGetRect(&ni) }.is_ok() {
                uids.push(uid);
            }
        }
        if uids.is_empty() {
            uids.push(2);
        }

        let uid = uids[0];
        // SAFETY: hwnd 是本进程枚举出的顶层窗口；PostMessageW 只投递消息，
        // 不等待对方处理，也不触碰输入队列。
        let posted = unsafe {
            PostMessageW(
                Some(hwnd),
                ELECTRON_TRAY_MESSAGE,
                WPARAM(uid as usize),
                LPARAM(ELECTRON_TRAY_CLICK as isize),
            )
        };
        if posted.is_err() {
            crate::log_debug!(
                "托盘消息：PostMessage 失败 hwnd=0x{:X} uID={uid} pid={pid}",
                hwnd.0 as usize
            );
            return None;
        }
        crate::log_info!(
            "托盘消息：PostMessage WM_APP+1 hwnd=0x{:X} uID={uid} pid={pid}（WM_LBUTTONDOWN）",
            hwnd.0 as usize
        );

        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(20));
            if let Some(main) = find_main_window(pid) {
                if unsafe { IsWindowVisible(main).as_bool() } {
                    // 应用自己 show() 后补一次前台请求；不等待结果，避免拖慢。
                    let _ = unsafe { SetForegroundWindow(main) };
                    crate::log_info!(
                        "托盘消息恢复成功 hwnd=0x{:X} pid={pid}",
                        main.0 as usize
                    );
                    return Some(main);
                }
            }
        }
        crate::log_warn!("托盘消息后 600ms 内主窗口未显示 pid={pid} uID={uid}");
        return None;
    }
    None
}

// ---------------------------------------------------------------- 托盘点击通道

/// [`top_level_windows_of`] 的 EnumWindows 回调上下文。
struct CollectCtx {
    pid: u32,
    out: Vec<HWND>,
}

/// 收集进程的**全部**顶层窗口（含隐藏；托盘图标宿主通常是个隐藏小窗）。
fn top_level_windows_of(pid: u32) -> Vec<HWND> {
    let mut ctx = CollectCtx { pid, out: Vec::new() };
    // SAFETY: ctx 地址在 EnumWindows 返回前有效；回调只写 ctx。
    unsafe {
        let _ = EnumWindows(Some(collect_proc), LPARAM(&mut ctx as *mut CollectCtx as isize));
    }
    ctx.out
}

unsafe extern "system" fn collect_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    // SAFETY: lparam 是 top_level_windows_of 传入的 &mut CollectCtx。
    let ctx = unsafe { &mut *(lparam.0 as *mut CollectCtx) };
    let mut wnd_pid: u32 = 0;
    // SAFETY: 标准 Win32 查询。
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut wnd_pid)) };
    if wnd_pid == ctx.pid {
        ctx.out.push(hwnd);
    }
    windows::core::BOOL(1)
}

/// 屏幕坐标 → `SendInput` 绝对坐标（0..65535）；span 至少 2，避免除零。
fn absolute_coord(value: i32, origin: i32, span: i32) -> i32 {
    let span = span.max(2) as i64;
    (((value - origin) as i64 * 65535) / (span - 1)) as i32
}

/// 点击应用**自己的**托盘图标恢复主窗口（通用通道）。
///
/// `Shell_NotifyIconGetRect(hWnd, uID)` 精确定位该进程注册的图标，不会误点别人的；
/// `SendInput` 在一个批次里发「移到图标 → 左键按下 → 抬起 → 移回原位」四个事件，
/// 中间不 sleep——光标通常来不及被绘制到托盘，视觉上接近无感。
///
/// 只点第一个有效图标：同一进程若有多个图标，点错比点不到更糟。
/// 返回恢复后的主窗口 hwnd；1.5s 内没恢复返回 None。
fn tray_click_activate(pid: u32) -> Option<HWND> {
    use windows::Win32::UI::Shell::{Shell_NotifyIconGetRect, NOTIFYICONIDENTIFIER};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN,
        MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SetCursorPos, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
        SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
    };

    // SAFETY: 本函数全部为标准 Win32 调用；本地缓冲在作用域内有效。
    unsafe {
        let (vx, vy) = (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
        );
        let vw = GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2);
        let vh = GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2);

        let mut origin = windows::Win32::Foundation::POINT::default();
        if GetCursorPos(&mut origin).is_err() {
            crate::log_debug!("托盘点击：读不到当前光标位置，放弃（避免把光标留在托盘）");
            return None;
        }

        let mi = |cx: i32,
                  cy: i32,
                  flags: windows::Win32::UI::Input::KeyboardAndMouse::MOUSE_EVENT_FLAGS|
         -> INPUT {
            let ax = absolute_coord(cx, vx, vw);
            let ay = absolute_coord(cy, vy, vh);
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: ax,
                        dy: ay,
                        mouseData: 0,
                        dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                        time: 0,
                        dwExtraInfo: 0,
                    },
                },
            }
        };

        for hwnd in top_level_windows_of(pid) {
            for uid in 0..64u32 {
                let ni = NOTIFYICONIDENTIFIER {
                    cbSize: core::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                    hWnd: hwnd,
                    uID: uid,
                    guidItem: windows::core::GUID::zeroed(),
                };
                let Ok(rect) = Shell_NotifyIconGetRect(&ni) else {
                    continue;
                };
                if rect.right <= rect.left || rect.bottom <= rect.top {
                    continue;
                }

                let cx = (rect.left + rect.right) / 2;
                let cy = (rect.top + rect.bottom) / 2;
                crate::log_info!(
                    "定位托盘图标：pid={pid} uID={uid} rect=({},{},{},{})，原子点击 ({cx},{cy}) 并回位",
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom
                );

                // 一个批次完成：移动 → 按下 → 抬起 → 回原位。中间没有 sleep，
                // 光标通常不会在托盘位置被渲染出来。
                let inputs = [
                    mi(cx, cy, MOUSEEVENTF_MOVE),
                    mi(cx, cy, MOUSEEVENTF_LEFTDOWN),
                    mi(cx, cy, MOUSEEVENTF_LEFTUP),
                    mi(origin.x, origin.y, MOUSEEVENTF_MOVE),
                ];
                let sent = SendInput(&inputs, core::mem::size_of::<INPUT>() as i32);
                let _ = SetCursorPos(origin.x, origin.y);
                if sent != inputs.len() as u32 {
                    crate::log_warn!(
                        "托盘点击：SendInput 只送入 {sent}/{} 个事件",
                        inputs.len()
                    );
                }

                // 等待主窗口重新可见（最多 1.5s，100ms 步进）
                for _ in 0..15 {
                    std::thread::sleep(Duration::from_millis(100));
                    if let Some(main) = find_main_window(pid) {
                        if IsWindowVisible(main).as_bool() {
                            return Some(main);
                        }
                    }
                }
                crate::log_warn!(
                    "托盘图标 uID={uid} 点击后主窗口未恢复；停止继续点，避免误触其它图标"
                );
                return None;
            }
        }
    }
    crate::log_info!("pid={pid} 没有可定位的托盘图标");
    None
}

// ---------------------------------------------------------------- 窗口查找

/// `EnumWindows` 的回调上下文。
struct FindCtx {
    pid: u32,
    best: Option<(HWND, i32)>,
}

/// 找该 PID 的「最像主窗口」的顶层窗口（v1.1.16：**隐藏窗口也参与**）。
///
/// 网易云等播放器「最小化到托盘」= 窗口被 `Hide()`——v1.1.15 只看可见窗口，
/// 托盘态必然扑空然后掉进（已删除的）网页回退。现在的打分：
/// 可见 +2、标题非空 +4、面积 ≥ 200×120 +2、有 owner（对话框）-3；
/// 隐藏窗口也能靠标题 + 面积得分，可见窗口天然排在前面。
///
/// 排除项：工具窗口（`WS_EX_TOOLWINDOW`，托盘辅助窗）、DWM cloaked 窗口
/// （挂起的 UWP 宿主帧）、我们自己的窗口。
fn find_main_window(pid: u32) -> Option<HWND> {
    let mut ctx = FindCtx { pid, best: None };
    // SAFETY: ctx 的地址在 EnumWindows 返回前一直有效；回调只写 ctx。
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut ctx as *mut FindCtx as isize));
    }
    ctx.best.map(|(h, _)| h)
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
    // SAFETY: lparam 是 find_main_window 里传入的 &mut FindCtx。
    let ctx = unsafe { &mut *(lparam.0 as *mut FindCtx) };

    let mut wnd_pid: u32 = 0;
    // SAFETY: 标准 Win32 查询，hwnd 由系统提供。
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut wnd_pid)) };
    if wnd_pid != ctx.pid {
        return windows::core::BOOL(1);
    }
    // SAFETY: 同上。
    unsafe {
        // 工具窗口 / 消息窗口不配当主窗口（GetWindowLongW 返回 i32，标志位 0x80 安全）
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        if ex & (WS_EX_TOOLWINDOW.0 as i32) != 0 {
            return windows::core::BOOL(1);
        }
        // DWM cloaked（挂起的 UWP 宿主帧）：看不见的「可见」窗口，跳过
        let mut cloaked: u32 = 0;
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut core::ffi::c_void,
            core::mem::size_of::<u32>() as u32,
        )
        .is_ok()
            && cloaked != 0
        {
            return windows::core::BOOL(1);
        }
    }

    // 排除我们自己的窗口（类名 BarlineWidgetWnd）
    let mut class = [0u16; 64];
    // SAFETY: class 是本地缓冲。
    let n = unsafe { GetClassNameW(hwnd, &mut class) };
    if n > 0 {
        let cls = String::from_utf16_lossy(&class[..n as usize]);
        if cls.starts_with("Barline") {
            return windows::core::BOOL(1);
        }
    }

    let mut score = 0i32;
    // SAFETY: 同上。
    unsafe {
        if IsWindowVisible(hwnd).as_bool() {
            score += 2;
        }
        let title_len = GetWindowTextLengthW(hwnd);
        if title_len > 0 {
            score += 4;
        }
        let mut rect = windows::Win32::Foundation::RECT::default();
        if GetWindowRect(hwnd, &mut rect).is_ok() {
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w >= 200 && h >= 120 {
                score += 2;
            }
        }
        // 有 owner 的通常是对话框 / 提示窗，降权
        if GetWindow(hwnd, GW_OWNER).is_ok() {
            score -= 3;
        }
    }

    match ctx.best {
        Some((_, best_score)) if best_score >= score => {}
        _ => ctx.best = Some((hwnd, score)),
    }
    windows::core::BOOL(1)
}

/// 恢复 / 显示窗口后再抢前台（v1.1.19 重写：**验证-重试轮换策略**）。
///
/// 实测取证（v1.1.18 后的诊断程序 `examples/diag_soda.rs`，2026-11-02）：
///
/// 1. `SetForegroundWindow` **返回 true ≠ 前台真的转移**——存在返回 true 但
///    前台几百毫秒内仍在原窗口（甚至漂到别的窗口）的竞态；旧代码见到 true
///    就短路，永不重试，导致汽水窗口「显示了但从未激活」。
/// 2. 窗口「显示但从未激活」是**死态**：模拟真实用户点击（SendInput）都无法
///    激活它（前台纹丝不动），CEF 输入挂起，表现为「能拖动、内容全部点不动」。
///    窗口线程内部 `GUITHREADINFO` 还显示 active/focus 指向自己（幽灵激活），
///    但系统前台在别处。
/// 3. 突破前台锁最有效的是 **ALT 键解锁**（`keybd_event(VK_MENU)` down/up，
///    让系统认为刚有用户输入），比 `AttachThreadInput` 更可靠；后者在本机
///    实测全部失败。
///
/// 因此激活改为「轮换策略 + 每步验证」：每次尝试后真正确认前台已转移，
/// 没转移就换下一个策略，最多 6 步 ≈ 1.2s（成功路径通常第 0/1 步内完成）。
fn show_and_foreground(hwnd: HWND) -> bool {
    // SAFETY: 标准窗口操作。
    unsafe {
        if IsIconic(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() {
            // 最小化 / 托盘隐藏：SW_RESTORE = 激活 + 显示 + 恢复（而不是只显示）
            let _ = ShowWindow(hwnd, SW_RESTORE);
        }
        if !IsWindowEnabled(hwnd).as_bool() {
            crate::log_info!("目标窗口被禁用输入（应用托盘化常见），恢复 EnableWindow");
            let _ = EnableWindow(hwnd, true);
        }
    }
    if try_foreground(hwnd) {
        return true;
    }
    crate::log_warn!("轮换 6 步策略后前台仍未转移到目标窗口");
    false
}

/// 轮换激活策略，每步真正验证前台转移，成功立即返回。
///
/// 策略序：0 裸 `SetForegroundWindow` → 1/2 ALT 解锁前台锁 → 3/4
/// `AttachThreadInput`+`SetFocus`/`SetActiveWindow` → 5 `SwitchToThisWindow`。
/// 用户点封面时我们是前台进程，策略 0 通常直接成功（几十 ms）；
/// 前台权被别的程序持有时 ALT 解锁兜住（diag 实测策略 1 成功）。
fn try_foreground(hwnd: HWND) -> bool {
    const VK_MENU: u8 = 0x12; // ALT
    // SAFETY: 标准输入/窗口 API；所有查询在作用域内完成。
    unsafe {
        let target_tid = GetWindowThreadProcessId(hwnd, None);
        let self_tid = windows::Win32::System::Threading::GetCurrentThreadId();

        for step in 0..6u32 {
            match step {
                1 | 2 => {
                    // ALT 按下再抬起：系统视作刚有用户输入，前台锁放行
                    keybd_event(VK_MENU, 0, KEYEVENTF_EXTENDEDKEY, 0);
                    keybd_event(VK_MENU, 0, KEYEVENTF_KEYUP, 0);
                    std::thread::sleep(Duration::from_millis(60));
                }
                3 | 4 => {
                    if target_tid != 0 && target_tid != self_tid {
                        let _ = AttachThreadInput(self_tid, target_tid, true);
                    }
                    // 附加输入队列期间把焦点显式还给目标窗口
                    let _ = SetFocus(Some(hwnd));
                    let _ = SetActiveWindow(hwnd);
                }
                5 => {
                    // 任务栏切窗口同款 API，绕前台锁且不碰输入队列
                    SwitchToThisWindow(hwnd, false);
                    std::thread::sleep(Duration::from_millis(200));
                    if GetForegroundWindow() == hwnd {
                        return true;
                    }
                    continue;
                }
                _ => {}
            }

            let ok = SetForegroundWindow(hwnd).as_bool();
            if target_tid != 0 && target_tid != self_tid && (step == 3 || step == 4) {
                let _ = AttachThreadInput(self_tid, target_tid, false);
            }
            // 关键：返回 true 只代表「请求被接受」——必须等前台真的转移
            std::thread::sleep(Duration::from_millis(180));
            if GetForegroundWindow() == hwnd {
                if !ok {
                    crate::log_debug!("策略 {step}：SetForegroundWindow 返回 false 但前台已转移");
                }
                crate::log_debug!("策略 {step} 成功，前台已转移到目标窗口");
                return true;
            }
            crate::log_debug!("策略 {step} 未生效（SetForegroundWindow={ok}），换下一个");
        }
    }
    false
}

/// 用 `IApplicationActivationManager` 激活 AUMID（打包应用 / UWP 的正规通道）。
fn activate_by_aumid(aumid: &str) -> bool {
    let wide = crate::platform::wide::to_wide(aumid);
    // SAFETY: wide 是 NUL 结尾的本地缓冲；COM 对象在作用域结束释放。
    unsafe {
        let mgr: IApplicationActivationManager =
            match CoCreateInstance(&ApplicationActivationManager, None, CLSCTX_ALL) {
                Ok(m) => m,
                Err(e) => {
                    crate::log_debug!("IApplicationActivationManager 创建失败：{e}");
                    return false;
                }
            };
        let empty = crate::platform::wide::to_wide("");
        match mgr.ActivateApplication(
            PCWSTR(wide.as_ptr()),
            PCWSTR(empty.as_ptr()),
            ACTIVATEOPTIONS(0),
        ) {
            Ok(pid) => {
                crate::log_debug!("ActivateApplication 成功，pid={pid}");
                true
            }
            Err(e) => {
                crate::log_debug!("ActivateApplication 失败：{e}");
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "barline-launch-test-{}-{name}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("建临时目录");
        dir
    }

    #[test]
    fn activation_labels_are_stable() {
        assert_eq!(Activation::Window.as_str(), "window");
        assert_eq!(Activation::TrayMessage.as_str(), "tray-message");
        assert_eq!(Activation::SecondInstance.as_str(), "second-instance");
        assert_eq!(Activation::Tray.as_str(), "tray");
        assert_eq!(Activation::Aumid.as_str(), "aumid");
        assert_eq!(Activation::Failed.as_str(), "failed");
    }

    /// 这三个值来自 Electron `notify_icon_host.cc`，改动会让托盘消息失效：
    /// `kNotifyIconMessage = WM_APP + 1`、左键是 `WM_LBUTTONDOWN`（不是抬起）。
    #[test]
    fn electron_tray_message_constants_are_pinned() {
        assert_eq!(ELECTRON_TRAY_HOST_CLASS, "Electron_NotifyIconHostWindow");
        assert_eq!(ELECTRON_TRAY_MESSAGE, 0x8001);
        assert_eq!(ELECTRON_TRAY_CLICK, 0x0201);
        assert!(is_electron_tray_host("Electron_NotifyIconHostWindow"));
        assert!(is_electron_tray_host("electron_notifyiconhostwindow"));
        assert!(!is_electron_tray_host("Chrome_WidgetWin_1"));
    }

    /// Electron 判定只看 exe 旁的 resources 布局：app.asar 或未打包的 app/package.json。
    #[test]
    fn electron_resources_dir_accepts_asar_and_unpacked_app() {
        let root = temp_root("electron");
        let resources = root.join("resources");
        std::fs::create_dir_all(&resources).expect("建 resources");
        std::fs::write(resources.join("app.asar"), b"x").expect("写 asar");
        assert!(electron_resources_dir(&root.join("player.exe")).is_some());

        std::fs::remove_file(resources.join("app.asar")).expect("删 asar");
        std::fs::create_dir_all(resources.join("app")).expect("建 app");
        std::fs::write(resources.join("app").join("package.json"), b"{}")
            .expect("写 package.json");
        assert!(electron_resources_dir(&root.join("player.exe")).is_some());

        std::fs::remove_dir_all(&root).expect("清临时目录");
    }

    /// `second-instance` 可能刚好跨 64KB 分块边界；carry 必须把它接起来。
    #[test]
    fn file_contains_handles_chunk_boundary() {
        let root = temp_root("asar-scan");
        let file = root.join("app.asar");
        let mut bytes = vec![b'x'; 64 * 1024 - 4];
        bytes.extend_from_slice(b"second-instance");
        bytes.push(b'y');
        std::fs::write(&file, &bytes).expect("写 asar");

        assert!(file_contains(&file, b"second-instance").expect("扫描 asar"));
        std::fs::write(&file, b"no marker here").expect("改写");
        assert!(!file_contains(&file, b"second-instance").expect("扫描无标记文件"));
        std::fs::remove_dir_all(&root).expect("清临时目录");
    }

    /// 绝对坐标两端必须精确落在 0 / 65535，负原点的多屏也要正确。
    #[test]
    fn absolute_coord_maps_both_edges() {
        assert_eq!(absolute_coord(0, 0, 1920), 0);
        assert_eq!(absolute_coord(1919, 0, 1920), 65535);
        assert_eq!(absolute_coord(-1920, -1920, 3840), 0);
        assert_eq!(absolute_coord(1919, -1920, 3840), 65535);
    }
}
