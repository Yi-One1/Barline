//! WASAPI：系统音量读写（T16 的先行部分，T08 的滚轮 HUD 需要它）。
//!
//! ## 为什么现在就要
//!
//! T08 的验收项写着「滚轮：音量按步进变化，HUD 浮现」。如果只改内存里的数字，
//! 那是假实现。所以这里先把**系统主音量**的读写落地（约 90 行）。
//! 「当前播放器」的 `ISimpleAudioVolume` 路径见文件末尾的会话音量段
//! （v2.2.0 重写：直接对会话控制对象取音量接口，不再绕 GUID）。
//!
//! ## 线程
//!
//! `IAudioEndpointVolume` 的 `SetMasterVolumeLevelScalar` / `GetMasterVolumeLevelScalar`
//! 是同步 COM 调用，在 UI 线程（STA）直接调是安全的——不涉及 `IAsyncOperation`。
//! 单次耗时 < 1ms，不会卡消息泵。

use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL};
use windows::core::{Interface, PWSTR};

/// 取默认渲染设备的音量接口。失败返回 `None`（调用方退化为只更新 HUD）。
fn endpoint_volume() -> Option<IAudioEndpointVolume> {
    // SAFETY: 所有 COM 对象在函数作用域内释放；CLSID 是系统注册的进程内组件。
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).ok()?;
        let device = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia).ok()?;
        device.Activate(CLSCTX_ALL, None).ok()
    }
}

/// 读系统主音量 0.0..=1.0。失败返回 `None`。
pub fn system_volume() -> Option<f32> {
    let vol = endpoint_volume()?;
    // SAFETY: 纯读取标量。
    unsafe { vol.GetMasterVolumeLevelScalar().ok() }
}

/// 写系统主音量（0.0..=1.0，内部钳位）。返回是否成功。
pub fn set_system_volume(v: f32) -> bool {
    let v = v.clamp(0.0, 1.0);
    let Some(vol) = endpoint_volume() else {
        crate::log_debug!("拿不到 IAudioEndpointVolume，音量未改变");
        return false;
    };
    // SAFETY: 第二参数是「事件上下文」指针，传 null 表示不需要通知来源。
    match unsafe { vol.SetMasterVolumeLevelScalar(v, core::ptr::null()) } {
        Ok(()) => {
            crate::log_debug!("系统音量 → {:.0}%", v * 100.0);
            true
        }
        Err(e) => {
            crate::log_warn!("设置系统音量失败：{e}");
            false
        }
    }
}

/// 读系统静音状态。
pub fn system_muted() -> Option<bool> {
    let vol = endpoint_volume()?;
    // SAFETY: 纯读取布尔标量。
    unsafe { vol.GetMute().ok().map(|b| b.as_bool()) }
}

/// 设置系统静音。
pub fn set_system_mute(mute: bool) -> bool {
    let Some(vol) = endpoint_volume() else {
        return false;
    };
    // SAFETY: 同上。
    unsafe { vol.SetMute(mute, core::ptr::null()) }.is_ok()
}

/// 切换系统静音，返回切换后的状态（拿不到设备时返回 `false`）。
pub fn toggle_system_mute() -> bool {
    let cur = system_muted().unwrap_or(false);
    let next = !cur;
    if set_system_mute(next) {
        crate::log_info!("系统静音 → {}", if next { "开" } else { "关" });
        next
    } else {
        crate::log_warn!("切换静音失败（可能没有默认渲染设备）");
        cur
    }
}

// ------------------------------------------------------------------ 会话音量

/// 「没有匹配会话」的限流日志：最多每 5 秒一条（滚轮会连发，不能刷屏）。
///
/// `seen` 是本次枚举到的候选会话（`进程名(pid)`，最多 8 条）。只在真正要写日志时
/// 才拼进串里，正常路径零成本；排查「这台机器为什么调不到当前播放器」时，
/// 这一行能直接看出是压根没有音频会话，还是有会话但没匹配上。
fn log_no_match_throttled(want_process: &str, want_aumid: &str, seen: &[String]) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static LAST_MS: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    if now.saturating_sub(LAST_MS.load(Ordering::Relaxed)) < 5_000 {
        return;
    }
    LAST_MS.store(now, Ordering::Relaxed);
    crate::log_info!(
        "会话音量：没有匹配的音频会话（process={want_process:?} aumid={want_aumid:?}；候选={seen:?}）——播放器没在出声、映射表未收录，或候选里没有它"
    );
}

/// 读完 `GetSessionIdentifier` 等 API 分配的 `PWSTR` 并归还内存。
fn take_pwstr(pw: PWSTR) -> String {
    if pw.is_null() {
        return String::new();
    }
    // SAFETY: pw 由 COM 分配、以 NUL 结尾；读完后立刻 CoTaskMemFree。
    unsafe {
        let len = (0..).take_while(|&i| *pw.0.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
        CoTaskMemFree(Some(pw.0.cast()));
        s
    }
}

/// 会话标识是否携带目标 AUMID（大小写不敏感包含）。
///
/// 会话标识通常是 `应用标识|会话 GUID`；UWP 与设了显式 AUMID 的运行时，
/// 前半段就是 AUMID。这是「静态表不认识、窗口属性也查不到」时的最后一层
/// 确定性匹配——宁可多一次字符串比较，也不要漏掉能自动对上的机会。
fn identifier_matches(identifier: &str, want_aumid: &str) -> bool {
    let want = want_aumid.trim();
    if identifier.is_empty() || want.is_empty() {
        return false;
    }
    identifier
        .to_ascii_lowercase()
        .contains(&want.to_ascii_lowercase())
}

/// 找「当前播放器」的会话音量接口（v2.2.0 重写）。
///
/// 与旧实现的区别：**直接对会话控制对象 `QueryInterface` 出 `ISimpleAudioVolume`**，
/// 不再从 `GetSessionIdentifier` 里抠 GUID 再 `GetSimpleAudioVolume`。旧链路要求
/// 尾段恰好是会话 GUID、且 `GetSimpleAudioVolume` 认得它，任何一环偏了都会静默
/// 落到一个「幽灵会话」上（读到 1.0、写了没效果）——这正是 v1.1.17 判定
/// 「会话音量不可用」的根因面。会话控制对象本身就实现了 `ISimpleAudioVolume`，
/// 一次 `cast` 拿到的就是当前会话的真实音量，少一次枚举、少一段字符串解析。
///
/// 匹配是**三级自动回退**（静态表只是最快的一级，不是唯一手段）：
/// 1. 进程名 / AUMID / `player_map` 反查（[`crate::media::session_matches`]）；
/// 2. SMTC 没给进程名时，用窗口属性 `System.AppUserModel.ID` 反查进程映像名
///    （[`crate::media::appid`]，30s 缓存）；
/// 3. 仍不中时，看音频会话标识里是否包含 SMTC 的 AUMID。
///
/// 两条硬规则：
/// 1. **单个会话失败只跳过该会话**，不能让整个查找提前返回 `None`；
/// 2. 同名会话可能多个（浏览器每个标签一个）：**优先 Active 状态**的。
fn session_simple_volume(
    want_process: &str,
    want_aumid: &str,
) -> Option<(windows::Win32::Media::Audio::ISimpleAudioVolume, f32)> {
    use windows::Win32::Media::Audio::{IAudioSessionControl2, IAudioSessionManager2};

    // v2.2.0：未知播放器的通用兜底——AUMID 反查窗口属性拿进程映像名。
    // 静态表认得的播放器 want_process 非空，不会走到这里。
    let derived = if want_process.trim().is_empty() && !want_aumid.trim().is_empty() {
        crate::media::appid::process_for_aumid(want_aumid)
    } else {
        None
    };
    if let Some(name) = derived.as_deref() {
        crate::log_debug!("会话音量：AUMID {want_aumid} 经窗口属性反查 → {name}");
    }
    let want_process = if want_process.trim().is_empty() {
        derived.as_deref().unwrap_or("")
    } else {
        want_process
    };

    // 诊断用候选（只在最终没命中时写进限流日志）
    let mut seen: Vec<String> = Vec::new();
    let mut fallback: Option<windows::Win32::Media::Audio::ISimpleAudioVolume> = None;

    // SAFETY: 所有 COM 对象在函数作用域内释放；会话对象由 windows crate 管理引用计数。
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            match CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) {
                Ok(e) => e,
                Err(e) => {
                    crate::log_debug!("会话音量：设备枚举器创建失败：{e}");
                    log_no_match_throttled(want_process, want_aumid, &seen);
                    return None;
                }
            };
        let device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
            Ok(d) => d,
            Err(e) => {
                crate::log_debug!("会话音量：没有默认渲染设备：{e}");
                log_no_match_throttled(want_process, want_aumid, &seen);
                return None;
            }
        };
        let mgr: IAudioSessionManager2 = match device.Activate(CLSCTX_ALL, None) {
            Ok(m) => m,
            Err(e) => {
                crate::log_debug!("会话音量：IAudioSessionManager2 激活失败：{e}");
                log_no_match_throttled(want_process, want_aumid, &seen);
                return None;
            }
        };
        let Ok(sessions) = mgr.GetSessionEnumerator() else {
            log_no_match_throttled(want_process, want_aumid, &seen);
            return None;
        };
        let count = sessions.GetCount().unwrap_or(0);

        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            let Ok(ctl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = ctl2.GetProcessId() else {
                continue;
            };
            if pid == 0 || pid == std::process::id() {
                continue;
            }
            let name = crate::media::launch::process_image_name(pid);
            if name.is_empty() {
                continue;
            }
            if seen.len() < 8 {
                seen.push(format!("{name}({pid})"));
            }
            let mut matched = crate::media::session_matches(&name, want_process, want_aumid);
            if !matched && !want_aumid.trim().is_empty() {
                // 三级回退：会话标识可能直接带着 AUMID（UWP / 显式 AUMID 运行时）
                if let Ok(pw) = ctl2.GetSessionIdentifier() {
                    let identifier = take_pwstr(pw);
                    if identifier_matches(&identifier, want_aumid) {
                        crate::log_debug!(
                            "会话音量：AUMID 命中会话标识（pid={pid}, name={name}）"
                        );
                        matched = true;
                    }
                }
            }
            if !matched {
                continue;
            }
            let Ok(vol) =
                ctrl.cast::<windows::Win32::Media::Audio::ISimpleAudioVolume>()
            else {
                crate::log_debug!("会话 pid={pid} 不支持 ISimpleAudioVolume，跳过");
                continue;
            };
            if ctrl.GetState().map(|s| s.0 == 1).unwrap_or(false) {
                // 活跃会话优先：命中即读，结束查找
                match vol.GetMasterVolume() {
                    Ok(v) => return Some((vol, v)),
                    Err(e) => crate::log_debug!("会话 pid={pid} 读音量失败：{e}"),
                }
            }
            if fallback.is_none() {
                fallback = Some(vol);
            }
        }
    }

    let Some(vol) = fallback else {
        log_no_match_throttled(want_process, want_aumid, &seen);
        return None;
    };
    // SAFETY: 纯读取标量；vol 是上面枚举到的有效会话对象。
    match unsafe { vol.GetMasterVolume() } {
        Ok(v) => Some((vol, v)),
        Err(e) => {
            crate::log_debug!("会话音量：读当前值失败：{e}");
            log_no_match_throttled(want_process, want_aumid, &seen);
            None
        }
    }
}

/// 「当前播放器」会话音量步进（v1.1.16 问题 6）。
///
/// 一次定位会话、读当前值、加步进、写回，返回新值；找不到匹配会话返回
/// `None`——**绝不触碰系统主音量**，调用方据此不弹 HUD。
pub fn step_session_volume(want_process: &str, want_aumid: &str, delta: f32) -> Option<f32> {
    let (vol, old) = session_simple_volume(want_process, want_aumid)?;
    let next = (old + delta).clamp(0.0, 1.0);
    // SAFETY: 事件上下文传 null 表示不需要通知来源。
    match unsafe { vol.SetMasterVolume(next, core::ptr::null()) } {
        Ok(()) => {
            let tag = if want_process.is_empty() {
                want_aumid
            } else {
                want_process
            };
            crate::log_info!("会话音量（{tag}）{:.0}% → {:.0}%", old * 100.0, next * 100.0);
            Some(next)
        }
        Err(e) => {
            crate::log_warn!("设置会话音量失败：{e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    /// 音量钳位逻辑（不触碰真实设备，保证单测在无音频设备的环境也能跑）。
    fn clamp01(v: f32) -> f32 {
        v.clamp(0.0, 1.0)
    }

    #[test]
    fn volume_clamps_to_unit_range() {
        assert_eq!(clamp01(-0.5), 0.0);
        assert_eq!(clamp01(1.5), 1.0);
        assert_eq!(clamp01(0.42), 0.42);
    }

    /// v2.2.0：会话标识里带 AUMID 时算命中（未知播放器的第三级回退）。
    #[test]
    fn session_identifier_matches_aumid_case_insensitively() {
        assert!(super::identifier_matches(
            "cn.toside.music.desktop|{guid}",
            "cn.toside.music.desktop"
        ));
        assert!(super::identifier_matches(
            "CN.TOSIDE.MUSIC.DESKTOP|{guid}",
            "cn.toside.music.desktop"
        ));
        assert!(!super::identifier_matches(
            "C:\\apps\\other.exe|{guid}",
            "cn.toside.music.desktop"
        ));
        assert!(!super::identifier_matches("", "cn.toside.music.desktop"));
        assert!(!super::identifier_matches("cn.toside.music.desktop|{guid}", ""));
    }
}
