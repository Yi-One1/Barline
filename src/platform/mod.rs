//! 平台层：最底层的 Win32 封装，只被依赖、不依赖任何业务模块（ARCHITECTURE.md 附录 A）。

pub mod appbar;
pub mod capture;
pub mod com;
pub mod dpi;
pub mod perf;
pub mod single_instance;
pub mod wake;
pub mod wide;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use windows::core::PWSTR;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{SHGetKnownFolderPath, FOLDERID_LocalAppData, KNOWN_FOLDER_FLAG};

/// `%LOCALAPPDATA%`。走 `SHGetKnownFolderPath` 而不是读环境变量（§14.1：环境变量可能被篡改）。
///
/// 失败时依次退化：`%LOCALAPPDATA%` 环境变量 → 系统临时目录。永不返回空路径。
pub fn local_app_data_dir() -> PathBuf {
    // SAFETY: SHGetKnownFolderPath 返回由 CoTaskMemAlloc 分配的 NUL 结尾宽字符串，
    // 我们把它复制成 String 后立刻 CoTaskMemFree，所有权完整交还。
    let from_api = unsafe {
        match SHGetKnownFolderPath(&FOLDERID_LocalAppData, KNOWN_FOLDER_FLAG(0), None) {
            Ok(pwstr) => {
                let s = pwstr_to_string(pwstr);
                CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
                Some(PathBuf::from(s))
            }
            Err(_) => None,
        }
    };
    if let Some(p) = from_api {
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    if let Some(v) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(v);
        if !p.as_os_str().is_empty() {
            return p;
        }
    }
    std::env::temp_dir()
}

/// `%LOCALAPPDATA%\Barline`。**旧配置根 / 回退位置**（v2.0.0 起配置默认在 exe 同级）。
///
/// 仍然承担三个职责：① exe 目录不可写时的配置回退位置；② v1.x 老配置的迁移源；
/// ③ v1.18 及更早版本的「默认数据目录」（`storage::init_from_config` 的迁移源）。
pub fn barline_dir() -> PathBuf {
    local_app_data_dir().join("Barline")
}

/// 当前 exe 所在目录（便携版 = 解压目录，安装版 = `%LOCALAPPDATA%\Programs\Barline`）。
///
/// 取不到（`current_exe` 失败）返回 `None`，调用方回退到 [`barline_dir`]。
pub fn exe_dir() -> Option<PathBuf> {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
        .filter(|p| !p.as_os_str().is_empty())
}

/// 目录是否可写：在**父目录**里写一个探针文件后立刻删掉。
///
/// 为什么不直接建目标目录：`App::bootstrap` 里紧接着要做「旧目录 → 新目录」的
/// 净搬，而 `storage::move_item` 见到已存在的目标会按「两份都保留」跳过——
/// 探针顺手把 `data` / `lyrics` 建出来就等于把迁移废掉。父目录可写
/// 基本等价于能建出同名子目录（ACL 通常按目录树继承）。
///
/// 为什么不看 `readonly` 属性：Windows 的目录只读位只描述文件属性，
/// 真正的拦住写入的是 ACL（Program Files 老式权限、只读 U 盘、受限共享盘），
/// 只有真写一次才能得到答案。探针文件用完立刻删除，不留痕迹。
pub fn dir_is_writable(dir: &Path) -> bool {
    let parent = dir.parent().unwrap_or(dir);
    let probe = parent.join(".barline-probe");
    match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

static DEFAULT_DATA_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// 默认数据目录（v1.19.0 / 需求 9）：`<exe 同级>\data`。
///
/// exe 目录不可写（安装到只读位置 / 便携版放在只读盘）时回退到
/// [`barline_dir`]，与 v1.18.0 及更早的行为一致——宁可原位写，也不报错。
/// 结果缓存一份：探针只写一次。
pub fn default_data_dir() -> PathBuf {
    DEFAULT_DATA_ROOT
        .get_or_init(|| {
            if let Some(exe) = exe_dir() {
                let data = exe.join("data");
                if dir_is_writable(&data) {
                    return data;
                }
                crate::log_debug!(
                    "exe 目录不可写，数据目录回退到 {}",
                    barline_dir().display()
                );
            }
            barline_dir()
        })
        .clone()
}

static LYRICS_DIR: OnceLock<PathBuf> = OnceLock::new();

/// 本地歌词默认目录（v1.19.0 / 需求 9）：`<exe 同级>\lyrics`。
///
/// 它**不跟着数据目录走**（用户裁决）：数据目录只管缓存 / 日志 / WebView2，
/// 歌词目录是用户放 `.lrc` 的地方，始终贴着自己的 exe。
/// exe 目录不可写时退化为 `<数据目录>\lyrics`，保证至少有一个可写位置。
pub fn lyrics_dir() -> PathBuf {
    LYRICS_DIR
        .get_or_init(|| {
            if let Some(exe) = exe_dir() {
                let dir = exe.join("lyrics");
                if dir_is_writable(&dir) {
                    return dir;
                }
            }
            data_dir().join("lyrics")
        })
        .clone()
}

static CONFIG_ROOT: OnceLock<PathBuf> = OnceLock::new();

/// 配置根：`<exe 同级>`（v2.0.0 起）。exe 目录不可写时回退 [`barline_dir`]。
///
/// 未初始化（测试 / 极早调用）时返回 [`barline_dir`]，与 v1.x 行为一致。
pub fn config_root() -> PathBuf {
    CONFIG_ROOT.get().cloned().unwrap_or_else(barline_dir)
}

/// 决定配置根，必要时把老位置的 `config.json` 搬过来。**启动早期调用一次**
/// （`log::init` 之后、`Config::load` 之前）。
///
/// 为什么放 exe 同级：用户要求「尽量绿色，不往 C 盘写数据」。当初固定在
/// `%LOCALAPPDATA%` 的理由是「配置不能跟着数据目录走」——放 exe 同级同样不跟着走，
/// 且能自举（读到配置之前就能找到配置）。
///
/// 三条分支：① exe 目录不可写 → 留在 `%LOCALAPPDATA%\Barline`（回退，不改行为）；
/// ② exe 下已有 `config.json` → 直接用；③ 只有老位置有 → **复制成功后**把老文件
/// 改名成 `config.json.migrated-<时间戳>.bak`（不删，可回溯，也避免两份并存误导）。
/// 复制失败一律退回老位置——宁可写 C 盘，也不能让用户丢掉设置。
pub fn init_config_root() -> PathBuf {
    let legacy = barline_dir();
    // 预览构建（`1. 一键启动预览.bat` 设置 BARLINE_PREVIEW=1）跑的是 `target\release`，
    // 若也做迁移，会把用户**正式版**的配置搬进构建产物目录、旧文件改名 .bak，
    // 结果正式版下次启动读不到配置、设置全丢。预览只用 exe 同级的新配置（默认值）。
    let allow_migrate = !preview_build();
    let (root, action) = pick_config_root(exe_dir().as_deref(), &legacy, allow_migrate);
    let _ = CONFIG_ROOT.set(root.clone());
    match action {
        ConfigRootAction::Fallback => crate::log_warn!(
            "exe 目录不可写，配置根留在 {}（绿色模式未生效）",
            root.display()
        ),
        ConfigRootAction::Migrated => crate::log_info!(
            "配置已迁移到 {}（旧文件改名 config.json.migrated-*.bak）",
            root.display()
        ),
        ConfigRootAction::UseNew => crate::log_debug!("配置根：{}", root.display()),
        ConfigRootAction::Fresh => crate::log_info!("配置根：{}（首次使用）", root.display()),
        ConfigRootAction::PreviewSkip => crate::log_info!(
            "预览构建：配置根 {}，跳过从 {} 迁移（不动正式配置）",
            root.display(),
            legacy.display()
        ),
    }
    root
}

/// 预览构建（`BARLINE_PREVIEW=1`）。与 `autostart::needs_startup_write` 用的是同一个判据。
fn preview_build() -> bool {
    std::env::var_os("BARLINE_PREVIEW").is_some()
}

/// [`init_config_root`] 的决策结果（便于日志与测试断言）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfigRootAction {
    /// exe 目录不可写，用旧位置
    Fallback,
    /// 从旧位置搬过来了
    Migrated,
    /// exe 下已有配置，直接用
    UseNew,
    /// 全新用户，exe 下还没有配置
    Fresh,
    /// 预览构建：用 exe 同级但**不迁移**，避免动到正式配置
    PreviewSkip,
}

/// 纯决策 + 真实迁移（测试直接喂临时目录，不依赖全局状态）。
fn pick_config_root(
    exe: Option<&Path>,
    legacy: &Path,
    allow_migrate: bool,
) -> (PathBuf, ConfigRootAction) {
    let Some(exe) = exe else {
        return (legacy.to_path_buf(), ConfigRootAction::Fallback);
    };
    if !dir_writable_in(exe) {
        return (legacy.to_path_buf(), ConfigRootAction::Fallback);
    }
    let new_cfg = exe.join("config.json");
    if new_cfg.exists() {
        return (exe.to_path_buf(), ConfigRootAction::UseNew);
    }
    let old_cfg = legacy.join("config.json");
    if old_cfg.exists() {
        if !allow_migrate {
            return (exe.to_path_buf(), ConfigRootAction::PreviewSkip);
        }
        return match migrate_config_file(&old_cfg, &new_cfg) {
            Ok(()) => (exe.to_path_buf(), ConfigRootAction::Migrated),
            Err(_) => (legacy.to_path_buf(), ConfigRootAction::Fallback),
        };
    }
    (exe.to_path_buf(), ConfigRootAction::Fresh)
}

/// 复制老配置到新位置（tmp + 原子 rename），成功后把老文件改名留档。
///
/// **先复制、再改名**：任何一步失败都不会让「唯一一份配置」消失。
fn migrate_config_file(src: &Path, dst: &Path) -> std::io::Result<()> {
    let bytes = fs::read(src)?;
    let tmp = dst.with_extension("json.tmp");
    if let Err(e) = fs::write(&tmp, &bytes) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, dst) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    let bak = src.with_file_name(format!(
        "config.json.migrated-{}.bak",
        crate::log::timestamp_compact()
    ));
    // 改名失败不算迁移失败：新位置已经拿到配置，旧文件留着只是多一份副本
    let _ = fs::rename(src, bak);
    Ok(())
}

/// 目录**本身**可写：在该目录里写探针文件后立刻删掉。
///
/// 与 [`dir_is_writable`] 的区别：那个探的是父目录（用于判断「能不能建出子目录」），
/// 这个探的是目录自身（用于判断「能不能把 config.json 直接写在这里」）。
fn dir_writable_in(dir: &Path) -> bool {
    if !dir.is_dir() {
        return false;
    }
    let probe = dir.join(".barline-probe");
    match fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

static DATA_DIR: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// 设置生效的数据目录（v1.1.5 问题 3）。**只在启动早期调用一次**
/// （`App::bootstrap` 里 `Config::load` 之后、任何缓存/歌词模块使用之前）。
pub fn set_data_dir(dir: PathBuf) {
    let _ = DATA_DIR.set(dir);
}

/// 当前生效的数据目录：日志、歌词缓存、应用歌词目录、WebView2 数据的根。
/// 未初始化（测试 / 极早启动日志）时退化为 [`barline_dir`]。
pub fn data_dir() -> PathBuf {
    DATA_DIR.get().cloned().unwrap_or_else(barline_dir)
}

/// 「是 / 否」询问弹窗（MessageBoxW）。返回 `true` = 用户选了「是」。
pub fn confirm_dialog(parent: windows::Win32::Foundation::HWND, title: &str, text: &str) -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO, IDYES,
    };
    let t = windows::core::HSTRING::from(title);
    let body = windows::core::HSTRING::from(text);
    // SAFETY: 两个 HSTRING 在调用期间存活；parent 可为空句柄（桌面归属）。
    unsafe {
        MessageBoxW(
            Some(parent),
            PCWSTR(body.as_ptr()),
            PCWSTR(t.as_ptr()),
            MB_YESNO | MB_ICONQUESTION | MB_SETFOREGROUND,
        ) == IDYES
    }
}

/// 目录选择对话框（v1.1.5 问题 3；IFileOpenDialog，FOS_PICKFOLDERS）。
///
/// 用户取消 / COM 失败一律 `None`（调用方静默忽略即可）。成功返回绝对路径。
pub fn pick_folder(parent: windows::Win32::Foundation::HWND, title: &str) -> Option<PathBuf> {
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    use windows::Win32::UI::Shell::{
        FileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, IFileOpenDialog, SIGDN_FILESYSPATH,
    };
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetOptions(FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM);
        if !title.is_empty() {
            let _ = dialog.SetTitle(&windows::core::HSTRING::from(title));
        }
        // Show 返回 Err = 用户取消（HRESULT_FROM_WIN32(ERROR_CANCELLED)）或失败
        if dialog.Show(Some(parent)).is_err() {
            return None;
        }
        let item = dialog.GetResult().ok()?;
        let pwstr = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = pwstr_to_string(pwstr);
        CoTaskMemFree(Some(pwstr.0 as *const core::ffi::c_void));
        let p = PathBuf::from(s);
        if p.as_os_str().is_empty() {
            None
        } else {
            Some(p)
        }
    }
}

/// 系统的「应用模式」明暗设置（HKCU\...\Themes\Personalize\AppsUseLightTheme）。
///
/// 为什么不沿用小组件的壁纸采样结果（QA-M4 缺陷 #3）：设置页内容跟随系统的
/// `prefers-color-scheme`（CSS 媒体查询），标题栏必须与它**同源**，否则浅色系统 +
/// 深壁纸时出现「深标题栏 + 浅内容」。用 `RegGetValueW` 直接读 API（不走 reg.exe
/// 命令行——本机安全钩子会拦截）。读不到（老系统 / 值缺失）按浅色处理，
/// 即 Windows 出厂默认 `AppsUseLightTheme = 1`。
pub fn system_app_theme_dark() -> bool {
    // 缺省 = 浅色（Windows 出厂默认 AppsUseLightTheme = 1）
    !read_personalize_flag("AppsUseLightTheme").unwrap_or(true)
}

/// 任务栏 / 托盘区的明暗（`SystemUsesLightTheme`）。
///
/// 与 [`system_app_theme_dark`] 是两个**不同**的开关：Windows 允许「应用深色 +
/// 任务栏浅色」。托盘图标贴在任务栏上，所以必须读这一项，否则会出现
/// 「浅色任务栏 + 白色字形」= 图标消失。
/// 读不到时回退到应用模式（老系统上两者通常一致）。
pub fn system_taskbar_theme_dark() -> bool {
    match read_personalize_flag("SystemUsesLightTheme") {
        Some(light) => !light,
        None => system_app_theme_dark(),
    }
}

/// 读 `HKCU\…\Themes\Personalize` 下的一个 DWORD 开关。
///
/// 返回 `None` = 读不到（值缺失 / 老系统 / 注册表不可访问），由调用方决定兜底。
fn read_personalize_flag(name: &str) -> Option<bool> {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};

    let subkey = crate::platform::wide::to_wide(
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
    );
    let value = crate::platform::wide::to_wide(name);
    let mut data: u32 = 1; // 缺省 = 浅色
    let mut size = core::mem::size_of::<u32>() as u32;
    // SAFETY: 两个宽字符串以 NUL 结尾且在本调用期间存活；出参都是本地变量。
    let hr = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR(subkey.as_ptr()),
            windows::core::PCWSTR(value.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut data as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    if hr != ERROR_SUCCESS {
        return None;
    }
    Some(data != 0)
}

/// 把窗口强行提到前台。
///
/// `SetForegroundWindow` 在「用户正在操作别的程序」时会被系统拒绝（返回 false）。
/// 标准绕过办法是先把本线程 attach 到当前前台窗口的输入队列上，改完再 detach——
/// 这样前台权限被判给「同一个输入队列」，不会抢走用户的输入焦点语义。
///
/// 托盘菜单尤其需要它：`TrackPopupMenuEx` 的宿主不是前台窗口时，菜单会收不到
/// 键盘/鼠标、点外面也不消失，表现为「菜单卡住」。
pub fn force_foreground(hwnd: windows::Win32::Foundation::HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, SetForegroundWindow, SetWindowPos, HWND_NOTOPMOST,
        HWND_TOPMOST, SWP_NOMOVE, SWP_NOACTIVATE, SWP_NOSIZE,
    };

    // SAFETY: 全是无副作用的窗口/线程查询与置顶调用；句柄都来自本进程或系统。
    unsafe {
        let fg = GetForegroundWindow();
        let tid_cur = GetCurrentThreadId();
        let tid_fg = if fg.is_invalid() {
            0
        } else {
            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, None)
        };
        let attached = tid_fg != 0 && tid_fg != tid_cur && AttachThreadInput(tid_cur, tid_fg, true).as_bool();
        let _ = BringWindowToTop(hwnd);
        // 经典抢前台技巧：先进 TOPMOST 带抬到最前，**立刻降回 NOTOPMOST**——
        // 窗口保持在普通窗口之上，但不永久钉在 topmost 带（v1.1.14 问题 11：
        // 此前没有撤销步骤，设置页被永久置顶，遮住其他窗口）。
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_NOTOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
        if !SetForegroundWindow(hwnd).as_bool() {
            crate::log_debug!("SetForegroundWindow 仍被拒绝（前台窗口可能正被用户操作）");
        }
        if attached {
            let _ = AttachThreadInput(tid_cur, tid_fg, false);
        }
    }
}

/// 把 PWSTR 读成 String（读到 NUL 为止），不持有所有权。
fn pwstr_to_string(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: 调用方保证 p 指向一段以 NUL 结尾的合法 UTF-16 序列
    // （SHGetKnownFolderPath 的契约）。
    let mut len = 0usize;
    unsafe {
        while *p.0.add(len) != 0 {
            len += 1;
            // 防御性上限：路径不可能超过 32K 个 UTF-16 码元
            if len > 32768 {
                break;
            }
        }
        let slice = core::slice::from_raw_parts(p.0, len);
        String::from_utf16_lossy(slice)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v1.19.0（需求 9）：默认数据目录是 `<exe 同级>\data`；exe 目录不可写时
    /// 回退到配置根（`%LOCALAPPDATA%\Barline`）。两种结果都必须是绝对路径。
    #[test]
    fn default_data_dir_is_exe_data_or_config_root() {
        let data = default_data_dir();
        assert!(data.is_absolute(), "默认数据目录必须是绝对路径：{}", data.display());
        let expected = exe_dir().map(|e| e.join("data"));
        assert!(
            Some(&data) == expected.as_ref() || data == barline_dir(),
            "默认数据目录只能是 <exe>\\data 或配置根，实际 {}",
            data.display()
        );
    }

    /// v1.19.0（需求 9）：歌词默认目录以 `lyrics` 结尾，且与数据目录解耦
    /// （正常情况下是 `<exe 同级>\lyrics`）。
    #[test]
    fn lyrics_dir_ends_with_lyrics() {
        let lyrics = lyrics_dir();
        assert!(lyrics.is_absolute(), "歌词目录必须是绝对路径");
        assert_eq!(
            lyrics.file_name().map(|n| n.to_string_lossy().to_string()),
            Some(String::from("lyrics")),
            "歌词目录必须叫 lyrics：{}",
            lyrics.display()
        );
        if let Some(exe) = exe_dir() {
            assert!(
                lyrics == exe.join("lyrics") || lyrics == data_dir().join("lyrics"),
                "歌词目录只能是 <exe>\\lyrics 或 <数据目录>\\lyrics，实际 {}",
                lyrics.display()
            );
        }
    }

    // ---------------------------------------------- v2.0.0 G2：配置根搬到 exe 同级

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("barline_cfgroot_{tag}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// 取不到 exe 目录 → 回退旧位置，绝不 panic。
    #[test]
    fn config_root_falls_back_without_exe() {
        let legacy = tmp("no_exe_legacy");
        let (root, action) = pick_config_root(None, &legacy, true);
        assert_eq!(root, legacy);
        assert_eq!(action, ConfigRootAction::Fallback);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// exe 目录不存在（不是目录）→ 视为不可写，回退旧位置。
    #[test]
    fn config_root_falls_back_when_exe_missing() {
        let legacy = tmp("miss_exe_legacy");
        let ghost = legacy.join("not_a_dir");
        let (root, action) = pick_config_root(Some(&ghost), &legacy, true);
        assert_eq!(root, legacy, "不可写的 exe 目录必须回退");
        assert_eq!(action, ConfigRootAction::Fallback);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// 全新用户：exe 下没有配置、旧位置也没有 → 直接用 exe 同级。
    #[test]
    fn config_root_fresh_user_uses_exe_dir() {
        let exe = tmp("fresh_exe");
        let legacy = tmp("fresh_legacy");
        let (root, action) = pick_config_root(Some(&exe), &legacy, true);
        assert_eq!(root, exe);
        assert_eq!(action, ConfigRootAction::Fresh);
        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// exe 下已有配置（正常升级 / 便携版换机）→ 直接用，不动旧位置。
    #[test]
    fn config_root_prefers_existing_new_config() {
        let exe = tmp("has_new_exe");
        let legacy = tmp("has_new_legacy");
        fs::write(exe.join("config.json"), r#"{"version":1}"#).unwrap();
        fs::write(legacy.join("config.json"), r#"{"version":99}"#).unwrap();

        let (root, action) = pick_config_root(Some(&exe), &legacy, true);
        assert_eq!(root, exe);
        assert_eq!(action, ConfigRootAction::UseNew);
        assert_eq!(
            fs::read_to_string(legacy.join("config.json")).unwrap(),
            r#"{"version":99}"#,
            "已有新配置时不许碰旧文件"
        );
        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// 老用户升级：把配置复制到 exe 同级，**内容一字不差**，旧文件改名留档。
    ///
    /// 这是 G2 的核心契约：不许丢名单 / 热键 / 歌词目录。
    #[test]
    fn config_root_migrates_legacy_config_and_keeps_backup() {
        let exe = tmp("mig_exe");
        let legacy = tmp("mig_legacy");
        let body = r#"{"version":1,"media":{"whitelist":["cloudmusic.exe"]}}"#;
        fs::write(legacy.join("config.json"), body).unwrap();

        let (root, action) = pick_config_root(Some(&exe), &legacy, true);
        assert_eq!(root, exe);
        assert_eq!(action, ConfigRootAction::Migrated);
        assert_eq!(
            fs::read_to_string(exe.join("config.json")).unwrap(),
            body,
            "迁移后内容必须一字不差"
        );
        assert!(
            !legacy.join("config.json").exists(),
            "旧文件必须改名，避免两份配置并存误导"
        );
        let baks: Vec<String> = fs::read_dir(&legacy)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("config.json.migrated-") && n.ends_with(".bak"))
            .collect();
        assert_eq!(baks.len(), 1, "旧配置必须留一份 .bak 可回溯：{baks:?}");
        assert_eq!(
            fs::read_to_string(legacy.join(&baks[0])).unwrap(),
            body,
            "备份内容必须原样"
        );
        // 迁移过程不留 .tmp
        assert!(!exe.join("config.json.tmp").exists(), "迁移后不该残留 tmp");
        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// 迁移是幂等的：第二次启动 exe 下已有配置 → UseNew，不再动旧文件。
    #[test]
    fn config_root_migration_is_idempotent() {
        let exe = tmp("idem_exe");
        let legacy = tmp("idem_legacy");
        fs::write(legacy.join("config.json"), "{}").unwrap();

        let first = pick_config_root(Some(&exe), &legacy, true);
        assert_eq!(first.1, ConfigRootAction::Migrated);
        let second = pick_config_root(Some(&exe), &legacy, true);
        assert_eq!(second.0, exe);
        assert_eq!(second.1, ConfigRootAction::UseNew, "第二次启动不该再迁");
        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&legacy);
    }

    /// 预览构建（`allow_migrate = false`）：用 exe 同级，但**一个字节都不许动**旧配置。
    ///
    /// 现场风险：预览版跑的是 `target\release`，若也迁移，会把**正式版**配置搬进
    /// 构建产物、旧文件改名 `.bak`，正式版下次启动读不到配置、设置全丢。
    #[test]
    fn config_root_preview_skips_migration() {
        let exe = tmp("prev_exe");
        let legacy = tmp("prev_legacy");
        fs::write(legacy.join("config.json"), r#"{"version":1}"#).unwrap();

        let (root, action) = pick_config_root(Some(&exe), &legacy, false);
        assert_eq!(root, exe, "预览版配置根仍在 exe 同级");
        assert_eq!(action, ConfigRootAction::PreviewSkip);
        assert!(!exe.join("config.json").exists(), "预览不许复制配置");
        assert!(
            legacy.join("config.json").exists(),
            "预览不许动正式配置（否则正式版会丢设置）"
        );
        let _ = fs::remove_dir_all(&exe);
        let _ = fs::remove_dir_all(&legacy);
    }
}
