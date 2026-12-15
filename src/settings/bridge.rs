//! 设置页 ↔ Rust 的消息协议（`ARCHITECTURE.md` §13.2）。
//!
//! 两个方向都是 JSON：
//! ```text
//! Rust → JS : { "type": "state", "payload": { config, version, conflicts, dataDir } }
//!             { "type": "toast", "payload": { "level": "info", "text": "..." } }
//! JS → Rust : { "type": "set",    "payload": { "path": "lyrics.enabled", "value": true } }
//!             { "type": "action", "payload": "openLogDir" }
//!             { "type": "record", "payload": "start" | "stop" }
//! ```
//!
//! **`path` 走白名单 match，不用反射**（§13.2 第 5 条）：反射会让 JS 侧能写任意字段，
//! 一旦 HTML 被注入就是配置任意写。白名单只有下面 `apply_set` 里列出的那几条。

use serde_json::Value;

use crate::config::{
    CloseAction, Config, HotkeyBinding, HotkeyConfig, LangSerde, UiAccent, UiTheme, VolumeScope,
};
use crate::render::theme::BackgroundMode;

/// JS → Rust 的一条消息。
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    /// 改一个配置项
    Set { path: String, value: Value },
    /// 触发一个动作（打开日志目录等）
    Action(String),
    /// 快捷键录制开始 / 结束（用于挂起全局热键）
    Record(bool),
    /// v1.16.0（G4）：把某一节恢复默认（payload = `group-*`）
    ResetSection(String),
    /// v1.16.0（G6）：下载并静默安装新版本（payload = 版本 / 安装包 / 校验文件地址）
    InstallUpdate(crate::update::InstallUpdateRequest),
}

/// 解析 JS 消息。非法消息返回 `None`（记日志后忽略，绝不让页面把宿主搞崩）。
pub fn parse(msg: &str) -> Option<Incoming> {
    let v: Value = serde_json::from_str(msg).ok()?;
    let kind = v.get("type")?.as_str()?;
    let payload = v.get("payload");
    match kind {
        "set" => {
            let p = payload?;
            Some(Incoming::Set {
                path: p.get("path")?.as_str()?.to_string(),
                value: p.get("value").cloned().unwrap_or(Value::Null),
            })
        }
        "action" => Some(Incoming::Action(payload?.as_str()?.to_string())),
        "record" => Some(Incoming::Record(payload?.as_str()? == "start")),
        "resetSection" => Some(Incoming::ResetSection(payload?.as_str()?.to_string())),
        "installUpdate" => Some(Incoming::InstallUpdate(
            serde_json::from_value(payload?.clone()).ok()?,
        )),
        _ => None,
    }
}

/// 这个键"能不能被识别"——U1=B 要求桥接层回传的状态，**别只回 ok**。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyRecognition {
    /// 该进程名在本机的内存缓存（`MediaIndex.app_names` 的值里）或
    /// `player_map::TABLE` 里出现过 → 下次它开播时**保证**命中
    Verified,
    /// 两处都查不到：可能有效（若它的 AUMID 末段恰好等于这个值），也可能永不命中
    /// → 添加成功，但必须温和提示用户"从「检测到的应用」点加入更稳"
    Unverified,
}

/// 黑白名单写入的结果分档（决定给用户哪条 toast）。
/// **带 payload，不是 `Copy`**（`Added` 携带 `KeyRecognition`），实现用 `Clone`。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlacklistOutcome {
    /// 加成功；`recognition` 决定要不要多一条"未能验证"的温和提示
    Added(KeyRecognition),
    Duplicate,
    Invalid(crate::media::blacklist::NormError),
    Full,
    Removed,
    NotFound,
    Cleared,
    BadPath,
}

/// 黑白名单写入的**唯一**入口（`apply_set` 不走这条路）。
///
/// 白名单与黑名单共用这一个入口——两条链路的写入校验（归一化、去重、上限、
/// `KeyRecognition`）逐字相同，只是落在不同的表上。
///
/// v1.13.0：**互斥已取消**。两份名单由 `media.mode` 二选一生效，永不同时参与判定，
/// 所以同一应用可以同时待在两张表里（切模式即换规则），加入时不再检查另一份名单。
///
/// 为什么不复用 `apply_set` 的 `bool`：这里要区分
/// 「重复 / 非法 / 超长 / 已满 / **未能验证**」五种结果给不同 toast，`bool` 表达不了。
///
/// `index` 用于 `KeyRecognition` 判据（纯内存，UI 线程可直接算）：
/// `Verified` ⟺ `index.knows_process(key)`——它同时查内存缓存值与
/// `player_map::TABLE` 的进程名主干。**不查运行时 AUMID**（那要跨进程），
/// 所以 `Unverified` 不等于"一定不生效"，只是"不能保证"——文案必须这么写。
pub fn apply_blacklist(
    cfg: &mut Config,
    path: &str,
    value: &Value,
    index: &crate::media::blacklist::MediaIndex,
) -> BlacklistOutcome {
    use crate::media::blacklist::{normalize_entry, NormError};

    // 这次操作落在哪张表上。
    let to_white = match path {
        "media.blacklist_add" | "media.blacklist_remove" | "media.blacklist_clear" => false,
        "media.whitelist_add" | "media.whitelist_remove" | "media.whitelist_clear" => true,
        _ => return BlacklistOutcome::BadPath,
    };

    // ``_clear`` 不需要 value：只清用户资产，**不动 app_names**
    // （缓存是"AUMID → 真实名"的实测事实，与用户意图无关）。
    if path.ends_with("_clear") {
        if to_white {
            cfg.media.whitelist.clear();
        } else {
            cfg.media.blacklist.clear();
        }
        return BlacklistOutcome::Cleared;
    }

    let is_add = path.ends_with("_add");
    let Some(s) = value.as_str() else {
        return if is_add {
            BlacklistOutcome::Invalid(NormError::Empty)
        } else {
            BlacklistOutcome::BadPath
        };
    };
    let key = match normalize_entry(s) {
        Ok(k) => k,
        Err(e) => {
            return if is_add {
                BlacklistOutcome::Invalid(e)
            } else {
                BlacklistOutcome::BadPath
            }
        }
    };

    if is_add {
        // 先只读地取两个判断，再动表——同一结构体的两个字段不能同时借可变/不可变。
        let own = if to_white { &cfg.media.whitelist } else { &cfg.media.blacklist };
        if own.contains(&key) {
            return BlacklistOutcome::Duplicate;
        }
        if own.len() >= crate::config::defaults::limits::BLACKLIST_MAX_ENTRIES {
            return BlacklistOutcome::Full;
        }
        let recognition = if index.knows_process(&key) {
            KeyRecognition::Verified
        } else {
            KeyRecognition::Unverified
        };
        if to_white {
            cfg.media.whitelist.push(key);
        } else {
            cfg.media.blacklist.push(key);
        }
        return BlacklistOutcome::Added(recognition);
    }

    // ---- remove ----
    let list = if to_white { &mut cfg.media.whitelist } else { &mut cfg.media.blacklist };
    let before = list.len();
    list.retain(|e| *e != key);
    if list.len() == before {
        BlacklistOutcome::NotFound
    } else {
        BlacklistOutcome::Removed
    }
}


/// 应用一条 `set`。返回 `true` 表示配置真的变了。
///
/// 白名单之外的路径一律拒绝（返回 `false` 并记警告）。
pub fn apply_set(cfg: &mut Config, path: &str, value: &Value) -> bool {
    match path {
        // ---------------- 外观 ----------------
        "appearance.background_mode" => {
            let Some(s) = value.as_str() else { return false };
            cfg.appearance.background_mode = match s {
                "transparent" | "Transparent" => BackgroundMode::Transparent,
                // "blur" = v1.1.11 删除模糊前的旧值，迁移为半透明
                _ => BackgroundMode::Translucent,
            };
            true
        }
        // v1.1.12：常规背景模式 + 两态不透明度（百分比 1..=100）
        "appearance.idle_mode" => {
            let Some(s) = value.as_str() else { return false };
            cfg.appearance.idle_mode = match s {
                "translucent" | "Translucent" => BackgroundMode::Translucent,
                _ => BackgroundMode::Transparent,
            };
            true
        }
        "appearance.hover_alpha" => {
            let Some(v) = value.as_f64() else { return false };
            cfg.appearance.hover_alpha = (v as f32).round().clamp(1.0, 100.0) as u8;
            true
        }
        "appearance.idle_alpha" => {
            let Some(v) = value.as_f64() else { return false };
            cfg.appearance.idle_alpha = (v as f32).round().clamp(1.0, 100.0) as u8;
            true
        }
        "appearance.monitor_index" => {
            let Some(v) = value.as_u64() else { return false };
            cfg.appearance.monitor_index = v as u32;
            true
        }
        // ---------------- 设置窗口外观（v1.16.0 / G2） ----------------
        // 只写 `cfg.ui`：任务栏小组件读的是 `cfg.appearance`，这里不碰。
        "ui.theme" => {
            let Some(s) = value.as_str() else { return false };
            cfg.ui.theme = match s {
                "light" => UiTheme::Light,
                "dark" => UiTheme::Dark,
                "custom" => UiTheme::Custom,
                _ => UiTheme::Follow,
            };
            true
        }
        "ui.accent" => {
            let Some(s) = value.as_str() else { return false };
            cfg.ui.accent = match s {
                "pink" => UiAccent::Pink,
                "green" => UiAccent::Green,
                "blue" => UiAccent::Blue,
                "purple" => UiAccent::Purple,
                _ => UiAccent::Orange,
            };
            true
        }
        // ---------------- 歌词 ----------------
        // v1.1.1：行数固定单行，`lyrics.mode` 已从白名单删除——设置页不再发送，
        // 旧页面残留的 set 请求走兜底分支返回 false（等于忽略，不报错）。
        "lyrics.enabled" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.lyrics.enabled = v;
            true
        }
        "lyrics.karaoke_sweep" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.lyrics.karaoke_sweep = v;
            true
        }
        "lyrics.online_enabled" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.lyrics.online_enabled = v;
            true
        }
        // v1.7.0：在线歌词落盘（只新建不覆盖）
        "lyrics.write_back" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.lyrics.write_back = v;
            true
        }
        // v1.8.0：歌词查询顺序（false = 磁盘缓存优先，保持 v1.7.0 现状；
        // true = 本地歌词文件优先）。只认 JSON 布尔——"yes" / 1 / null 一律拒绝。
        "lyrics.local_first" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.lyrics.local_first = v;
            true
        }
        // v2.0.0：按路径删一条**本地**目录。下载目录唯一，前端禁用删除按钮，
        // 这里再兜一层——即使被伪造消息打进来也不会把下载目录删掉。
        "lyrics.dirs_remove" => {
            let Some(s) = value.as_str() else { return false };
            let before = cfg.lyrics.dirs.len();
            cfg.lyrics.dirs.retain(|d| {
                !(d.kind == crate::config::LyricDirKind::Local
                    && d.resolved().to_string_lossy().eq_ignore_ascii_case(s))
            });
            if cfg.lyrics.dirs.len() == before {
                return false;
            }
            // 归一化兜底：万一删到只剩本地项（手改 json 才可能），补回下载目录
            cfg.lyrics.normalize_dirs();
            true
        }
        // v2.0.0（G5）：拖拽排序。value = 按新顺序排列的**解析后绝对路径**数组。
        // 非数组 / 空数组 / 全是非字符串 → 拒绝；未知路径忽略，缺项按原顺序补末尾，
        // 重排后照例 `normalize_dirs()` 兜底（下载目录仍唯一）。
        "lyrics.dirs_reorder" => {
            let Some(arr) = value.as_array() else { return false };
            let order: Vec<String> = arr
                .iter()
                .filter_map(|v| v.as_str())
                .map(str::to_string)
                .collect();
            if order.is_empty() {
                return false;
            }
            cfg.lyrics.reorder_dirs(&order)
        }
        // 下载目录「恢复默认」：清空路径 → 重新跟随数据目录（`<数据目录>\lyrics`）
        "lyrics.download_reset" => {
            let Some(d) = cfg.lyrics.dirs.iter_mut().find(|d| {
                d.kind == crate::config::LyricDirKind::Download
            }) else {
                return false;
            };
            if d.path.trim().is_empty() {
                return false;
            }
            d.path.clear();
            true
        }
        // ---------------- 音量 ----------------
        "volume.wheel_enabled" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.volume.wheel_enabled = v;
            true
        }
        "volume.scope" => {
            // v2.2.0：会话音量恢复可用——两档都接受，其余值一律拒绝。
            // 口径与 `VolumeScope` 的 serde 表示（snake_case）逐字符一致。
            let Some(s) = value.as_str() else { return false };
            cfg.volume.scope = match s {
                "system" => VolumeScope::System,
                "current_player" => VolumeScope::CurrentPlayer,
                _ => return false,
            };
            true
        }
        "volume.step" => {
            let Some(v) = value.as_f64() else { return false };
            cfg.volume.step = (v as f32).clamp(0.01, 0.2);
            true
        }
        // ---------------- 通用 ----------------
        "general.language" => {
            let Some(s) = value.as_str() else { return false };
            cfg.general.language = match s {
                "zh" | "Zh" => LangSerde::Zh,
                "en" | "En" => LangSerde::En,
                _ => LangSerde::System,
            };
            true
        }
        "general.autostart" => {
            let Some(v) = value.as_bool() else { return false };
            // 真正写注册表；失败就不改配置（避免 UI 与实际不一致）
            if !crate::config::autostart::set_enabled(v) {
                crate::log_warn!("设置开机自启失败（注册表写入被拒绝）");
                return false;
            }
            cfg.general.autostart = v;
            true
        }
        // v1.19.0（G4）：「启动时最小化」只影响自启拉起时的行为，没有外部世界
        // 要同步（判定处每次读 cfg），写完即生效。
        "general.start_minimized" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.general.start_minimized = v;
            true
        }
        // 本轮（G3）：「关闭窗口时」。只改配置，行为在 `NativeSettings::request_close`
        // 读取；`quit` 的二次确认由设置窗弹居中对话框（取消时根本不会发这条 set）。
        "general.close_action" => {
            let Some(s) = value.as_str() else { return false };
            let Some(action) = CloseAction::parse(s) else {
                crate::log_warn!("设置页请求了未知的关闭窗口行为：{s}");
                return false;
            };
            cfg.general.close_action = action;
            true
        }
        // 三个点击行为共用同一套白名单：只接受 `none` / `open_app`，
        // 旧页面若还发 `open_main` / `open_settings`，`parse` 会归并为
        // `open_app`，但不会接受布尔或脏值。
        "general.tray_single_click" | "general.tray_double_click" | "general.widget_double_click" => {
            let Some(s) = value.as_str() else { return false };
            let Some(action) = crate::config::ClickAction::parse(s) else {
                crate::log_warn!("设置页请求了未知的点击行为：{s}");
                return false;
            };
            match path {
                "general.tray_single_click" => cfg.general.tray_single_click = action,
                "general.tray_double_click" => cfg.general.tray_double_click = action,
                _ => cfg.general.widget_double_click = action,
            }
            true
        }
        // v1.19.0（G4b）：「显示小组件」功能整体删除（配置键 `general.widget_hidden`
        // 连字段一起没了），白名单自然收紧 —— 旧页面 / 注入脚本写这条会落到
        // 下面的 `_ => false` 被拒，不再需要专门的分支来点名。
        // ---------------- 存储（v1.1.5 问题 3）----------------
        // 浏览对话框 / 恢复默认按钮送来的路径。规范化（剥引号、去尾分隔符、
        // 相对锚定）；等于默认根目录时存空串（配置干净，语义同默认）。
        // 无实际变化返回 false（调用方据此跳过迁移弹窗）。
        "storage.data_dir" => {
            let Some(s) = value.as_str() else { return false };
            let default_root = crate::platform::default_data_dir();
            let new_val = match crate::storage::resolve_custom_dir(s, &default_root) {
                Some(p) if p == default_root => String::new(),
                Some(p) => p.to_string_lossy().to_string(),
                None => String::new(),
            };
            if cfg.storage.data_dir == new_val {
                return false;
            }
            cfg.storage.data_dir = new_val;
            true
        }
        // ---------------- 黑名单（v1.9.0 / G7）----------------
        // 黑名单必须走 apply_blacklist（归一化 + 分档 toast + KeyRecognition）。
        // 从 apply_set 进来的一律拒绝（app.rs 的 reduce_settings_message 已前置分流，
        // 这里是纵深防御）：保证旧页面/注入脚本无法绕过归一化写入原始字符串。
        "media.blacklist_add" | "media.blacklist_remove" | "media.blacklist_clear" => {
            crate::log_warn!("黑名单写入必须走 apply_blacklist，拒绝路径：{path}");
            false
        }
        // v1.12.0：白名单共用同一个写入入口（归一化、分档 toast 都在那边）
        "media.whitelist_add" | "media.whitelist_remove" | "media.whitelist_clear" => {
            crate::log_warn!("白名单写入必须走 apply_blacklist，拒绝路径：{path}");
            false
        }
        // v1.13.0：筛选方式切换必须走 reduce_filter_mode（脏值丢弃 + 同步索引 + 即时对账）。
        // 让它掉进 apply_set 的通用路径只会改配置、不同步索引，症状是「切了没反应」。
        "media.mode" => {
            crate::log_warn!("筛选方式切换必须走 reduce_filter_mode，拒绝路径：{path}");
            false
        }
        // v1.21.0（G2）：总开关与模式切换同一条纪律——必须走 reduce_filter_enabled，
        // 同样要先同步 MediaIndex，否则判定链读不到新值（症状：开关拨了没反应）。
        "media.enabled" => {
            crate::log_warn!("媒体筛选总开关必须走 reduce_filter_enabled，拒绝路径：{path}");
            false
        }
        // v2.2.0：名单条目别名（只影响显示，不参与筛选）。`name` 为空 = 清除别名。
        "media.alias" => {
            let Some(obj) = value.as_object() else {
                return false;
            };
            let Some(process) = obj.get("process").and_then(Value::as_str) else {
                return false;
            };
            let Ok(key) = crate::media::blacklist::normalize_entry(process) else {
                return false;
            };
            let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
            if name.trim().is_empty() {
                cfg.media.aliases.remove(&key);
                return true;
            }
            let Some(alias) = crate::media::blacklist::normalize_alias(name) else {
                return false;
            };
            cfg.media.aliases.insert(key, alias);
            true
        }
        // ---------------- 快捷键 ----------------
        "hotkeys.enabled" => {
            let Some(v) = value.as_bool() else { return false };
            cfg.hotkeys.enabled = v;
            true
        }
        _ => {
            // v1.2.3（G4）：逐行「恢复默认」——`hotkeys.reset.<action>`。
            // v1.19.0（G2）：整组重置的 `hotkeys.reset` 已删除（快捷键卡底部的
            // 「全部恢复默认」按钮随需求 15 一起去掉，整节重置走右上角
            // `resetSection`），所以这里只剩逐行重置这一种写法。
            if let Some(action) = path.strip_prefix("hotkeys.reset.") {
                let Some(action) = crate::event::HotkeyAction::parse(action) else {
                    crate::log_warn!("设置页请求恢复未知快捷键动作：{path}");
                    return false;
                };
                set_binding(&mut cfg.hotkeys, action, HotkeyConfig::default_binding(action));
                return true;
            }
            // hotkeys.<action> = { modifiers, vk }
            if let Some(action) = path.strip_prefix("hotkeys.") {
                return apply_binding(&mut cfg.hotkeys, action, value);
            }
            crate::log_warn!("设置页请求了白名单之外的配置路径：{path}");
            false
        }
    }
}

/// `hotkeys.<action>` 的绑定写入。
fn apply_binding(cfg: &mut crate::config::HotkeyConfig, action: &str, value: &Value) -> bool {
    let (Some(mods), Some(vk)) = (value.get("modifiers"), value.get("vk")) else {
        return false;
    };
    let (Some(mods), Some(vk)) = (mods.as_u64(), vk.as_u64()) else {
        return false;
    };
    // 至少要有 Ctrl / Alt / Shift / Win 之一，且必须有一个键
    if mods == 0 || vk == 0 {
        return false;
    }
    let Some(action) = crate::event::HotkeyAction::parse(action) else {
        return false;
    };
    let b = HotkeyBinding {
        modifiers: (mods as u32) & 0x000F, // 只保留 ALT/CONTROL/SHIFT/WIN
        vk: vk as u32,
    };
    set_binding(cfg, action, b);
    true
}

/// 把某个动作的绑定写进配置（v1.2.3：`apply_binding` 与逐行「恢复默认」共用）。
fn set_binding(
    cfg: &mut crate::config::HotkeyConfig,
    action: crate::event::HotkeyAction,
    b: HotkeyBinding,
) {
    use crate::event::HotkeyAction as A;
    match action {
        A::PlayPause => cfg.play_pause = b,
        A::Prev => cfg.prev = b,
        A::Next => cfg.next = b,
        A::ToggleLyrics => cfg.toggle_lyrics = b,
        A::Mute => cfg.mute = b,
    }
}

/// 动作名（日志 / 冲突上报用）。
pub fn action_name(a: crate::event::HotkeyAction) -> &'static str {
    a.as_str()
}

/// 各分区是否已经全部等于默认值（v1.16.0 / G4）。
///
/// 只比较「恢复默认」会动的项（v1.21.0 / G6：判据完全按页面走）：
/// - `通用` **含数据目录**（`storage.data_dir` 是这一页的一部分）；
/// - `媒体筛选` 不含 `app_names` 实测缓存；
/// - `快捷键` 不含 `hotkeys_version` / `conflict_notified` 两个内部标记。
pub fn reset_section(cfg: &mut Config, section: &str) -> bool {
    let d = Config::default();
    match section {
        "group-appearance" => {
            cfg.appearance = d.appearance;
            cfg.ui = d.ui;
        }
        "group-lyrics" => cfg.lyrics = d.lyrics,
        "group-volume" => cfg.volume = d.volume,
        "group-blacklist" => {
            // v1.21.0：恢复默认 = 总开关也回到默认关闭（名单一并清空）
            cfg.media.enabled = d.media.enabled;
            cfg.media.mode = d.media.mode;
            cfg.media.blacklist.clear();
            cfg.media.whitelist.clear();
            // v2.2.0：自定义别名属于本页，恢复默认一并清空
            cfg.media.aliases.clear();
        }
        "group-hotkeys" => cfg.hotkeys = d.hotkeys,
        "group-general" => {
            cfg.general = d.general;
            // v1.21.0（G6）：数据目录属于这一页，恢复默认要一起回默认根。
            // 迁移 / 删旧目录的弹窗与 pending 标记由 `App` 负责。
            cfg.storage.data_dir = d.storage.data_dir.clone();
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn parse_set_message() {
        let m = parse(r#"{"type":"set","payload":{"path":"lyrics.enabled","value":true}}"#);
        assert_eq!(
            m,
            Some(Incoming::Set {
                path: "lyrics.enabled".into(),
                value: json!(true)
            })
        );
    }

    #[test]
    fn parse_action_and_record() {
        assert_eq!(
            parse(r#"{"type":"action","payload":"openLogDir"}"#),
            Some(Incoming::Action("openLogDir".into()))
        );
        assert_eq!(
            parse(r#"{"type":"record","payload":"start"}"#),
            Some(Incoming::Record(true))
        );
        assert_eq!(
            parse(r#"{"type":"record","payload":"stop"}"#),
            Some(Incoming::Record(false))
        );
        assert_eq!(
            parse(r#"{"type":"resetSection","payload":"group-lyrics"}"#),
            Some(Incoming::ResetSection("group-lyrics".into()))
        );
    }

    #[test]
    fn parse_install_update_message() {
        let tag = "https://github.com/Yi-One1/Barline/releases/download/v1.16.0";
        let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let msg = format!(
            r#"{{"type":"installUpdate","payload":{{"version":"1.16.0","setupUrl":"{tag}/Barline-v1.16.0-x64-setup.exe","digest":"{digest}","shaUrl":"{tag}/Barline-v1.16.0-x64-setup.exe.sha256"}}}}"#
        );
        assert_eq!(
            parse(&msg),
            Some(Incoming::InstallUpdate(crate::update::InstallUpdateRequest {
                version: "1.16.0".into(),
                setup_url: format!("{tag}/Barline-v1.16.0-x64-setup.exe"),
                digest: digest.into(),
                sha_url: format!("{tag}/Barline-v1.16.0-x64-setup.exe.sha256"),
            }))
        );
        // 新版只发 digest、不带 .sha256 也能解析
        let only_digest = format!(
            r#"{{"type":"installUpdate","payload":{{"version":"1.16.0","setupUrl":"{tag}/Barline-v1.16.0-x64-setup.exe","digest":"{digest}"}}}}"#
        );
        assert_eq!(
            parse(&only_digest),
            Some(Incoming::InstallUpdate(crate::update::InstallUpdateRequest {
                version: "1.16.0".into(),
                setup_url: format!("{tag}/Barline-v1.16.0-x64-setup.exe"),
                digest: digest.into(),
                sha_url: String::new(),
            }))
        );
        // 缺字段 / 类型不对：丢弃，不让页面把宿主搞崩。
        assert_eq!(parse(r#"{"type":"installUpdate","payload":{"version":"1.16.0"}}"#), None);
        assert_eq!(
            parse(r#"{"type":"installUpdate","payload":{"version":1,"setupUrl":"a","shaUrl":"b"}}"#),
            None
        );
    }

    #[test]
    fn parse_rejects_garbage() {
        assert_eq!(parse("not json"), None);
        assert_eq!(parse(r#"{"type":"unknown"}"#), None);
        assert_eq!(parse(r#"{"type":"set"}"#), None);
    }

    /// v1.16.0 / G2：设置窗口主题与强调色。只写 `cfg.ui`，不碰小组件的
    /// `cfg.appearance`；未知值回落默认档，类型错误拒绝。
    #[test]
    fn apply_set_ui_theme_and_accent() {
        use crate::config::{UiAccent, UiTheme};
        let mut c = Config::default();
        assert!(apply_set(&mut c, "ui.theme", &json!("dark")));
        assert_eq!(c.ui.theme, UiTheme::Dark);
        assert!(apply_set(&mut c, "ui.theme", &json!("custom")));
        assert_eq!(c.ui.theme, UiTheme::Custom);
        assert!(apply_set(&mut c, "ui.accent", &json!("purple")));
        assert_eq!(c.ui.accent, UiAccent::Purple);
        // 未知字符串回落默认档（旧页面 / 手改配置都安全）
        assert!(apply_set(&mut c, "ui.theme", &json!("bogus")));
        assert_eq!(c.ui.theme, UiTheme::Follow);
        assert!(apply_set(&mut c, "ui.accent", &json!("bogus")));
        assert_eq!(c.ui.accent, UiAccent::Orange);
        // 类型错误必须拒绝
        assert!(!apply_set(&mut c, "ui.theme", &json!(1)));
        assert!(!apply_set(&mut c, "ui.accent", &json!(null)));
        // 小组件外观完全不受影响
        assert_eq!(c.appearance.background_mode, BackgroundMode::Translucent);
    }

    /// v1.16.0 / G4：恢复默认只动自己那一节；数据目录、实测缓存、提示标记不参与。
    #[test]
    fn reset_section_only_touches_its_own_section() {
        use crate::config::FilterMode;
        let mut c = Config::default();
        // 先改一圈，确保不是「默认值碰巧相等」
        c.appearance.hover_alpha = 33;
        c.ui.theme = UiTheme::Dark;
        c.ui.accent = UiAccent::Purple;
        c.lyrics.enabled = true;
        c.lyrics.dirs.push(crate::config::LyricDir::local("D:\\lrc"));
        c.volume.step = 0.1;
        c.media.mode = FilterMode::Whitelist;
        c.media.blacklist = vec!["a.exe".into()];
        c.media.whitelist = vec!["b.exe".into()];
        c.media.app_names.insert("x".into(), "x.exe".into());
        c.media.aliases.insert("a.exe".into(), "我给它的名字".into());
        c.hotkeys.enabled = true;
        c.general.autostart = false;
        c.general.start_minimized = false;
        c.general.close_action = CloseAction::Quit;
        c.storage.data_dir = "D:\\data".into();

        // 外观：连同设置窗口主题一起回到默认
        assert!(reset_section(&mut c, "group-appearance"));
        assert_eq!(c.appearance, Config::default().appearance);
        assert_eq!(c.ui, Config::default().ui);
        assert_eq!(c.lyrics.dirs.len(), 2, "其它节不能动（默认下载目录 + 刚加的一条）");

        // 歌词：目录清空
        assert!(reset_section(&mut c, "group-lyrics"));
        assert_eq!(c.lyrics, Config::default().lyrics);
        assert_eq!(c.lyrics.dirs, Config::default().lyrics.dirs, "歌词目录回到默认（只剩下载目录）");

        // 媒体筛选：两份名单都清空，实测缓存保留
        assert!(reset_section(&mut c, "group-blacklist"));
        assert_eq!(c.media.mode, FilterMode::Blacklist);
        assert!(c.media.blacklist.is_empty() && c.media.whitelist.is_empty());
        assert_eq!(c.media.app_names.len(), 1, "app_names 是实测缓存");
        assert!(c.media.aliases.is_empty(), "v2.2.0：别名属于本页，恢复默认要清空");

        // 通用：整页恢复（含数据目录回默认根）；实测缓存不参与
        assert!(reset_section(&mut c, "group-general"));
        assert!(c.general.autostart, "本轮（G2）：整节恢复要把自启打回默认「开」");
        assert!(c.general.start_minimized, "整节恢复必须把「启动时最小化」打回默认开");
        assert_eq!(
            c.general.close_action,
            CloseAction::HideToTray,
            "整节恢复必须把「关闭窗口时」打回默认「隐藏到托盘」"
        );
        assert_eq!(
            c.storage.data_dir, "",
            "v1.21.0（G6）：数据目录属于「通用」页，恢复默认要一起回默认根"
        );
        assert_eq!(c.media.app_names.len(), 1, "实测缓存不属于任何一页");

        // 关于 / 未知分区拒绝
        assert!(!reset_section(&mut c, "group-about"));
        assert!(!reset_section(&mut c, "nope"));
    }

    #[test]
    fn apply_set_whitelisted_paths() {
        let mut c = Config::default();
        assert!(apply_set(&mut c, "lyrics.enabled", &json!(false)));
        assert!(!c.lyrics.enabled);
        assert!(apply_set(&mut c, "lyrics.karaoke_sweep", &json!(false)));
        assert!(!c.lyrics.karaoke_sweep);
        assert!(apply_set(
            &mut c,
            "appearance.background_mode",
            &json!("Translucent")
        ));
        assert_eq!(c.appearance.background_mode, BackgroundMode::Translucent);
        // v1.1.11：透明档 + 旧 blur 值迁移为半透明
        assert!(apply_set(
            &mut c,
            "appearance.background_mode",
            &json!("transparent")
        ));
        assert_eq!(c.appearance.background_mode, BackgroundMode::Transparent);
        assert!(apply_set(
            &mut c,
            "appearance.background_mode",
            &json!("blur")
        ));
        assert_eq!(c.appearance.background_mode, BackgroundMode::Translucent);
    }

    /// **v1.21.0（G2）**：`media.enabled` 不许从 `apply_set` 直接写——它会绕过
    /// 「同步 MediaIndex + 即时对账」。整节恢复默认则必须把开关打回关闭。
    #[test]
    fn media_enabled_requires_its_own_entry_and_resets_to_off() {
        let mut c = Config::default();
        assert!(!c.media.enabled, "新装默认关闭");
        assert!(
            !apply_set(&mut c, "media.enabled", &json!(true)),
            "apply_set 必须拒绝这条 path"
        );
        assert!(!c.media.enabled, "被拒绝的写入不许改动配置");

        c.media.enabled = true;
        c.media.blacklist = vec!["cloudmusic.exe".into()];
        assert!(reset_section(&mut c, "group-blacklist"));
        assert!(!c.media.enabled, "恢复默认 = 总开关回到关闭");
        assert!(c.media.blacklist.is_empty());
    }

    /// v1.1.1：行数固定单行，`lyrics.mode` 不再在白名单里——旧页面/旧脚本的
    /// set 请求必须被静默拒绝（返回 false，不 panic、不改配置）。
    #[test]
    fn apply_set_rejects_removed_lyrics_mode() {
        let mut c = Config::default();
        assert!(!apply_set(&mut c, "lyrics.mode", &json!("OneLine")));
        assert!(!apply_set(&mut c, "lyrics.mode", &json!("two_line")));
    }

    /// v1.7.0：`lyrics.write_back` 必须在白名单里（它是显式 match，
    /// 不加就被 `_` 分支静默拒绝——设置页的勾选会永远无效且不报错）。
    #[test]
    fn apply_set_lyrics_write_back() {
        let mut c = Config::default();
        assert!(apply_set(&mut c, "lyrics.write_back", &json!(false)));
        assert!(!c.lyrics.write_back);
        assert!(apply_set(&mut c, "lyrics.write_back", &json!(true)));
        assert!(c.lyrics.write_back);
        // 类型不对 → 拒绝，且不改配置
        assert!(!apply_set(&mut c, "lyrics.write_back", &json!("yes")));
        assert!(c.lyrics.write_back);
    }

    /// v1.8.0：`lyrics.local_first` 必须在白名单里（显式 match，不加就被 `_`
    /// 分支静默拒绝 → 开关永远无效且不报错），且**只接受 `as_bool()`**。
    #[test]
    fn apply_set_lyrics_local_first() {
        let mut c = Config::default();
        assert!(!c.lyrics.local_first, "默认 = 磁盘缓存优先");
        assert!(apply_set(&mut c, "lyrics.local_first", &json!(true)));
        assert!(c.lyrics.local_first);
        assert!(apply_set(&mut c, "lyrics.local_first", &json!(false)));
        assert!(!c.lyrics.local_first);
        // 类型不对 → 拒绝，且**配置不变**（A3.4）
        assert!(apply_set(&mut c, "lyrics.local_first", &json!(true)));
        for bad in [json!("yes"), json!("true"), json!(1), json!(0), json!(null)] {
            assert!(
                !apply_set(&mut c, "lyrics.local_first", &bad),
                "{bad} 不是 JSON 布尔，必须拒绝"
            );
            assert!(c.lyrics.local_first, "被拒绝的写入不许改动配置：{bad}");
        }
    }


    /// v1.2.2：「界面缩放」整项删除，白名单必须同时关掉这个口子——
    /// 旧客户端 / 脚本再发 set 也不能写进配置。
    #[test]
    fn apply_set_rejects_removed_ui_scale() {
        let mut c = Config::default();
        assert!(
            !apply_set(&mut c, "appearance.ui_scale", &json!(1.25)),
            "已删除的 appearance.ui_scale 必须被白名单拒绝"
        );
        assert!(!apply_set(&mut c, "appearance.ui_scale", &json!(1.0)));
    }

    #[test]
    fn apply_set_rejects_unknown_path() {
        let mut c = Config::default();
        assert!(!apply_set(&mut c, "general.something", &json!(1)));
        assert!(!apply_set(&mut c, "version", &json!(9)));
    }

    /// **点击行为白名单**：三条路径都只接受 `none` / `open_app`；
    /// 旧档位 `open_main` / `open_settings` 会被 `parse` 归并为 `open_app`，
    /// 布尔、数字、null 等错类型一律拒绝且**不改配置**。
    #[test]
    fn apply_set_click_actions() {
        use crate::config::ClickAction as C;
        let mut c = Config::default();
        assert_eq!(c.general.tray_single_click, C::None);
        assert_eq!(c.general.tray_double_click, C::OpenApp);
        assert_eq!(c.general.widget_double_click, C::OpenApp);

        for path in [
            "general.tray_single_click",
            "general.tray_double_click",
            "general.widget_double_click",
        ] {
            assert!(apply_set(&mut c, path, &json!("open_app")));
            assert!(apply_set(&mut c, path, &json!("none")));
        }
        assert_eq!(c.general.tray_single_click, C::None);
        assert_eq!(c.general.tray_double_click, C::None);
        assert_eq!(c.general.widget_double_click, C::None);

        // 旧档位只读兼容：写入也归并为 open_app
        assert!(apply_set(
            &mut c,
            "general.widget_double_click",
            &json!("open_settings")
        ));
        assert_eq!(c.general.widget_double_click, C::OpenApp);

        // 脏值 / 错类型：拒绝且不改配置
        for bad in [json!("yes"), json!(0), json!(1), json!(true), json!(null)] {
            assert!(
                !apply_set(&mut c, "general.widget_double_click", &bad),
                "非合法档位必须被拒绝：{bad}"
            );
            assert_eq!(
                c.general.widget_double_click,
                C::OpenApp,
                "被拒绝的写入不得改动配置（{bad}）"
            );
        }

        // 需求 13 + G4b：「显示小组件」已整体删除，旧路径落到白名单兜底被拒
        assert!(
            !apply_set(&mut c, "general.widget_hidden", &json!(true)),
            "已删除的设置不得再被写入"
        );
    }

    /// 本轮（G3）：`general.close_action` 只接受 `hide` / `quit`，
    /// 脏值与错类型一律拒绝且不改配置（同 `general.widget_double_click` 的纵深防御口径）。
    #[test]
    fn apply_set_close_action() {
        let mut c = Config::default();
        assert_eq!(
            c.general.close_action,
            CloseAction::HideToTray,
            "默认隐藏到托盘"
        );

        assert!(apply_set(&mut c, "general.close_action", &json!("quit")));
        assert_eq!(c.general.close_action, CloseAction::Quit, "改档必须真的写进配置");

        assert!(apply_set(&mut c, "general.close_action", &json!("hide")));
        assert_eq!(c.general.close_action, CloseAction::HideToTray);

        for bad in [json!("quit_app"), json!(0), json!(1), json!(true), json!(null)] {
            assert!(
                !apply_set(&mut c, "general.close_action", &bad),
                "非合法档位必须被拒绝：{bad}"
            );
            assert_eq!(
                c.general.close_action,
                CloseAction::HideToTray,
                "被拒绝的写入不得改动配置（{bad}）"
            );
        }
    }

    #[test]
    fn apply_set_rejects_wrong_type() {
        let mut c = Config::default();
        assert!(!apply_set(&mut c, "lyrics.enabled", &json!("yes")));
        assert!(!apply_set(&mut c, "volume.step", &json!("big")));
    }

    /// **v2.2.0**：「调节范围」两档都可写，非法值一律拒绝且不改配置。
    ///
    /// v1.1.17 曾把这里硬编码成「任何值都归一化为 System」，页面即使给了控件
    /// 也点不动。这条测试锁住恢复后的白名单口径（与 `VolumeScope` 的
    /// snake_case 表示逐字符一致）。
    #[test]
    fn apply_set_volume_scope_accepts_both_modes() {
        let mut c = Config::default();
        assert_eq!(
            c.volume.scope,
            VolumeScope::CurrentPlayer,
            "v2.2.0：默认当前播放器"
        );

        assert!(apply_set(&mut c, "volume.scope", &json!("current_player")));
        assert_eq!(c.volume.scope, VolumeScope::CurrentPlayer);

        assert!(apply_set(&mut c, "volume.scope", &json!("system")));
        assert_eq!(c.volume.scope, VolumeScope::System);

        for bad in [
            json!("player"),
            json!("CurrentPlayer"),
            json!(1),
            json!(null),
        ] {
            assert!(
                !apply_set(&mut c, "volume.scope", &bad),
                "非法档位必须被拒绝：{bad}"
            );
            assert_eq!(
                c.volume.scope,
                VolumeScope::System,
                "被拒绝的写入不得改动配置"
            );
        }
    }

    /// **v2.2.0**：音量默认范围是「当前播放器」，「恢复默认设置」也回到它。
    #[test]
    fn volume_scope_defaults_to_current_player() {
        assert_eq!(
            Config::default().volume.scope,
            VolumeScope::CurrentPlayer,
            "新装默认当前播放器"
        );
        let mut c = Config::default();
        c.volume.scope = VolumeScope::System;
        assert!(reset_section(&mut c, "group-volume"));
        assert_eq!(
            c.volume.scope,
            VolumeScope::CurrentPlayer,
            "恢复默认也必须回到当前播放器"
        );
    }

    /// **v2.2.0**：名单条目别名（只影响显示）。
    ///
    /// - 键走进程名归一化（`CloudMusic` → `cloudmusic.exe`）；
    /// - 空 `name` = 清除别名；
    /// - 非法键 / 超长值 / 错误类型一律拒绝，且不留下脏数据；
    /// - 不触碰名单本身（别名不是筛选规则）。
    #[test]
    fn apply_set_media_alias_sets_and_clears() {
        let mut c = Config::default();
        c.media.blacklist = vec!["cloudmusic.exe".into()];

        assert!(apply_set(
            &mut c,
            "media.alias",
            &json!({"process": "CloudMusic", "name": "  客厅网易云  "})
        ));
        assert_eq!(
            c.media.aliases.get("cloudmusic.exe").map(String::as_str),
            Some("客厅网易云"),
            "键要归一化、值要 trim"
        );
        assert_eq!(
            c.media.blacklist,
            vec!["cloudmusic.exe".to_string()],
            "别名不许改名单"
        );

        // 空名清除
        assert!(apply_set(
            &mut c,
            "media.alias",
            &json!({"process": "cloudmusic.exe", "name": "   "})
        ));
        assert!(c.media.aliases.is_empty());

        // 非法键 / 超长值 / 错误类型
        assert!(!apply_set(
            &mut c,
            "media.alias",
            &json!({"process": "a*b.exe", "name": "x"})
        ));
        assert!(!apply_set(
            &mut c,
            "media.alias",
            &json!({
                "process": "a.exe",
                "name": "长".repeat(crate::config::defaults::limits::ALIAS_MAX_LEN + 1)
            })
        ));
        assert!(!apply_set(&mut c, "media.alias", &json!("a.exe")));
        assert!(c.media.aliases.is_empty(), "被拒绝的写入不得留下脏数据");
    }

    /// v1.2.3（G4）：逐行「恢复默认」只动**目标那一组**，其它 5 组必须原样保留
    /// （否则用户精心改过的组合会被一个 ↺ 全清掉）。
    #[test]
    fn reset_one_hotkey_restores_that_binding() {
        use crate::event::HotkeyAction as A;
        use crate::config::defaults::mods;
        let mut c = Config::default();
        // 先把 6 组都改成非默认值，才能证明"只动一组"
        let custom = json!({"modifiers": mods::CONTROL | mods::ALT | mods::SHIFT, "vk": 0x51});
        for action in A::ALL {
            assert!(apply_set(
                &mut c,
                &format!("hotkeys.{}", action.as_str()),
                &custom
            ));
        }
        assert_eq!(c.hotkeys.prev.vk, 0x51);

        assert!(apply_set(&mut c, "hotkeys.reset.prev", &json!(true)));

        let want = HotkeyConfig::default_binding(A::Prev);
        assert_eq!(c.hotkeys.prev, want, "prev 必须回到默认 Ctrl+Alt+←");
        assert_eq!((c.hotkeys.prev.modifiers, c.hotkeys.prev.vk), (mods::CONTROL | mods::ALT, crate::config::defaults::vk::LEFT));
        // 其余 4 组不受影响（v1.19.0 / G4：`toggle_widget` 已随「显示小组件」一起删除）
        for action in [A::PlayPause, A::Next, A::ToggleLyrics, A::Mute] {
            let now = match action {
                A::PlayPause => c.hotkeys.play_pause,
                A::Next => c.hotkeys.next,
                A::ToggleLyrics => c.hotkeys.toggle_lyrics,
                A::Mute => c.hotkeys.mute,
                _ => unreachable!("只枚举四条非 prev 绑定"),
            };
            assert_eq!(now.vk, 0x51, "{} 被逐行恢复误伤", action.as_str());
            assert_eq!(now, custom_binding());
        }
    }

    /// 上面那条用的自定义绑定（与 JSON 里写的一致）。
    fn custom_binding() -> HotkeyBinding {
        use crate::config::defaults::mods;
        HotkeyBinding {
            modifiers: mods::CONTROL | mods::ALT | mods::SHIFT,
            vk: 0x51,
        }
    }

    /// 未知动作名必须被拒绝（不许 panic、不许静默成功）。
    #[test]
    fn reset_unknown_action_is_rejected() {
        let mut c = Config::default();
        assert!(!apply_set(&mut c, "hotkeys.reset.bogus", &json!(true)));
        assert!(!apply_set(&mut c, "hotkeys.reset.", &json!(true)));
        assert!(!apply_set(&mut c, "hotkeys.reset.PlayPause", &json!(true)));
        // v1.19.0（G2）：整组重置路径已删除（需求 15 去掉「全部恢复默认」按钮），
        // 写进来必须被白名单拒掉，不能悄悄把热键全打回默认值。
        c.hotkeys.prev.vk = 0x51;
        assert!(!apply_set(&mut c, "hotkeys.reset", &json!(true)));
        assert_eq!(c.hotkeys.prev.vk, 0x51, "被拒的整组重置不得改动配置");
        // 逐行重置仍然可用
        assert!(apply_set(&mut c, "hotkeys.reset.prev", &json!(true)));
        assert_eq!(
            c.hotkeys.prev,
            HotkeyConfig::default_binding(crate::event::HotkeyAction::Prev)
        );
    }

    /// `default_binding` 必须与 `HotkeyConfig::default()` 逐项一致（防两处漂移）。
    #[test]
    fn default_binding_matches_default_config() {
        let d = HotkeyConfig::default();
        for (action, binding) in crate::hotkey::bindings(&d) {
            assert_eq!(HotkeyConfig::default_binding(action), *binding, "{:?}", action);
        }
    }

    #[test]
    fn apply_binding_sets_hotkey() {
        let mut c = Config::default();
        assert!(apply_set(
            &mut c,
            "hotkeys.prev",
            &json!({"modifiers": 7, "vk": 81})
        ));
        assert_eq!(c.hotkeys.prev.modifiers, 7);
        assert_eq!(c.hotkeys.prev.vk, 81);
    }

    #[test]
    fn apply_binding_rejects_empty() {
        let mut c = Config::default();
        assert!(!apply_set(
            &mut c,
            "hotkeys.prev",
            &json!({"modifiers": 0, "vk": 81})
        ));
        assert!(!apply_set(&mut c, "hotkeys.prev", &json!({"modifiers": 3})));
    }

    /// v2.0.0：按路径删**本地**目录；旧键 `lyrics.local_dirs_*` 已下线，必须走兜底。
    #[test]
    fn dirs_remove_only_touches_local_entries() {
        let mut c = Config::default();
        c.lyrics
            .dirs
            .push(crate::config::LyricDir::local("D:/lyrics"));
        assert!(
            !apply_set(&mut c, "lyrics.local_dirs_add", &json!("E:/other")),
            "已删除的 add 路径必须走兜底并返回 false（忽略，不报错）"
        );
        assert!(
            !apply_set(&mut c, "lyrics.local_dirs_remove", &json!("D:/lyrics")),
            "旧键必须走兜底：它匹配不到任何分支"
        );
        assert!(apply_set(
            &mut c,
            "lyrics.dirs_remove",
            &json!("D:/lyrics")
        ));
        assert_eq!(
            c.lyrics.dirs,
            Config::default().lyrics.dirs,
            "删完只剩默认下载目录"
        );
    }

    /// 下载目录**删不掉**：按路径删除只对 `kind = local` 生效。
    #[test]
    fn download_dir_cannot_be_removed() {
        let mut c = Config::default();
        let dl = c
            .lyrics
            .download()
            .expect("默认必须有下载目录")
            .resolved();
        assert!(
            !apply_set(
                &mut c,
                "lyrics.dirs_remove",
                &json!(dl.to_string_lossy())
            ),
            "下载目录不许被删"
        );
        assert!(c.lyrics.download().is_some(), "下载目录必须还在");
    }

    /// 「恢复默认」把下载目录的自定义路径清空 → 重新跟随数据目录。
    #[test]
    fn download_dir_reset_clears_custom_path() {
        let mut c = Config::default();
        {
            let d = c
                .lyrics
                .dirs
                .iter_mut()
                .find(|d| d.kind == crate::config::LyricDirKind::Download)
                .unwrap();
            d.path = "E:\\my-lyrics".into();
        }
        assert!(apply_set(&mut c, "lyrics.download_reset", &json!(true)));
        assert_eq!(
            c.lyrics.download().unwrap().resolved(),
            crate::platform::download_dir(),
            "重置后必须回到 <数据目录>\\lyrics"
        );
        // 已经是默认值时再点一次不算改动（不落盘、不刷界面）
        assert!(!apply_set(&mut c, "lyrics.download_reset", &json!(true)));
    }

    /// v2.0.0（G5）：拖拽排序 set 键——按路径数组重排、保序、非法 payload 拒绝。
    #[test]
    fn dirs_reorder_is_accepted_and_preserves_order() {
        let mut c = Config::default();
        c.lyrics
            .dirs
            .insert(0, crate::config::LyricDir::local("D:\\a"));
        c.lyrics
            .dirs
            .push(crate::config::LyricDir::local("E:\\b"));
        let dl = c
            .lyrics
            .download()
            .expect("默认必须有下载目录")
            .resolved()
            .to_string_lossy()
            .to_string();

        assert!(apply_set(
            &mut c,
            "lyrics.dirs_reorder",
            &json!(["E:\\b", dl, "D:\\a"])
        ));
        assert_eq!(
            c.lyrics.dirs,
            vec![
                crate::config::LyricDir::local("E:\\b"),
                crate::config::LyricDir::download_default(),
                crate::config::LyricDir::local("D:\\a"),
            ],
            "必须按数组顺序落盘，下载目录可排到中间"
        );

        // 非数组 / 空数组 / 全是非法项 → 拒绝（旧页面残留的脏 payload 不生效）
        assert!(!apply_set(&mut c, "lyrics.dirs_reorder", &json!("E:\\b")));
        assert!(!apply_set(&mut c, "lyrics.dirs_reorder", &json!([])));
        assert!(!apply_set(
            &mut c,
            "lyrics.dirs_reorder",
            &json!(["Z:\\nope", 1, null])
        ));
    }



    /// add：表内进程名（CloudMusic）→ `Added(Verified)`；大小写/路径/无后缀都归一化。
    #[test]
    fn apply_blacklist_add_verified_for_table_process() {
        let cfg = &mut Config::default();
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());
        let out = apply_blacklist(cfg, "media.blacklist_add", &json!("  CloudMusic  "), &idx);
        assert_eq!(out, BlacklistOutcome::Added(KeyRecognition::Verified));
        assert_eq!(cfg.media.blacklist, vec!["cloudmusic.exe".to_string()]);
    }

    /// add：从未出现过的名字 → `Added(Unverified)`（U1=B 失败不静默的桥接层落点）。
    /// 重复添加（任何大小写/形态）→ `Duplicate`，且不产生第二条。
    #[test]
    fn apply_blacklist_add_unverified_for_unknown_process() {
        let cfg = &mut Config::default();
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());
        let out = apply_blacklist(cfg, "media.blacklist_add", &json!("zzz-test.exe"), &idx);
        assert_eq!(out, BlacklistOutcome::Added(KeyRecognition::Unverified));
        assert_eq!(cfg.media.blacklist, vec!["zzz-test.exe".to_string()]);
        // 同一条的其它形态 → Duplicate（重复判定先于识别判定）
        let out = apply_blacklist(cfg, "media.blacklist_add", &json!("ZZZ-TEST"), &idx);
        assert_eq!(out, BlacklistOutcome::Duplicate);
        assert_eq!(cfg.media.blacklist.len(), 1);
        // 添加成功后缓存里学到了它 → 同名键变 Verified（同源判据）
        let mut learned = crate::config::MediaConfig::default();
        learned.app_names.insert("a!b".into(), "zzz-test.exe".into());
        let idx2 = crate::media::blacklist::MediaIndex::new(&learned);
        let mut cfg2 = Config::default();
        let out = apply_blacklist(&mut cfg2, "media.blacklist_add", &json!("zzz-test"), &idx2);
        assert_eq!(out, BlacklistOutcome::Added(KeyRecognition::Verified));
    }

    /// add：非法字符 / 空串 / 超长 / 满 200 → 各自的分档。
    #[test]
    fn apply_blacklist_add_rejects_invalid_empty_too_long_full() {
        use crate::media::blacklist::NormError;
        let cfg = &mut Config::default();
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!("a*b.exe"), &idx),
            BlacklistOutcome::Invalid(NormError::InvalidChar)
        );
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!(""), &idx),
            BlacklistOutcome::Invalid(NormError::Empty)
        );
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!(".exe"), &idx),
            BlacklistOutcome::Invalid(NormError::Empty)
        );
        let long = format!("{}.exe", "a".repeat(300));
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!(long), &idx),
            BlacklistOutcome::Invalid(NormError::TooLong)
        );
        // 满 200
        for i in 0..crate::config::defaults::limits::BLACKLIST_MAX_ENTRIES {
            cfg.media.blacklist.push(format!("app{i}.exe"));
        }
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!("overflow.exe"), &idx),
            BlacklistOutcome::Full
        );
        assert_eq!(cfg.media.blacklist.len(), crate::config::defaults::limits::BLACKLIST_MAX_ENTRIES);
        // 非 string value → Invalid(Empty)（toast「请输入进程名」）
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_add", &json!(42), &idx),
            BlacklistOutcome::Invalid(NormError::Empty)
        );
    }

    /// remove：归一化后精确删除（大小写不敏感）；不存在 → NotFound。
    #[test]
    fn apply_blacklist_remove_normalizes_and_reports_not_found() {
        let cfg = &mut Config::default();
        cfg.media.blacklist = vec!["cloudmusic.exe".into()];
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());
        // 无后缀 / 大小写 / 路径形态都能删掉同一条
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_remove", &json!("C:\\x\\CloudMusic"), &idx),
            BlacklistOutcome::Removed
        );
        assert!(cfg.media.blacklist.is_empty());
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_remove", &json!("cloudmusic.exe"), &idx),
            BlacklistOutcome::NotFound
        );
    }

    /// clear：只清 blacklist，**绝不清 app_names**（D12：缓存是实测事实）。
    #[test]
    fn apply_blacklist_clear_keeps_learned_app_names() {
        let cfg = &mut Config::default();
        cfg.media.blacklist = vec!["a.exe".into(), "b.exe".into()];
        cfg.media
            .app_names
            .insert("x!y".into(), "real.exe".into());
        let idx = crate::media::blacklist::MediaIndex::new(&cfg.media);
        assert_eq!(
            apply_blacklist(cfg, "media.blacklist_clear", &json!(true), &idx),
            BlacklistOutcome::Cleared
        );
        assert!(cfg.media.blacklist.is_empty());
        assert_eq!(cfg.media.app_names.len(), 1, "app_names 不许被 clear 连带清掉");
    }

    /// apply_set 显式拒绝黑名单三条 path（纵深防御：防旧页面/注入脚本绕过归一化）。
    #[test]
    fn apply_set_rejects_media_blacklist_paths() {
        let mut c = Config::default();
        for path in [
            "media.blacklist_add",
            "media.blacklist_remove",
            "media.blacklist_clear",
        ] {
            assert!(!apply_set(&mut c, path, &json!("cloudmusic.exe")), "{path} 必须被拒绝");
        }
        assert!(c.media.blacklist.is_empty(), "被拒绝的写入不许改动配置");
    }

    /// **v1.12.0 白名单**：与黑名单共用同一入口——归一化、去重、删除、清空。
    #[test]
    fn apply_whitelist_add_remove_clear() {
        let mut cfg = Config::default();
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());

        // add：归一化 + Verified，只动白名单不动黑名单
        let out = apply_blacklist(&mut cfg, "media.whitelist_add", &json!("  CloudMusic  "), &idx);
        assert_eq!(out, BlacklistOutcome::Added(KeyRecognition::Verified));
        assert_eq!(cfg.media.whitelist, vec!["cloudmusic.exe".to_string()]);
        assert!(cfg.media.blacklist.is_empty(), "加白名单不许顺手写黑名单");

        // 重复（其它形态）→ Duplicate
        let out = apply_blacklist(&mut cfg, "media.whitelist_add", &json!("CLOUDMUSIC"), &idx);
        assert_eq!(out, BlacklistOutcome::Duplicate);
        assert_eq!(cfg.media.whitelist.len(), 1);

        // remove：归一化后精确删除；再删 → NotFound
        let out = apply_blacklist(&mut cfg, "media.whitelist_remove", &json!("C:////x////CloudMusic"), &idx);
        assert_eq!(out, BlacklistOutcome::Removed);
        assert!(cfg.media.whitelist.is_empty());
        let out = apply_blacklist(&mut cfg, "media.whitelist_remove", &json!("cloudmusic.exe"), &idx);
        assert_eq!(out, BlacklistOutcome::NotFound);

        // clear：只清白名单，不影响黑名单与 app_names
        cfg.media.whitelist.push("a.exe".into());
        cfg.media.blacklist.push("b.exe".into());
        cfg.media.app_names.insert("x!y".into(), "real.exe".into());
        let out = apply_blacklist(&mut cfg, "media.whitelist_clear", &json!(null), &idx);
        assert_eq!(out, BlacklistOutcome::Cleared);
        assert!(cfg.media.whitelist.is_empty());
        assert_eq!(cfg.media.blacklist, vec!["b.exe".to_string()], "清白的不能连带清黑的");
        assert_eq!(cfg.media.app_names.len(), 1);
    }

    /// **两份名单可以重叠（v1.13.0 取消互斥）**：同一应用允许同时待在两张表里。
    ///
    /// 依据是语义而不是宽容：`media.mode` 一次只让一份生效，重叠不会产生矛盾；
    /// 反过来强制互斥会让「用户在黑名单模式里也把常用播放器记一笔白名单」
    /// 变得做不到——而这恰恰是切模式时的常见用法。
    #[test]
    fn whitelist_and_blacklist_may_overlap() {
        let idx = crate::media::blacklist::MediaIndex::new(&crate::config::MediaConfig::default());
        let mut cfg = Config::default();

        // 黑 → 白：同一应用（不同写法，归一化后同形）不该被拒
        assert_eq!(
            apply_blacklist(&mut cfg, "media.blacklist_add", &json!("cloudmusic.exe"), &idx),
            BlacklistOutcome::Added(KeyRecognition::Verified)
        );
        assert_eq!(
            apply_blacklist(&mut cfg, "media.whitelist_add", &json!("CloudMusic"), &idx),
            BlacklistOutcome::Added(KeyRecognition::Verified)
        );
        assert_eq!(cfg.media.blacklist, vec!["cloudmusic.exe".to_string()]);
        assert_eq!(cfg.media.whitelist, vec!["cloudmusic.exe".to_string()], "两边各留一份");

        // 白 → 黑
        let mut cfg = Config::default();
        assert_eq!(
            apply_blacklist(&mut cfg, "media.whitelist_add", &json!("spotify.exe"), &idx),
            BlacklistOutcome::Added(KeyRecognition::Verified)
        );
        assert_eq!(
            apply_blacklist(&mut cfg, "media.blacklist_add", &json!("Spotify"), &idx),
            BlacklistOutcome::Added(KeyRecognition::Verified)
        );
        assert_eq!(cfg.media.whitelist, vec!["spotify.exe".to_string()]);
        assert_eq!(cfg.media.blacklist, vec!["spotify.exe".to_string()]);

        // 但**同一张表**里重复仍然拒绝（Duplicate 仍然有效）
        assert_eq!(
            apply_blacklist(&mut cfg, "media.blacklist_add", &json!("spotify"), &idx),
            BlacklistOutcome::Duplicate
        );
    }

    /// apply_set 同样拒绝白名单三条 path（纵深防御与黑名单完全对称）。
    #[test]
    fn apply_set_rejects_media_whitelist_paths() {
        let mut c = Config::default();
        for path in [
            "media.whitelist_add",
            "media.whitelist_remove",
            "media.whitelist_clear",
        ] {
            assert!(!apply_set(&mut c, path, &json!("cloudmusic.exe")), "{path} 必须被拒绝");
        }
        assert!(c.media.whitelist.is_empty(), "被拒绝的写入不许改动配置");
    }

    /// **v1.11.0 / D6**：`BlacklistOutcome::BadPath` 的三条产出路径各钉一条。
    ///
    /// 这个结果在 UI 侧是「静默记日志、不打扰用户」（`app.rs` 的 `other =>` 臂），
    /// 一旦被误改成 `Removed` / `NotFound`，用户会看到一条假的「已移除」提示，
    /// 而配置其实没动。三条来源：值不是字符串、entry 归一化失败、path 不认识。
    #[test]
    fn apply_blacklist_bad_path_covers_three_sources_and_keeps_config() {
        let mut cfg = Config::default();
        cfg.media.blacklist.push(String::from("cloudmusic.exe"));
        let before = cfg.media.blacklist.clone();
        let idx = crate::media::blacklist::MediaIndex::new(&cfg.media);

        for (path, value, why) in [
            ("media.blacklist_remove", json!(42), "值不是字符串"),
            ("media.blacklist_remove", json!(""), "entry 归一化失败"),
            (
                "media.blacklist_unknown",
                json!("cloudmusic.exe"),
                "path 不认识",
            ),
        ] {
            assert_eq!(
                apply_blacklist(&mut cfg, path, &value, &idx),
                BlacklistOutcome::BadPath,
                "{why}（path={path}）必须返回 BadPath"
            );
            assert_eq!(
                cfg.media.blacklist, before,
                "{why}：BadPath 不许改动配置（否则 UI 静默、配置却变了）"
            );
        }
    }

}
