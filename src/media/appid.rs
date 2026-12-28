//! AUMID → 进程映像名的**通用桥**（v2.2.0）。
//!
//! ## 为什么需要它
//!
//! SMTC 只告诉我们「谁在播放」的 AUMID，**不给 PID**；而 WASAPI 的会话音量
//! 只能按进程 / 会话来定位。项目**不使用静态对照表**，所以任何表外应用都能靠
//! 这段运行时反查拿到真实进程（Electron 系应用的 AUMID 往往是反向域名
//! `cn.toside.music.desktop`，与音频会话进程 `lx-music-desktop.exe` 没有任何公共子串）：
//!
//! ## 怎么桥
//!
//! Windows 的任务栏分组依赖窗口属性 `System.AppUserModel.ID`
//! （[`PKEY_APP_USER_MODEL_ID`]）。Chromium / Electron 创建窗口时会把
//! `app.setAppUserModelId()` 的值写进这个属性。于是：
//!
//! ```text
//! SMTC 的 AUMID → 枚举顶层窗口，比对 PKEY_AppUserModel.ID
//!               → 拿到该窗口的 PID
//!               → 进程映像名（lx-music-desktop.exe）
//!               → 交给会话音量按进程名匹配
//! ```
//!
//! 这是确定性映射，不是猜测：AUMID 必须**完全相等**才算命中。
//!
//! ## 成本
//!
//! 只要 SMTC 还在、AUMID 反查不到进程时就走这条路（未知播放器），
//! 并且结果缓存 30 秒（含失败结果），滚轮连发不会反复枚举窗口。

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY, ERROR_SUCCESS};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId};

/// `System.AppUserModel.ID`（文档固定值：fmtid 9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3，pid 5）。
///
/// windows crate 把这个常量放在 `Storage::EnhancedStorage` 模块里；为少开一个
/// feature，这里直接写字面量，并用测试锁住与文档一致。
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};

/// 缓存有效期：成功 / 失败统一 30 秒。
///
/// 失败也缓存：下面的「全进程 AUMID 扫描」要开几百个进程句柄，不能每滚一格重扫；
/// 播放器窗口晚几秒才建的情况可接受（下一次滚轮就重新尝试）。
const CACHE_TTL: Duration = Duration::from_secs(30);

/// 多条目缓存：不同 AUMID（网易云、汽水、LX Music…）同时存在时，单槽缓存会逐条互相
/// 顶掉，导致每一轮 tick 都重新枚举窗口 / 全进程扫描（日志每 20ms 刷屏）。
/// 上限 32 条；过期条目按 TTL 清理。
type CacheMap = HashMap<String, (Option<(u32, String)>, Instant)>;

fn cache() -> &'static Mutex<CacheMap> {
    static CACHE: OnceLock<Mutex<CacheMap>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// AUMID → 进程映像名（小写、含 `.exe`）。未知返回 `None`。
///
/// 结果（含失败）缓存 30 秒；空 AUMID 直接返回 `None`，不碰窗口。
pub(crate) fn process_for_aumid(aumid: &str) -> Option<String> {
    process_entry_for_aumid(aumid).map(|(_, name)| name)
}

/// AUMID → `(pid, 进程映像名)`（小写、含 `.exe`）。未知返回 `None`。
///
/// 与 [`process_for_aumid`] 共用同一条 30 秒缓存；多返回 pid 是为了让调用方
/// 能用 [`crate::media::appname`] 读真实进程的版本信息 / 父进程宿主来生成显示名
/// （纯运行时解析，无静态对照表）。
pub(crate) fn process_entry_for_aumid(aumid: &str) -> Option<(u32, String)> {
    let key = aumid.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    if let Ok(guard) = cache().lock() {
        if let Some((found, at)) = guard.get(&key) {
            if at.elapsed() < CACHE_TTL {
                return found.clone();
            }
        }
    }

    // 两条确定性通道：
    //   ① 窗口属性 System.AppUserModel.ID（Chromium/Electron 常规路径）；
    //   ② 全进程 AUMID 扫描（显式 AUMID 只挂在某个子进程上时，① 查不到）。
    let found = find_window_pid(&key)
        .map(|pid| (pid, "窗口属性"))
        .or_else(|| find_process_pid_by_aumid(&key).map(|pid| (pid, "进程 AUMID 扫描")))
        .and_then(|(pid, source)| {
            let name = crate::media::launch::process_image_name(pid);
            if name.is_empty() {
                None
            } else {
                crate::log_info!("AUMID {aumid} 经{source}反查 → {name}（pid={pid}）");
                Some((pid, name))
            }
        });
    if found.is_none() {
        crate::log_debug!("AUMID {aumid} 窗口属性与进程 AUMID 扫描都没能反查到进程");
    }

    if let Ok(mut guard) = cache().lock() {
        guard.retain(|_, (_, at)| at.elapsed() < CACHE_TTL);
        if guard.len() >= 32 {
            guard.clear();
        }
        guard.insert(key, (found.clone(), Instant::now()));
    }
    found
}

/// 读某个进程的 AUMID（小写）。
///
/// 对「设了显式 AUMID」的进程（Chromium / Electron 常见）有效；纯 Win32
/// 无身份进程会返回错误，按 `None` 处理。调用方只需比对字符串。
pub(crate) fn process_aumid(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    // SAFETY: 句柄在作用域内关闭；缓冲区长度由第一次调用给出，第二次按该长度分配。
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut len = 0u32;
        // 第一次调用只为拿所需长度；没有身份时 len 保持 0，直接放弃。
        let _ = GetApplicationUserModelId(handle, &mut len, None);
        if len == 0 {
            let _ = CloseHandle(handle);
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        let rc = GetApplicationUserModelId(
            handle,
            &mut len,
            Some(windows::core::PWSTR(buf.as_mut_ptr())),
        );
        let _ = CloseHandle(handle);
        if rc != ERROR_SUCCESS {
            return None;
        }
        let n = (len as usize).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        let s = s.trim_end_matches('\0').trim().to_ascii_lowercase();
        (!s.is_empty()).then_some(s)
    }
}

/// 扫描全部进程，找 AUMID 与目标相等的那个（大小写不敏感）。
///
/// 只在「AUMID 没有挂在任何顶层窗口上」时兜底。代价是几百次开进程 + 读 AUMID，
/// 因此结果由 [`process_for_aumid`] 缓存 30 秒；且只对未知播放器发生。
fn find_process_pid_by_aumid(want: &str) -> Option<u32> {
    // SAFETY: 快照句柄在作用域内关闭；PROCESSENTRY32W 的 dwSize 按文档初始化。
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: core::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let me = std::process::id();
        let mut found = None;
        let mut ok = Process32FirstW(snap, &mut entry).is_ok();
        while ok {
            let pid = entry.th32ProcessID;
            if pid != 0
                && pid != me
                && process_aumid(pid).is_some_and(|a| a.eq_ignore_ascii_case(want))
            {
                found = Some(pid);
                break;
            }
            ok = Process32NextW(snap, &mut entry).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// 枚举顶层窗口，找 `System.AppUserModel.ID` 与目标完全相等（大小写不敏感）的那个。
///
/// 只取第一个命中；隐藏窗口也参与（托盘态的播放器没有可见窗口）。
fn find_window_pid(want: &str) -> Option<u32> {
    struct Ctx<'a> {
        want: &'a str,
        pid: Option<u32>,
    }

    unsafe extern "system" fn callback(hwnd: HWND, lparam: LPARAM) -> windows::core::BOOL {
        // SAFETY: lparam 是 find_window_pid 传入的 &mut Ctx；EnumWindows 同步回调。
        let ctx = unsafe { &mut *(lparam.0 as *mut Ctx<'_>) };
        if let Some(aumid) = window_aumid(hwnd) {
            if aumid.eq_ignore_ascii_case(ctx.want) {
                let mut pid = 0u32;
                // SAFETY: 标准 Win32 查询，hwnd 由系统提供。
                unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
                if pid != 0 {
                    ctx.pid = Some(pid);
                    return windows::core::BOOL(0); // 停止枚举
                }
            }
        }
        windows::core::BOOL(1)
    }

    let mut ctx = Ctx { want, pid: None };
    // SAFETY: ctx 在栈上且生命周期覆盖同步枚举；回调只写 ctx。
    unsafe {
        let _ = EnumWindows(Some(callback), LPARAM(&mut ctx as *mut Ctx<'_> as isize));
    }
    ctx.pid
}

/// 读一个窗口的 `System.AppUserModel.ID`；没有设置 / 读取失败返回 `None`。
fn window_aumid(hwnd: HWND) -> Option<String> {
    // SAFETY: hwnd 由 EnumWindows 提供；属性存储与字符串都是系统分配，
    // 分别在作用域内按 COM / CoTaskMemFree 规则释放。
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(hwnd).ok()?;
        let mut pv = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let out = match PropVariantToStringAlloc(&pv) {
            Ok(pw) if !pw.is_null() => {
                let s = pw.to_string().ok();
                CoTaskMemFree(Some(pw.0.cast()));
                s
            }
            _ => None,
        };
        let _ = PropVariantClear(&mut pv);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 属性键必须与微软文档逐字段一致（写错一位就永远查不到 AUMID）。
    #[test]
    fn property_key_matches_documented_value() {
        assert_eq!(
            PKEY_APP_USER_MODEL_ID.fmtid,
            GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3)
        );
        assert_eq!(PKEY_APP_USER_MODEL_ID.pid, 5);
    }

    /// 空 AUMID 不查窗口、直接返回 None（滚轮路径不应因空值去枚举窗口）。
    #[test]
    fn empty_aumid_is_rejected_without_enumeration() {
        assert!(process_for_aumid("").is_none());
        assert!(process_for_aumid("   ").is_none());
    }
}
