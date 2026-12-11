//! 本地歌词查找（`ARCHITECTURE.md` §12.4 的「假设 A1」）。
//!
//! **SMTC 不暴露音频文件路径**，所以没法做「与音频同目录同名」。
//! 替代方案：在一组歌词目录里按文件名匹配曲目。
//!
//! 搜索顺序（第一个命中即返回）：
//! `config.lyrics.dirs` 的**列表顺序**（v2.0.0：本地目录与下载目录混排，
//! 顺序即优先级，G5 起可拖动调整）。空路径的下载目录解析为 `<数据目录>\lyrics`。
//!
//! v1.19.0 起**不再搜索** `%USERPROFILE%\Music`（用户裁决：默认目录里去掉它），
//! 高层词库目录由用户自己在设置页添加。
//!
//! 文件名候选：`歌手 - 歌名.lrc` / `歌名 - 歌手.lrc` / `歌名.lrc`。
//! 匹配**大小写不敏感**，并对全角符号与 `\/:*?"<>|` 做归一化。
//!
//! 遍历上限（`TASKS.md` T10 第 3 条）：深度 ≤ 4 层、总条目 ≤ 5000，
//! 避免用户把整个 D 盘加进来时卡住歌词线程。

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use crate::media::Track;

/// 递归深度上限。
const MAX_DEPTH: usize = 4;
/// 单次查找扫描的文件条目上限。
const MAX_ENTRIES: usize = 5000;
/// 歌词文件扩展名（小写）。
const EXT: &str = "lrc";

/// 命中的本地歌词。
#[derive(Debug, Clone)]
pub struct LocalHit {
    pub path: PathBuf,
    /// 日志用：`local:Music/xxx.lrc`
    pub source: String,
}

/// 归一化文件名：小写 + 去掉首尾空白 + 全角转半角 + 非法字符替换成空格。
///
/// 不做 Unicode 正规化（那需要额外依赖）；中文全角字符的 `NFKC` 折叠只覆盖
/// 标点与数字这些**在歌名里高频**的情况。
pub fn normalize_name(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_space = false;
    for c in s.trim().chars() {
        let c = match c {
            // 全角 ASCII（！ 到 ～）→ 半角
            '\u{3000}' => ' ',
            '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
            _ => c,
        };
        // Windows 文件名非法字符 + 常见分隔符，统一成空格
        let c = if matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|') {
            ' '
        } else {
            c
        };
        if c.is_whitespace() {
            if !last_space && !out.is_empty() {
                out.push(' ');
                last_space = true;
            }
        } else {
            for lower in c.to_lowercase() {
                out.push(lower);
            }
            last_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// 由曲目生成文件名候选（已归一化，**不含扩展名**）。
///
/// 顺序即优先级：`歌手 - 歌名` 最具体，`歌名` 最宽松。
pub fn candidates(track: &Track) -> Vec<String> {
    let title = normalize_name(&track.title);
    let artist = normalize_name(&track.artist);
    let mut out: Vec<String> = Vec::with_capacity(3);
    if title.is_empty() {
        return out;
    }
    if !artist.is_empty() {
        out.push(format!("{artist} - {title}"));
        out.push(format!("{title} - {artist}"));
    }
    out.push(title);
    out.dedup();
    out
}

/// 目录清单：**按配置里的顺序**（v2.0.0 起两类目录混排，顺序即优先级）。
///
/// - 只收「存在且是目录」的项，解析后的绝对路径（空路径的下载目录 → `<数据目录>\lyrics`）；
/// - 去重（同一路径只留第一次出现的）；
/// - 不再隐式追加任何默认目录——`<exe>\lyrics` 已废弃（用户 2026-12-11 裁决）。
pub fn search_dirs(dirs: &[crate::config::LyricDir]) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::with_capacity(dirs.len());
    for d in dirs {
        let p = d.resolved();
        if p.as_os_str().is_empty() || !p.is_dir() || out.contains(&p) {
            continue;
        }
        out.push(p);
    }
    out
}

/// 在目录里查曲目对应的 `.lrc`。命中返回第一个。
pub fn find(track: &Track, dirs: &[crate::config::LyricDir]) -> Option<LocalHit> {
    let cands = candidates(track);
    if cands.is_empty() {
        return None;
    }
    for dir in search_dirs(dirs) {
        if let Some(hit) = find_in(&dir, &cands) {
            return Some(hit);
        }
    }
    None
}

/// 在单个目录（递归）里查候选名。
fn find_in(root: &Path, cands: &[String]) -> Option<LocalHit> {
    index_cache().find(root, cands)
}

/// 目录索引缓存：只缓存「归一化文件名 → 路径」，**不缓存歌词正文**。
///
/// 失效策略刻意做得「保守但便宜」：
/// - 命中时逐候选 `path.is_file()` 校验；路径消失/变成目录就重建；
/// - 真 miss 时检查建索引时记录的各层目录 mtime；目录有增删改名就重建；
/// - 只改文件内容不会动目录 mtime，索引继续命中，`read_text` 每次读新内容。
///
/// 这样新增/删除/重命名 `.lrc` 能立即被发现，又不会因为「歌不在这个目录」
/// 而每切一首歌就重新遍历 5000 个文件。
#[derive(Default)]
struct IndexCache {
    entries: Mutex<HashMap<PathBuf, Arc<IndexSnapshot>>>,
}

impl IndexCache {
    fn find(&self, root: &Path, cands: &[String]) -> Option<LocalHit> {
        let cached = self
            .entries
            .lock()
            .ok()
            .and_then(|m| m.get(root).cloned());
        let Some(snapshot) = cached else {
            return self.rebuild(root, cands);
        };

        let (hit, had_candidate_path) = snapshot.lookup(cands);
        if hit.is_some() {
            return hit;
        }
        // 候选键存在但文件已不在：缓存路径失效，必须重建。
        // 候选键完全不存在时，只有目录 mtime 变了才重建；否则这就是一次真 miss。
        if had_candidate_path || !snapshot.unchanged() {
            self.rebuild(root, cands)
        } else {
            None
        }
    }

    fn rebuild(&self, root: &Path, cands: &[String]) -> Option<LocalHit> {
        let snapshot = Arc::new(index_dir(root));
        if let Ok(mut entries) = self.entries.lock() {
            entries.insert(root.to_path_buf(), Arc::clone(&snapshot));
        }
        snapshot.lookup(cands).0
    }

    #[cfg(test)]
    fn cached(&self, root: &Path) -> Option<Arc<IndexSnapshot>> {
        self.entries
            .lock()
            .ok()
            .and_then(|m| m.get(root).cloned())
    }
}

/// 一次目录扫描的结果。`dirs` 是各层目录的 mtime 指纹，用于判断是否值得重建。
struct IndexSnapshot {
    files: HashMap<String, PathBuf>,
    dirs: Vec<(PathBuf, Option<SystemTime>)>,
}

impl IndexSnapshot {
    /// 返回 `(命中, 是否有候选键对应的路径)`。
    /// 第二个值用来区分「文件被删了」和「本来就没有这首歌」。
    fn lookup(&self, cands: &[String]) -> (Option<LocalHit>, bool) {
        let mut had_candidate_path = false;
        for c in cands {
            let Some(path) = self.files.get(c.as_str()) else {
                continue;
            };
            had_candidate_path = true;
            if path.is_file() {
                return (
                    Some(LocalHit {
                        source: format!("local:{}", path.display()),
                        path: path.clone(),
                    }),
                    true,
                );
            }
        }
        (None, had_candidate_path)
    }

    /// 建索引时记录的各层目录，现在是否仍然一致。
    /// 任意一层 mtime 变了、目录消失或拿不到 mtime，都返回 false（触发重建）。
    fn unchanged(&self) -> bool {
        for (dir, expected) in &self.dirs {
            let Some(expected) = expected else {
                return false;
            };
            let Ok(meta) = std::fs::metadata(dir) else {
                return false;
            };
            let Ok(now) = meta.modified() else {
                return false;
            };
            if now != *expected {
                return false;
            }
        }
        true
    }
}

fn index_cache() -> &'static IndexCache {
    static CACHE: OnceLock<IndexCache> = OnceLock::new();
    CACHE.get_or_init(IndexCache::default)
}

/// 建「归一化文件名（不含扩展名） → 路径」索引，并记录各层目录 mtime。
///
/// 后写入的覆盖先写入的：同名文件时**浅层目录优先**（递归顺序保证父目录先入表）。
fn index_dir(root: &Path) -> IndexSnapshot {
    let mut files: HashMap<String, PathBuf> = HashMap::new();
    let mut dirs: Vec<(PathBuf, Option<SystemTime>)> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(root.to_path_buf(), 0)];
    let mut budget = MAX_ENTRIES;

    while let Some((dir, depth)) = stack.pop() {
        if depth > MAX_DEPTH {
            continue;
        }
        let mtime = std::fs::metadata(&dir)
            .and_then(|m| m.modified())
            .ok();
        dirs.push((dir.clone(), mtime));

        let Ok(entries) = std::fs::read_dir(&dir) else {
            // 读不了就把本层标记为「不可信」，下次 miss 强制重建，避免永久缓存空结果。
            if let Some(last) = dirs.last_mut() {
                last.1 = None;
            }
            continue;
        };
        for entry in entries.flatten() {
            if budget == 0 {
                return IndexSnapshot { files, dirs };
            }
            budget -= 1;
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_dir() {
                stack.push((path, depth + 1));
                continue;
            }
            let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
                continue;
            };
            if !ext.eq_ignore_ascii_case(EXT) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let key = normalize_name(stem);
            if key.is_empty() {
                continue;
            }
            // 深度更浅的优先：只在键不存在时插入
            files.entry(key).or_insert(path);
        }
    }
    IndexSnapshot { files, dirs }
}

/// 读一个歌词文件的文本（自动处理 UTF-8 BOM / UTF-16 BOM / GBK 兜底）。
///
/// 国内歌词站大量是 **GBK**，纯 `read_to_string` 会直接失败。
/// 这里不做完整编码探测（那要 +1 个依赖）：UTF-8 失败时按 GBK 近似处理
/// ——用 `String::from_utf8_lossy` 兜底会出乱码，所以改为「按字节丢弃非法序列」，
/// 保证至少能显示可读部分而不是整首空白。
pub fn read_text(path: &Path) -> Option<String> {
    let bytes = std::fs::read(path).ok()?;
    if bytes.is_empty() {
        return None;
    }
    // UTF-16 LE BOM
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&u16s));
    }
    // UTF-16 BE BOM
    if bytes.starts_with(&[0xFE, 0xFF]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&u16s));
    }
    match String::from_utf8(bytes) {
        Ok(s) => Some(s),
        // 非 UTF-8：按 GBK 解码。GBK 与 UTF-8 的字节范围有交集，
        // 这里只求"能读"，不做严格校验。
        Err(e) => {
            let bytes = e.into_bytes();
            Some(decode_gbk(&bytes))
        }
    }
}

/// 极简 GBK 解码：走 `MultiByteToWideChar(936)`。
fn decode_gbk(bytes: &[u8]) -> String {
    use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS};

    if bytes.is_empty() {
        return String::new();
    }
    // SAFETY: 只读 bytes 的 len 个字节；先问长度再分配，两步之间没有 TOCTOU 风险
    // （输入是我们自己持有的不可变切片）。CP_ACP 在本机是 936（简体中文）。
    let need = unsafe { MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None) };
    if need <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut buf = vec![0u16; need as usize];
    // SAFETY: buf 长度为 need，正好是上一步返回的宽字符数。
    let written = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0),
            bytes,
            Some(&mut buf),
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&buf[..written as usize])
    .trim_start_matches('\u{feff}')
    .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(title: &str, artist: &str) -> Track {
        Track {
            title: title.into(),
            artist: artist.into(),
            album: String::new(),
            duration_ms: 200_000,
        }
    }

    #[test]
    fn candidates_are_ordered_most_specific_first() {
        let c = candidates(&track("晴天", "周杰伦"));
        assert_eq!(c, vec!["周杰伦 - 晴天", "晴天 - 周杰伦", "晴天"]);
    }

    #[test]
    fn candidates_without_artist_only_title() {
        let c = candidates(&track("晴天", ""));
        assert_eq!(c, vec!["晴天"]);
    }

    #[test]
    fn candidates_for_empty_title_are_empty() {
        assert!(candidates(&track("   ", "周杰伦")).is_empty());
    }

    #[test]
    fn normalize_is_case_insensitive_and_strips_illegal_chars() {
        assert_eq!(normalize_name("Hello World"), "hello world");
        assert_eq!(normalize_name("A/B:C*D?E"), "a b c d e");
        assert_eq!(normalize_name("  多  空格  "), "多 空格");
        assert_eq!(normalize_name(""), "");
    }

    #[test]
    fn normalize_folds_fullwidth_ascii() {
        // 全角数字与字母
        assert_eq!(normalize_name("ＡＢＣ１２３"), "abc123");
        // 全角空格
        assert_eq!(normalize_name("a\u{3000}b"), "a b");
    }

    #[test]
    fn find_hits_title_and_artist_title_in_temp_dir() {
        let dir = std::env::temp_dir().join("barline_locate_test");
        let _ = std::fs::create_dir_all(&dir);
        let a = dir.join("周杰伦 - 晴天.lrc");
        let b = dir.join("简单爱.lrc");
        let _ = std::fs::write(&a, "[00:01.00]x");
        let _ = std::fs::write(&b, "[00:01.00]y");

        let dirs = vec![crate::config::LyricDir::local(dir.to_string_lossy().to_string())];
        let hit = find(&track("晴天", "周杰伦"), &dirs);
        assert!(hit.is_some(), "artist - title 未命中");
        assert!(hit.map(|h| h.path.ends_with("周杰伦 - 晴天.lrc")).unwrap_or(false));

        let hit = find(&track("简单爱", ""), &dirs);
        assert!(hit.is_some(), "title 未命中");

        let miss = find(&track("不存在的歌", "无名"), &dirs);
        assert!(miss.is_none());

        let _ = std::fs::remove_file(&a);
        let _ = std::fs::remove_file(&b);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn find_is_case_insensitive_on_disk() {
        let dir = std::env::temp_dir().join("barline_locate_case");
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("Hello World.lrc");
        let _ = std::fs::write(&p, "[00:01.00]x");
        let dirs = vec![crate::config::LyricDir::local(dir.to_string_lossy().to_string())];
        assert!(find(&track("hello world", ""), &dirs).is_some());
        let _ = std::fs::remove_file(&p);
        let _ = std::fs::remove_dir(&dir);
    }

    /// v2.0.0：搜索顺序 = 配置顺序；不存在的目录跳过；重复路径只留一份。
    ///
    /// 这条锁的是「顺序即优先级」——G5 的拖拽排序改的就是这个数组。
    #[test]
    fn search_dirs_follows_config_order_and_skips_missing() {
        let a = std::env::temp_dir().join("barline_locate_order_a");
        let b = std::env::temp_dir().join("barline_locate_order_b");
        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
        std::fs::create_dir_all(&a).unwrap();
        std::fs::create_dir_all(&b).unwrap();

        let list = vec![
            crate::config::LyricDir::local(b.to_string_lossy().to_string()),
            crate::config::LyricDir::local(a.join("nope").to_string_lossy().to_string()),
            crate::config::LyricDir::local(a.to_string_lossy().to_string()),
            crate::config::LyricDir::local(b.to_string_lossy().to_string()),
        ];
        let dirs = search_dirs(&list);
        assert_eq!(
            dirs,
            vec![b.clone(), a.clone()],
            "顺序按配置、缺失跳过、重复去掉"
        );

        let _ = std::fs::remove_dir_all(&a);
        let _ = std::fs::remove_dir_all(&b);
    }

    fn cache_test_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "barline_locate_index_{tag}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// 命中时复用同一份索引快照，不能每次切歌都重新遍历目录。
    #[test]
    fn index_cache_reuses_hit_without_rebuild() {
        let dir = cache_test_dir("reuse");
        let file = dir.join("周杰伦 - 晴天.lrc");
        std::fs::write(&file, "[00:01.00]x").unwrap();

        let cache = IndexCache::default();
        let cands = candidates(&track("晴天", "周杰伦"));
        let first = cache.find(&dir, &cands).expect("首次应命中");
        let first_snapshot = cache.cached(&dir).expect("首次应写缓存");
        let second = cache.find(&dir, &cands).expect("第二次应命中");
        let second_snapshot = cache.cached(&dir).expect("第二次应保留缓存");

        assert_eq!(first.path, second.path);
        assert!(
            Arc::ptr_eq(&first_snapshot, &second_snapshot),
            "连续命中不应重建索引"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 真 miss（目录 mtime 没变）不能每次都重建；否则没本地文件的歌照样卡。
    #[test]
    fn index_cache_keeps_true_miss_without_rebuild() {
        let dir = cache_test_dir("miss");
        let cache = IndexCache::default();
        let cands = vec![String::from("不存在的歌")];

        assert!(cache.find(&dir, &cands).is_none());
        let first = cache.cached(&dir).expect("miss 也应缓存空索引");
        assert!(cache.find(&dir, &cands).is_none());
        let second = cache.cached(&dir).expect("miss 后仍应有缓存");
        assert!(
            Arc::ptr_eq(&first, &second),
            "未变化的空目录不应被反复扫描"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 新增文件会改变目录 mtime，下一次 miss 必须重建并命中。
    #[test]
    fn index_cache_sees_new_file_after_directory_change() {
        let dir = cache_test_dir("new_file");
        let cache = IndexCache::default();
        let cands = vec![String::from("新歌")];

        assert!(cache.find(&dir, &cands).is_none());
        let before = cache.cached(&dir).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(dir.join("新歌.lrc"), "[00:01.00]x").unwrap();

        let hit = cache.find(&dir, &cands).expect("新增文件后应命中");
        let after = cache.cached(&dir).unwrap();
        assert!(hit.path.ends_with("新歌.lrc"));
        assert!(
            !Arc::ptr_eq(&before, &after),
            "目录变化后必须换一份新索引"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 缓存里的路径被删除后，不能继续返回一个不存在的文件。
    #[test]
    fn index_cache_rebuilds_when_cached_path_disappears() {
        let dir = cache_test_dir("deleted");
        let file = dir.join("会被删掉.lrc");
        std::fs::write(&file, "[00:01.00]x").unwrap();
        let cache = IndexCache::default();
        let cands = vec![String::from("会被删掉")];

        assert!(cache.find(&dir, &cands).is_some());
        let before = cache.cached(&dir).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::remove_file(&file).unwrap();

        assert!(cache.find(&dir, &cands).is_none());
        let after = cache.cached(&dir).unwrap();
        assert!(
            !Arc::ptr_eq(&before, &after),
            "文件消失后必须重建索引"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 只改文件内容不动目录结构：索引继续命中，但读到的必须是新内容。
    #[test]
    fn index_cache_still_reads_edited_file_content() {
        let dir = cache_test_dir("edited");
        let file = dir.join("手改歌词.lrc");
        std::fs::write(&file, "[00:01.00]旧").unwrap();
        let cache = IndexCache::default();
        let cands = vec![String::from("手改歌词")];

        let first = cache.find(&dir, &cands).expect("首次应命中");
        let before = cache.cached(&dir).unwrap();
        std::fs::write(&file, "[00:01.00]新").unwrap();
        let second = cache.find(&dir, &cands).expect("改内容后仍应命中");
        let after = cache.cached(&dir).unwrap();

        assert_eq!(first.path, second.path);
        assert!(Arc::ptr_eq(&before, &after), "只改内容不应重建目录索引");
        assert_eq!(
            read_text(&second.path).as_deref(),
            Some("[00:01.00]新"),
            "命中索引后必须重新读文件，不能返回旧正文"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// 递归子目录里新增文件也要能被 mtime 指纹发现。
    #[test]
    fn index_cache_sees_new_file_in_nested_directory() {
        let dir = cache_test_dir("nested");
        let sub = dir.join("子目录");
        std::fs::create_dir_all(&sub).unwrap();
        let cache = IndexCache::default();
        let cands = vec![String::from("深处的新歌")];

        assert!(cache.find(&dir, &cands).is_none());
        let before = cache.cached(&dir).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(sub.join("深处的新歌.lrc"), "[00:01.00]x").unwrap();

        let hit = cache.find(&dir, &cands).expect("子目录新增文件后应命中");
        let after = cache.cached(&dir).unwrap();
        assert!(hit.path.ends_with("深处的新歌.lrc"));
        assert!(!Arc::ptr_eq(&before, &after), "子目录变化也必须刷新索引");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// v2.0.0：默认下载目录（空路径）解析到 `<数据目录>\lyrics`，不写死盘符。
    #[test]
    fn default_download_dir_resolves_under_data_dir() {
        let d = crate::config::LyricDir::download_default();
        assert_eq!(d.resolved(), crate::platform::download_dir());
        assert_eq!(
            d.resolved().file_name().map(|n| n.to_string_lossy().to_string()),
            Some(String::from("lyrics")),
            "下载目录必须叫 lyrics"
        );
    }

    #[test]
    fn read_text_handles_utf8_and_utf16_bom() {        let dir = std::env::temp_dir().join("barline_read_test");
        let _ = std::fs::create_dir_all(&dir);

        let utf8 = dir.join("u8.lrc");
        let _ = std::fs::write(&utf8, "[00:01.00]你好");
        assert_eq!(read_text(&utf8).as_deref(), Some("[00:01.00]你好"));

        let utf16 = dir.join("u16.lrc");
        let mut bytes = vec![0xFF, 0xFE];
        for u in "[00:01.00]你好".encode_utf16() {
            bytes.extend_from_slice(&u.to_le_bytes());
        }
        let _ = std::fs::write(&utf16, &bytes);
        assert_eq!(read_text(&utf16).as_deref(), Some("[00:01.00]你好"));

        let _ = std::fs::remove_file(&utf8);
        let _ = std::fs::remove_file(&utf16);
        let _ = std::fs::remove_dir(&dir);
    }
}
