//! AUMID → 进程映像名的**通用桥**（v2.2.0）。
//!
//! ## 为什么需要它
//!
//! SMTC 只告诉我们「谁在播放」的 AUMID，**不给 PID**；而 WASAPI 的会话音量
//! 只能按进程 / 会话来定位。静态映射表（[`crate::media::player_map`]）能覆盖
//! 已知播放器，但不可能穷举：Electron 系应用（如 LX Music）上报的 AUMID 是
//! 反向域名 `cn.toside.music.desktop`，与音频会话进程 `lx-music-desktop.exe`
//! 没有任何公共子串——新播放器一出，静态表就漏。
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
//! 只在「SMTC 没给进程名、静态表也不认识」时才走这条路（未知播放器），
//! 并且结果缓存 30 秒（含失败结果），滚轮连发不会反复枚举窗口。

use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Foundation::{HWND, LPARAM, PROPERTYKEY};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Com::StructuredStorage::{
    PropVariantClear, PropVariantToStringAlloc,
};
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

/// 缓存有效期：成功查到时缓存久一点，失败只缓存 5 秒——
/// 播放器可能刚启动、窗口还没建，太快重试会频繁枚举，太久又会「开了窗口仍不认」。
const CACHE_TTL: Duration = Duration::from_secs(30);
const NEGATIVE_TTL: Duration = Duration::from_secs(5);

/// (AUMID 小写, 映像名或 None=未找到, 记录时刻)
type CacheEntry = Option<(String, Option<String>, Instant)>;

fn cache() -> &'static Mutex<CacheEntry> {
    static CACHE: OnceLock<Mutex<CacheEntry>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

/// AUMID → 进程映像名（小写、含 `.exe`）。未知返回 `None`。
///
/// 结果（含失败）缓存 30 秒；空 AUMID 直接返回 `None`，不碰窗口。
pub(crate) fn process_for_aumid(aumid: &str) -> Option<String> {
    let key = aumid.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    if let Ok(guard) = cache().lock() {
        if let Some((cached_key, cached_name, at)) = guard.as_ref() {
            let ttl = if cached_name.is_some() {
                CACHE_TTL
            } else {
                NEGATIVE_TTL
            };
            if cached_key == &key && at.elapsed() < ttl {
                return cached_name.clone();
            }
        }
    }

    let name = find_window_pid(&key)
        .map(crate::media::launch::process_image_name)
        .filter(|n| !n.is_empty());

    if let Ok(mut guard) = cache().lock() {
        *guard = Some((key, name.clone(), Instant::now()));
    }
    name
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
