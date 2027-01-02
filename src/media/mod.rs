//! 媒体层：数据模型 + 媒体线程入口。
//!
//! 数据模型（`Track` / `NowPlaying` / `MediaSessionInfo` / `CoverImage` / `Rgb`）是
//! **跨模块契约**，逐字段照抄 `ARCHITECTURE.md` §7.1，不得改名改类型。

pub mod appid;
pub mod appname;
pub mod blacklist;
pub mod cover;
pub mod launch;
pub mod shellapps;
pub mod smtc;
pub mod wasapi;

/// 完全没有任何身份信息（空 AUMID、空映像名）时的唯一占位名。
/// 只要拿到进程名，显示名必须走 [`appname`] 的运行时解析，不再使用静态对照表。
pub const UNKNOWN_APP_NAME: &str = "未知播放器";

use std::sync::mpsc::{SendError, Sender};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::Instant;

use crate::event::{AppEvent, MediaCommand};
use crate::platform::wake::EventSink;

/// 毫秒。全项目时间统一用 i64 毫秒，禁止混用秒 / f32。
pub type Ms = i64;

/// 曲目代次。单调递增，用于丢弃过期的歌词 / 封面异步结果。
pub type TrackId = u64;

/// 播放状态。`NoSession` 时小组件应完全隐藏（M2 起生效，M1 恒显）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    NoSession,
    Paused,
    Playing,
    /// WASAPI 兜底：正在出声（无曲目元数据，极简条显示「正在播放 + 应用名」）
    Fallback,
    /// WASAPI 兜底：已停止出声但音频会话仍在（暂停粘性：停在兜底条上显示暂停态）
    FallbackPaused,
}

impl PlaybackState {
    /// 日志友好名。
    pub fn as_str(self) -> &'static str {
        match self {
            PlaybackState::NoSession => "NoSession",
            PlaybackState::Paused => "Paused",
            PlaybackState::Playing => "Playing",
            PlaybackState::Fallback => "Fallback",
            PlaybackState::FallbackPaused => "FallbackPaused",
        }
    }

    /// 是否是 WASAPI 兜底态（正在出声或暂停粘性）。
    pub fn is_fallback(self) -> bool {
        matches!(
            self,
            PlaybackState::Fallback | PlaybackState::FallbackPaused
        )
    }
}

/// 元数据来源。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaSource {
    #[default]
    None,
    Smtc,
    Wasapi,
}

/// 曲目元数据。同时作为歌词缓存 key。
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub album: String,
    /// 总时长；0 表示播放器未上报
    pub duration_ms: Ms,
}

impl Track {
    /// 缓存键：时长按 3 秒粒度取整，避免不同播放器上报 ±1s 造成缓存击穿。
    pub fn key(&self) -> String {
        format!(
            "{}|{}|{}|{}",
            self.title.trim().to_lowercase(),
            self.artist.trim().to_lowercase(),
            self.album.trim().to_lowercase(),
            self.duration_ms / 3000
        )
    }

    pub fn is_empty(&self) -> bool {
        self.title.is_empty()
    }
}

/// 会话来源信息（用于「来自网易云音乐」与点击封面激活）。
#[derive(Debug, Clone, Default)]
pub struct MediaSessionInfo {
    /// SMTC 的 SourceAppUserModelId，例如 "CloudMusic.exe"
    pub aumid: String,
    /// 运行时解析出的应用显示名（appname：exe 版本信息 / 父进程宿主 / 映像名）
    pub app_name: String,
    /// 进程 id（WASAPI 兜底时必填；SMTC 时由 aumid 反查，可能为 0）
    pub process_id: u32,
    /// 进程名，例如 "cloudmusic.exe"（小写）
    pub process_name: String,
    pub source: MediaSource,
}

/// 封面位图（预乘 alpha 的 BGRA，行紧密排列）。
#[derive(Debug, Clone)]
pub struct CoverImage {
    pub width: u32,
    pub height: u32,
    /// len == width * height * 4，预乘 alpha，BGRA 顺序
    pub bgra: Vec<u8>,
    /// 从封面提取的主色（用于进度条与悬停背景）
    pub dominant: Rgb,
    /// 原始缩略图字节的 FNV-1a 64 指纹：同一首歌里播放器晚一步换封面时，
    /// 渲染位图缓存与帧指纹靠它区分新旧图（不能只看 track_id）。
    pub fingerprint: u64,
}

/// 24 位颜色。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Rgb {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// 系统强调色兜底值（Win11 默认蓝）。
    pub const SYSTEM_ACCENT_FALLBACK: Rgb = Rgb::new(0x00, 0x78, 0xD4);
}

/// 小组件渲染所需的完整「当前播放」快照。UI 线程只读它，不再访问 COM。
#[derive(Debug, Clone)]
pub struct NowPlaying {
    pub track_id: TrackId,
    /// Fallback 态为 None
    pub track: Option<Track>,
    pub session: MediaSessionInfo,
    pub state: PlaybackState,
    /// 采样时刻的播放位置
    pub position_ms: Ms,
    /// 采样时刻（单调时钟），用于 UI 线程线性外推
    pub position_at: Instant,
    pub can_prev: bool,
    pub can_next: bool,
    pub can_seek: bool,
    // v1.1.16：can_shuffle/can_repeat/shuffle/repeat 已随右键菜单两项删除
    pub cover: Option<Arc<CoverImage>>,
}

impl Default for NowPlaying {
    fn default() -> Self {
        Self {
            track_id: 0,
            track: None,
            session: MediaSessionInfo::default(),
            state: PlaybackState::NoSession,
            position_ms: 0,
            position_at: Instant::now(),
            can_prev: false,
            can_next: false,
            can_seek: false,
            cover: None,
        }
    }
}

impl NowPlaying {
    /// UI 线程使用：按单调时钟外推到「此刻」的播放位置。
    /// 暂停 / 兜底态直接返回采样值，保证扫光停住（PRD P0-09）。
    pub fn position_now(&self) -> Ms {
        if self.state != PlaybackState::Playing {
            return self.position_ms;
        }
        let dur = self.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        let elapsed = self.position_at.elapsed().as_millis() as Ms;
        let p = self.position_ms + elapsed;
        if dur > 0 {
            p.min(dur)
        } else {
            p
        }
    }

    /// 标题（无会话时给占位文案）。渲染热路径调用，避免每帧 `format!`。
    pub fn title_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        match self.track.as_ref() {
            Some(t) if !t.title.is_empty() => t.title.as_str(),
            _ => fallback,
        }
    }

    /// 歌手。
    pub fn artist_or<'a>(&'a self, fallback: &'a str) -> &'a str {
        match self.track.as_ref() {
            Some(t) if !t.artist.is_empty() => t.artist.as_str(),
            _ => fallback,
        }
    }
}

/// 「SMTC 会话 ↔ 音频会话」匹配判定（v1.1.15 问题 6/7 共用）。
///
/// `image_name` 是音频会话所在进程的可执行文件名（小写）；`want_process` /
/// `want_aumid` 来自 SMTC 会话（`want_process` 已由运行时身份解析得到真实映像名）。
/// 匹配键就是**原始映像名 / AUMID 字符串本身**（双向 contains）；不查任何静态表。
pub fn session_matches(image_name: &str, want_process: &str, want_aumid: &str) -> bool {
    let name = image_name.trim().to_ascii_lowercase();
    if name.is_empty() {
        return false;
    }
    for raw in [want_process, want_aumid] {
        let key = raw.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        if name.contains(&key) || key.contains(&name) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod match_tests {
    use super::*;

    /// 原始进程名 / AUMID 字符串双向包含匹配；大小写不敏感；空键不命中。
    #[test]
    fn session_matches_process_and_aumid() {
        // 直查进程名
        assert!(session_matches("cloudmusic.exe", "cloudmusic.exe", ""));
        assert!(session_matches("CloudMusic.exe", "CLOUDMUSIC.EXE", ""), "大小写不敏感");
        // 运行时身份解析拿到的真实进程名（如 Edge → msedge.exe）直接命中
        assert!(session_matches("msedge.exe", "msedge.exe", "MSEdge"));
        assert!(session_matches("sodamusic.exe", "sodamusic.exe", "汽水音乐"));
        // AUMID 本身就带 exe 名时也能兜底命中
        assert!(session_matches("cloudmusic.exe", "", "CloudMusic.exe"));
        assert!(session_matches("foobar2000.exe", "foobar2000.exe", ""));
        // 不相关进程不能命中
        assert!(!session_matches("chrome.exe", "", "MSEdge"));
        assert!(!session_matches("chrome.exe", "", ""));
        assert!(!session_matches("", "cloudmusic.exe", ""), "空进程名不匹配");
    }
}

/// 被拉黑的会话信息（v1.9.0 / G7）。媒体线程 → UI 线程，**只**用于托盘菜单
/// 文案与置灰（`App.ignored`），不得据此恢复任何渲染/歌词/播控。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgnoredSessionInfo {
    pub process_name: String,
    pub aumid: String,
    /// 运行时解析的显示名（appname）；空身份时为「未知播放器」
    pub app_name: String,
}

/// 一次枚举的完整快照（v1.9.0 / G7，`docs/ARCH-G7-黑名单.md` §5.1 / §6.1）。
#[derive(Debug, Clone)]
pub struct MediaAppsSnapshot {
    pub apps: Vec<smtc::MediaAppEntry>,
    /// epoch 毫秒；JS 用 `new Date(at_ms)` 格式化 HH:MM
    pub at_ms: u64,
    /// `(aumid, process)` 本轮新学到的真实名 → UI 线程负责落盘
    /// （媒体线程已先写进 `MediaIndex` 内存副本，见 ARCH-G7 §5.6 三段式）。
    pub learned: Vec<(String, String)>,
    /// 是否因超上限/超预算被截断（前端可提示"结果可能不完整"）
    pub over_budget: bool,
}

/// 媒体线程门面：持有命令发送端与 join 句柄。
pub struct MediaService {
    tx: Sender<MediaCommand>,
    handle: Option<JoinHandle<()>>,
}

impl MediaService {
    /// 启动媒体线程（MTA）。失败（线程创建失败）返回 `None`，不影响小组件运行。
    ///
    /// `index` 是 UI 线程与媒体线程共享的黑名单/真实名索引（G7）：
    /// 由 `App::bootstrap` 从 `Config.media` 构建并注入。
    pub fn spawn(sink: EventSink<AppEvent>, index: Arc<blacklist::MediaIndex>) -> Option<Self> {
        let (tx, rx) = std::sync::mpsc::channel::<MediaCommand>();
        let spawned = std::thread::Builder::new()
            .name(String::from("barline-media"))
            .stack_size(512 * 1024)
            .spawn(move || smtc::run(sink, rx, index));

        match spawned {
            Ok(handle) => Some(Self {
                tx,
                handle: Some(handle),
            }),
            Err(e) => {
                crate::log_err!("媒体线程创建失败：{e}");
                None
            }
        }
    }

    /// 投递一条命令。**返回是否送达**（v1.11.0 / D5）。
    ///
    /// 线程已退出时返回 `false`——调用方据此复位界面。此前这里静默吞掉失败，
    /// 于是设置页点「刷新」枚举后按钮会永久置灰（页面只等 `mediaApps` 解灰，
    /// 而枚举请求早就死在半路了）。
    pub fn send(&self, cmd: MediaCommand) -> bool {
        match self.tx.send(cmd) {
            Ok(()) => true,
            Err(SendError(_)) => {
                crate::log_warn!("媒体线程已退出，命令被丢弃");
                false
            }
        }
    }

    /// 通知媒体线程退出并等待它结束（最多 2s，避免拖住关机）。
    pub fn shutdown(&mut self) {
        let _ = self.tx.send(MediaCommand::Quit);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for MediaService {
    fn drop(&mut self) {
        self.shutdown();
    }
}
