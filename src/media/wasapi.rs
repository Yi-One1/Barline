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

use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{
    eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
    MMDeviceEnumerator, DEVICE_STATE_ACTIVE,
};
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

// ------------------------------------------------------------------ WASAPI 兜底探测

/// 一条处于 Active 状态的音频会话（WASAPI 兜底探测用）。
///
/// 只在没有 SMTC 会话时由媒体线程每 2 秒取一次；只读，不修改任何音频状态。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ActiveAudioApp {
    /// 持有该音频会话的进程 id
    pub pid: u32,
    /// 进程映像名（小写、含 `.exe`）
    pub image: String,
}

/// 从 Active 音频会话里挑出**唯一**在出声的应用（纯函数，可单测）。
///
/// 规则与「唯一出声」兜底同源：
/// - 空映像名忽略；
/// - 同一映像名的多个进程 / 会话只算一个应用（浏览器、多进程播放器）；
/// - 出现两个及以上不同映像名 → 拒绝猜测，返回 `None`。
fn pick_unique_active_app(sessions: &[ActiveAudioApp]) -> Option<ActiveAudioApp> {
    let first = sessions.iter().find(|s| !s.image.trim().is_empty())?;
    let ambiguous = sessions.iter().any(|s| {
        let image = s.image.trim();
        !image.is_empty() && !image.eq_ignore_ascii_case(first.image.trim())
    });
    if ambiguous {
        return None;
    }
    Some(first.clone())
}

/// 枚举默认渲染设备上当前处于 Active 状态的音频会话。
///
/// 单个会话失败只跳过该会话；拿不到设备 / 会话枚举器时返回空列表（不影响媒体线程）。
fn active_audio_apps() -> Vec<ActiveAudioApp> {
    let mut out: Vec<ActiveAudioApp> = Vec::new();
    // SAFETY: 所有 COM 对象都在本函数作用域内释放；默认渲染设备可能不存在。
    unsafe {
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return out;
        };
        let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return out;
        };
        let Ok(sessions) = mgr.GetSessionEnumerator() else {
            return out;
        };
        let count = sessions.GetCount().unwrap_or(0);
        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            // 只认「正在播放（Active）且确实有声音（peak ≥ 阈值）」的会话：
            // 暂停 / 停止态为 Inactive 不算；有的播放器暂停时仍保持 Active 但峰值为 0
            // （如汽水音乐），也不能把它当成「在出声」，否则会挡住真正在响的应用。
            let active = ctrl.GetState().map(|state| state.0 == 1).unwrap_or(false);
            if !active {
                continue;
            }
            if let Ok(meter) = ctrl.cast::<IAudioMeterInformation>() {
                if let Ok(peak) = meter.GetPeakValue() {
                    if peak < AUDIBLE_PEAK {
                        continue;
                    }
                }
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = ctrl2.GetProcessId() else {
                continue;
            };
            if pid == 0 || pid == std::process::id() {
                continue;
            }
            let image = crate::media::launch::process_image_name(pid);
            if image.is_empty() {
                continue;
            }
            // 嵌入式运行时 / 助手进程（如 Steam 内置浏览器的 steamwebhelper）归属宿主应用，
            // 否则白名单里的 steam.exe 匹配不上它、多个助手同时在响还会误判成多个应用。
            let (pid, image) = crate::media::appname::host_identity_for(pid, &image)
                .unwrap_or((pid, image));
            if out.iter().any(|a| a.pid == pid && a.image == image) {
                continue;
            }
            out.push(ActiveAudioApp { pid, image });
        }
    }
    out
}

/// 当前唯一的在播音频应用；没有或有多个不同应用同时在响时返回 `None`。
///
/// 只在媒体线程（MTA）调用，由上层按 2s 闸节流。
pub(crate) fn unique_active_app() -> Option<ActiveAudioApp> {
    pick_unique_active_app(&active_audio_apps())
}

/// 默认渲染设备上当前所有正在出声的应用（宿主归并、按 pid 去重）。
///
/// 暂停抑制集合用：暂停那一刻可能同时有多个应用在响（如被暂停的播放器尾音 +
/// 另一个仍在播放的播放器），不能只取「唯一在出声」——需要全部映像名。
pub(crate) fn audible_apps() -> Vec<ActiveAudioApp> {
    active_audio_apps()
}

/// 从一份在出声列表拆出：唯一在出声应用（多个不同映像名 → `None`）与全部映像名
/// （小写、去重）。`unique` 用于兜底显示，`images` 用于暂停抑制集合。
pub(crate) fn summarize_audible(apps: &[ActiveAudioApp]) -> (Option<ActiveAudioApp>, Vec<String>) {
    let unique = pick_unique_active_app(apps);
    let mut images: Vec<String> = Vec::new();
    for app in apps {
        let image = app.image.trim().to_ascii_lowercase();
        if !image.is_empty() && !images.contains(&image) {
            images.push(image);
        }
    }
    (unique, images)
}

/// 一条音频会话所属的应用进程（设置页「检测到的应用」用，覆盖所有活动播放设备）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct AudioSessionApp {
    pub pid: u32,
    /// 进程映像名（小写、含 `.exe`）
    pub image: String,
    /// 该进程在任一播放设备上是否有正在出声（Active）的会话
    pub active: bool,
}

/// 枚举**所有活动播放设备**上的音频会话（含 Voicemeeter 这类虚拟声卡）。
///
/// 音量合成器就是按这个范围列应用的；只看默认设备会漏掉输出到其它设备的应用。
/// 同一 pid 的多个会话 / 多个设备合并为一条，`active` 取或；读不到进程名的跳过。
/// 只在媒体线程调用；单个会话 / 设备失败只跳过，不影响整体。
pub(crate) fn audio_session_apps() -> Vec<AudioSessionApp> {
    let mut out: Vec<AudioSessionApp> = Vec::new();
    let mut by_pid: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    // SAFETY: 所有 COM 对象都在本函数作用域内释放；只读枚举，不修改音频状态。
    unsafe {
        let Ok(enumerator) =
            CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return out;
        };
        let Ok(devices) = enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE) else {
            return out;
        };
        let device_count = devices.GetCount().unwrap_or(0);
        for di in 0..device_count {
            let Ok(device) = devices.Item(di) else {
                continue;
            };
            let Ok(mgr) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
                continue;
            };
            let Ok(sessions) = mgr.GetSessionEnumerator() else {
                continue;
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
                let active = ctrl.GetState().map(|state| state.0 == 1).unwrap_or(false);
                if let Some(&idx) = by_pid.get(&pid) {
                    out[idx].active |= active;
                    continue;
                }
                let image = crate::media::launch::process_image_name(pid);
                if image.is_empty() {
                    continue;
                }
                by_pid.insert(pid, out.len());
                out.push(AudioSessionApp { pid, image, active });
            }
        }
    }
    out
}

// ------------------------------------------------------------------ 会话音量

/// 「在出声」的判定阈值（`GetPeakValue` 0..=1）。
///
/// 数字静音是 0，正常音乐即使在很轻的段落也远高于 0.003；取这个值是为了
/// 既不被底噪骗，也不要求用户把音量拧到很大。
const AUDIBLE_PEAK: f32 = 0.003;

/// 从「可听会话」里挑**唯一**的进程：多个进程同时在响返回 `None`（拒绝猜测）。
fn pick_unique_audible(cands: &[(u32, f32)]) -> Option<u32> {
    let (pid, _) = *cands.first()?;
    cands.iter().all(|(p, _)| *p == pid).then_some(pid)
}

/// 「没有匹配会话」的限流日志：最多每 5 秒一条（滚轮会连发，不能刷屏）。
///
/// `seen` 是本次枚举到的候选会话（`pid` + 进程名 + 峰值，最多 8 条）。只在真正要
/// 写日志时才去补进程 AUMID（要开进程句柄，有成本）；排查「这台机器为什么调不到
/// 当前播放器」时，这一行能直接看出是压根没有音频会话、还是有会话但身份对不上。
fn log_no_match_throttled(want_process: &str, want_aumid: &str, seen: &[(u32, String, f32)]) {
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
    let detail: Vec<String> = seen
        .iter()
        .map(|(pid, name, peak)| match crate::media::appid::process_aumid(*pid) {
            Some(a) => format!("{name}({pid},peak={peak:.3},aumid={a})"),
            None => format!("{name}({pid},peak={peak:.3})"),
        })
        .collect();
    crate::log_info!(
        "会话音量：没有匹配的音频会话（process={want_process:?} aumid={want_aumid:?}；候选={detail:?}）——播放器没在出声、身份对不上，或候选里没有它"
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
/// 前半段就是 AUMID。这是「进程名对不上、窗口属性也查不到」时的最后一层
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
/// 匹配是**四级自动回退**（运行时真实进程名只是最快的一级，不是唯一手段）：
/// 1. 进程名 / AUMID 原始字符串双向匹配（[`crate::media::session_matches`]）；
/// 2. SMTC 没给进程名时，用窗口属性 `System.AppUserModel.ID` 反查进程映像名
///    （[`crate::media::appid`]，30s 缓存）；
/// 3. 仍不中时，看音频会话标识 / 会话进程自身的 AUMID 是否等于 SMTC 的 AUMID；
/// 4. 身份完全对不上时，**若此刻确实在播放且只有一个进程在出声**，接管那个
///    唯一可听会话（拒绝多进程同时出声的猜测）。
///
/// 两条硬规则：
/// 1. **单个会话失败只跳过该会话**，不能让整个查找提前返回 `None`；
/// 2. 同名会话可能多个（浏览器每个标签一个）：**优先 Active 状态**的。
fn session_simple_volume(
    want_process: &str,
    want_aumid: &str,
    allow_audible_fallback: bool,
) -> Option<(windows::Win32::Media::Audio::ISimpleAudioVolume, f32)> {
    use windows::Win32::Media::Audio::IAudioSessionManager2;

    // v2.2.0：未知播放器的通用兜底——AUMID 反查窗口属性拿进程映像名。
    // SMTC 身份已知时 want_process 非空，不会走到这里。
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
    let mut seen: Vec<(u32, String, f32)> = Vec::new();
    let mut fallback: Option<windows::Win32::Media::Audio::ISimpleAudioVolume> = None;
    // 最后一层用：当前在出声的会话（按进程分组判断唯一性）
    let mut audible: Vec<(u32, f32, String, windows::Win32::Media::Audio::ISimpleAudioVolume)> =
        Vec::new();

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
            let peak = match ctrl.cast::<IAudioMeterInformation>() {
                // SAFETY: 纯读取峰值标量（外层已是 unsafe 块）。
                Ok(meter) => meter.GetPeakValue().unwrap_or(0.0),
                Err(_) => 0.0,
            };
            if seen.len() < 8 {
                seen.push((pid, name.clone(), peak));
            }
            let mut matched = crate::media::session_matches(&name, want_process, want_aumid);
            if !matched && !want_aumid.trim().is_empty() {
                // 回退 A：会话标识可能直接带着 AUMID（UWP / 显式 AUMID 运行时）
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
            if !matched && !want_aumid.trim().is_empty() {
                // 回退 B：会话进程自身的显式 AUMID（Chromium / Electron 通常在这里）
                if crate::media::appid::process_aumid(pid)
                    .is_some_and(|a| a.eq_ignore_ascii_case(want_aumid.trim()))
                {
                    crate::log_debug!(
                        "会话音量：会话进程 AUMID 命中（pid={pid}, name={name}）"
                    );
                    matched = true;
                }
            }
            if !matched {
                // 记下「在出声」的候选，留给最后一层判断（只在播放中才允许）
                if allow_audible_fallback && peak >= AUDIBLE_PEAK {
                    if let Ok(vol) =
                        ctrl.cast::<windows::Win32::Media::Audio::ISimpleAudioVolume>()
                    {
                        audible.push((pid, peak, name.clone(), vol));
                    }
                }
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

        // 最后一层：身份完全对不上，但确实在播放，且只有一个进程在出声。
        if fallback.is_none() && allow_audible_fallback && !audible.is_empty() {
            let pids: Vec<(u32, f32)> = audible
                .iter()
                .map(|(pid, peak, _, _)| (*pid, *peak))
                .collect();
            if pick_unique_audible(&pids).is_some() {
                if let Some((pid, peak, name, vol)) =
                    audible.into_iter().max_by(|a, b| a.1.total_cmp(&b.1))
                {
                    match vol.GetMasterVolume() {
                        Ok(v) => {
                            crate::log_info!(
                                "会话音量：唯一在出声的会话 {name}({pid}) peak={peak:.3}，按 AUMID {want_aumid} 自动接管"
                            );
                            return Some((vol, v));
                        }
                        Err(e) => crate::log_debug!("自动接管的会话读音量失败：{e}"),
                    }
                }
            } else {
                crate::log_debug!(
                    "会话音量：有多个进程同时在出声，拒绝猜测（AUMID {want_aumid}）"
                );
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

/// 「当前播放器」会话音量步进（v1.1.16 问题 6；v2.2.0 加可听会话兜底）。
///
/// 一次定位会话、读当前值、加步进、写回，返回新值；找不到匹配会话返回
/// `None`——**绝不触碰系统主音量**，调用方据此不弹 HUD。
///
/// `allow_audible_fallback`：仅在 SMTC 明确处于「播放中」时为真。这时若身份
/// 完全对不上、但只有一个进程在出声，允许接管它；暂停时一律不猜，避免把
/// 别的应用（游戏 / 语音）当成当前播放器。
pub fn step_session_volume(
    want_process: &str,
    want_aumid: &str,
    delta: f32,
    allow_audible_fallback: bool,
) -> Option<f32> {
    let (vol, old) = session_simple_volume(want_process, want_aumid, allow_audible_fallback)?;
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

    /// 2026-12-28：WASAPI 兜底的唯一应用挑选：同映像名多进程算一个；
    /// 两个不同映像名同时在响 → 拒绝猜测；空映像名忽略。
    #[test]
    fn fallback_picker_requires_a_single_unique_image() {
        let app = |pid: u32, image: &str| super::ActiveAudioApp {
            pid,
            image: image.to_string(),
        };
        // 单进程
        assert_eq!(
            super::pick_unique_active_app(&[app(10, "qqlive.exe")]),
            Some(app(10, "qqlive.exe"))
        );
        // 同一映像名多个进程（多进程播放器）→ 仍算一个应用，取第一个
        assert_eq!(
            super::pick_unique_active_app(&[app(10, "qqlive.exe"), app(11, "QQLive.exe")]),
            Some(app(10, "qqlive.exe"))
        );
        // 空映像名被忽略
        assert_eq!(
            super::pick_unique_active_app(&[app(10, "  "), app(12, "qqlive.exe")]),
            Some(app(12, "qqlive.exe"))
        );
        assert_eq!(super::pick_unique_active_app(&[app(10, "  ")]), None);
        assert_eq!(super::pick_unique_active_app(&[]), None);
        // 两个不同应用同时在响 → 拒绝猜测
        assert_eq!(
            super::pick_unique_active_app(&[app(10, "qqlive.exe"), app(20, "cloudmusic.exe")]),
            None
        );
    }

    /// 2026-12-28：暂停抑制集合需要「全部在出声映像名」，即使多个应用同时响
    /// （unique 为 None）也要把它们都收进列表（小写、去重、忽略空名）。
    #[test]
    fn summarize_audible_keeps_all_images_even_when_not_unique() {
        let app = |pid: u32, image: &str| super::ActiveAudioApp {
            pid,
            image: image.to_string(),
        };
        let (unique, images) = super::summarize_audible(&[
            app(10, "QQLive.exe"),
            app(20, "cloudmusic.exe"),
            app(21, "QQLive.exe"),
            app(30, "  "),
        ]);
        assert_eq!(unique, None, "两个不同应用同时在响 → 不猜唯一应用");
        assert_eq!(images, vec!["qqlive.exe", "cloudmusic.exe"]);
    }

    /// v2.2.0 最后一层：只有「唯一进程在出声」才允许接管，多个进程同时响必须拒绝。
    #[test]
    fn audible_fallback_requires_a_unique_pid() {
        // 单进程（同一进程多个会话）→ 可以
        assert_eq!(super::pick_unique_audible(&[(17232, 0.4)]), Some(17232));
        assert_eq!(
            super::pick_unique_audible(&[(17232, 0.4), (17232, 0.1)]),
            Some(17232)
        );
        // 两个进程同时在响 → 拒绝猜测
        assert_eq!(
            super::pick_unique_audible(&[(17232, 0.4), (15520, 0.2)]),
            None
        );
        // 没有候选 → 不接管
        assert_eq!(super::pick_unique_audible(&[]), None);
    }
}
