//! 文件日志：`<数据目录>\barline.log`（v2.0.0 起；v1.x 在 `%LOCALAPPDATA%\Barline`）
//!
//! 设计要点（ARCHITECTURE.md §14.7）：
//! - **第一条日志就落在数据目录**：默认数据目录不依赖配置（`<exe 同级>\data`），
//!   所以启动早期就能算出来，不必先写 C 盘再搬。只有用户自定义了数据目录时，
//!   才由 `storage::init_from_config` 搬一次（见 [`relocate`]）；
//! - 全局 `OnceLock<Logger>`，内部 `Mutex<BufWriter<File>>`，任何线程可写；
//! - 单文件超 10 MB 轮转为 `barline.1.log`，最多保留 3 个历史文件；
//! - 行格式：`2025-11-01 19:45:12.345 [INFO ] [media] session changed: ...`
//!   第三个方括号是「模块标签」——取 `module_path!()` 的第二段，
//!   例如 `barline::media::smtc` → `media`，便于按模块 grep。
//! - `release` 默认 INFO，`debug` 默认 DEBUG，可用 `BARLINE_LOG=debug` 覆盖；
//! - `panic` hook 落盘后 flush，保证崩溃现场不丢。
//!
//! 这里不用 `log` / `tracing` crate（体积白名单，见 §4.1）。

use std::fs::{self, File, OpenOptions};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use windows::Win32::System::SystemInformation::GetLocalTime;

/// 单文件上限（与 `config::defaults::limits::LOG_MAX_BYTES` 保持一致）。
pub const LOG_MAX_BYTES: u64 = 10 * 1024 * 1024;
/// 历史文件保留个数：barline.1.log .. barline.3.log
const ROTATE_KEEP: u32 = 3;
/// 需要随数据目录一起搬的日志文件（当前 + 轮转历史）。
const LOG_FILES: [&str; 4] = ["barline.log", "barline.1.log", "barline.2.log", "barline.3.log"];

/// 日志级别。`PartialOrd` 用于阈值比较（Debug < Info < Warn < Error）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Debug,
    Info,
    Warn,
    Error,
}

impl Level {
    /// 固定 5 字符宽，便于日志对齐。
    const fn tag(self) -> &'static str {
        match self {
            Level::Debug => "DEBUG",
            Level::Info => "INFO ",
            Level::Warn => "WARN ",
            Level::Error => "ERROR",
        }
    }
}

struct Logger {
    /// 写句柄。`None` 表示文件打开失败（此时只吞掉日志，不影响主流程）。
    file: Mutex<Option<BufWriter<File>>>,
    /// 当前文件已写字节数，用于轮转判断。
    written: AtomicU64,
    /// 当前日志路径。`Mutex`：支持启动后期数据目录迁移时换路径（v1.1.5）。
    path: Mutex<PathBuf>,
    min_level: Level,
}

static LOGGER: OnceLock<Logger> = OnceLock::new();

/// 日志初始路径：**数据目录**下的 `barline.log`（v2.0.0）。
///
/// 为什么不先写配置根再搬（v1.x 的做法）：
/// - 配置根在 `%LOCALAPPDATA%`（C 盘），用户要求「尽量别往 C 盘写」；
/// - 而且旧实现靠 [`relocate`] 搬，搬运时目标 `barline.log` 已存在就按
///   「两份都保留」跳过——于是每次启动都往 C 盘追加十几行、然后放弃搬迁
///   （实测 15 次启动累计 10 KB）。
///
/// 现在默认数据目录（`<exe 同级>\data`）**不需要读配置**就能算出来，
/// 所以第一条日志直接落在数据目录；只有用户自定义了数据目录时，
/// `storage::init_from_config` 才会搬一次。
pub fn initial_path() -> PathBuf {
    crate::platform::default_data_dir().join("barline.log")
}

/// 当前日志文件路径（未初始化 / 打开失败时 `None`）。给启动日志与设置页用。
pub fn current_path() -> Option<PathBuf> {
    LOGGER.get()?.path.lock().ok().map(|p| p.clone())
}

/// 日志初始化。**必须是 `main` 的第一条语句**，之后任何失败都能落盘。
pub fn init() {
    let path = initial_path();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    if let Err(_e) = fs::create_dir_all(&dir) {
        // 连目录都建不出来（极罕见），退化到临时目录，保证还有日志可看。
        let fallback = std::env::temp_dir().join("Barline");
        let _ = fs::create_dir_all(&fallback);
        install(fallback.join("barline.log"));
        return;
    }
    install(path);
}

fn install(path: PathBuf) {
    rotate_if_needed(&path);

    let opened = OpenOptions::new().create(true).append(true).open(&path);
    let (file, size) = match opened {
        Ok(f) => {
            let len = f.metadata().map(|m| m.len()).unwrap_or(0);
            (Some(BufWriter::with_capacity(16 * 1024, f)), len)
        }
        Err(_) => (None, 0),
    };

    let min_level = if cfg!(debug_assertions) || debug_requested() {
        Level::Debug
    } else {
        Level::Info
    };

    let _ = LOGGER.set(Logger {
        file: Mutex::new(file),
        written: AtomicU64::new(size),
        path: Mutex::new(path),
        min_level,
    });

    // panic hook：先落盘再交给默认 hook（release 下 panic=abort，hook 是最后机会）。
    std::panic::set_hook(Box::new(|info| {
        write(Level::Error, "panic", format_args!("{info}"));
        flush();
    }));
}

fn debug_requested() -> bool {
    matches!(std::env::var("BARLINE_LOG"), Ok(v) if v.eq_ignore_ascii_case("debug"))
}

fn rotate_if_needed(path: &PathBuf) {
    let size = fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size < LOG_MAX_BYTES {
        return;
    }
    // 先删最老的，再逐个后移
    let _ = fs::remove_file(with_index(path, ROTATE_KEEP));
    for i in (1..ROTATE_KEEP).rev() {
        let _ = fs::rename(with_index(path, i), with_index(path, i + 1));
    }
    let _ = fs::rename(path, with_index(path, 1));
}

fn with_index(path: &Path, index: u32) -> PathBuf {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| String::from("barline"));
    path.with_file_name(format!("{stem}.{index}.log"))
}

/// 把 `module_path!()` 压成模块标签：`barline::media::smtc` → `media`。
fn tag_of(module: &str) -> &str {
    let mut parts = module.split("::");
    let _crate = parts.next();
    match parts.next() {
        Some(second) => second,
        None => module,
    }
}

/// 真正的写入口。宏都指向它。
pub fn write(level: Level, module: &str, args: std::fmt::Arguments<'_>) {
    let Some(logger) = LOGGER.get() else {
        return;
    };
    if level < logger.min_level {
        return;
    }

    let stamp = timestamp();
    let tag = tag_of(module);
    let line = format!("{stamp} [{}] [{}] {}\n", level.tag(), tag, args);

    if let Ok(mut guard) = logger.file.lock() {
        if let Some(writer) = guard.as_mut() {
            use std::io::Write as _;
            let _ = writer.write_all(line.as_bytes());
            // 每条都 flush：M1 阶段日志量 ~1 行/秒，flush 成本可忽略，
            // 换来「taskkill 之后日志一定完整」的调试确定性。
            let _ = writer.flush();
        }
    }

    let total = logger.written.fetch_add(line.len() as u64, Ordering::Relaxed) + line.len() as u64;
    if total >= LOG_MAX_BYTES {
        rotate_live(logger);
    }
}

/// 运行期轮转：关旧文件、滚动、重开。
fn rotate_live(logger: &Logger) {
    if let Ok(mut guard) = logger.file.lock() {
        // 先把 writer 换出来并落盘，再关闭
        if let Some(mut writer) = guard.take() {
            use std::io::Write as _;
            let _ = writer.flush();
        }
    }
    let path = logger.path.lock().map(|p| p.clone()).unwrap_or_default();
    rotate_if_needed(&path);
    if let Ok(f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        if let Ok(mut guard) = logger.file.lock() {
            *guard = Some(BufWriter::with_capacity(16 * 1024, f));
        }
        logger.written.store(0, Ordering::Relaxed);
    }
}

/// 数据目录迁移：把日志（含轮转历史）搬到新目录并从那里继续写（v1.1.5；v2.0.0 修合并）。
///
/// **必须先关写句柄再搬**——Windows 不允许改名打开中的文件。搬迁规则见 [`move_logs`]：
/// 目标不存在就净搬，**目标已存在就追加合并再删源**（v1.x 是跳过，导致旧文件
/// 永远留在原地继续被追加）。任何失败都不阻塞启动（日志留在原地继续写旧路径）。
pub fn relocate(new_dir: &Path) {
    let Some(logger) = LOGGER.get() else {
        return;
    };
    // 1) 关写句柄
    if let Ok(mut guard) = logger.file.lock() {
        if let Some(mut writer) = guard.take() {
            use std::io::Write as _;
            let _ = writer.flush();
        }
    }
    // 2) 搬当前日志 + 轮转历史
    let old_dir = logger
        .path
        .lock()
        .map(|p| p.parent().map(Path::to_path_buf).unwrap_or_default())
        .unwrap_or_default();
    if old_dir != new_dir {
        let _ = fs::create_dir_all(new_dir);
        for line in move_logs(&old_dir, new_dir) {
            // 这里还不能用 log_info!：写句柄刚关掉，走 eprintln 到控制台（预览模式可见）。
            eprintln!("日志搬迁：{line}");
        }
    }
    // 3) 换路径并重开
    let new_path = new_dir.join("barline.log");
    if let Ok(mut p) = logger.path.lock() {
        *p = new_path.clone();
    }
    if let Ok(f) = OpenOptions::new().create(true).append(true).open(&new_path) {
        let len = f.metadata().map(|m| m.len()).unwrap_or(0);
        if let Ok(mut guard) = logger.file.lock() {
            *guard = Some(BufWriter::with_capacity(16 * 1024, f));
        }
        logger.written.store(len, Ordering::Relaxed);
    }
}

/// 单个日志文件的搬迁结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Merged {
    /// 目标不存在，整个文件搬过去
    Moved,
    /// 目标已存在，内容已追加到目标末尾、源已删除
    Appended,
    /// 源为空：删掉源即可（没有内容可并）
    DroppedEmpty,
}

/// 把 `old_dir` 下的 4 个日志文件搬到 `new_dir`。返回人类可读的结果行。
///
/// **目标已存在时追加合并**，不是跳过。合并方向是安全的：源文件里的行都是
/// **本次启动刚写下的**（日志初始化 → 读配置 → 迁移，最多几十行），接在目标
/// 末尾正好保持时间顺序；反过来才会乱序。
fn move_logs(old_dir: &Path, new_dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for name in LOG_FILES {
        let src = old_dir.join(name);
        let dst = new_dir.join(name);
        if src == dst || !src.exists() {
            continue;
        }
        match merge_file(&src, &dst) {
            Ok(Merged::Moved) => out.push(format!("{name}: 已迁移")),
            Ok(Merged::Appended) => out.push(format!("{name}: 已并入目标")),
            Ok(Merged::DroppedEmpty) => {}
            Err(e) => out.push(format!("{name}: 搬迁失败（{e}），已保留原文件")),
        }
    }
    out
}

/// 单个文件：目标不存在 → 净搬；已存在 → 追加后删源。
fn merge_file(src: &Path, dst: &Path) -> std::io::Result<Merged> {
    if !dst.exists() {
        crate::storage::move_item(src, dst)?;
        return Ok(Merged::Moved);
    }
    let bytes = fs::read(src)?;
    if bytes.is_empty() {
        let _ = fs::remove_file(src);
        return Ok(Merged::DroppedEmpty);
    }
    {
        use std::io::Write as _;
        let mut f = OpenOptions::new().append(true).open(dst)?;
        f.write_all(&bytes)?;
        f.flush()?;
    }
    // 内容已经在目标里了；删源失败只影响整洁，不回滚（否则两份都留着更容易误导）
    let _ = fs::remove_file(src);
    Ok(Merged::Appended)
}

/// 显式 flush（退出前调用）。
pub fn flush() {
    if let Some(logger) = LOGGER.get() {
        if let Ok(mut guard) = logger.file.lock() {
            if let Some(writer) = guard.as_mut() {
                use std::io::Write as _;
                let _ = writer.flush();
            }
        }
    }
}

/// `2025-11-01 19:45:12.345`
fn timestamp() -> String {
    // SAFETY: GetLocalTime 只写一个由我们提供的栈上 SYSTEMTIME，无任何前置条件。
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

/// 文件名安全的紧凑时间戳：`20251101-194512`。用于 `config.bad.<ts>.json` 之类。
pub fn timestamp_compact() -> String {
    // SAFETY: 同 timestamp()
    let st = unsafe { GetLocalTime() };
    format!(
        "{:04}{:02}{:02}-{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

#[macro_export]
macro_rules! log_debug {
    ($($arg:tt)*) => {
        $crate::log::write($crate::log::Level::Debug, module_path!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_info {
    ($($arg:tt)*) => {
        $crate::log::write($crate::log::Level::Info, module_path!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_warn {
    ($($arg:tt)*) => {
        $crate::log::write($crate::log::Level::Warn, module_path!(), format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! log_err {
    ($($arg:tt)*) => {
        $crate::log::write($crate::log::Level::Error, module_path!(), format_args!($($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tag_is_second_segment() {
        assert_eq!(tag_of("barline::media::smtc"), "media");
        assert_eq!(tag_of("barline::main"), "main");
        assert_eq!(tag_of("barline"), "barline");
    }

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("barline_log_{tag}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    /// v2.0.0：日志第一条就落在**数据目录**，配置根（C 盘）不再产生日志。
    ///
    /// 这条锁的是「日志根 == 数据根」这个契约：以后有人把 `initial_path`
    /// 改回 `barline_dir()`，这里立刻红。
    #[test]
    fn initial_log_path_lives_in_data_dir() {
        let p = initial_path();
        assert!(p.is_absolute(), "日志路径必须是绝对路径：{}", p.display());
        assert_eq!(
            p.file_name().and_then(|n| n.to_str()),
            Some("barline.log"),
            "日志文件名固定"
        );
        assert_eq!(
            p.parent(),
            Some(crate::platform::default_data_dir().as_path()),
            "日志必须直接放在默认数据目录下：{}",
            p.display()
        );
        assert!(
            p.starts_with(crate::platform::default_data_dir()),
            "日志路径必须落在数据目录内：{}",
            p.display()
        );
    }

    /// v2.0.0：目标已存在时**追加合并**，不是跳过（v1.x 的 bug）。
    ///
    /// 现场症状：配置根那份日志每次启动长十几行、永不消失。
    #[test]
    fn move_logs_appends_when_target_exists() {
        let old = tmp("merge_old");
        let new = tmp("merge_new");
        fs::write(old.join("barline.log"), "启动行\n").unwrap();
        fs::write(new.join("barline.log"), "历史行\n").unwrap();

        let report = move_logs(&old, &new);
        assert!(report.iter().any(|l| l.contains("已并入目标")), "{report:?}");
        assert_eq!(
            fs::read_to_string(new.join("barline.log")).unwrap(),
            "历史行\n启动行\n",
            "顺序必须是「目标在前、源在后」（源里是本次启动刚写的行）"
        );
        assert!(!old.join("barline.log").exists(), "合并后源必须删除");
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    /// 目标不存在 → 净搬（rename 路径），源不保留。
    #[test]
    fn move_logs_moves_when_target_absent() {
        let old = tmp("mv_old");
        let new = tmp("mv_new");
        fs::write(old.join("barline.log"), "x\n").unwrap();
        fs::write(old.join("barline.2.log"), "y\n").unwrap();

        let report = move_logs(&old, &new);
        assert_eq!(
            report.iter().filter(|l| l.contains("已迁移")).count(),
            2,
            "当前日志与轮转历史都要搬：{report:?}"
        );
        assert!(new.join("barline.log").exists());
        assert!(new.join("barline.2.log").exists());
        assert!(!old.join("barline.log").exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    /// 源为空文件：删掉即可，不给目标留空行。
    #[test]
    fn move_logs_drops_empty_source() {
        let old = tmp("empty_old");
        let new = tmp("empty_new");
        fs::write(old.join("barline.1.log"), "").unwrap();
        fs::write(new.join("barline.1.log"), "keep\n").unwrap();

        move_logs(&old, &new);
        assert_eq!(fs::read_to_string(new.join("barline.1.log")).unwrap(), "keep\n");
        assert!(!old.join("barline.1.log").exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    /// 同一目录：什么都不做（`relocate` 每次启动都会调，必须幂等）。
    #[test]
    fn move_logs_same_dir_is_noop() {
        let dir = tmp("same");
        fs::write(dir.join("barline.log"), "x\n").unwrap();
        assert!(move_logs(&dir, &dir).is_empty());
        assert_eq!(fs::read_to_string(dir.join("barline.log")).unwrap(), "x\n");
        let _ = fs::remove_dir_all(&dir);
    }

    /// 源缺失：跳过，不报错、不在目标造空文件。
    #[test]
    fn move_logs_skips_missing_source() {
        let old = tmp("miss_old");
        let new = tmp("miss_new");
        assert!(move_logs(&old, &new).is_empty());
        assert!(!new.join("barline.log").exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }
}
