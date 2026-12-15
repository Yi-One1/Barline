//! 配置持久化（`ARCHITECTURE.md` §7.5 / §14.1）。
//!
//! - 路径：`<exe 同级>\config.json`（v2.0.0 起；exe 目录不可写时回退
//!   `%LOCALAPPDATA%\Barline\config.json`）。**无论数据目录迁到哪里，config.json
//!   都不跟着走**——它必须能在「读到配置之前」被找到（自举），且改错数据目录
//!   不能把设置一起弄丢。
//! - 格式：单行压缩 JSON（约 2 KB）
//! - 读：不存在 → 默认值并写盘；解析失败 → 备份为 `config.bad.<ts>.json`，用默认值并写盘
//! - 写：先写 `config.json.tmp`，再 `rename` 覆盖（Windows 上 Rust 的 `fs::rename`
//!   内部就是 `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`，原子替换，断电不损坏）

pub mod autostart;
pub mod defaults;

use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::render::theme::BackgroundMode;

/// 音量作用域。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeScope {
    #[default]
    System,
    CurrentPlayer,
}

/// 媒体源筛选方式（v1.13.0）。
///
/// **一次只有一种生效**：切到哪一档，就只有那一份名单参与判定，另一份原样保留
/// （切回来还在），但完全不参与过滤。这是用户 2026-11-13 拍板的形态——
/// 「切换控件 + 不同时出现」，目的是让「我现在在用哪种规则」变成界面上的一眼可见。
///
/// 由此**互斥被取消**：同一应用允许同时出现在两份名单里（比如黑名单里留着它、
/// 白名单里也留一份），因为两者永不同时生效，不存在语义矛盾。
/// `Config::load` 不再剔除冲突项，写入路径也不再返回 `Conflict`。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FilterMode {
    /// 黑名单模式（默认，向后兼容 v1.11.0 及更早）：名单内的应用被排除，
    /// 名单为空 = 谁都不排除。
    #[default]
    Blacklist,
    /// 白名单模式：**只**接管名单内的应用；名单为空 = 一个都不接管（v1.22.0 起）。
    ///
    /// 注意「空黑名单」仍是放行全部，两档语义从此不同；切换本身可能让小组件
    /// 立刻进入空态，这是白名单语义的直接结果，不算异常。
    Whitelist,
}

impl FilterMode {
    /// 配置里的字符串（与 serde 的 `snake_case` 表示一致）。
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Blacklist => "blacklist",
            Self::Whitelist => "whitelist",
        }
    }

    /// 从设置页传来的字符串解析。**脏值一律返回 `None`**（调用方原样丢弃），
    /// 不猜、不 fallback——否则手滑写个 `"white"` 会静默变成黑名单模式，
    /// 用户看到的现象是「切了没反应」。
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim() {
            "blacklist" => Some(Self::Blacklist),
            "whitelist" => Some(Self::Whitelist),
            _ => None,
        }
    }
}

/// 界面语言（含 `System`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LangSerde {
    #[default]
    System,
    Zh,
    En,
}

/// 一组热键绑定。`modifiers` 使用 `MOD_*` 位；`vk` 为虚拟键码；
/// 两者都为 0 表示未绑定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub modifiers: u32,
    pub vk: u32,
}

impl HotkeyBinding {
    pub fn is_bound(&self) -> bool {
        self.vk != 0
    }
}

/// 外观。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    /// 悬停背景模式（v1.1.12：默认档；`background_mode` 字段名沿用旧配置）
    pub background_mode: BackgroundMode,
    /// 常规（不悬停）背景模式：默认透明 = 沿用 v1.1.11 前的行为
    pub idle_mode: BackgroundMode,
    /// 悬停半透明的不透明度百分比（1..=100，默认 70 = 原 0xB3）
    pub hover_alpha: u8,
    /// 常规半透明的不透明度百分比（1..=100，默认 50）
    pub idle_alpha: u8,
    /// 显示显示器：0 = 主显示器，否则为显示器序号
    pub monitor_index: u32,
}

/// 设置窗口主题（v1.16.0 / G2）。
///
/// **只作用于设置窗口本身**：任务栏小组件的外观 / 行为保持原样。
/// `Custom` 固定浅色底 + 用户挑选的强调色（与参考项目 BarWright 语义一致）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiTheme {
    #[default]
    Follow,
    Light,
    Dark,
    Custom,
}

impl UiTheme {
    /// 实际是否使用深色：`Follow` 读系统应用明暗；`Custom` 固定浅色底。
    pub fn is_dark(self) -> bool {
        match self {
            Self::Follow => crate::platform::system_app_theme_dark(),
            Self::Dark => true,
            Self::Light | Self::Custom => false,
        }
    }
}

/// 自定义主题的强调色（仅 `UiTheme::Custom` 生效）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UiAccent {
    #[default]
    Orange,
    Pink,
    Green,
    Blue,
    Purple,
}

/// 设置窗口外观（v1.16.0 / G2）。
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct UiConfig {
    pub theme: UiTheme,
    pub accent: UiAccent,
}

/// 歌词目录类型（v2.0.0）。
///
/// 两类目录的**权限完全不同**，这是本轮的核心约束：
/// - [`LyricDirKind::Local`]：用户自己的歌词目录，程序**只读**——绝不写入、
///   绝不落盘、绝不删改（历史版本曾把下载的歌词写进这里，v2.0.0 已迁移走）；
/// - [`LyricDirKind::Download`]：本软件下载的歌词落盘处，**全局唯一**。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricDirKind {
    /// 用户自己的目录：只读
    #[default]
    Local,
    /// 本软件下载的歌词落盘处：唯一
    Download,
}

/// 一条歌词目录（v2.0.0）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LyricDir {
    /// 绝对路径；**空串 = 默认位置**（只对 `Download` 有意义）：
    /// 解析为 `<数据目录>\lyrics`，这样用户改数据目录时下载目录自动跟着走，
    /// 也不会把某个盘符写死进配置。
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub kind: LyricDirKind,
}

impl LyricDir {
    /// 用户本地目录。
    pub fn local(path: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            kind: LyricDirKind::Local,
        }
    }

    /// 默认下载目录（空路径 = 跟随数据目录）。
    pub fn download_default() -> Self {
        Self {
            path: String::new(),
            kind: LyricDirKind::Download,
        }
    }

    /// 解析成绝对路径。空路径的下载目录 → [`crate::platform::download_dir`]。
    ///
    /// 注意：**只有下载目录允许空路径**；本地目录的空路径在归一化阶段就被丢掉了。
    pub fn resolved(&self) -> PathBuf {
        let raw = self.path.trim();
        if self.kind == LyricDirKind::Download && raw.is_empty() {
            return crate::platform::download_dir();
        }
        PathBuf::from(raw)
    }
}

/// 歌词。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsConfig {
    pub enabled: bool,
    pub karaoke_sweep: bool,
    pub online_enabled: bool,
    /// 歌词目录（v2.0.0）：**顺序 = 搜索优先级**（v2.0.0 G5 起可拖动排序）。
    /// 归一化保证：至少一个 `download`、且只有一个。
    pub dirs: Vec<LyricDir>,
    /// 在线歌词落盘（v1.7.0）：命中在线歌词后保存到**下载目录**。只新建、绝不覆盖。默认开。
    pub write_back: bool,
    /// 歌词查询顺序（v1.8.0）：
    /// - `false`（默认）= 磁盘缓存优先 → `内存 → 磁盘缓存 → 本地 → 负缓存 → 在线`
    ///   （= v1.7.0 现状：省时优先，重启也命中）；
    /// - `true` = 本地歌词文件优先 → `本地 → 内存 → 磁盘缓存 → 负缓存 → 在线`
    ///   （手改 `.lrc` **立刻**生效，含正在播放的那一首；代价是每次切歌多一次目录遍历）。
    ///
    /// 它管的是「本地文件层 vs 缓存层」的先后，与 `dirs` 的目录间顺序是两件事。
    /// 缺省走容器级 `#[serde(default)]` 兜底 → 旧 `config.json` 删掉该行落到 `false`。
    pub local_first: bool,
    /// **v1.x 兼容字段**：只在反序列化时接收 `local_dirs`，迁移后不再写出。
    /// 别在新代码里用它——搜索/落盘一律走 [`Self::dirs`]。
    #[serde(rename = "local_dirs", default, skip_serializing)]
    pub legacy_local_dirs: Vec<String>,
    /// v2.0.0 一次性迁移标记：老版本写进 `local_dirs[0]\Barline` 的歌词是否已搬走。
    /// 迁移只在 `storage::init_from_config` 里做一次，靠它保证不会二次搬运用户文件。
    pub legacy_writeback_migrated: bool,
}

impl LyricsConfig {
    /// 下载目录（归一化后必然存在）。
    pub fn download(&self) -> Option<&LyricDir> {
        self.dirs.iter().find(|d| d.kind == LyricDirKind::Download)
    }

    /// 搜索顺序（解析后的绝对路径，按列表顺序）。
    ///
    /// **不做存在性过滤**——那是 `locate` 的职责（它要按「目录不存在就跳过」处理）。
    pub fn search_paths(&self) -> Vec<PathBuf> {
        self.dirs.iter().map(LyricDir::resolved).collect()
    }

    /// v2.0.0：把 v1.x 的 `local_dirs` 升成双类型 `dirs`。返回是否改动（调用方要落盘）。
    ///
    /// 迁移规则：老条目按原顺序变成本地目录，**插在下载目录之前**
    /// （用户手放的 `.lrc` 优先于程序下载的，与 v1.x「用户目录 → 默认目录」一致）。
    ///
    /// 注意 `dirs` 的容器级 `#[serde(default)]`：旧 JSON 没有 `dirs` 时它已经被填成
    /// 「一条默认下载目录」，所以这里不能简单 `push` 到末尾，否则顺序会反。
    pub fn migrate_dirs(&mut self) -> bool {
        let mut changed = false;
        if !self.legacy_local_dirs.is_empty() {
            let legacy = std::mem::take(&mut self.legacy_local_dirs);
            let mut locals: Vec<LyricDir> = Vec::with_capacity(legacy.len());
            for raw in legacy {
                let p = raw.trim().to_string();
                if p.is_empty()
                    || self.dirs.iter().any(|d| d.path.eq_ignore_ascii_case(&p))
                    || locals.iter().any(|d| d.path.eq_ignore_ascii_case(&p))
                {
                    continue;
                }
                locals.push(LyricDir::local(p));
            }
            let at = self
                .dirs
                .iter()
                .position(|d| d.kind == LyricDirKind::Download)
                .unwrap_or(self.dirs.len());
            self.dirs.splice(at..at, locals);
            changed = true;
        }
        changed | self.normalize_dirs()
    }

    /// 归一化：丢空路径、去重、保证「有且只有一个下载目录」。幂等。
    ///
    /// 手改 json 也安全：多余的下载目录**降级为本地目录**（不丢路径，只是程序
    /// 不再往里写）；一个都没有就补一个默认的。
    pub fn normalize_dirs(&mut self) -> bool {
        let before = self.dirs.clone();
        let mut out: Vec<LyricDir> = Vec::with_capacity(self.dirs.len() + 1);
        let mut has_download = false;
        for d in std::mem::take(&mut self.dirs) {
            let path = d.path.trim().to_string();
            // 本地目录的空路径没有意义；下载目录的空路径 = 默认位置
            if path.is_empty() && d.kind != LyricDirKind::Download {
                continue;
            }
            if out.iter().any(|x| x.path.eq_ignore_ascii_case(&path)) {
                continue;
            }
            if d.kind == LyricDirKind::Download {
                if has_download {
                    out.push(LyricDir::local(path));
                    continue;
                }
                has_download = true;
            }
            out.push(LyricDir {
                path,
                kind: d.kind,
            });
        }
        if !has_download {
            out.push(LyricDir::download_default());
        }
        self.dirs = out;
        self.dirs != before
    }

    /// v2.0.0（G5）：按给定路径顺序重排目录。`order` 是**解析后的绝对路径**数组
    /// （设置页下发的就是它显示的那一列，前端不自己拼路径）。
    ///
    /// 规则：
    /// - 只认当前存在、且解析后路径能对上的条目（Windows 大小写不敏感）；
    /// - `order` 里没提到的目录**保持原有相对顺序追加在末尾**，一个都不丢；
    /// - 未知路径、空串、重复出现的路径直接忽略；
    /// - 最后仍走 [`Self::normalize_dirs`] 兜底（有且只有一个下载目录）。
    ///
    /// 返回是否真的改动了顺序/结构（调用方据此决定落盘与回推页面）。
    pub fn reorder_dirs(&mut self, order: &[String]) -> bool {
        if order.is_empty() {
            return false;
        }
        let before = self.dirs.clone();
        let mut rest = std::mem::take(&mut self.dirs);
        let mut out: Vec<LyricDir> = Vec::with_capacity(rest.len());
        for raw in order {
            let key = raw.trim();
            if key.is_empty() {
                continue;
            }
            let hit = rest.iter().position(|d| {
                d.resolved()
                    .to_string_lossy()
                    .eq_ignore_ascii_case(key)
            });
            if let Some(pos) = hit {
                out.push(rest.remove(pos));
            }
        }
        // 没被点名的目录按原相对顺序补在末尾——宁可丢顺序，不能丢目录
        out.extend(rest);
        self.dirs = out;
        let reordered = self.dirs != before;
        reordered | self.normalize_dirs()
    }
}

/// 音量。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeConfig {
    pub wheel_enabled: bool,
    pub scope: VolumeScope,
    /// 每格步进：0.01 / 0.02 / 0.05 / 0.1（v1.1.10 问题 5）。
    ///
    /// **序列化按 0.01 粒度取整**——serde_json 序列化 f32 会先拓宽成 f64
    /// （`0.05f32` → `0.05000000074505806`），设置页 JS 用 `String(value)`
    /// 匹配下拉选项 `"0.05"` 永不相等 → 「每次步进」一直显示空白。
    /// 取整后设置页与 config.json 里都存干净值；内存里的 f32 不动。
    #[serde(serialize_with = "serialize_step_percent")]
    pub step: f32,
}

/// `volume.step` 序列化钩子：按 0.01 粒度取整（v1.1.10 问题 5）。
///
/// `(0.05f32 as f64 * 100.0).round() / 100.0` = `0.05f64`，ryu 最短表示
/// 正好是 `0.05`；0.01 / 0.02 / 0.1 同理。步进值只来自设置页下拉
/// （0.01/0.02/0.05/0.1）或桥接层 clamp(0.01, 0.2)，取整到两位百分数
/// 不会丢失合法输入。
fn serialize_step_percent<S: serde::Serializer>(v: &f32, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_f64(((*v as f64) * 100.0).round() / 100.0)
}

/// 热键（5 组，v1.19.0 起「显示 / 隐藏小组件」随需求 13 一并删除）。全部字段都是
/// `Copy`，整体也 `Copy`——注册时要同时借用 `config.hotkeys` 与 `&mut app.hotkeys`，
/// 值语义最省事。
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub enabled: bool,
    /// 默认值版本（0 = 旧 `Ctrl+Alt+*`）。见 `defaults::HOTKEYS_VERSION`
    #[serde(default)]
    pub hotkeys_version: u32,
    /// 「快捷键被占用」气泡是否已经提示过（只提示一次）
    #[serde(default)]
    pub conflict_notified: bool,
    pub play_pause: HotkeyBinding,
    pub prev: HotkeyBinding,
    pub next: HotkeyBinding,
    pub toggle_lyrics: HotkeyBinding,
    pub mute: HotkeyBinding,
}

/// 通用。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub autostart: bool,
    /// **开机自启时最小化启动**（v1.19.0 / G4 需求 12，默认开）。
    ///
    /// 只对**自启拉起**（命令行带 `--autostart`，见 `config::autostart::AUTOSTART_ARG`）生效；
    /// 用户手动启动时这个开关不起作用（手动启动本来就不会自弹窗口）。
    pub start_minimized: bool,
    /// **关闭设置窗口时做什么**（本轮 G3）：隐藏到托盘 / 退出程序。
    ///
    /// 默认 `HideToTray`（保持旧行为：销毁设置窗口、释放 WebView2，进程留在托盘）。
    /// `Quit` = 连托盘与小组件一起退出；切换成 `Quit` 由前端先弹二次确认。
    pub close_action: CloseAction,
    pub language: LangSerde,
    /// 左键单击托盘图标要做什么。
    ///
    /// 默认「无操作」：托盘单击通常留给用户做别的事，避免误触弹窗。
    pub tray_single_click: ClickAction,
    /// 左键双击托盘图标要做什么。
    ///
    /// 默认「打开软件界面」：打开后停在上次关闭窗口时停留的页面；
    /// 进程重启后没有历史页面，落回主界面。
    pub tray_double_click: ClickAction,
    /// 左键双击小组件（空白 / 信息区 / 歌词区）要做什么。
    ///
    /// 默认「打开软件界面」；页面的记忆规则与托盘双击相同。
    /// **不覆盖**任何控件：三个播控键、封面、进度条的双击语义完全不变
    /// （见 `docs/ARCHITECTURE.md` §G8-③）——小组件空白区的判定就是 `hit_test`
    /// 返回 [`HitTarget::None`](crate::ui::hit::HitTarget::None)。
    #[serde(alias = "double_click", alias = "double_click_open_settings")]
    pub widget_double_click: ClickAction,
}

/// 「点击后做什么」的两种行为（托盘左右键与小组件双击共用）。
///
/// 序列化成短字符串（`"none"` / `"open_app"`），设置页分段控件直接用它当
/// `data-value`。旧配置里的 `"open_main"` / `"open_settings"` 都迁移为
/// `"open_app"`——现在统一按「打开软件界面并恢复上次页面」处理。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClickAction {
    #[default]
    None,
    OpenApp,
}

impl ClickAction {
    /// 稳定字符串：配置路径 / 设置页 `data-value` / 日志共用。
    pub fn as_str(self) -> &'static str {
        match self {
            ClickAction::None => "none",
            ClickAction::OpenApp => "open_app",
        }
    }

    /// 字符串 → 行为。脏值返回 `None`（**不 panic、不静默落到默认**）。
    ///
    /// `open_main` / `open_settings` 是 v2.5.x 及更早的旧档位，读取时统一
    /// 归并为 `open_app`；新写入只接受 `none` / `open_app`。
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "none" => ClickAction::None,
            "open_app" | "open_main" | "open_settings" => ClickAction::OpenApp,
            _ => return None,
        })
    }
}

impl Serialize for ClickAction {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}

/// 同时接受 `bool`（v1.10.0–v1.18.0 旧字段）与字符串。
impl<'de> Deserialize<'de> for ClickAction {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl serde::de::Visitor<'_> for V {
            type Value = ClickAction;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("bool（旧配置）或 none / open_app")
            }

            fn visit_bool<E: serde::de::Error>(self, v: bool) -> Result<Self::Value, E> {
                Ok(if v {
                    ClickAction::OpenApp
                } else {
                    ClickAction::None
                })
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                ClickAction::parse(v).ok_or_else(|| {
                    E::custom(format!("未知的点击行为：{v:?}（只接受 none / open_app）"))
                })
            }
        }
        d.deserialize_any(V)
    }
}

/// 「关闭窗口时」的行为（本轮 G3）。
///
/// 序列化为稳定短字符串（`"hide"` / `"quit"`）：配置文件与设置页分段控件的
/// `data-value` 共用一套 key；前端在提交 `quit` 前必须先弹应用内二次确认。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CloseAction {
    /// 关闭设置窗口 = 销毁窗口、进程留在托盘（默认，也是 v1.22.0 之前的唯一行为）。
    #[default]
    #[serde(rename = "hide")]
    HideToTray,
    /// 关闭设置窗口 = 退出整个程序（托盘与小组件一起退出）。
    #[serde(rename = "quit")]
    Quit,
}

impl CloseAction {
    /// 稳定字符串：配置 / 设置页 `data-value` / 日志共用。
    pub fn as_str(self) -> &'static str {
        match self {
            CloseAction::HideToTray => "hide",
            CloseAction::Quit => "quit",
        }
    }

    /// 字符串 → 行为。脏值返回 `None`（**不 panic、不静默落到默认**）。
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "hide" => CloseAction::HideToTray,
            "quit" => CloseAction::Quit,
            _ => return None,
        })
    }
}

/// 存储配置（v1.1.5 问题 3；v1.1.6 净搬 + A→B 切换）。
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct StorageConfig {
    /// 自定义数据目录（绝对路径推荐；空 = 默认 `<exe 同级>\data`，exe 目录
    /// 不可写时回退 `%LOCALAPPDATA%\Barline`）。
    /// `config.json` 本身不受影响，永远留在 `%LOCALAPPDATA%\Barline`；缓存/日志
    /// 在下次启动时自动净搬过去（`storage::init_from_config`）。
    pub data_dir: String,
    /// 上次启动**实际生效**的数据目录（启动后由程序写回并落盘）。
    /// 迁移源以它为准——支持「自定义 A 切换到 B」时把 A 的数据搬去 B。
    /// 空 = 老默认位置 `%LOCALAPPDATA%\Barline`（v1.18.0 及更早）。
    pub active_data_dir: String,
    /// 用户在设置页选择的数据目录迁移选项：下次启动是否把旧目录文件
    /// 迁到新目录（弹窗询问后写入，启动执行后复位）。
    pub pending_migrate: bool,
    /// 用户在设置页选择的数据目录删除选项：下次启动迁移/腾空后是否删除
    /// 原目录里的文件（弹窗询问后写入，启动执行后复位；config.json 永远豁免）。
    pub pending_delete_old: bool,
}

/// 媒体源过滤（v1.9.0 / G7，U1=B，`docs/ARCH-G7-黑名单.md` §3.1）。
///
/// 两个字段都只存**归一化后**的值。
/// * `blacklist` 是**用户资产**（顺序有意义：首次添加顺序，不排序）；
/// * `app_names` 是**实测缓存**（顺序无意义，用 `BTreeMap` 保证 JSON 输出稳定，
///   否则 `HashMap` 的随机迭代顺序会让 `config.json` 每次保存都字节级变化）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaConfig {
    /// **媒体筛选总开关**（v1.21.0 / G2）。`false` = 彻底不做筛选（所有应用都接管），
    /// 两份名单原样保留；只有 `true` 才按 `mode` 判定。
    ///
    /// 默认 `false`（新装即关闭）。老配置的 JSON 里没有这个字段时，
    /// `Config::load` 会在「任一名单非空」的情况下一次性回填为 `true`
    /// （= 有名单就视为已启用），避免升级后用户原有筛选突然失效；回填后立即落盘，
    /// 之后用户主动关掉就是关掉，不会被再次打开。
    pub enabled: bool,
    /// **当前生效的筛选方式**（v1.13.0）。默认 `Blacklist`——老配置没有这个字段时
    /// 反序列化即为黑名单模式，行为与 v1.12.0 及更早逐字节一致（无迁移、无破坏）。
    pub mode: FilterMode,
    /// 黑名单。上限 `limits::BLACKLIST_MAX_ENTRIES`，单条 ≤ `limits::BLACKLIST_MAX_LEN`。
    /// **只清这个表不清 `app_names`**（缓存是实测事实，与用户意图无关）。
    ///
    /// 只在 `mode == Blacklist` 时参与判定；切到白名单模式后原样保留但不生效。
    pub blacklist: Vec<String>,
    /// 白名单（v1.12.0）。语义：**空 = 不启用**；非空 = **只接管名单内的应用**，
    /// 名单外的一律按被拉黑处理（不渲染、不查歌词、不响应播控）。
    ///
    /// 只在 `mode == Whitelist` 时参与判定。与 `blacklist` **可以重叠**
    /// （v1.13.0 起取消互斥：两者永不同时生效，重叠不会产生矛盾），
    /// 所以同一应用可以既在黑名单又在白名单里，切模式即换规则。
    pub whitelist: Vec<String>,
    /// AUMID（**小写**）→ 真实进程名（小写、含 `.exe`）。**落盘**，重启后仍有效。
    ///
    /// 来源：设置页枚举时的 WASAPI 反查（ARCH-G7 §5）。用途：`identity()` 的**第①级**。
    /// 上限 `limits::APP_NAME_CACHE_MAX`，满时淘汰字典序最小的键；
    /// `Config::load` 会做双表归一化（手改 json 写坏也不炸）。
    pub app_names: std::collections::BTreeMap<String, String>,
    /// 名单条目**别名**（v2.2.0）：`进程名（小写、含 .exe） → 用户自定义显示名`。
    ///
    /// **只影响显示**，绝不参与筛选判定；空表 = 全部用静态表品牌名 / 进程名。
    /// 与 `blacklist`/`whitelist` 解耦：同一应用在两份名单里共用同一个别名。
    /// `Config::load` 会做归一化（非法键/值丢弃、超长截断到上限、满时淘汰字典序最小键）。
    pub aliases: std::collections::BTreeMap<String, String>,
}

/// 全量配置。`#[serde(default)]` 保证缺字段 / 新增字段时都能正常反序列化。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 配置结构版本，用于未来迁移
    pub version: u32,
    pub appearance: AppearanceConfig,
    /// v1.16.0（G2）：设置窗口主题 / 强调色（不影响小组件）
    pub ui: UiConfig,
    pub lyrics: LyricsConfig,
    pub volume: VolumeConfig,
    pub hotkeys: HotkeyConfig,
    pub general: GeneralConfig,
    /// v1.1.5：存储位置
    pub storage: StorageConfig,
    /// v1.9.0（G7）：媒体源过滤（黑名单 + 真实进程名缓存）
    pub media: MediaConfig,
}

/// `%LOCALAPPDATA%\Barline\config.json`
pub fn config_path() -> PathBuf {
    crate::platform::config_root().join("config.json")
}

impl Config {
    /// 读配置。任何异常都**不阻塞启动**：缺失 / 损坏一律退化为默认值。
    pub fn load() -> Self {
        let path = config_path();
        let raw = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(e) => {
                if e.kind() == std::io::ErrorKind::NotFound {
                    crate::log_info!("配置文件不存在，写入默认配置：{}", path.display());
                } else {
                    crate::log_warn!("读取配置失败（{e}），使用默认配置");
                }
                let cfg = Config::default();
                if let Err(e) = cfg.save() {
                    crate::log_err!("写入默认配置失败：{e}");
                }
                return cfg;
            }
        };

        match serde_json::from_slice::<Config>(&raw) {
            Ok(mut cfg) => {
                crate::log_info!("配置已加载：version={}", cfg.version);
                if cfg.hotkeys.migrate() {
                    // 迁移结果要立刻落盘，否则下次启动又会判定为「旧配置」
                    if let Err(e) = cfg.save() {
                        crate::log_warn!("迁移后的配置保存失败：{e}");
                    }
                }
                // v2.0.0（G4）：`lyrics.local_dirs` → 双类型 `lyrics.dirs`，并把 schema 版本推到当前。
                // 幂等：第二次启动 `migrate_dirs` 返回 false，不再落盘。
                let dirs_migrated = cfg.lyrics.migrate_dirs();
                if dirs_migrated || cfg.version < crate::config::defaults::CURRENT_VERSION {
                    cfg.version = crate::config::defaults::CURRENT_VERSION;
                    crate::log_info!(
                        "歌词目录已升级为双类型：本地 {} 个 + 下载目录 {}，配置版本 → {}",
                        cfg.lyrics
                            .dirs
                            .iter()
                            .filter(|d| d.kind == LyricDirKind::Local)
                            .count(),
                        cfg.lyrics
                            .download()
                            .map(|d| d.resolved().display().to_string())
                            .unwrap_or_default(),
                        cfg.version
                    );
                    if let Err(e) = cfg.save() {
                        crate::log_warn!("歌词目录迁移后的配置保存失败：{e}");
                    }
                }
                // v1.21.0（G2）：老配置没有 `media.enabled` 时，按「有名单就视为已启用」
                // 一次性回填。判据必须看**原始 JSON 字段是否存在**——只看名单非空的话，
                // 用户主动关掉开关后每次启动都会被重新打开。
                let enabled_backfilled =
                    backfill_media_enabled(&mut cfg, media_enabled_field_missing(&raw));
                if enabled_backfilled {
                    crate::log_info!("media.enabled 字段缺失且名单非空，已回填为启用（v1.21.0 迁移）");
                }
                // v1.9.0（G7）：黑名单 + 真实名缓存归一化。手改 json 也安全——
                // 坏值静默丢弃，不 panic、不弹窗。**顺序必须"先 normalize 后 save"**
                // （反了会把未归一化的脏表写回磁盘，ARCH-G7 §3.3 / R12）。
                // 归一化必须幂等（R12）：正常第二次启动不再判定为"有变化"。
                // v1.13.0：白名单一起归一化，但**不再做互斥剔除**——两档模式永不同时
                // 生效，重叠不产生矛盾；剔除反而会让用户切回黑名单模式后莫名少一条。
                let bl = crate::media::blacklist::normalize_list(&cfg.media.blacklist);
                let wl = crate::media::blacklist::normalize_list(&cfg.media.whitelist);
                let an = crate::media::blacklist::normalize_app_names(&cfg.media.app_names);
                let al = crate::media::blacklist::normalize_aliases(&cfg.media.aliases);
                if bl != cfg.media.blacklist
                    || wl != cfg.media.whitelist
                    || an != cfg.media.app_names
                    || al != cfg.media.aliases
                    || enabled_backfilled
                {
                    crate::log_info!(
                        "media 已归一化：blacklist {} → {} 条，whitelist {} → {} 条，app_names {} → {} 条，aliases {} → {} 条",
                        cfg.media.blacklist.len(),
                        bl.len(),
                        cfg.media.whitelist.len(),
                        wl.len(),
                        cfg.media.app_names.len(),
                        an.len(),
                        cfg.media.aliases.len(),
                        al.len()
                    );
                    cfg.media.blacklist = bl;
                    cfg.media.whitelist = wl;
                    cfg.media.app_names = an;
                    cfg.media.aliases = al;
                    // 归一化结果立刻落盘，避免每次启动重复清洗
                    if let Err(e) = cfg.save() {
                        crate::log_warn!("归一化后的 media 配置保存失败：{e}");
                    }
                }
                cfg
            }
            Err(e) => {
                crate::log_err!("配置文件损坏（{e}），已备份并回退到默认配置");
                backup_bad_config(&path);
                let cfg = Config::default();
                if let Err(e) = cfg.save() {
                    crate::log_err!("写入默认配置失败：{e}");
                }
                cfg
            }
        }
    }

    /// 原子写盘：先写 `.tmp`，再 `rename` 覆盖。
    pub fn save(&self) -> std::io::Result<()> {
        let path = config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec(self)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))?;
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, &bytes)?;
        // Windows 上 rename 走 MoveFileExW(MOVEFILE_REPLACE_EXISTING)：目标已存在也原子替换。
        fs::rename(&tmp, &path)?;
        crate::log_debug!("配置已保存（{} 字节）", bytes.len());
        Ok(())
    }
}

/// v1.21.0（G2）：原始 JSON 里是否存在 `media.enabled` 字段。
///
/// 迁移判据必须是「字段缺失」，不能只看「名单非空」：否则用户主动关掉开关后，
/// 每次启动都会被名单重新打开。解析失败（配置已损坏）按「字段存在」处理，
/// 交给损坏分支兜底，不在迁移里猜。
fn media_enabled_field_missing(raw: &[u8]) -> bool {
    match serde_json::from_slice::<serde_json::Value>(raw) {
        Ok(v) => v.get("media").and_then(|m| m.get("enabled")).is_none(),
        Err(_) => false,
    }
}

/// v1.21.0（G2）：字段缺失且任一名单非空 → 回填为启用（保住老用户的筛选意图）。
///
/// 返回是否发生回填；调用方据此落盘，保证只回填一次。
fn backfill_media_enabled(cfg: &mut Config, field_missing: bool) -> bool {
    if !field_missing || cfg.media.enabled {
        return false;
    }
    if cfg.media.blacklist.is_empty() && cfg.media.whitelist.is_empty() {
        return false;
    }
    cfg.media.enabled = true;
    true
}

fn backup_bad_config(path: &PathBuf) {
    let stamp = crate::log::timestamp_compact();
    let backup = path.with_file_name(format!("config.bad.{stamp}.json"));
    match fs::rename(path, &backup) {
        Ok(()) => crate::log_err!("损坏的配置已备份为 {}", backup.display()),
        Err(e) => crate::log_err!("备份损坏配置失败：{e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// v2.0.0（G2）：配置路径必须走 `platform::config_root()`，不许再硬编码
    /// `barline_dir()`——否则配置根搬到 exe 同级后，读的仍是 C 盘那份。
    #[test]
    fn config_path_follows_config_root() {
        let p = config_path();
        assert_eq!(
            p.file_name().and_then(|n| n.to_str()),
            Some("config.json"),
            "配置文件名固定"
        );
        assert_eq!(
            p.parent(),
            Some(crate::platform::config_root().as_path()),
            "配置路径必须挂在配置根下：{}",
            p.display()
        );
    }

    // ------------------------------------------------ v2.0.0：歌词目录双类型

    /// v1.x 的 `local_dirs` → `dirs`：按原顺序变成本地目录，下载目录追加在末尾。
    ///
    /// 顺序不能反：用户手放的 `.lrc` 必须优先于程序下载的（与 v1.x
    /// 「用户目录 → 默认目录」一致）。
    #[test]
    fn legacy_local_dirs_migrate_to_local_then_download() {
        let raw = br#"{"version":1,"lyrics":{"local_dirs":["D:\\a","E:\\b"]}}"#;
        let mut cfg: Config = serde_json::from_slice(raw).expect("旧配置必须能读");
        // 容器级 serde(default)：旧 JSON 没有 `dirs`，已经被填成一条默认下载目录
        assert_eq!(
            cfg.lyrics.dirs,
            vec![LyricDir::download_default()],
            "缺 dirs 字段时按默认（一条下载目录）"
        );

        assert!(cfg.lyrics.migrate_dirs(), "有老字段时必须报告改动");
        assert_eq!(
            cfg.lyrics.dirs,
            vec![
                LyricDir::local("D:\\a"),
                LyricDir::local("E:\\b"),
                LyricDir::download_default(),
            ],
            "老目录按原顺序在前，下载目录追加在末尾"
        );
        assert!(cfg.lyrics.legacy_local_dirs.is_empty(), "迁移后老字段要清空");
        assert!(!cfg.lyrics.migrate_dirs(), "第二次必须幂等（返回 false，不重复落盘）");
    }

    /// 归一化：去重、丢空路径、多余下载目录降级为本地、缺下载目录自动补。
    #[test]
    fn normalize_dirs_keeps_exactly_one_download() {
        let mut c = LyricsConfig {
            dirs: vec![
                LyricDir {
                    path: "D:\\dup".into(),
                    kind: LyricDirKind::Local,
                },
                LyricDir {
                    path: "D:\\dup".into(),
                    kind: LyricDirKind::Local,
                },
                LyricDir {
                    path: "   ".into(),
                    kind: LyricDirKind::Local,
                },
                LyricDir {
                    path: "E:\\dl1".into(),
                    kind: LyricDirKind::Download,
                },
                LyricDir {
                    path: "F:\\dl2".into(),
                    kind: LyricDirKind::Download,
                },
            ],
            ..Default::default()
        };
        assert!(c.normalize_dirs());
        assert_eq!(
            c.dirs.iter().filter(|d| d.kind == LyricDirKind::Download).count(),
            1,
            "下载目录必须唯一"
        );
        assert_eq!(c.dirs[0], LyricDir::local("D:\\dup"), "重复项只留一条");
        assert_eq!(
            c.dirs.last(),
            Some(&LyricDir::local("F:\\dl2")),
            "多余的下载目录降级为本地（不丢路径）"
        );
        assert!(!c.normalize_dirs(), "归一化必须幂等");
    }

    /// 一个下载目录都没有时，归一化必须补一个默认的（否则落盘会静默失效）。
    #[test]
    fn normalize_adds_missing_download_dir() {
        let mut c = LyricsConfig {
            dirs: vec![LyricDir::local("D:\\only")],
            ..Default::default()
        };
        assert!(c.normalize_dirs());
        assert_eq!(
            c.dirs.last(),
            Some(&LyricDir::download_default()),
            "缺下载目录必须补默认项"
        );
    }

    // ------------------------------------------------ v2.0.0（G5）：拖拽排序

    /// 按给定顺序重排：下载目录可被拖到任意位置；同一顺序重复调用必须幂等。
    #[test]
    fn reorder_dirs_follows_given_order() {
        let mut c = LyricsConfig {
            dirs: vec![
                LyricDir::local("D:\\a"),
                LyricDir::local("E:\\b"),
                LyricDir::download_default(),
            ],
            ..Default::default()
        };
        let dl = LyricDir::download_default()
            .resolved()
            .to_string_lossy()
            .to_string();
        let order = vec!["E:\\b".to_string(), dl, "D:\\a".to_string()];
        assert!(c.reorder_dirs(&order), "顺序变了必须报告改动");
        assert_eq!(
            c.dirs,
            vec![
                LyricDir::local("E:\\b"),
                LyricDir::download_default(),
                LyricDir::local("D:\\a"),
            ],
            "必须按 order 排列，下载目录可以挪到中间"
        );
        assert!(!c.reorder_dirs(&order), "同一顺序再来一次必须幂等");
    }

    /// 未知路径忽略、缺项按原相对顺序补末尾——一个目录都不能丢。
    #[test]
    fn reorder_dirs_ignores_unknown_and_missing() {
        let mut c = LyricsConfig {
            dirs: vec![
                LyricDir::local("D:\\a"),
                LyricDir::local("E:\\b"),
                LyricDir::download_default(),
            ],
            ..Default::default()
        };
        assert!(c.reorder_dirs(&["Z:\\nope".to_string(), "e:\\B".to_string()]));
        assert_eq!(
            c.dirs,
            vec![
                LyricDir::local("E:\\b"),
                LyricDir::local("D:\\a"),
                LyricDir::download_default(),
            ],
            "只挪被点名的项（路径大小写不敏感），其余保持原相对顺序"
        );
        assert!(
            !c.reorder_dirs(&["Z:\\nope".to_string()]),
            "全是未知路径 = 没有改动"
        );
    }

    /// 重复路径 / 多余下载目录：重排后归一化仍保证下载目录唯一。
    #[test]
    fn reorder_dirs_keeps_single_download() {
        let mut c = LyricsConfig {
            dirs: vec![
                LyricDir::local("D:\\a"),
                LyricDir::download_default(),
            ],
            ..Default::default()
        };
        let dl = LyricDir::download_default()
            .resolved()
            .to_string_lossy()
            .to_string();
        assert!(c.reorder_dirs(&[dl.clone(), dl, "D:\\a".to_string()]));
        assert_eq!(c.dirs.len(), 2, "重复路径不许变出第二条目录");
        assert_eq!(
            c.dirs
                .iter()
                .filter(|d| d.kind == LyricDirKind::Download)
                .count(),
            1,
            "下载目录必须仍唯一"
        );
    }

    /// 序列化不再写出 `local_dirs`（只写新结构），避免两份真相并存。
    #[test]
    fn serialization_drops_legacy_local_dirs_field() {
        let cfg = Config::default();
        let s = serde_json::to_string(&cfg).expect("序列化");
        assert!(s.contains("\"dirs\""), "必须写出新字段 dirs");
        assert!(
            !s.contains("\"local_dirs\""),
            "老字段不许再写回磁盘：{s}"
        );
    }

    /// 默认下载目录路径留空 = 跟随数据目录，不把盘符写死进配置。
    #[test]
    fn default_download_dir_path_is_empty() {
        let cfg = Config::default();
        let dl = cfg.lyrics.download().expect("默认必须有下载目录");
        assert!(dl.path.is_empty(), "默认项必须是空路径（跟随数据目录）");
        assert_eq!(dl.resolved(), crate::platform::download_dir());
    }

    #[test]
    fn serde_roundtrip_preserves_all_fields() {
        let mut cfg = Config::default();
        cfg.media
            .aliases
            .insert("cloudmusic.exe".into(), "客厅网易云".into());
        let json = serde_json::to_vec(&cfg).expect("序列化不应失败");
        let back: Config = serde_json::from_slice(&json).expect("反序列化不应失败");

        assert_eq!(back.version, cfg.version);
        // v1.2.2：`ui_scale` 已删除（死配置），改用它旁边的两个背景模式字段
        assert_eq!(back.appearance.background_mode, cfg.appearance.background_mode);
        assert_eq!(back.appearance.idle_mode, cfg.appearance.idle_mode);
        assert_eq!(back.lyrics.enabled, cfg.lyrics.enabled);
        assert_eq!(back.volume.step, cfg.volume.step);
        assert_eq!(back.media.aliases, cfg.media.aliases);
        assert_eq!(back.hotkeys.play_pause, cfg.hotkeys.play_pause);
        assert_eq!(back.hotkeys.mute, cfg.hotkeys.mute);
        assert_eq!(back.general.language, cfg.general.language);
    }

    /// **v2.2.0 向后兼容**：`volume.hud_ms` 已删除（提示停留改为固定 1.5s）。
    ///
    /// 旧 config.json 里仍带着这个键时，serde 必须照常加载、忽略未知字段——
    /// 不能因为一个废弃键就整份配置回退默认（那会把用户的音量范围/步进全清掉）。
    #[test]
    fn legacy_volume_hud_ms_is_ignored() {
        let old = r#"{"version":3,"volume":{"wheel_enabled":true,"scope":"current_player","step":0.05,"hud_ms":2000}}"#;
        let cfg: Config = serde_json::from_str(old).expect("旧配置必须能反序列化");
        assert!(cfg.volume.wheel_enabled);
        assert_eq!(cfg.volume.scope, VolumeScope::CurrentPlayer);
        assert!((cfg.volume.step - 0.05).abs() < 1e-6);
    }

    /// **v1.13.0 向后兼容（关键）**：v1.12.0 及更早的 config.json 没有 `media.mode`。
    ///
    /// 默认必须是 `Blacklist` —— 老用户升级后行为逐字节不变（黑名单照样生效、
    /// 白名单那半张表仍然不参与判定）。若默认成 `Whitelist`，一个空白名单等于
    /// 「全部放行」，等于把老用户的拉黑全部悄悄作废。
    #[test]
    fn missing_media_mode_defaults_to_blacklist() {
        let old = r#"{"media":{"blacklist":["cloudmusic.exe"],"whitelist":[],"app_names":{}}}"#;
        let cfg: Config = serde_json::from_str(old).expect("老配置必须能反序列化");
        assert_eq!(cfg.media.mode, FilterMode::Blacklist);
        assert_eq!(cfg.media.blacklist, vec!["cloudmusic.exe".to_string()]);
    }

    /// **v1.21.0（G2）**：总开关默认关闭；老配置缺字段时**只在名单非空**才回填，
    /// 用户显式关掉（字段存在为 false）绝不被名单重新打开。
    #[test]
    fn media_enabled_defaults_off_and_backfills_only_for_legacy_lists() {
        // 缺字段 + 名单为空 → 保持关闭，也不落盘
        let mut cfg: Config =
            serde_json::from_str(r#"{"media":{"blacklist":[],"whitelist":[]}}"#).expect("合法");
        assert!(!cfg.media.enabled, "缺字段时默认必须是关闭");
        assert!(!backfill_media_enabled(&mut cfg, true), "空名单不该回填");
        assert!(!cfg.media.enabled);

        // 缺字段 + 黑名单非空 → 回填（老用户筛选不能突然失效）
        let mut cfg: Config = serde_json::from_str(
            r#"{"media":{"blacklist":["cloudmusic.exe"],"whitelist":[]}}"#,
        )
        .expect("合法");
        assert!(backfill_media_enabled(&mut cfg, true));
        assert!(cfg.media.enabled);

        // 缺字段 + 只有白名单非空 → 同样回填
        let mut cfg: Config =
            serde_json::from_str(r#"{"media":{"blacklist":[],"whitelist":["spotify.exe"]}}"#)
                .expect("合法");
        assert!(backfill_media_enabled(&mut cfg, true));

        // 字段存在（用户主动关掉）→ 名单再长也不回填，否则每次启动都会被打开
        let mut cfg: Config = serde_json::from_str(
            r#"{"media":{"enabled":false,"blacklist":["cloudmusic.exe"]}}"#,
        )
        .expect("合法");
        assert!(!backfill_media_enabled(&mut cfg, false));
        assert!(!cfg.media.enabled);
    }

    /// 迁移判据看「原始 JSON 有没有这个键」，不看反序列化后的值。
    #[test]
    fn media_enabled_field_missing_detects_key_presence() {
        assert!(media_enabled_field_missing(
            br#"{"media":{"blacklist":["a.exe"]}}"#
        ));
        assert!(!media_enabled_field_missing(
            br#"{"media":{"enabled":false,"blacklist":["a.exe"]}}"#
        ));
        assert!(
            media_enabled_field_missing(br#"{}"#),
            "没有 media 对象也算字段缺失（此时名单必为空，不会回填）"
        );
        assert!(
            !media_enabled_field_missing(b"not json"),
            "损坏配置交给备份+默认值分支，不在迁移里猜"
        );
    }

    /// 开关要跟着配置落盘，且能读回来（手改 json 写成 true 也认）。
    #[test]
    fn media_enabled_roundtrips_in_json() {
        let mut cfg = Config::default();
        cfg.media.enabled = true;
        let s = serde_json::to_string(&cfg).expect("序列化失败");
        assert!(s.contains("\"enabled\":true"), "落盘必须带 enabled：{s}");
        let back: Config = serde_json::from_str(&s).expect("反序列化失败");
        assert!(back.media.enabled);
    }

    /// `FilterMode` 在 JSON 里是 `snake_case` 字符串，与前端发的取值逐字一致；
    /// 未知取值**整份配置**不变（serde 报错 → `load` 走备份+默认值），
    /// 但单字段解析 `FilterMode::parse` 返回 `None` 由调用方丢弃。
    #[test]
    fn filter_mode_serde_and_parse_agree() {
        assert_eq!(FilterMode::default(), FilterMode::Blacklist, "默认必须是黑名单");
        for m in [FilterMode::Blacklist, FilterMode::Whitelist] {
            let json = serde_json::to_string(&m).expect("序列化失败");
            assert_eq!(json, format!("\"{}\"", m.as_str()));
            assert_eq!(FilterMode::parse(m.as_str()), Some(m));
            assert_eq!(
                serde_json::from_str::<FilterMode>(&json).ok(),
                Some(m),
                "serde 与 as_str/parse 必须是同一套字面量"
            );
        }
        // 脏值一律拒绝，不猜（猜错会让用户看到"切了没反应"）
        // 注意 `"blacklist "`（带尾部空格）是**可接受**的：parse 会 trim，见下一条
        for bad in ["", " ", "white", "Black", "whitelists", "0", "black list"] {
            assert_eq!(FilterMode::parse(bad), None, "{bad:?} 不该被接受");
        }
        assert_eq!(FilterMode::parse(" blacklist "), Some(FilterMode::Blacklist), "首尾空白可容忍");
    }

    /// v2.4.0：旧配置里的 `lyrics.scroll` 字段已删除（长歌词滚动固定开启）。
    ///
    /// serde 默认忽略未知字段，旧 `config.json` 里残留的 `"scroll": false` 不会
    /// 让加载失败，也不会再影响行为——这里把这个兼容口径钉住。
    #[test]
    fn legacy_scroll_field_is_ignored_after_removal() {
        let mut cfg = Config::default();
        let mut json = serde_json::to_value(&cfg).expect("序列化不应失败");
        json["lyrics"]
            .as_object_mut()
            .expect("lyrics 必须是对象")
            .insert("scroll".into(), serde_json::json!(false));
        cfg = serde_json::from_value(json).expect("残留 scroll 字段不应报错");
        let again = serde_json::to_value(&cfg).expect("再次序列化不应失败");
        assert!(
            again["lyrics"].get("scroll").is_none(),
            "新配置不应再写出 lyrics.scroll"
        );
    }

    /// v1.7.0 向后兼容：旧配置没有 `lyrics.write_back` 字段 → 反序列化不报错且默认 true。
    ///
    /// `LyricsConfig` 容器的 `#[serde(default)]` 负责兜底：缺字段时整个字段取
    /// `LyricsConfig::default()` 的值，所以旧用户升级后落盘是**开着**的，
    /// 不需要额外的配置迁移代码。
    #[test]
    fn legacy_config_without_write_back_defaults_true() {
        let mut cfg = Config::default();
        cfg.lyrics.write_back = false; // 故意写非默认值再删掉字段，验证走 serde default
        let mut json = serde_json::to_value(&cfg).expect("序列化不应失败");
        json["lyrics"]
            .as_object_mut()
            .expect("lyrics 必须是对象")
            .remove("write_back");
        let back: Config = serde_json::from_value(json).expect("缺 write_back 字段不应报错");
        assert!(
            back.lyrics.write_back,
            "旧配置缺省 write_back 必须为 true（默认开）"
        );
    }

    /// **v1.8.0 / A1.1 向后兼容**：旧配置里没有 `lyrics.local_first` 字段 →
    /// 反序列化不报错且落到 `false`（= 磁盘缓存优先 = 与 v1.7.0 行为一致）。
    ///
    /// 兜底机制与 `write_back` 同款：`LyricsConfig` 容器上的 `#[serde(default)]`
    /// 让 serde 用 `LyricsConfig::default()` 逐字段补齐缺失字段。
    #[test]
    fn legacy_config_without_local_first_defaults_false() {
        let mut cfg = Config::default();
        cfg.lyrics.local_first = true; // 故意写非默认值再删掉字段，验证走 serde default
        let mut json = serde_json::to_value(&cfg).expect("序列化不应失败");
        json["lyrics"]
            .as_object_mut()
            .expect("lyrics 必须是对象")
            .remove("local_first");
        let back: Config = serde_json::from_value(json).expect("缺 local_first 字段不应报错");
        assert!(
            !back.lyrics.local_first,
            "旧配置缺省 local_first 必须为 false（默认 = 磁盘缓存优先）"
        );

        // 更极端：整段 lyrics 都没有 → 仍然落到默认值，不 panic
        let only_version: Config = serde_json::from_slice(br#"{"version":1}"#)
            .expect("只有 version 的旧配置必须仍能加载");
        assert!(!only_version.lyrics.local_first);
        assert!(only_version.lyrics.write_back, "同容器的其它默认值不受影响");
    }

    /// **点击行为持久化与旧字段兼容**。
    ///
    /// ① 新字段键名是 `general.tray_single_click` / `tray_double_click` /
    ///    `widget_double_click`，值是 `none` / `open_app`；
    /// ② 旧配置里的 `general.double_click` 与更早的
    ///    `"double_click_open_settings": true / false` 仍能读入
    ///    `widget_double_click`：旧 `true` / `open_main` / `open_settings` 统一
    ///    迁移为「打开软件界面」，旧 `false` 迁移为「无操作」；
    /// ③ 整段 general 缺失时落到「托盘单击无操作、两个双击打开软件界面」。
    #[test]
    fn click_actions_are_persisted_and_legacy_values_are_accepted() {
        use crate::config::ClickAction;
        let cfg = Config::default();
        let json = serde_json::to_value(&cfg).expect("序列化不应失败");
        assert_eq!(json["general"]["tray_single_click"], "none");
        assert_eq!(json["general"]["tray_double_click"], "open_app");
        assert_eq!(json["general"]["widget_double_click"], "open_app");

        let legacy_true: Config = serde_json::from_slice(
            br#"{"version":1,"general":{"double_click_open_settings":true}}"#,
        )
        .expect("旧配置必须能加载");
        assert_eq!(
            legacy_true.general.widget_double_click,
            ClickAction::OpenApp,
            "旧 true 应迁到「打开软件界面」"
        );
        let legacy_false: Config = serde_json::from_slice(
            br#"{"version":1,"general":{"double_click_open_settings":false}}"#,
        )
        .expect("旧配置必须能加载");
        assert_eq!(
            legacy_false.general.widget_double_click,
            ClickAction::None,
            "旧 false 应迁到「无操作」"
        );

        let legacy_three_state: Config =
            serde_json::from_slice(br#"{"version":1,"general":{"double_click":"open_settings"}}"#)
                .expect("旧三档配置必须能加载");
        assert_eq!(
            legacy_three_state.general.widget_double_click,
            ClickAction::OpenApp,
            "旧 open_settings 应迁到「打开软件界面」"
        );

        let only_version: Config =
            serde_json::from_slice(br#"{"version":1}"#).expect("只有 version 的旧配置必须仍能加载");
        assert_eq!(only_version.general.tray_single_click, ClickAction::None);
        assert_eq!(
            only_version.general.tray_double_click,
            ClickAction::OpenApp
        );
        assert_eq!(
            only_version.general.widget_double_click,
            ClickAction::OpenApp
        );
        assert!(only_version.general.autostart, "缺省 autostart 取新默认「开」");
        assert!(only_version.general.start_minimized, "「启动时最小化」默认开");
    }

    /// 本轮（G2）：默认值只补「字段缺失」，老配置里显式落盘的 `false` 必须原样保留。
    ///
    /// 这是「只对新配置生效」的契约：任何一次启动都不许把用户主动关掉的自启重新打开。
    #[test]
    fn explicit_autostart_in_legacy_config_is_kept() {
        let off: Config =
            serde_json::from_slice(br#"{"version":1,"general":{"autostart":false}}"#)
                .expect("带显式 autostart 的旧配置必须能加载");
        assert!(
            !off.general.autostart,
            "老配置显式关掉的自启不许被默认值覆盖"
        );

        let on: Config =
            serde_json::from_slice(br#"{"version":1,"general":{"autostart":true}}"#)
                .expect("带显式 autostart 的旧配置必须能加载");
        assert!(on.general.autostart, "显式开启的必须保持开启");
    }

    /// 本轮（G3）：「关闭窗口时」默认隐藏到托盘；落盘用稳定短字符串；
    /// 老配置缺字段取默认，显式 `quit` 原样加载。
    #[test]
    fn close_action_defaults_to_hide_and_uses_stable_keys() {
        assert_eq!(CloseAction::default(), CloseAction::HideToTray);
        assert_eq!(CloseAction::HideToTray.as_str(), "hide");
        assert_eq!(CloseAction::Quit.as_str(), "quit");
        assert_eq!(CloseAction::parse("hide"), Some(CloseAction::HideToTray));
        assert_eq!(CloseAction::parse("quit"), Some(CloseAction::Quit));
        assert_eq!(CloseAction::parse("bogus"), None, "脏值必须被拒绝");

        let cfg = Config::default();
        let json = serde_json::to_value(&cfg).expect("序列化不应失败");
        assert_eq!(
            json["general"]["close_action"], "hide",
            "默认落盘键名必须是 general.close_action，值 hide"
        );

        let quit: Config = serde_json::from_slice(
            br#"{"version":1,"general":{"close_action":"quit"}}"#,
        )
        .expect("显式 quit 必须能加载");
        assert_eq!(quit.general.close_action, CloseAction::Quit);

        let only_version: Config =
            serde_json::from_slice(br#"{"version":1}"#).expect("只有 version 的旧配置必须仍能加载");
        assert_eq!(
            only_version.general.close_action,
            CloseAction::HideToTray,
            "老配置缺字段 → 默认隐藏到托盘"
        );
    }

    /// **v1.2.2 旧配置兼容（删除 `ui_scale` 后最重要的回归保障）**：
    /// 用户机器上现存的 `config.json` 里还留着 `appearance.ui_scale`，
    /// 字段删掉之后必须**照常加载**（serde 默认忽略未知字段），
    /// 且同级的其它字段照常解析、缺省字段照常落默认值。
    ///
    /// **v1.8.1（G6）扩表**：本轮又删掉了三组死配置（`window` 整棵、
    /// `appearance.accent_source` / `accent_custom`、`lyrics.mode`），
    /// 老用户的 `config.json` 里必然带着它们。这里把它们一起写进「旧版本写出来的
    /// 真实配置形状」里，钉住「删字段不影响旧文件加载」——这条比原来只测 `ui_scale`
    /// 更强，也是本轮唯一还能观测到 B-6/B-7/B-8 兼容性口径的地方
    /// （原来的 `legacy_two_line_fields_load_without_error` 随着被测字段一起删了）。
    #[test]
    fn legacy_ui_scale_field_is_ignored() {
        // 一段「旧版本写出来的真实配置形状」：既有已删的 ui_scale，也有正常字段，
        // 还有 v1.8.1 删掉的三组死配置键。
        let json = br##"{
            "version": 1,
            "appearance": {
                "ui_scale": 1.25,
                "background_mode": "transparent",
                "hover_alpha": 85,
                "accent_source": "custom",
                "accent_custom": "#112233"
            },
            "lyrics": {"enabled": false, "mode": "two_line"},
            "window": {
                "settings_w": 1024,
                "settings_h": 700,
                "settings_x": 10,
                "settings_y": 20,
                "lyrics_visible": true,
                "lyrics_two_line": true
            }
        }"##;
        let cfg: Config =
            serde_json::from_slice(json).expect("带已删除字段 ui_scale 的旧配置必须仍能加载");

        // 旧字段被忽略（不报错），同级字段照常解析
        assert_eq!(cfg.appearance.background_mode, BackgroundMode::Transparent);
        assert_eq!(cfg.appearance.hover_alpha, 85);
        assert_eq!(cfg.appearance.idle_mode, BackgroundMode::Transparent, "缺省字段落默认值");
        assert!(!cfg.lyrics.enabled);

        // 其余字段全靠 `#[serde(default)]` 补齐，不能因缺字段而失败
        assert_eq!(cfg.volume.step, 0.05, "v2.4.0 起默认步进 5%");
        assert!(cfg.hotkeys.play_pause.is_bound());
    }

    /// v1.1.10 问题 5：`volume.step` 序列化必须按 0.01 粒度取整。
    ///
    /// serde_json 对 f32 先拓宽 f64（0.05f32 → 0.05000000074505806），
    /// 设置页 JS `String(value)` 与选项 "0.05" 永不相等 → 「每次步进」
    /// 一直空白。回归断言：序列化后的 JSON 数值必须严格等于干净值。
    #[test]
    fn volume_step_serializes_as_clean_percent() {
        // 期望值用 f64 字面量：json!(0.01f32 as f64) 会复现 f32→f64 拓宽，
        // 反而是被修掉的脏值
        for step in [0.01f64, 0.02, 0.05, 0.1] {
            let mut cfg = Config::default();
            cfg.volume.step = step as f32;
            let v = serde_json::to_value(&cfg).expect("序列化不应失败");
            assert_eq!(
                v["volume"]["step"],
                serde_json::json!(step),
                "step={step} 必须序列化为干净百分数"
            );
        }
    }

    #[test]
    fn empty_object_yields_full_defaults() {
        let cfg: Config = serde_json::from_slice(b"{}").expect("空对象应可用");
        assert_eq!(cfg.version, defaults::CURRENT_VERSION);
        assert_eq!(cfg.hotkeys.next.vk, defaults::vk::RIGHT);
    }

    /// v1.16.0 / G2：`ui` 是新增字段。旧配置缺它必须落到「跟随系统 + 橙色」，
    /// 且新值能随 `Config` 完整 roundtrip（不丢用户选择）。
    #[test]
    fn ui_defaults_follow_and_orange() {
        let old: Config = serde_json::from_slice(br#"{"version":1}"#).expect("旧配置必须仍能加载");
        assert_eq!(old.ui.theme, UiTheme::Follow);
        assert_eq!(old.ui.accent, UiAccent::Orange);

        let mut changed = Config::default();
        changed.ui.theme = UiTheme::Custom;
        changed.ui.accent = UiAccent::Purple;
        let json = serde_json::to_string(&changed).expect("序列化不应失败");
        let back: Config = serde_json::from_str(&json).expect("反序列化不应失败");
        assert_eq!(back.ui, changed.ui);
    }

    // ------------------------------------------------ v1.9.0（G7）media 分组

    /// 旧配置（v1.8.1 及更早）没有 `media` 字段 → 反序列化不报错且两表均空
    /// （容器级 `#[serde(default)]` 兜底；ARCH-G7 B3 兼容性口径）。
    #[test]
    fn legacy_config_without_media_defaults_empty() {
        let cfg: Config = serde_json::from_slice(br#"{"version":1}"#).expect("旧配置必须仍能加载");
        assert!(cfg.media.blacklist.is_empty());
        assert!(cfg.media.app_names.is_empty());
    }

    /// `media` 双表随 `Config` 一起落盘：roundtrip 后逐字节一致
    /// （BTreeMap 保证 JSON 输出稳定；`blacklist` 顺序有意义不排序）。
    #[test]
    fn media_roundtrip_preserves_blacklist_and_app_names() {
        let mut cfg = Config::default();
        cfg.media.blacklist = vec!["cloudmusic.exe".to_string(), "msedge.exe".to_string()];
        cfg.media
            .app_names
            .insert("com.sesame.qishui.desktop".to_string(), "sodamusic.exe".to_string());
        let json = serde_json::to_vec(&cfg).expect("序列化");
        let back: Config = serde_json::from_slice(&json).expect("反序列化");
        assert_eq!(back.media, cfg.media);
        assert_eq!(back.version, cfg.version);
    }
}
