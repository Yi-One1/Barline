//! Windows 系统「应用目录」：开始菜单里的已安装应用名称、AppID 与快捷方式目标。
//!
//! 这里**不维护任何软件名单**：系统自己在开始菜单 / 音量合成器里怎么叫一个应用，
//! 这里就拿到怎么叫（本地化名称）。数据来自两处系统来源：
//!
//! 1. `shell:AppsFolder`（开始菜单应用目录）：每个应用的本地化显示名、
//!    `System.AppUserModel.ID`（AppID：可能是 exe 完整路径、AUMID 或已知文件夹相对路径）；
//! 2. 开始菜单「程序」目录下的 `.lnk` 快捷方式：AppID → 真实目标 exe（
//!    Electron 应用如 LX Music 的 AUMID 与进程名毫无公共子串，只能靠它对上）。
//!
//! 两层都带 5 分钟内存缓存：设置页刷新、媒体线程每次判定都会查，不能反复枚举 Shell。

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use windows::core::{GUID, Interface, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, IBindCtx, IPersistFile, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, STGM_READ,
};
use windows::Win32::UI::Shell::{
    SHCreateItemFromParsingName, SHGetKnownFolderItem, SHGetKnownFolderPath, BHID_EnumItems,
    FOLDERID_AppsFolder, FOLDERID_CommonPrograms, FOLDERID_Programs, IEnumShellItems, IShellItem,
    IShellItem2, IShellLinkW, KF_FLAG_DEFAULT, SIGDN_DESKTOPABSOLUTEPARSING, SIGDN_NORMALDISPLAY,
    ShellLink,
};

const CACHE_TTL: Duration = Duration::from_secs(300);

/// `System.AppUserModel.ID`（文档固定值，避免为常量多开一个 feature）。
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3),
    pid: 5,
};
/// `System.ItemNameDisplay`（开始菜单里看到的本地化名称）。
const PKEY_ITEM_NAME_DISPLAY: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
    pid: 10,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellApp {
    pub name: String,
    /// 小写 AppID（完整路径 / AUMID / `{已知文件夹 GUID}\相对路径`）
    pub app_id: String,
    /// 由 AppID 直接解析出的 exe 完整路径（小写）；AppID 不是路径时为空
    pub exe_path: String,
    /// exe 文件名（小写、含 `.exe`）；没有路径时为空
    pub exe_image: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShortcutApp {
    pub name: String,
    /// 快捷方式显式设置的 AppUserModelID（小写）；多数 Win32 快捷方式为空
    pub aumid: String,
    pub exe_path: String,
    pub exe_image: String,
}

type AppsCell = Mutex<Option<(Instant, Arc<Vec<ShellApp>>)>>;
type ShortcutsCell = Mutex<Option<(Instant, Arc<Vec<ShortcutApp>>)>>;

fn apps_cell() -> &'static AppsCell {
    static CELL: OnceLock<AppsCell> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn shortcuts_cell() -> &'static ShortcutsCell {
    static CELL: OnceLock<ShortcutsCell> = OnceLock::new();
    CELL.get_or_init(|| Mutex::new(None))
}

fn apps_catalog() -> Arc<Vec<ShellApp>> {
    if let Ok(guard) = apps_cell().lock() {
        if let Some((at, apps)) = guard.as_ref() {
            if at.elapsed() < CACHE_TTL {
                return apps.clone();
            }
        }
    }
    let built = Arc::new(build_apps());
    if let Ok(mut guard) = apps_cell().lock() {
        *guard = Some((Instant::now(), built.clone()));
    }
    built
}

fn shortcut_catalog() -> Arc<Vec<ShortcutApp>> {
    if let Ok(guard) = shortcuts_cell().lock() {
        if let Some((at, list)) = guard.as_ref() {
            if at.elapsed() < CACHE_TTL {
                return list.clone();
            }
        }
    }
    let built = Arc::new(build_shortcuts());
    if let Ok(mut guard) = shortcuts_cell().lock() {
        *guard = Some((Instant::now(), built.clone()));
    }
    built
}

/// AUMID / AppID → Windows 开始菜单里的本地化应用名。
///
/// 匹配顺序：AppID 全等 → AppID 就是 exe 名（`cloudmusic.exe`）→ AppID 是完整 exe 路径
/// → 显示名全等（少数应用直接拿本地化显示名当 AUMID，如汽水音乐）。
pub(crate) fn display_name_for_aumid(aumid: &str) -> Option<String> {
    let apps = apps_catalog();
    lookup_aumid_name(&apps, aumid)
}

/// 进程完整路径 / 映像名 → Windows 开始菜单里的本地化应用名。
pub(crate) fn display_name_for_process_path(path: &str, image: &str) -> Option<String> {
    let apps = apps_catalog();
    if let Some(name) = lookup_process_name(&apps, path, image) {
        return Some(name);
    }
    // 开始菜单快捷方式：目标 exe 精确匹配，或同一安装目录下 X 与 XLauncher 这类前缀关系
    let shortcuts = shortcut_catalog();
    lookup_shortcut_process_name(&shortcuts, path, image)
}

/// 只有映像名（没有 pid / 路径）时按 exe 文件名查开始菜单应用名。
pub(crate) fn display_name_for_image(image: &str) -> Option<String> {
    let apps = apps_catalog();
    lookup_image_name(&apps, image)
}

/// AUMID → 真实 exe 映像名（来自开始菜单 AppID 自带路径，或快捷方式目标的 AppID 匹配）。
///
/// 只在 AUMID 本身就是系统应用目录里的 AppID 时才查快捷方式；按显示名匹配的不算
/// （如汽水音乐 AUMID 是显示名，快捷方式指向的是启动器而非正在播放的进程）。
pub(crate) fn image_for_aumid(aumid: &str) -> Option<String> {
    let key = aumid.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let apps = apps_catalog();
    if let Some(image) = lookup_aumid_image(&apps, &key) {
        return Some(image);
    }
    if !apps.iter().any(|a| a.app_id == key) {
        return None;
    }
    shortcut_catalog()
        .iter()
        .find(|s| s.aumid == key && !s.exe_image.is_empty())
        .map(|s| s.exe_image.clone())
}

/// 路径归一化（小写、统一反斜杠、去引号 / 空白）。
fn normalize_path(p: &str) -> String {
    p.trim()
        .trim_matches('"')
        .replace('/', "\\")
        .to_ascii_lowercase()
}

fn image_of_path(p: &str) -> String {
    p.rsplit('\\').next().unwrap_or("").to_ascii_lowercase()
}

fn parent_dir(p: &str) -> &str {
    p.rsplit_once('\\').map(|(dir, _)| dir).unwrap_or("")
}

fn lookup_aumid_name(apps: &[ShellApp], aumid: &str) -> Option<String> {
    let raw = aumid.trim();
    let key = raw.to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let key_path = normalize_path(raw);
    apps.iter()
        .find(|a| a.app_id == key && !a.name.is_empty())
        .or_else(|| {
            apps.iter()
                .find(|a| !a.exe_image.is_empty() && a.exe_image == key && !a.name.is_empty())
        })
        .or_else(|| {
            apps.iter()
                .find(|a| !a.exe_path.is_empty() && a.exe_path == key_path && !a.name.is_empty())
        })
        .or_else(|| {
            apps.iter()
                .find(|a| !a.name.is_empty() && a.name.eq_ignore_ascii_case(raw))
        })
        .map(|a| a.name.clone())
}

fn lookup_aumid_image(apps: &[ShellApp], key: &str) -> Option<String> {
    let key_path = normalize_path(key);
    apps.iter()
        .find(|a| a.app_id == key && !a.exe_image.is_empty())
        .or_else(|| {
            apps.iter()
                .find(|a| !a.exe_image.is_empty() && a.exe_image == key)
        })
        .or_else(|| {
            apps.iter()
                .find(|a| !a.exe_path.is_empty() && a.exe_path == key_path && !a.exe_image.is_empty())
        })
        .map(|a| a.exe_image.clone())
}

fn lookup_process_name(apps: &[ShellApp], path: &str, image: &str) -> Option<String> {
    let p = normalize_path(path);
    let img = image.trim().to_ascii_lowercase();
    if !p.is_empty() {
        if let Some(a) = apps
            .iter()
            .find(|a| !a.exe_path.is_empty() && a.exe_path == p && !a.name.is_empty())
        {
            return Some(a.name.clone());
        }
    }
    if !img.is_empty() {
        if let Some(a) = apps
            .iter()
            .find(|a| !a.exe_image.is_empty() && a.exe_image == img && !a.name.is_empty())
        {
            return Some(a.name.clone());
        }
    }
    None
}

fn lookup_image_name(apps: &[ShellApp], image: &str) -> Option<String> {
    let img = image.trim().to_ascii_lowercase();
    if img.is_empty() {
        return None;
    }
    apps.iter()
        .find(|a| !a.exe_image.is_empty() && a.exe_image == img && !a.name.is_empty())
        .map(|a| a.name.clone())
}

fn lookup_shortcut_process_name(shortcuts: &[ShortcutApp], path: &str, image: &str) -> Option<String> {
    let p = normalize_path(path);
    let img = image.trim().to_ascii_lowercase();
    if !p.is_empty() {
        if let Some(s) = shortcuts
            .iter()
            .find(|s| !s.exe_path.is_empty() && s.exe_path == p && !s.name.is_empty())
        {
            return Some(s.name.clone());
        }
    }
    // 启动器命名：SodaMusic.exe ↔ SodaMusicLauncher.exe；要求同安装目录树下且文件名有前缀关系，
    // 不做整棵安装目录的泛匹配（避免把 Steam 目录下的游戏认成 Steam）。
    let img_stem = img.strip_suffix(".exe").unwrap_or(&img);
    if img_stem.is_empty() || p.is_empty() {
        return None;
    }
    for s in shortcuts {
        if s.exe_path.is_empty() || s.name.is_empty() {
            continue;
        }
        let target_stem = s.exe_image.strip_suffix(".exe").unwrap_or(&s.exe_image);
        if target_stem.is_empty() {
            continue;
        }
        let related = target_stem.starts_with(img_stem) || img_stem.starts_with(target_stem);
        if !related {
            continue;
        }
        let dir = parent_dir(&s.exe_path);
        if dir.is_empty() {
            continue;
        }
        if p.len() > dir.len()
            && p.starts_with(dir)
            && p.as_bytes().get(dir.len()) == Some(&b'\\')
        {
            return Some(s.name.clone());
        }
    }
    None
}

/// 解析 AppID 里的可执行文件路径：
/// - 完整路径 `D:\apps\x.exe` → 直接取；
/// - 已知文件夹相对路径 `{7C5A40EF-...}\VB\Voicemeeter\voicemeeterpro.exe` → 用
///   `SHGetKnownFolderPath` 展开前缀。
fn resolve_app_id_exe_path(app_id: &str) -> String {
    let raw = app_id.trim().trim_matches('"');
    if raw.is_empty() {
        return String::new();
    }
    let normalized = normalize_path(raw);
    if !normalized.ends_with(".exe") {
        return String::new();
    }
    if is_absolute_path(&normalized) {
        return normalized;
    }
    // `{GUID}\...`
    let Some(rest) = normalized.strip_prefix('{') else {
        return String::new();
    };
    let Some((guid_text, tail)) = rest.split_once('}') else {
        return String::new();
    };
    let tail = tail.trim_start_matches('\\');
    if tail.is_empty() {
        return String::new();
    }
    let Some(guid) = parse_guid(guid_text) else {
        return String::new();
    };
    let base = unsafe {
        SHGetKnownFolderPath(&guid, KF_FLAG_DEFAULT, None)
            .map(take_pwstr)
            .unwrap_or_default()
    };
    if base.is_empty() {
        return String::new();
    }
    format!("{}\\{}", base.trim_end_matches('\\').to_ascii_lowercase(), tail)
}

fn is_absolute_path(p: &str) -> bool {
    let b = p.as_bytes();
    b.len() >= 3 && b[0].is_ascii_alphabetic() && b[1] == b':' && b[2] == b'\\'
}

fn parse_guid(text: &str) -> Option<GUID> {
    let s = text.trim().trim_matches(['{', '}']);
    let parts: Vec<&str> = s.split('-').collect();
    if parts.len() != 5
        || parts[0].len() != 8
        || parts[1].len() != 4
        || parts[2].len() != 4
        || parts[3].len() != 4
        || parts[4].len() != 12
    {
        return None;
    }
    let hex = |t: &str| -> Option<Vec<u8>> {
        (0..t.len() / 2)
            .map(|i| u8::from_str_radix(&t[i * 2..i * 2 + 2], 16).ok())
            .collect()
    };
    let data1 = u32::from_str_radix(parts[0], 16).ok()?;
    let data2 = u16::from_str_radix(parts[1], 16).ok()?;
    let data3 = u16::from_str_radix(parts[2], 16).ok()?;
    let p3 = hex(parts[3])?;
    let p4 = hex(parts[4])?;
    let mut data4 = [0u8; 8];
    data4[..2].copy_from_slice(&p3);
    data4[2..].copy_from_slice(&p4);
    Some(GUID {
        data1,
        data2,
        data3,
        data4,
    })
}

fn take_pwstr(pw: windows::core::PWSTR) -> String {
    if pw.0.is_null() {
        return String::new();
    }
    // SAFETY: COM 分配的以 NUL 结尾的 UTF-16 字符串，读完立刻归还。
    unsafe {
        let len = (0..).take_while(|&i| *pw.0.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(pw.0, len));
        CoTaskMemFree(Some(pw.0.cast()));
        s
    }
}

fn build_apps() -> Vec<ShellApp> {
    let mut out: Vec<ShellApp> = Vec::new();
    // SAFETY: 全部 COM 对象都在本次调用作用域内释放；系统目录枚举只读。
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let Ok(root) =
            SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)
        else {
            return out;
        };
        let Ok(enumerator) = root
            .BindToHandler::<Option<&IBindCtx>, IEnumShellItems>(None, &BHID_EnumItems)
        else {
            return out;
        };
        loop {
            let mut items: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if enumerator.Next(&mut items, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = items[0].take() else {
                continue;
            };
            let item2 = item.cast::<IShellItem2>().ok();
            let name = item2
                .as_ref()
                .and_then(|i| i.GetString(&PKEY_ITEM_NAME_DISPLAY).ok())
                .map(take_pwstr)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    item.GetDisplayName(SIGDN_NORMALDISPLAY)
                        .ok()
                        .map(take_pwstr)
                })
                .unwrap_or_default();
            let app_id = item2
                .as_ref()
                .and_then(|i| i.GetString(&PKEY_APP_USER_MODEL_ID).ok())
                .map(take_pwstr)
                .filter(|s| !s.trim().is_empty())
                .or_else(|| {
                    item.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)
                        .ok()
                        .map(take_pwstr)
                })
                .unwrap_or_default();
            let name = name.trim().to_string();
            let app_id = app_id.trim().to_string();
            if name.is_empty() && app_id.is_empty() {
                continue;
            }
            let exe_path = resolve_app_id_exe_path(&app_id);
            let exe_image = image_of_path(&exe_path);
            out.push(ShellApp {
                name,
                app_id: app_id.to_ascii_lowercase(),
                exe_path,
                exe_image,
            });
        }
    }
    out
}

fn build_shortcuts() -> Vec<ShortcutApp> {
    let mut roots: Vec<PathBuf> = Vec::new();
    // SAFETY: 只读查询系统已知文件夹路径。
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        for id in [FOLDERID_Programs, FOLDERID_CommonPrograms] {
            if let Ok(pw) = SHGetKnownFolderPath(&id, KF_FLAG_DEFAULT, None) {
                let path = take_pwstr(pw);
                if !path.is_empty() {
                    roots.push(PathBuf::from(path));
                }
            }
        }
    }
    let mut out: Vec<ShortcutApp> = Vec::new();
    for root in roots {
        collect_shortcuts(&root, 0, &mut out);
    }
    out
}

fn collect_shortcuts(dir: &Path, depth: usize, out: &mut Vec<ShortcutApp>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(ft) = entry.file_type() else {
            continue;
        };
        if ft.is_dir() {
            collect_shortcuts(&path, depth + 1, out);
            continue;
        }
        let is_lnk = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("lnk"));
        if !is_lnk {
            continue;
        }
        if let Some(sc) = read_shortcut(&path) {
            out.push(sc);
        }
    }
}

fn read_shortcut(path: &Path) -> Option<ShortcutApp> {
    let path_str = path.to_str()?;
    let wide: Vec<u16> = path_str.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: wide 以 NUL 结尾；COM 对象在函数作用域内释放。
    unsafe {
        let item: IShellItem2 =
            SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None::<&IBindCtx>).ok()?;
        let name = item
            .GetString(&PKEY_ITEM_NAME_DISPLAY)
            .ok()
            .map(take_pwstr)
            .unwrap_or_default();
        let name = strip_lnk_suffix(name.trim()).to_string();
        let aumid = item
            .GetString(&PKEY_APP_USER_MODEL_ID)
            .ok()
            .map(take_pwstr)
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase();
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let persist: IPersistFile = link.cast().ok()?;
        persist.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, core::ptr::null_mut(), 0).ok()?;
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let target = String::from_utf16_lossy(&buf[..end]);
        let exe_path = normalize_path(&target);
        if exe_path.is_empty() {
            return None;
        }
        if name.is_empty() && aumid.is_empty() {
            return None;
        }
        let exe_image = image_of_path(&exe_path);
        Some(ShortcutApp {
            name,
            aumid,
            exe_path,
            exe_image,
        })
    }
}

fn strip_lnk_suffix(name: &str) -> &str {
    let lower = name.to_ascii_lowercase();
    if lower.ends_with(".lnk") && name.len() >= 4 {
        &name[..name.len() - 4]
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(name: &str, app_id: &str, exe_path: &str) -> ShellApp {
        ShellApp {
            name: name.to_string(),
            app_id: app_id.to_ascii_lowercase(),
            exe_path: exe_path.to_ascii_lowercase(),
            exe_image: image_of_path(exe_path),
        }
    }

    /// 开始菜单里以 exe 完整路径为 AppID 的 Win32 应用（网易云、Steam、Voicemeeter…）
    fn app_disk(name: &str, path: &str) -> ShellApp {
        ShellApp {
            name: name.to_string(),
            app_id: path.to_ascii_lowercase(),
            exe_path: path.to_ascii_lowercase(),
            exe_image: image_of_path(path),
        }
    }

    fn shortcut(name: &str, aumid: &str, exe_path: &str) -> ShortcutApp {
        ShortcutApp {
            name: name.to_string(),
            aumid: aumid.to_ascii_lowercase(),
            exe_path: exe_path.to_ascii_lowercase(),
            exe_image: image_of_path(exe_path),
        }
    }

    #[test]
    fn aumid_name_matches_app_id_exe_name_path_and_display_name() {
        let apps = vec![
            app("LX Music", "cn.toside.music.desktop", ""),
            app_disk("网易云音乐", r"D:\apps\CloudMusic\cloudmusic.exe"),
            app_disk("腾讯视频", r"D:\apps\QQLive\QQLive.exe"),
        ];
        assert_eq!(lookup_aumid_name(&apps, "CN.TOSIDE.MUSIC.DESKTOP").as_deref(), Some("LX Music"));
        assert_eq!(lookup_aumid_name(&apps, "cloudmusic.exe").as_deref(), Some("网易云音乐"));
        assert_eq!(
            lookup_aumid_name(&apps, r"d:\apps\qqlive\qqlive.exe").as_deref(),
            Some("腾讯视频")
        );
        // 少数应用把本地化显示名直接当 AUMID（汽水音乐）
        let apps2 = vec![app("汽水音乐", "com.soda.music", "")];
        assert_eq!(lookup_aumid_name(&apps2, "汽水音乐").as_deref(), Some("汽水音乐"));
        assert_eq!(lookup_aumid_name(&apps, "unknown"), None);
    }

    #[test]
    fn aumid_image_only_trusts_app_id_or_path_matches() {
        let apps = vec![
            app("LX Music", "cn.toside.music.desktop", ""),
            app("汽水音乐", "com.soda.music", ""),
            app_disk("网易云音乐", r"D:\apps\CloudMusic\cloudmusic.exe"),
        ];
        assert_eq!(lookup_aumid_image(&apps, "cloudmusic.exe").as_deref(), Some("cloudmusic.exe"));
        assert_eq!(lookup_aumid_image(&apps, r"d:\apps\cloudmusic\cloudmusic.exe").as_deref(), Some("cloudmusic.exe"));
        // 按显示名匹配不能推目标 exe（汽水音乐 AUMID 是显示名，不是 AppID）
        assert_eq!(lookup_aumid_image(&apps, "汽水音乐"), None);
        assert_eq!(lookup_aumid_image(&apps, "cn.toside.music.desktop"), None);
    }

    #[test]
    fn process_name_prefers_full_path_then_image() {
        let apps = vec![
            app_disk("网易云音乐", r"D:\apps\CloudMusic\cloudmusic.exe"),
            app_disk("Steam", r"D:\games\Steam\Steam.exe"),
            app_disk("Voicemeeter Banana", r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeterpro.exe"),
        ];
        assert_eq!(
            lookup_process_name(&apps, r"d:\apps\cloudmusic\cloudmusic.exe", "cloudmusic.exe").as_deref(),
            Some("网易云音乐")
        );
        assert_eq!(lookup_process_name(&apps, "", "steam.exe").as_deref(), Some("Steam"));
        assert_eq!(
            lookup_process_name(&apps, r"C:\Program Files (x86)\VB\Voicemeeter\voicemeeterpro.exe", "voicemeeterpro.exe").as_deref(),
            Some("Voicemeeter Banana")
        );
        assert_eq!(lookup_process_name(&apps, r"D:\x\tmpthumb.exe", "tmpthumb.exe"), None);
    }

    #[test]
    fn shortcut_process_name_supports_exact_target_and_launcher_siblings() {
        let shortcuts = vec![
            shortcut("LX Music", "cn.toside.music.desktop", r"D:\apps\LX Music\lx-music-desktop\lx-music-desktop.exe"),
            shortcut("汽水音乐", "com.soda.music", r"D:\apps\汽水音乐\Soda Music\SodaMusicLauncher.exe"),
            shortcut("Steam", "", r"D:\games\Steam\steam.exe"),
        ];
        assert_eq!(
            lookup_shortcut_process_name(
                &shortcuts,
                r"D:\apps\LX Music\lx-music-desktop\lx-music-desktop.exe",
                "lx-music-desktop.exe"
            )
            .as_deref(),
            Some("LX Music")
        );
        // 启动器与主程序同目录树、文件名前缀一致 → 汽水音乐
        assert_eq!(
            lookup_shortcut_process_name(
                &shortcuts,
                r"D:\apps\汽水音乐\Soda Music\3.9.0\SodaMusic.exe",
                "sodamusic.exe"
            )
            .as_deref(),
            Some("汽水音乐")
        );
        // Steam 目录下的游戏不能被认成 Steam
        assert_eq!(
            lookup_shortcut_process_name(
                &shortcuts,
                r"D:\games\Steam\steamapps\common\SomeGame\game.exe",
                "game.exe"
            ),
            None
        );
    }

    #[test]
    fn known_folder_app_id_resolves_to_full_exe_path() {
        let path = resolve_app_id_exe_path(
            r"{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}\VB\Voicemeeter\voicemeeterpro.exe",
        );
        assert!(
            path.ends_with(r"\vb\voicemeeter\voicemeeterpro.exe"),
            "实际路径：{path}"
        );
        assert!(path.starts_with(r"c:\program files (x86)"), "实际路径：{path}");
        // 纯 AUMID / 非 exe 路径不当作磁盘路径
        assert!(resolve_app_id_exe_path("cn.toside.music.desktop").is_empty());
        assert!(resolve_app_id_exe_path("com.soda.music").is_empty());
        assert!(resolve_app_id_exe_path(r"D:\apps\x\app.exe").ends_with(r"\app.exe"));
    }

    #[test]
    fn guid_parser_rejects_bad_shapes() {
        assert!(parse_guid("7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E").is_some());
        assert!(parse_guid("7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8").is_none());
        assert!(parse_guid("not-a-guid").is_none());
        assert!(parse_guid("ZZZZZZZZ-A0FB-4BFC-874A-C0F2E0B9FA8E").is_none());
    }

    #[test]
    fn lnk_suffix_is_stripped_case_insensitively() {
        assert_eq!(strip_lnk_suffix("LX Music.lnk"), "LX Music");
        assert_eq!(strip_lnk_suffix("Steam.LNK"), "Steam");
        assert_eq!(strip_lnk_suffix("Steam"), "Steam");
    }
}
