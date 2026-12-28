//! 进程显示名解析：完全运行时解析，**不依赖任何静态对照表**。
//!
//! 只用于**展示**（设置页「检测到的应用」、WASAPI 兜底条、SMTC 应用名），
//! 不参与筛选身份判定——身份键始终是真实进程映像名（小写含 `.exe`）。解析顺序：
//!
//! 1. Windows 系统应用目录（开始菜单 / 快捷方式）里的本地化显示名——
//!    系统在开始菜单、音量合成器里怎么叫它，这里就怎么叫（网易云音乐、汽水音乐…）；
//! 2. 自身 exe 版本信息（`ProductName` → `FileDescription`）——未登记的新软件
//!    只要能读到版本资源，就显示它自己的产品名；
//! 3. 嵌入运行时 / 助手进程（`msedgewebview2.exe`、WebHelper 等）归属宿主应用；
//! 4. 父进程链找宿主（宿主的显示名）——兜底只有子进程在出声的情况；
//! 5. 映像名去掉 `.exe` 兜底（永不退回「未知播放器」）。
//!
//! 结果按 `(pid, image)` 缓存 5 分钟：WASAPI 兜底每 1 秒探一次、设置页反复刷新，
//! 不该反复开进程句柄 / 读版本资源。父进程快照只在缓存未命中时取。

use std::collections::{BTreeMap, HashMap};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Storage::FileSystem::{
    GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::core::PCWSTR;

use crate::media::shellapps;
use crate::media::UNKNOWN_APP_NAME;

/// 显示名缓存有效期（毫秒级精度足够：进程退出/换 PID 后最多 5 分钟重查）。
const CACHE_TTL: Duration = Duration::from_secs(300);
/// 父进程链最多向上找几层（WebView2 可能是 渲染 → 浏览器 → 宿主 三层）。
const MAX_ANCESTOR_DEPTH: usize = 8;

/// 常见「运行时容器」：自身名字不是品牌，音频/会话实际属于宿主应用。
const GENERIC_CONTAINERS: &[&str] = &["msedgewebview2.exe"];

/// 父进程链的终点：桌面壳 / 系统服务 / 终端宿主。走到这些进程就停，
/// 绝不能把某个应用错认成「Windows 资源管理器」或「PowerShell」。
const STOP_ANCESTORS: &[&str] = &[
    "explorer.exe",
    "barline.exe",
    "svchost.exe",
    "services.exe",
    "wininit.exe",
    "lsass.exe",
    "csrss.exe",
    "smss.exe",
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "conhost.exe",
    "windowsterminal.exe",
    "taskhostw.exe",
    "runtimebroker.exe",
    "sihost.exe",
    "dwm.exe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct ProcRow {
    parent: u32,
    image: String,
}

type NameCache = HashMap<(u32, String), (String, Instant)>;

fn cache() -> &'static Mutex<NameCache> {
    static CACHE: OnceLock<Mutex<NameCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// 解析进程的显示名（永不返回「未知播放器」，除非 image 为空）。
pub(crate) fn display_name_for_process(pid: u32, image: &str) -> String {
    let image = image.trim().to_ascii_lowercase();
    if image.is_empty() {
        return UNKNOWN_APP_NAME.to_string();
    }
    if let Ok(guard) = cache().lock() {
        if let Some((name, at)) = guard.get(&(pid, image.clone())) {
            if at.elapsed() < CACHE_TTL {
                return name.clone();
            }
        }
    }
    let name = resolve_uncached(pid, &image);
    if let Ok(mut guard) = cache().lock() {
        guard.insert((pid, image), (name.clone(), Instant::now()));
    }
    name
}

/// 按映像名找一个正在运行的进程（只用于把 SMTC 的 AUMID 兜底身份翻成显示名）。
pub(crate) fn find_pid_by_image(image: &str) -> Option<u32> {
    let want = image.trim().to_ascii_lowercase();
    if want.is_empty() {
        return None;
    }
    let me = std::process::id();
    process_table()
        .into_iter()
        .find(|(pid, row)| *pid != 0 && *pid != me && row.image == want)
        .map(|(pid, _)| pid)
}

/// 映像名对应的**唯一**运行进程；没有或有多个同名进程（如几十个 WebView2）返回 `None`。
/// 用于避免从同名进程里任选一个，导致宿主 / 显示名时对时错。
pub(crate) fn find_unique_pid_by_image(image: &str) -> Option<u32> {
    let want = image.trim().to_ascii_lowercase();
    if want.is_empty() {
        return None;
    }
    let me = std::process::id();
    let mut found = None;
    for (pid, row) in process_table() {
        if pid != 0 && pid != me && row.image == want {
            if found.is_some() {
                return None;
            }
            found = Some(pid);
        }
    }
    found
}

/// 嵌入式运行时 / 助手进程 → 它的宿主进程 `(pid, 映像名)`；独立应用返回 `None`。
///
/// 判定不写死软件名：通用运行时容器（WebView2）直接归属宿主；其余进程只有自身
/// 版本名明显是 Helper / Crashpad / Subprocess 组件时才归属宿主。
pub(crate) fn host_identity_for(pid: u32, image: &str) -> Option<(u32, String)> {
    if pid == 0 {
        return None;
    }
    let image = image.trim().to_ascii_lowercase();
    if image.is_empty() {
        return None;
    }
    if !is_generic_container(&image) {
        let own = own_version_name(pid)?;
        if !looks_like_helper_label(&own) {
            return None;
        }
    }
    host_ancestor(pid, &image)
}

/// 这个进程名是否在本机见过（内存显示名缓存里有，或当前确有同名进程在跑）。
/// 仅用于 `KeyRecognition::Verified` 的温和提示判定——不依赖任何预设名单。
pub(crate) fn is_known_process_name(image: &str) -> bool {
    let want = image.trim().to_ascii_lowercase();
    if want.is_empty() {
        return false;
    }
    let want_stem = want.strip_suffix(".exe").unwrap_or(&want);
    if let Ok(guard) = cache().lock() {
        if guard.keys().any(|(_, cached)| {
            let stem = cached.strip_suffix(".exe").unwrap_or(cached);
            stem.eq_ignore_ascii_case(want_stem)
        }) {
            return true;
        }
    }
    let exe = if want.ends_with(".exe") {
        want
    } else {
        format!("{want}.exe")
    };
    find_pid_by_image(&exe).is_some()
}

/// 设置页名单行用的「进程名 → 显示名」映射（运行时生成，无静态表）：
/// 先取显示名缓存里的全部已知映像名，再对配置里出现的进程名即时解析正在运行的进程。
pub(crate) fn display_names_for(entries: &[String]) -> BTreeMap<String, String> {
    let mut out: BTreeMap<String, String> = BTreeMap::new();
    if let Ok(guard) = cache().lock() {
        for ((_, image), (name, at)) in guard.iter() {
            if at.elapsed() < CACHE_TTL {
                out.entry(image.clone()).or_insert_with(|| name.clone());
            }
        }
    }
    let mut table: Option<HashMap<u32, ProcRow>> = None;
    for entry in entries {
        let image = entry.trim().to_ascii_lowercase();
        if image.is_empty() || out.contains_key(&image) {
            continue;
        }
        let tbl = table.get_or_insert_with(process_table);
        let Some(pid) = tbl
            .iter()
            .find(|(pid, row)| **pid != 0 && row.image == image)
            .map(|(pid, _)| *pid)
        else {
            continue;
        };
        let name = display_name_for_process(pid, &image);
        out.insert(image, name);
    }
    out
}

fn resolve_uncached(pid: u32, image: &str) -> String {
    let path = if pid != 0 {
        crate::media::launch::process_image_path(pid)
    } else {
        None
    };
    // ① 系统应用目录（Windows 开始菜单 / 快捷方式）的本地化名称
    let shell_name = path
        .as_deref()
        .and_then(|p| shellapps::display_name_for_process_path(p, image))
        .or_else(|| shellapps::display_name_for_image(image));
    if is_generic_container(image) {
        // 通用运行时容器：先沿父进程链找宿主；找不到再用运行时自己的产品名
        // （Microsoft Edge WebView2），绝不显示成 Edge 浏览器或未知播放器。
        let host = host_ancestor(pid, image).and_then(|(hp, hi)| host_display(hp, &hi));
        return compose_display_name(
            image,
            shell_name.as_deref(),
            own_version_name(pid).as_deref(),
            host.as_deref(),
        );
    }
    let own = own_version_name(pid);
    // 助手进程（Steam Client WebHelper / Crashpad 等）的产品名像组件名：
    // 能读到父进程宿主名时归到宿主品牌，不把「Client WebHelper」当播放器名。
    if own.as_deref().is_some_and(looks_like_helper_label) {
        if let Some(host) = host_ancestor(pid, image).and_then(|(hp, hi)| host_display(hp, &hi)) {
            return compose_display_name(image, shell_name.as_deref(), None, Some(&host));
        }
    }
    if own.is_none() {
        if let Some(host) = host_ancestor(pid, image).and_then(|(hp, hi)| host_display(hp, &hi)) {
            return compose_display_name(image, shell_name.as_deref(), None, Some(&host));
        }
    }
    compose_display_name(image, shell_name.as_deref(), own.as_deref(), None)
}

/// 产品名是否明显是「组件 / 助手」而不是应用品牌（纯启发式，无任何名单）。
fn looks_like_helper_label(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.contains("helper") || lower.contains("crashpad") || lower.contains("subprocess")
}

/// 显示名决策（纯函数，可单测）。
///
/// - 通用容器（WebView2）：宿主优先 → 系统应用目录名 → 自身版本名 → 映像名去 `.exe`；
/// - 普通进程：系统应用目录名优先 → 自身版本名 → 宿主 → 映像名去 `.exe`。
fn compose_display_name(
    image: &str,
    shell_name: Option<&str>,
    own_version: Option<&str>,
    host_name: Option<&str>,
) -> String {
    fn clean(v: Option<&str>) -> Option<&str> {
        v.map(str::trim).filter(|s| !s.is_empty())
    }
    if is_generic_container(image) {
        if let Some(host) = clean(host_name) {
            return host.to_string();
        }
        if let Some(name) = clean(shell_name) {
            return name.to_string();
        }
        if let Some(version) = clean(own_version) {
            return version.to_string();
        }
        return fallback_image_label(image);
    }
    if let Some(name) = clean(shell_name) {
        return name.to_string();
    }
    if let Some(version) = clean(own_version) {
        return version.to_string();
    }
    if let Some(host) = clean(host_name) {
        return host.to_string();
    }
    fallback_image_label(image)
}

pub(crate) fn is_generic_container(image: &str) -> bool {
    GENERIC_CONTAINERS
        .iter()
        .any(|g| image.eq_ignore_ascii_case(g))
}

/// 最后兜底：映像名去掉 `.exe`；空映像名才退回「未知播放器」。
fn fallback_image_label(image: &str) -> String {
    let lower = image.trim().to_ascii_lowercase();
    let stem = lower.strip_suffix(".exe").unwrap_or(&lower);
    if stem.is_empty() {
        UNKNOWN_APP_NAME.to_string()
    } else {
        stem.to_string()
    }
}

/// 沿父进程链找宿主 `(pid, 映像名)`（跳过同名进程，例如 WebView2 多进程嵌套）。
fn host_ancestor(pid: u32, own_image: &str) -> Option<(u32, String)> {
    if pid == 0 {
        return None;
    }
    let table = process_table();
    ancestor_chain(pid, own_image, &table).into_iter().next()
}

/// 宿主进程的显示名：系统应用目录本地化名 → 自身版本信息 → 映像名。
fn host_display(pid: u32, image: &str) -> Option<String> {
    let path = if pid != 0 {
        crate::media::launch::process_image_path(pid)
    } else {
        None
    };
    if let Some(name) = path
        .as_deref()
        .and_then(|p| shellapps::display_name_for_process_path(p, image))
        .or_else(|| shellapps::display_name_for_image(image))
    {
        return Some(name);
    }
    if let Some(own) = own_version_name(pid) {
        if let Some(label) = clean_version_label(&own) {
            return Some(label);
        }
    }
    let fallback = fallback_image_label(image);
    (fallback != UNKNOWN_APP_NAME && !fallback.is_empty()).then_some(fallback)
}

/// 纯函数：按进程表向上取祖先 `(pid, image)`。
///
/// - 同名进程（`msedgewebview2` 的渲染子进程 → 浏览器主进程）跳过继续向上；
/// - 遇到 `STOP_ANCESTORS` 立即停止且不收录该壳进程；
/// - 防环、最多 [`MAX_ANCESTOR_DEPTH`] 层。
fn ancestor_chain(
    pid: u32,
    own_image: &str,
    table: &HashMap<u32, ProcRow>,
) -> Vec<(u32, String)> {
    let mut out = Vec::new();
    let mut current = pid;
    for _ in 0..MAX_ANCESTOR_DEPTH {
        let Some(row) = table.get(&current) else {
            break;
        };
        let parent_id = row.parent;
        if parent_id == 0 || parent_id == current {
            break;
        }
        let Some(parent) = table.get(&parent_id) else {
            break;
        };
        current = parent_id;
        let image = parent.image.as_str();
        if image.is_empty() {
            break;
        }
        if image.eq_ignore_ascii_case(own_image) {
            continue;
        }
        if STOP_ANCESTORS
            .iter()
            .any(|stop| image.eq_ignore_ascii_case(stop))
        {
            break;
        }
        out.push((parent_id, parent.image.clone()));
    }
    out
}

/// 一次进程快照：pid → (父 pid, 小写映像名)。
fn process_table() -> HashMap<u32, ProcRow> {
    let mut out = HashMap::new();
    // SAFETY: 快照句柄在本函数末尾关闭；PROCESSENTRY32W.dwSize 按文档初始化。
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: core::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let end = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let image =
                    String::from_utf16_lossy(&entry.szExeFile[..end]).to_ascii_lowercase();
                out.insert(
                    entry.th32ProcessID,
                    ProcRow {
                        parent: entry.th32ParentProcessID,
                        image,
                    },
                );
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// 进程自身 exe 的版本信息显示名（ProductName → FileDescription）。
fn own_version_name(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let path = crate::media::launch::process_image_path(pid)?;
    version_info_display_name(&path)
}

/// 读取 exe 版本资源里的 FileDescription / ProductName（过滤系统通用模板名）。
fn version_info_display_name(path: &str) -> Option<String> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: wide 以 NUL 结尾；版本块缓冲区生命周期覆盖所有 VerQueryValue 调用，
    // 返回的指针都指向该缓冲区内，不单独释放。
    unsafe {
        let size = GetFileVersionInfoSizeW(PCWSTR(wide.as_ptr()), None);
        if size == 0 {
            return None;
        }
        let mut buf = vec![0u8; size as usize];
        if GetFileVersionInfoW(
            PCWSTR(wide.as_ptr()),
            None,
            size,
            buf.as_mut_ptr().cast(),
        )
        .is_err()
        {
            return None;
        }
        let block = buf.as_ptr().cast::<core::ffi::c_void>();
        let block_len = buf.len();
        let mut translations = version_translations(block, block_len);
        if translations.is_empty() {
            translations = vec![(0x0409, 0x04B0), (0x0804, 0x04B0), (0x0000, 0x04B0)];
        }
        // 品牌名优先用 ProductName（干净的应用名）；FileDescription 有时是整句描述。
        for key in ["ProductName", "FileDescription"] {
            for (lang, codepage) in &translations {
                let sub = format!("\\StringFileInfo\\{lang:04X}{codepage:04X}\\{key}");
                if let Some(raw) = version_query_string(block, block_len, &sub) {
                    if let Some(clean) = clean_version_label(&raw) {
                        return Some(clean);
                    }
                }
            }
        }
    }
    None
}

/// 读 `\VarFileInfo\Translation` 的 (语言, 代码页) 列表。
unsafe fn version_translations(block: *const core::ffi::c_void, block_len: usize) -> Vec<(u16, u16)> {
    let sub: Vec<u16> = "\\VarFileInfo\\Translation"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    if !unsafe { VerQueryValueW(block, PCWSTR(sub.as_ptr()), &mut ptr, &mut len) }.as_bool()
        || ptr.is_null()
    {
        return Vec::new();
    }
    let offset = (ptr as usize).saturating_sub(block as usize);
    let avail_units = (block_len.saturating_sub(offset) / 2).min(32);
    let units = (len as usize / 2).min(avail_units);
    let count = units / 2;
    if count == 0 {
        return Vec::new();
    }
    let values = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), count * 2) };
    values
        .chunks_exact(2)
        .map(|chunk| (chunk[0], chunk[1]))
        .collect()
}

/// 读一个字符串版本字段（按 NUL 截断，读取范围钳在版本块缓冲区以内）。
unsafe fn version_query_string(
    block: *const core::ffi::c_void,
    block_len: usize,
    sub: &str,
) -> Option<String> {
    let wide: Vec<u16> = sub.encode_utf16().chain(std::iter::once(0)).collect();
    let mut ptr: *mut core::ffi::c_void = std::ptr::null_mut();
    let mut len: u32 = 0;
    if !unsafe { VerQueryValueW(block, PCWSTR(wide.as_ptr()), &mut ptr, &mut len) }.as_bool()
        || ptr.is_null()
    {
        return None;
    }
    let offset = (ptr as usize).saturating_sub(block as usize);
    let avail_units = block_len.saturating_sub(offset) / 2;
    let max_units = avail_units.min(2048);
    if max_units == 0 {
        return None;
    }
    let units = unsafe { std::slice::from_raw_parts(ptr.cast::<u16>(), max_units) };
    let end = units.iter().position(|&u| u == 0).unwrap_or(units.len());
    let s = String::from_utf16_lossy(&units[..end]);
    (!s.is_empty()).then_some(s)
}

/// 过滤没有信息量的版本描述（空串、模板占位、通用的操作系统名）。
fn clean_version_label(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_lowercase();
    if lower.starts_with("todo") {
        return None;
    }
    if lower.contains("operating system") {
        return None;
    }
    if s.chars().count() > 48 {
        return None;
    }
    Some(s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(parent: u32, image: &str) -> ProcRow {
        ProcRow {
            parent,
            image: image.to_string(),
        }
    }

    #[test]
    fn compose_prefers_shell_then_version_then_host_then_image() {
        // 系统应用目录的本地化名最高优先（网易云音乐 / 汽水音乐这类系统名）
        assert_eq!(
            compose_display_name(
                "cloudmusic.exe",
                Some("网易云音乐"),
                Some("NetEase Cloud Music"),
                None
            ),
            "网易云音乐"
        );
        // 没有系统名 → 用自身版本信息（新软件不依赖任何预设表）
        assert_eq!(
            compose_display_name("tmpthumb.exe", None, Some("腾讯视频"), Some("QQLive")),
            "腾讯视频"
        );
        assert_eq!(
            compose_display_name("newapp.exe", None, Some("New App"), Some("Steam")),
            "New App"
        );
        // 自身无版本信息 → 用宿主产品名
        assert_eq!(
            compose_display_name("newhelper.exe", None, None, Some("New App")),
            "New App"
        );
        // 都没有 → 映像名去 .exe，绝不退回未知播放器
        assert_eq!(
            compose_display_name("weird-player.exe", None, None, None),
            "weird-player"
        );
        assert_eq!(compose_display_name("", None, None, None), "未知播放器");
    }

    #[test]
    fn webview2_prefers_host_app_then_shell_then_runtime_name() {
        // 腾讯视频里的 WebView2（带了宿主信息）→ 宿主品牌
        assert_eq!(
            compose_display_name(
                "msedgewebview2.exe",
                None,
                Some("Microsoft Edge WebView2"),
                Some("腾讯视频")
            ),
            "腾讯视频"
        );
        // 找不到宿主 → 运行时真实产品名，而不是 Edge / 未知播放器
        assert_eq!(
            compose_display_name(
                "msedgewebview2.exe",
                None,
                Some("Microsoft Edge WebView2"),
                None
            ),
            "Microsoft Edge WebView2"
        );
        assert_eq!(
            compose_display_name("msedgewebview2.exe", None, None, Some("腾讯视频")),
            "腾讯视频"
        );
        assert_eq!(
            compose_display_name("msedgewebview2.exe", None, None, None),
            "msedgewebview2"
        );
    }

    #[test]
    fn ancestor_chain_skips_same_image_and_stops_at_shell() {
        let mut table = HashMap::new();
        // 300(WebView2 渲染) -> 200(WebView2 浏览器) -> 100(QQLive) -> 50(explorer)
        table.insert(300, row(200, "msedgewebview2.exe"));
        table.insert(200, row(100, "msedgewebview2.exe"));
        table.insert(100, row(50, "qqlive.exe"));
        table.insert(50, row(1, "explorer.exe"));
        table.insert(1, row(0, "explorer.exe"));
        let chain = ancestor_chain(300, "msedgewebview2.exe", &table);
        assert_eq!(
            chain,
            vec![(100, "qqlive.exe".to_string())],
            "同名 WebView2 进程跳过；遇到 explorer 停止且不收录"
        );

        // TMPThumb -> QQLive -> explorer
        table.insert(400, row(100, "tmpthumb.exe"));
        let chain = ancestor_chain(400, "tmpthumb.exe", &table);
        assert_eq!(chain, vec![(100, "qqlive.exe".to_string())]);

        // 环 / 自指不会死循环
        table.insert(700, row(700, "loop.exe"));
        assert!(ancestor_chain(700, "loop.exe", &table).is_empty());
    }

    #[test]
    fn no_table_fallback_only_uses_image_name_without_metadata() {
        // pid=0 读不到版本信息 / 父进程 / 系统应用目录：只按映像名兜底，证明没有隐藏的对照表
        assert_eq!(
            display_name_for_process(0, "zzz-not-installed-player.exe"),
            "zzz-not-installed-player"
        );
        assert_eq!(
            display_name_for_process(0, "Zzz-Other-Player.EXE"),
            "zzz-other-player"
        );
        assert_eq!(display_name_for_process(0, ""), "未知播放器");
        assert_eq!(display_name_for_process(0, "   "), "未知播放器");
    }

    #[test]
    fn helper_labels_are_detected_heuristically() {
        assert!(looks_like_helper_label("Steam Client WebHelper"));
        assert!(looks_like_helper_label("Foo Helper"));
        assert!(looks_like_helper_label("Crashpad Handler"));
        assert!(!looks_like_helper_label("腾讯视频"));
        assert!(!looks_like_helper_label("Steam"));
    }

    #[test]
    fn version_labels_filter_meaningless_placeholders() {
        assert_eq!(clean_version_label("  Steam  "), Some("Steam".to_string()));
        assert_eq!(clean_version_label("腾讯视频"), Some("腾讯视频".to_string()));
        assert_eq!(clean_version_label(""), None);
        assert_eq!(clean_version_label("TODO: <File description>"), None);
        assert_eq!(
            clean_version_label("Microsoft® Windows® Operating System"),
            None
        );
        assert_eq!(clean_version_label(&"x".repeat(60)), None);
    }

    #[test]
    fn missing_file_has_no_version_name() {
        assert_eq!(
            version_info_display_name("Z:\\definitely-missing\\nope.exe"),
            None
        );
    }
}
