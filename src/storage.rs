//! 数据存储位置（问题 3 / v1.1.5；v1.1.6 改净搬 + 支持 A→B 切换）。
//!
//! 职责：
//! - 把 `config.storage.data_dir`（可为空 = 默认）解析成绝对路径；
//!   默认数据目录 v1.19.0 起是 `<exe 同级>\data`（exe 目录不可写时回退
//!   `%LOCALAPPDATA%\Barline`）；
//! - 启动时把**上次生效目录**（`config.storage.active_data_dir`，缺省为
//!   `%LOCALAPPDATA%\Barline`）下的已知缓存目录**净搬**到新数据目录——
//!   用户明确选了「删除原文件」时旧数据一律删除，否则旧数据原样保留
//!   （宁可两份，不可丢失）；
//! - 下载目录（`<数据目录>\lyrics`）**跟着数据目录走**，不需要单独搬；
//!   老版本写进 `<本地歌词目录>\Barline\` 的歌词由
//!   [`migrate_legacy_writeback`] 一次性搬到下载目录。
//!
//! 边界（用户约定）：
//! - `config.json`（及其 `.bad` 备份）**不随数据目录迁移**：v2.0.0 起配置根是
//!   `<exe 同级>`（见 `platform::config_root`），v1.x 是 `%LOCALAPPDATA%\Barline`。
//!   删净旧目录时仍豁免 `config.json` / `config.json.tmp`——降级回 v1.x 时那份
//!   配置还认得；
//! - 日志文件由 [`crate::log::relocate`] 在关闭写句柄后自行搬迁
//!   （打开中的文件 Windows 不允许改名，必须先关再搬）。

use std::fs;
use std::path::{Path, PathBuf};

/// 需要随数据目录迁移的**子目录**（相对根目录）。
///
/// - `lyrics-cache`：歌词磁盘缓存（`lyric::service`）
/// - `lyrics`：**下载目录**（v2.0.0 起改到数据目录下，因此跟着数据目录一起搬）
/// - `WebView2`：设置页 WebView2 用户数据（`settings::webview`）
pub const MIGRATE_DIRS: &[&str] = &["lyrics-cache", "lyrics", "WebView2"];

/// 启动入口：按配置初始化全局数据目录，按用户在设置页选择的选项执行
/// 迁移 / 删除（弹窗选项在改目录时写入 pending_*，这里执行后复位）。
///
/// 必须在 `Config::load` 之后、任何使用 [`crate::platform::data_dir`] 的模块
/// 初始化之前调用（`App::bootstrap` 满足该顺序）。会把本次实际生效目录
/// 写回 `config.storage.active_data_dir` 并落盘（下次启动从那里迁出）。
pub fn init_from_config(config: &mut crate::config::Config) {
    // 老默认位置（v1.18.0 及更早的默认数据目录，也是 v1.x 的配置根）：
    // v2.0.0 配置根搬到 exe 同级后，**这里仍然是「历史数据目录」的唯一候选**，
    // 不能换成 `config_root()`——否则老用户升级后的静默迁移会找不到源。
    let default_root = crate::platform::barline_dir();
    // 新默认数据目录：v1.19.0 起是 `<exe 同级>\data`（不可写时回退配置根）。
    let default_data = crate::platform::default_data_dir();
    // 上次实际生效目录：active_data_dir 优先（支持自定义 A → B 切换），否则默认根
    let old_root = resolve_custom_dir(&config.storage.active_data_dir, &default_root)
        .unwrap_or_else(|| default_root.clone());
    let new_root = data_dir_from_config(&config.storage.data_dir, &default_data);
    crate::platform::set_data_dir(new_root.clone());
    // 下载目录依赖 data_dir()，必须在 set_data_dir 之后算
    let lyrics_root = crate::platform::download_dir();
    let mut dirty = false;
    if old_root != new_root {
        let migrate = config.storage.pending_migrate;
        let delete_old = config.storage.pending_delete_old;
        // v1.19.0（需求 9）：默认数据目录从 `%LOCALAPPDATA%\Barline` 换成
        // `<exe 同级>\data`。老用户升级后的第一次启动**没有任何弹窗选择**
        // （pending_* 都是 false），这时必须静默搬迁而不是当作「不迁移」：
        // 卡片里显示的路径变了，缓存却留在旧位置会让「清空缓存」看起来失灵。
        // 判据三条同时成立：用户没设自定义目录、旧位置就是老默认根、没有待执行选择。
        // 静默搬迁**只搬不删**（旧文件夹原样留着，用户自己决定何时清）。
        let silent = !migrate
            && !delete_old
            && config.storage.data_dir.trim().is_empty()
            && old_root == default_root;
        crate::log_info!(
            "数据目录：{} → {}（迁移={} 静默迁移={} 删除原文件={}）",
            old_root.display(),
            new_root.display(),
            migrate,
            silent,
            delete_old
        );
        if migrate || silent {
            for line in migrate_dirs(&old_root, &new_root) {
                crate::log_info!("迁移：{line}");
            }
            // 日志最后搬：迁移期间旧日志仍在写（记录迁移过程本身）
            crate::log::relocate(&new_root);
            crate::log_info!("日志已搬迁至 {}", new_root.join("barline.log").display());
        } else if delete_old {
            // 不迁移但要删原文件：日志先关再删（否则删不动）
            crate::log::relocate(&new_root);
        }
        if delete_old {
            for line in delete_old_contents(&old_root) {
                crate::log_info!("清理原目录：{line}");
            }
            // 腾空后删除旧目录文件夹本身：remove_dir 只删空目录——默认根因
            // config.json 豁免必然留下（约定），自定义旧目录 A 腾空后即被整个删除
            match fs::remove_dir(&old_root) {
                Ok(()) => crate::log_info!("原数据目录已删除：{}", old_root.display()),
                Err(_) => crate::log_debug!(
                    "原数据目录未删除（非空，保留）：{}",
                    old_root.display()
                ),
            }
        }
        if !migrate && !silent && !delete_old {
            crate::log_info!("按用户选择：不迁移、不删除原目录文件");
        }
        dirty = true;
    }
    // 复位一次性选项 + 记录本次实际生效目录（下次启动从这里迁出）。
    // 落盘失败无碍：下次启动 old_root 退化为上次记录，重复执行也是幂等的。
    if config.storage.pending_migrate || config.storage.pending_delete_old {
        config.storage.pending_migrate = false;
        config.storage.pending_delete_old = false;
        dirty = true;
    }
    let active = new_root.to_string_lossy().to_string();
    if config.storage.active_data_dir != active {
        config.storage.active_data_dir = active;
        dirty = true;
    }
    // v1.19.0：目录不存在就建出来——设置页「数据目录 / 缓存位置 / 下载目录」
    // 不该显示一个不存在的路径。**必须在迁移之后**：`move_item` 见到已存在的
    // 目标目录会按「两份都保留」跳过，先建目录等于把迁移废掉。
    for dir in [&new_root, &lyrics_root] {
        if let Err(e) = fs::create_dir_all(dir) {
            crate::log_warn!("创建目录失败（{}）：{e}", dir.display());
        }
    }
    // v2.0.0（G4）：老版本写进 `<本地目录>\Barline\` 的歌词搬到下载目录（只做一次）。
    for line in migrate_legacy_writeback(config, &lyrics_root) {
        crate::log_info!("歌词落盘迁移：{line}");
        dirty = true;
    }
    if dirty {
        if let Err(e) = config.save() {
            crate::log_warn!("记录存储状态失败（不影响本次使用）：{e}");
        }
    }
    // v1.1.17 修复、v2.0.0 收口：无条件对齐日志路径。
    // v2.0.0 起 `log::init` 直接写在**默认数据目录**（`<exe 同级>\data`），
    // 所以这里只有「用户自定义了数据目录」时才真的搬一次；同路径由
    // `log::move_logs` 的 `src == dst` 判定跳过，幂等安全。
    // 目标已存在时是**追加合并**（v1.x 是跳过，导致旧日志永久滞留配置根）。
    crate::log::relocate(&new_root);
}

/// v2.0.0（G4）：把老版本写进 `<本地歌词目录>\Barline\` 的歌词搬到下载目录。
///
/// 背景：v1.7.0–v1.23 的落盘目标是 `local_dirs[0]\Barline\`，等于往**用户自己的
/// 目录**里写文件，与「本地目录只读」直接冲突。v2.0.0 起下载目录独立，这批历史
/// 文件必须搬走，否则用户目录里永远留着一坨程序产物。
///
/// 三条纪律：
/// 1. **只搬 `.lrc`**，同目录的其它文件原样不动（`move_lrc_files` 的既有语义）；
/// 2. 目标已有同名文件 → 保留目标、源不动（`move_item` 的「两份都保留」），不覆盖；
/// 3. 只在 `legacy_writeback_migrated == false` 时执行一次——否则用户后来自己
///    建的同名 `Barline` 目录也会被搬走。
fn migrate_legacy_writeback(
    config: &mut crate::config::Config,
    target: &Path,
) -> Vec<String> {
    let mut out = Vec::new();
    if config.lyrics.legacy_writeback_migrated {
        return out;
    }
    for d in config.lyrics.dirs.clone() {
        if d.kind != crate::config::LyricDirKind::Local {
            continue;
        }
        let base = PathBuf::from(d.path.trim());
        if base.as_os_str().is_empty() {
            continue;
        }
        let src = base.join("Barline");
        if !src.is_dir() {
            continue;
        }
        match move_lrc_files(&src, target) {
            Ok(0) => {}
            Ok(n) => out.push(format!("{} → {}（{n} 个 .lrc）", src.display(), target.display())),
            Err(e) => out.push(format!("{}: 搬迁失败（{e}），已保留原目录", src.display())),
        }
        // 搬空的目录删掉；还有东西（非 .lrc 或搬运失败）就留着
        if fs::remove_dir(&src).is_ok() {
            out.push(format!("{}: 空目录已删除", src.display()));
        }
    }
    config.lyrics.legacy_writeback_migrated = true;
    out
}

/// 删除 `root` 下除配置文件外的全部内容（用户在设置页明确选择后执行）。
/// 永远豁免：`config.json`、`config.json.tmp`——删掉它们等于丢掉全部设置
/// （损坏配置的 `.bad` 备份按「删干净」要求一并删除）。其余文件 / 子目录
/// 一律删除，最后尝试把 `root` 本身也删掉（只有空目录才会成功）。
pub fn delete_old_contents(root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        if name == "config.json" || name == "config.json.tmp" {
            continue;
        }
        let path = entry.path();
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        let r = if is_dir {
            fs::remove_dir_all(&path)
        } else {
            fs::remove_file(&path)
        };
        match r {
            Ok(()) => out.push(format!("{name}: 已删除")),
            Err(e) => out.push(format!("{name}: 删除失败（{e}），已保留")),
        }
    }
    out
}

/// 把 `src` 目录下（含子目录）的所有 `.lrc` 文件搬进 `dst`，保持相对结构。
///
/// 用于「本地歌词目录」改位置时的文件迁移（用户自己的文件，无句柄占用，
/// 立即执行）。返回移动的文件数；单文件失败不中断（调用方记日志）。
pub fn move_lrc_files(src: &Path, dst: &Path) -> std::io::Result<u32> {
    let mut moved = 0u32;
    if !src.is_dir() {
        return Ok(0);
    }
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let path = entry.path();
        if ty.is_dir() {
            let name = entry.file_name();
            moved += move_lrc_files(&path, &dst.join(name))?;
        } else if path.extension().map(|e| e.eq_ignore_ascii_case("lrc")).unwrap_or(false)
            && move_item(&path, &dst.join(entry.file_name()))?
        {
            moved += 1;
        }
    }
    Ok(moved)
}

/// 由配置字符串解析数据目录（`None` = 使用默认根目录）。
///
/// 规则：trim；去首尾成对引号（资源管理器「复制文件地址」常带引号）；
/// 去结尾多余的分隔符；相对路径锚定在 `default_root` 下。
pub fn resolve_custom_dir(raw: &str, default_root: &Path) -> Option<PathBuf> {
    let s = raw.trim().trim_matches('"').trim();
    if s.is_empty() {
        return None;
    }
    let mut p = PathBuf::from(s);
    // 去掉结尾分隔符（保留根如 `C:\`）
    while p.as_os_str().len() > 3 {
        let last = p.as_os_str().to_string_lossy();
        if last.ends_with('\\') || last.ends_with('/') {
            p = PathBuf::from(last.trim_end_matches(['\\', '/']).to_string());
        } else {
            break;
        }
    }
    if p.as_os_str().is_empty() {
        return None;
    }
    if p.is_absolute() {
        Some(p)
    } else {
        Some(default_root.join(p))
    }
}

/// 同 [`resolve_custom_dir`]，但 `None` 折叠为默认根目录（启动用）。
pub fn data_dir_from_config(raw: &str, default_root: &Path) -> PathBuf {
    resolve_custom_dir(raw, default_root).unwrap_or_else(|| default_root.to_path_buf())
}

/// 迁移 `old_root` 下所有 [`MIGRATE_DIRS`] 到 `new_root`（**净搬**）。
///
/// 同时清理旧根目录里 v1.1.5 遗留的 `<name>.old` 备份（其中数据已无引用，
/// 按用户指示一并删除）。返回人类可读的结果行（每子项一行，由调用方落日志）。
/// 同根 / 无可迁项返回空。单项失败不阻塞其余子项（旧数据原样保留）。
pub fn migrate_dirs(old_root: &Path, new_root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    if old_root == new_root {
        return out;
    }
    if let Err(e) = fs::create_dir_all(new_root) {
        out.push(format!("目标目录创建失败（{e}），本次不迁移"));
        return out;
    }
    for name in MIGRATE_DIRS {
        let src = old_root.join(name);
        let dst = new_root.join(name);
        if src.exists() {
            if dst.exists() {
                out.push(format!("{name}: 目标已存在，跳过（两份都保留）"));
            } else {
                match move_item(&src, &dst) {
                    Ok(true) => out.push(format!("{name}: 已迁移")),
                    Ok(false) => {}
                    Err(e) => out.push(format!("{name}: 迁移失败（{e}），已保留原目录")),
                }
            }
        }
        // v1.1.5 遗留的 .old 备份：数据已无引用，一并删除
        let stale = old_root.join(format!("{name}.old"));
        if stale.is_dir() {
            match fs::remove_dir_all(&stale) {
                Ok(()) => out.push(format!("{name}.old: 遗留备份已删除")),
                Err(e) => out.push(format!("{name}.old: 删除失败（{e}）")),
            }
        }
    }
    out
}

/// 迁移单个文件 / 目录（`src` → `dst`），**净搬：成功后源不保留**。
///
/// - `src` 不存在或 `dst` 已存在 → `Ok(false)`（不动）；
/// - rename 优先（同卷瞬间完成，源自然消失）；失败（跨卷 / 占用）退化
///   copy，copy 成功后**删除源**（失败则源保留，返回 Ok(true)——数据已在
///   新处，删除失败只影响整洁性）。
pub fn move_item(src: &Path, dst: &Path) -> std::io::Result<bool> {
    if !src.exists() || dst.exists() {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)?;
    }
    match fs::rename(src, dst) {
        Ok(()) => Ok(true),
        Err(_) => {
            if src.is_dir() {
                copy_dir(src, dst)?;
                if let Err(_e) = fs::remove_dir_all(src) {
                    // copy 已成功，源删不掉只影响整洁，不影响数据
                }
            } else {
                fs::copy(src, dst)?;
                if let Err(_e) = fs::remove_file(src) {
                    // 同上
                }
            }
            Ok(true)
        }
    }
}

/// 递归复制目录（零依赖，缓存目录量级足够）。
fn copy_dir(src: &Path, dst: &Path) -> std::io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let ty = entry.file_type()?;
        let to = dst.join(entry.file_name());
        if ty.is_dir() {
            copy_dir(&entry.path(), &to)?;
        } else {
            fs::copy(entry.path(), &to)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("barline_storage_{tag}"));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn resolve_empty_and_quoted() {
        let root = Path::new("C:\\Users\\me\\AppData\\Local\\Barline");
        assert_eq!(resolve_custom_dir("", root), None);
        assert_eq!(resolve_custom_dir("   ", root), None);
        assert_eq!(resolve_custom_dir("\"\"", root), None);
        // 成对引号剥掉
        assert_eq!(
            resolve_custom_dir("\"D:\\曲栏数据\"", root),
            Some(PathBuf::from("D:\\曲栏数据"))
        );
        // 结尾分隔符去掉（根盘符除外）
        assert_eq!(
            resolve_custom_dir("D:\\曲栏数据\\\\", root),
            Some(PathBuf::from("D:\\曲栏数据"))
        );
        // 相对路径锚定到默认根
        assert_eq!(
            resolve_custom_dir("music\\data", root),
            Some(root.join("music\\data"))
        );
    }

    #[test]
    fn migrate_moves_dirs_and_keeps_old_on_cross_volume() {
        let old = tmp("mv_old");
        let new = tmp("mv_new");
        // 两个子目录各放一个文件
        let cache = old.join("lyrics-cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("a.json"), "{}").unwrap();
        let webview = old.join("WebView2");
        fs::create_dir_all(&webview).unwrap();
        fs::write(webview.join("Cookies"), "x").unwrap();

        let report = migrate_dirs(&old, &new);
        assert!(report.iter().any(|l| l.contains("已迁移")), "{report:?}");
        assert!(new.join("lyrics-cache").join("a.json").exists());
        assert!(new.join("WebView2").join("Cookies").exists());
        // rename 路径：旧位置不再有原目录
        assert!(!cache.exists());
        assert!(!webview.exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    /// v2.0.0（G4）：老版本写进 `<本地目录>\Barline\` 的歌词搬到下载目录，只搬 `.lrc`。
    #[test]
    fn legacy_writeback_moves_lrc_to_download_dir() {
        let base = tmp("wb_old");
        let target = tmp("wb_new");
        let local = base.join("Music");
        let src = local.join("Barline");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("歌 - 手.lrc"), "[00:01]x").unwrap();
        fs::write(src.join("说明.txt"), "not lyrics").unwrap();

        let mut cfg = crate::config::Config::default();
        cfg.lyrics.dirs = vec![crate::config::LyricDir::local(
            local.to_string_lossy().to_string(),
        )];

        let report = migrate_legacy_writeback(&mut cfg, &target);
        assert!(!report.is_empty(), "应回报搬迁结果：{report:?}");
        assert!(
            target.join("歌 - 手.lrc").exists(),
            "歌词必须落到下载目录"
        );
        assert!(
            src.join("说明.txt").exists(),
            "非 .lrc 文件不许动"
        );
        assert!(src.exists(), "目录里还有非 .lrc，目录本身保留");
        assert!(cfg.lyrics.legacy_writeback_migrated, "迁移后必须置标记");
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&target);
    }

    /// 迁移只做一次：标记置真后再调用，不许再动用户目录（哪怕他后来自己建了同名目录）。
    #[test]
    fn legacy_writeback_runs_only_once() {
        let base = tmp("wb_once");
        let target = tmp("wb_once_new");
        let local = base.join("Music");
        let src = local.join("Barline");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("a.lrc"), "[00:01]a").unwrap();

        let mut cfg = crate::config::Config::default();
        cfg.lyrics.dirs = vec![crate::config::LyricDir::local(
            local.to_string_lossy().to_string(),
        )];
        migrate_legacy_writeback(&mut cfg, &target);
        assert!(!src.exists(), "首次迁移应把空目录删掉");

        // 用户后来自己又建了一个同名目录
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("b.lrc"), "[00:01]b").unwrap();
        let report = migrate_legacy_writeback(&mut cfg, &target);
        assert!(report.is_empty(), "第二次不许再搬：{report:?}");
        assert!(src.join("b.lrc").exists(), "用户的文件必须留在原处");
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&target);
    }

    /// 没有 `<本地目录>\Barline` 时什么都不做，但仍要置标记（避免每次启动重扫）。
    #[test]
    fn legacy_writeback_marks_done_when_nothing_to_move() {
        let base = tmp("wb_none");
        let target = tmp("wb_none_new");
        let local = base.join("Music");
        fs::create_dir_all(&local).unwrap();

        let mut cfg = crate::config::Config::default();
        cfg.lyrics.dirs = vec![crate::config::LyricDir::local(
            local.to_string_lossy().to_string(),
        )];
        assert!(migrate_legacy_writeback(&mut cfg, &target).is_empty());
        assert!(cfg.lyrics.legacy_writeback_migrated);
        let _ = fs::remove_dir_all(&base);
        let _ = fs::remove_dir_all(&target);
    }

    #[test]
    fn migrate_skips_when_dst_exists() {
        let old = tmp("sk_old");
        let new = tmp("sk_new");
        let cache = old.join("lyrics-cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("a.json"), "{}").unwrap();
        let dst = new.join("lyrics-cache");
        fs::create_dir_all(&dst).unwrap();
        fs::write(dst.join("b.json"), "{}").unwrap();

        let report = migrate_dirs(&old, &new);
        assert!(report.iter().any(|l| l.contains("跳过")), "{report:?}");
        // 两份都在，互不覆盖
        assert!(cache.join("a.json").exists());
        assert!(dst.join("b.json").exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn migrate_same_root_is_noop() {
        let root = tmp("same");
        fs::create_dir_all(root.join("lyrics-cache")).unwrap();
        assert!(migrate_dirs(&root, &root).is_empty());
        assert!(root.join("lyrics-cache").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_item_open_file_result_is_consistent() {
        // 净搬语义：Ok(true) 后 dst 拿到内容、src 必须不存在
        //（rename 直接搬走；copy 回退也删源——无论哪种，源都不保留）。
        let old = tmp("xv_old");
        let new = tmp("xv_new");
        let f = old.join("barline.log");
        fs::write(&f, "hello").unwrap();
        let hold = fs::OpenOptions::new().read(true).open(&f).unwrap();
        let moved = move_item(&f, &new.join("barline.log"));
        drop(hold);
        if let Ok(true) = moved {
            assert_eq!(
                fs::read_to_string(new.join("barline.log")).unwrap(),
                "hello"
            );
            assert!(!f.exists(), "净搬后源必须不存在（含 .old 也不许有）");
            assert!(!old.join("barline.log.old").exists());
        }
        // dst 已存在 / 源不存在等不迁移情形（此处不会发生，兜底放行）
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn copy_dir_copies_recursively() {
        // copy 回退分支的核心（跨卷迁移路径）
        let src = tmp("cp_src");
        let dst = tmp("cp_dst");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.json"), "{}").unwrap();
        fs::write(src.join("sub").join("b.lrc"), "[00:01]x").unwrap();
        copy_dir(&src, &dst).unwrap();
        assert_eq!(fs::read_to_string(dst.join("a.json")).unwrap(), "{}");
        assert_eq!(
            fs::read_to_string(dst.join("sub").join("b.lrc")).unwrap(),
            "[00:01]x"
        );
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }

    #[test]
    fn migrate_removes_emptied_old_root() {
        // 自定义旧目录 A（无 config.json）：净搬后腾空 → 文件夹整个删除
        let old = tmp("rm_old");
        let new = tmp("rm_new");
        let cache = old.join("lyrics-cache");
        fs::create_dir_all(&cache).unwrap();
        fs::write(cache.join("a.json"), "{}").unwrap();

        let report = migrate_dirs(&old, &new);
        assert!(report.iter().any(|l| l.contains("已迁移")), "{report:?}");
        assert!(new.join("lyrics-cache").join("a.json").exists());
        assert!(fs::remove_dir(&old).is_ok(), "腾空后旧目录应可直接删除");
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn migrate_cleans_legacy_dot_old_backups() {
        // v1.1.5 遗留的 .old 备份：一并删除
        let old = tmp("legacy_old");
        let new = tmp("legacy_new");
        let stale = old.join("lyrics-cache.old");
        fs::create_dir_all(&stale).unwrap();
        fs::write(stale.join("junk.json"), "{}").unwrap();

        let report = migrate_dirs(&old, &new);
        assert!(report.iter().any(|l| l.contains("遗留备份已删除")), "{report:?}");
        assert!(!stale.exists());
        let _ = fs::remove_dir_all(&old);
        let _ = fs::remove_dir_all(&new);
    }

    #[test]
    fn delete_old_contents_spares_config_only() {
        // 删干净语义：除 config.json / config.json.tmp 外全部删除，
        // 连 .bad 备份也删；根目录随后可直接删除
        let root = tmp("del_old");
        fs::write(root.join("config.json"), "{}").unwrap();
        fs::write(root.join("config.json.tmp"), "{}").unwrap();
        fs::write(root.join("config.bad.2026.json"), "{}").unwrap();
        fs::write(root.join("barline.log"), "x").unwrap();
        let sub = root.join("lyrics-cache");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join("a.json"), "{}").unwrap();

        let report = delete_old_contents(&root);
        assert!(report.iter().any(|l| l.starts_with("barline.log: 已删除")), "{report:?}");
        assert!(root.join("config.json").exists());
        assert!(root.join("config.json.tmp").exists());
        assert!(!root.join("config.bad.2026.json").exists());
        assert!(!root.join("barline.log").exists());
        assert!(!sub.exists());
        // 只剩 config.json / .tmp → remove_dir 删不掉（非空），符合约定
        assert!(fs::remove_dir(&root).is_err());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn move_lrc_files_moves_recursively_only_lrc() {
        let src = tmp("lrc_src");
        let dst = tmp("lrc_dst");
        fs::create_dir_all(src.join("sub")).unwrap();
        fs::write(src.join("a.lrc"), "[00:01]a").unwrap();
        fs::write(src.join("sub").join("b.lrc"), "[00:01]b").unwrap();
        fs::write(src.join("keep.txt"), "not lyrics").unwrap();
        fs::write(src.join("c.LRC"), "[00:01]c").unwrap();

        let moved = move_lrc_files(&src, &dst).unwrap();
        assert_eq!(moved, 3, "a/b/c（含大写扩展名）都应被移动");
        assert_eq!(fs::read_to_string(dst.join("a.lrc")).unwrap(), "[00:01]a");
        assert_eq!(fs::read_to_string(dst.join("sub").join("b.lrc")).unwrap(), "[00:01]b");
        assert_eq!(fs::read_to_string(dst.join("c.LRC")).unwrap(), "[00:01]c");
        // 非 .lrc 原地不动
        assert!(src.join("keep.txt").exists());
        let _ = fs::remove_dir_all(&src);
        let _ = fs::remove_dir_all(&dst);
    }
}
