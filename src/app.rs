//! 状态层（`ARCHITECTURE.md` §3.3 / §7.7）。
//!
//! `AppState` 是**唯一真相源**，里面没有任何 `HWND` / COM 指针，因此可单测。
//! `App::reduce(AppEvent) -> Vec<Effect>` 是纯函数；`App::apply(Vec<Effect>)` 才碰句柄。
//!
//! ## 处理范围（v1.8.1 / G6 清理后）
//!
//! `reduce()` 覆盖 `AppEvent` **全部 15 个变体**，没有兜底臂（见 `event.rs` 顶部的
//! 说明）：新增变体时编译器会直接报「未覆盖的模式」，不会静默吞成一条 debug 日志。
//!
//! 「Explorer 重启 / 显示配置变化 / 第二实例」这三类过去靠事件变体驱动的路径，
//! 现在是方法直调：`widget_wnd` 的窗口消息处理里直接调
//! [`App::on_taskbar_created`] / [`App::on_display_changed`] / [`App::on_second_instance`]。
//!
//! ## 与 M1 的三处行为变化
//!
//! 1. **可见性门控真的生效了**（M1 恒显）。~~`NoSession` / 用户隐藏 / 任务栏收起~~ →
//!    只剩「任务栏收起」一门：v1.14.0 起 `NoSession` 显示图标态，v1.19.0 / G4b
//!    删除了全部用户隐藏入口（小组件常显）。
//! 2. **静止态背景完全透明**：不再常驻画 `CAPSULE_BG`，只有悬停才画背景层。
//! 3. **主题不再每次重排都被重置**（M1 的 `state.theme = Theme::default()` 会抹掉采样结果）。

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Receiver;
use std::time::Instant;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetDoubleClickTime, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, KillTimer, MessageBoxW, PostMessageW, PostQuitMessage,
    SetTimer, GWL_EXSTYLE, IDYES, MB_ICONWARNING, MB_SETFOREGROUND, MB_YESNO, WS_EX_TOPMOST,
};
use windows::Win32::Foundation::POINT;

use crate::config::{CloseAction, Config};
use crate::event::{
    AppEvent, Effect, LyricRequest, MediaCommand, SettingsEntry, UpdateEvent, WidgetInput,
};
use crate::i18n::{self, Lang};
use crate::lyric::service::LyricService;
use crate::lyric::{LyricDraw, LyricStatus, LyricView};
use crate::media::blacklist::MediaIndex;
use crate::media::{self, MediaService, Ms, NowPlaying, PlaybackState};
use crate::platform::dpi::scale_for;
use crate::platform::wake::{
    EventSink, WakeHwnd, WM_BARLINE_APPBAR, WM_BARLINE_MENU, WM_BARLINE_MENU_DONE,
};
use crate::platform::wide::to_wide;
use crate::render::layout::{self, TaskbarEdge, WidgetForm, WidgetLayout};
use crate::render::sampler::{CoverageMap, SampleRequest, Sampler};
use crate::render::text::TextKind;
use crate::render::theme::Theme;
use crate::render::Renderer;
use crate::taskbar::geometry::{self, TaskbarGeometry};
use crate::taskbar::host::{HostMode, TaskbarHost};
use crate::ui::hit::HitTarget;
use crate::ui::interaction::Interaction;
use crate::ui::menu::{self, MenuCommand};
use crate::ui::widget_wnd::{self, TIMER_ANIM, TIMER_CLICK, TIMER_LYRIC};

/// 交互修饰态（PRD 机器 C）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoverState {
    #[default]
    Idle,
    Hover,
    Seeking,
    VolumeHud,
}

/// 乐观更新的临时覆盖（1s 内未收到会话更新则回滚）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptimisticOverride {
    pub kind: OptimisticKind,
    /// 相对于启动的单调毫秒
    pub until_ms: u64,
}

/// 乐观更新的种类。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimisticKind {
    Playing,
    Paused,
    NextTrack,
    PrevTrack,
}

/// 应用状态。**纯数据，无 Win32 句柄**。
#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub playing: NowPlaying,
    pub lyrics: LyricView,
    pub theme: Theme,
    pub layout: WidgetLayout,
    /// 交互修饰态（PRD 机器 C）
    pub hover: HoverState,
    /// 悬停背景不透明度 0.0..=1.0（M2 新增：淡入 120ms / 淡出 200ms）
    pub hover_alpha: f32,
    /// 歌词行不透明度 0.0..=1.0（v1.1.1：歌词开关宽度过渡期间同步淡入/淡出），
    /// 由 `App` 按 `lyric_w / LYRIC_W` 推导后写入，painter 只读
    pub lyric_alpha: f32,
    /// 跑马灯本帧是否激活（歌词形态 + 非占位 + 自然宽超出视口 > 0.5px）
    pub lyric_marquee: bool,
    /// 跑马灯当前偏移（文本左移量 0..=excess；`sync_lyric_scroll` 写入，painter 只读）
    pub lyric_scroll_offset: f32,
    /// 当前按下的按钮（M2 新增：画按下态）
    pub pressed: Option<HitTarget>,
    /// 当前指针悬停的目标（v1.5.0 起用于悬停反馈；G4 的光晕 / 缩放复用）
    ///
    /// 与 [`AppState::pressed`] 走**同一条通道**：由 `Interaction` 维护，
    /// `sync_interaction` 每帧拷进来，painter 只读。`None` = 指针不在任何控件上。
    /// （v1.19.0 / G4b：右上角 × 已删除，可悬停目标只剩播控三键与封面）
    pub hover_target: Option<HitTarget>,
    /// 播控三键的悬停放大进度 0.0..=1.0（v2.4.0）：`[上一首, 播放/暂停, 下一首]`。
    /// 由 `Interaction` 的 16ms 动画帧推进，painter 只读；命中区不随缩放变化。
    pub button_hover: [f32; 3],
    /// 任务栏自动隐藏且已收起（门控 2）
    pub taskbar_collapsed: bool,
    /// 最终可见性
    pub visible: bool,
    /// 拖动中的临时位置（毫秒），仅 Seeking 态有意义
    pub seek_preview_ms: Ms,
    /// 音量 HUD 当前值 0..=1
    pub volume_hud: f32,
    /// 音量 HUD 剩余毫秒
    pub volume_hud_left_ms: u32,
    /// 乐观更新的临时覆盖
    pub optimistic: Option<OptimisticOverride>,
    /// 几何代次，尺寸 / 位置变化时 +1，用于丢弃过期背景
    pub geometry_epoch: u64,
    /// 切歌瞬间的旧歌词转场：`(当前行, 开始时刻)`，150ms 后清空。
    /// 转场 = 120ms 淡出 + 150ms 上移（M3 遗留 P2）。v1.1.1 起没有下一行。
    ///
    /// 存的是**字符串副本**而不是引用：切歌时 `lyrics` 会被换成 Loading，
    /// 旧那首的 `Arc<Lyrics>` 随时可能被释放。
    pub lyric_fade: Option<(String, Instant)>,
    /// 前台窗口是否**全屏**（v1.4.4 / G2-B2）。
    ///
    /// 由 `sync_capture_freeze` 每秒顺带算出（与截图态探测共用**同一次**
    /// `foreground_info()` 查询，零新增跨进程调用），心跳采样据此跳过：
    /// 全屏视频 / 游戏时读桌面既贵又没意义。
    ///
    /// 只影响「静止态心跳」这一条路径——悬停进入 / 换壁纸 / 几何变化 / 退出截图态
    /// 仍然立即采样（用户能感知的路径一条都不许变慢）。
    ///
    /// **必须配合 [`AppState::foreground_monitor`] 一起看**：只有全屏窗口就在
    /// 小组件那块屏上时，跳过心跳才有意义（见 [`same_monitor`]）。
    pub foreground_fullscreen: bool,
    /// 前台窗口所在显示器的**整块**矩形（v1.4.4 补丁，物理像素）。
    ///
    /// 来自 `ForegroundInfo::monitor`（同一次 `foreground_info()` 查询就有，零新增调用）。
    /// 与 [`App::widget_monitor`] 比较即可知道「全屏的那块屏是不是小组件所在的那块」：
    /// 副屏全屏视频不该让主屏的字色自适应停摆。拿不到时全 0。
    pub foreground_monitor: RECT,
    /// **全屏遮挡态**（v1.5.6 / G3.5-A）：窗口仍 `visible`，只降 Z 序 + 静止降载。
    ///
    /// 由 appbar 的 `ABN_FULLSCREENAPP`（事件驱动主路径）与 1s 心跳对账共同翻转：
    /// `true` → `TaskbarHost::set_z_demoted(true)` 把窗口压到 `HWND_BOTTOM`，
    /// 让全屏窗口直接盖住它，**永不 `SW_HIDE`**；同时动画 / 歌词定时器停摆、
    /// 媒体线程暂停分层轮询、`redraw` / `ensure_on_top` / `request_backdrop` 全部跳过。
    /// 退出时事件到达即刻恢复 `HWND_TOPMOST`，窗口一直都在，不存在「1 秒延迟」。
    pub frozen: bool,
    /// 小组件 Z 序是否已降到 `HWND_BOTTOM`（与 `frozen` 同步，供门控双保险）。
    pub z_demoted: bool,
}

impl AppState {
    /// PRD 5.2 可见性门控。
    ///
    /// v1.19.0（G4b）：**用户隐藏来源全部删除**（原来有「显示小组件」配置、
    /// 托盘菜单项、`Ctrl+Alt+H`、右上角 × 四条路径）。用户裁决「本软件的用处
    /// 就是小组件，不存在隐藏小组件的需求」——小组件常驻，只剩一个隐藏来源：
    /// 任务栏自身自动隐藏后收起（门控 2）。
    pub fn compute_visible(&self) -> bool {
        if self.taskbar_collapsed {
            return false;
        }
        // v1.14.0：`NoSession` **不再隐藏**——改为显示双音符图标态（用户拍板）。
        // 图标态本身是 `WidgetForm::Icon`，由 `relayout_with` 决定形态。
        true
    }

    /// 叠加乐观更新后的「有效播放态」。
    ///
    /// 按钮图标与进度推进都读它，这样点下 ⏸ 后 200ms 内图标就会变成 ▶（PRD P0-04），
    /// 而不用等媒体线程下一轮轮询。
    pub fn effective_state(&self) -> PlaybackState {
        match self.optimistic.map(|o| o.kind) {
            Some(OptimisticKind::Playing) => PlaybackState::Playing,
            Some(OptimisticKind::Paused) => PlaybackState::Paused,
            _ => self.playing.state,
        }
    }

    /// 进度条应填充的比例（0..=1）。**唯一出处**（v1.11.0 / D-6）。
    ///
    /// 渲染（`render/painter.rs::draw_progress`）与测试都调这里，不允许再出现第二份
    /// 内联公式——两份副本的后果是「测试全绿、屏幕画错」。
    ///
    /// 分支优先级：
    /// 1. 拖动预览：松手前用 `seek_preview_ms`，否则圆点不跟手；
    /// 2. 正常播放位置；`duration <= 0`（播放器不报时长，如网易云）恒 0。
    ///
    /// **v2.2.0**：音量提示已改成独立胶囊，进度条永远只表示歌曲进度；
    /// 这里不再有「音量 HUD 压过歌曲进度」的分支（旧分支会让滚轮调音量时
    /// 整条横条跳成音量值，看起来像歌曲进度乱跳）。
    pub fn progress_fraction(&self) -> f32 {
        let dur = self.playing.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        if dur <= 0 {
            return 0.0;
        }
        let pos = if self.hover == HoverState::Seeking {
            self.seek_preview_ms
        } else {
            self.playing.position_now()
        };
        (pos as f32 / dur as f32).clamp(0.0, 1.0)
    }

    /// 歌词应该用的时间轴（PRD P0-09 / T12 第 6 条）。
    ///
    /// 拖动进度条时用预览位置——否则用户拖到 3:00 而歌词还停在 1:20，
    /// 松手瞬间才跳变。暂停时 `position_now()` 返回采样值，扫光自然停住。
    pub fn lyric_time(&self) -> Ms {
        if self.hover == HoverState::Seeking {
            self.seek_preview_ms
        } else {
            self.playing.position_now()
        }
    }

    /// 这一帧要画的歌词。渲染层与 UI 层共用同一份推导，避免两边算法漂移。
    pub fn lyric_draw(&self, lang: Lang) -> LyricDraw<'_> {
        self.lyrics.draw(self.lyric_time(), lang)
    }
}

/// 应用主体。持有句柄与副作用执行器。
pub struct App {
    pub state: AppState,
    pub config: Config,
    lang: Lang,
    sink: EventSink<AppEvent>,
    rx: Receiver<AppEvent>,
    /// 自动更新是否正在进行（防连点；结束后由失败事件复位）
    update_in_progress: bool,
    msg_hwnd: HWND,
    widget: Option<TaskbarHost>,
    /// 托盘图标（T14）。`None` 表示创建失败（不影响小组件）
    tray: Option<crate::ui::tray::Tray>,
    /// 托盘双击后紧跟的那条左键抬起要吞掉，避免把单击动作再排一次。
    tray_suppress_left_up: bool,
    /// 全局快捷键（T15）
    hotkeys: crate::hotkey::Hotkeys,
    /// 设置页（T13）
    settings: crate::settings::SettingsService,
    /// 设置页最后一次停留的分区（v1.12.0 / G1b）。
    ///
    /// **只在内存里**：进程退出即清空——用户要求「关窗再开停在上次分区，
    /// 但进程重启后回到第一个分区」，所以它刻意不写 config.json。
    ///
    /// 类型是 `Option<&'static str>` 而不是 `String`：值只能来自
    /// [`SETTINGS_SECTIONS`] 里的常量（经 [`accept_section`] 过滤），
    /// 从类型上就杜绝了「存进一个不存在的 DOM id，下次打开把用户送进空白页」。
    last_section: Option<&'static str>,
    /// 模块句柄（建设置窗口 / 加载图标用）
    hinstance: HINSTANCE,
    renderer: Option<Renderer>,
    media: Option<MediaService>,
    lyric: Option<LyricService>,
    /// UI 线程与媒体线程共享的黑名单 / 真实名索引（v1.9.0 / G7）。
    /// 媒体线程每轮 tick 读它做纯内存判定；UI 线程在配置变化时 `set` 整组同步。
    index: Arc<MediaIndex>,
    sampler: Option<Sampler>,
    geometry: Option<TaskbarGeometry>,
    /// 小组件当前的屏幕矩形（由 `relayout` 算好，`redraw` 直接用）
    target_rect: RECT,
    interact: Interaction,
    started: Instant,
    /// 上一帧的 alpha 覆盖率图（交给采样线程剔除自遮挡）
    last_coverage: Option<Arc<CoverageMap>>,
    /// 动画定时器当前是否已挂
    anim_timer_on: bool,
    /// 歌词推进定时器当前是否已挂（仅在「播放中 + 歌词就绪」时存在）
    lyric_timer_on: bool,
    /// 歌词区当前宽度（逻辑像素，**动画中间值** 0..=160）
    lyric_w: f32,
    /// 歌词区宽度过渡（PRD P0-06 的 200ms 收合，v1.1 起为宽度而非高度）
    lyric_anim: Option<WidthAnim>,
    /// 上一帧的歌词绘制指纹，用来跳过无变化的重绘
    last_lyric_key: Option<(Option<usize>, i32)>,
    /// 上一帧的**像素指纹**（`frame_hash`）。相同就完全不碰 D2D / UpdateLayeredWindow
    last_frame_hash: Option<u64>,
    /// 被指纹去重跳过的帧数（诊断用）
    skipped_frames: u64,
    /// 上一轮几何探测是否失败（避免日志刷屏）
    geom_failed: bool,
    /// 右键菜单正在打开（v1.1.14 问题 12）：期间暂停 `ensure_on_top`——
    /// 1s 心跳把 topmost 的小组件抬到菜单之上会遮住菜单内容
    menu_open: bool,
    /// 当前那份菜单的窗口句柄（v1.20.0 / G5）：0 表示没有。
    ///
    /// 用途一：菜单开着时又右键 → `flyout::close_now` 立刻关旧、再按新锚点开新。
    /// 用途二：`WM_BARLINE_MENU_DONE` 的 `lparam` 会和它比对，对不上说明是**旧菜单**
    /// 迟到的「已关闭」（被我们直接销毁那份），整条忽略，免得把新菜单的状态打乱。
    menu_hwnd: HWND,
    /// 当前这份菜单是从哪儿弹出来的（v1.20.0 / G5）：只用于诊断日志，
    /// 「该关谁 / 该开谁」已经统一成 `menu_hwnd` 一套。
    menu_origin: menu::MenuOrigin,
    /// 右键菜单的屏幕锚点（v1.20.0 / G4）：`WM_RBUTTONUP` 只记录锚点并投递
    /// `WM_BARLINE_MENU`，真正的同步菜单循环在后续消息里跑，避免 Explorer 的
    /// `SendMessage` 与抢前台互相等待。
    pending_menu: Option<(i32, i32)>,
    /// 截图态（v1.2.0 / G5 问题 2）：前景窗口是截图工具时冻结「跟屏幕变」的两件事
    /// （背景采样 + 任务栏几何重排），其余刷新（进度 / 歌词 / 封面 / 动画）照常
    capture_frozen: bool,
    /// 前台进程名缓存（卡顿续查）：同一 PID 在 TTL 内不重复 `OpenProcess`。
    capture_name: crate::platform::capture::ProcessNameCache,
    /// 上一次记录的 `target_rect`（只在诊断日志里对比用，v1.2.0）
    logged_rect: RECT,
    /// 已经为当前这次「窗口实际位置漂移」记过日志（避免每秒刷屏，v1.2.0）
    drift_logged: bool,
    /// 上一次**真的**投递了背景采样请求的时刻（v1.4.4 / G2-B1）。
    ///
    /// 心跳从 1s 放宽到 `limits::BACKDROP_IDLE_MS`（3s）后，靠它算「离上次采样
    /// 够不够久」。所有立即采样入口（悬停进入 / 换壁纸 / 几何变化 / 退出截图态）
    /// 都走 `request_backdrop`，那里会刷新这个时刻——所以立即采样之后不会马上
    /// 又补一次心跳，也不会因为刚补过心跳就推迟用户操作引起的采样。
    last_backdrop: Instant,
    /// **小组件自己**所在显示器的整块矩形（v1.4.4 补丁，物理像素）。
    ///
    /// 在 `relayout_with` 里随 `target_rect` 一起刷新（几何 / DPI / 显示器变化
    /// 本来就会驱动重排，时机正好），取不到就是全 0。
    /// 用途：判断「前台全屏的那块屏」是不是「小组件这块屏」——只有同屏才跳过心跳，
    /// 否则副屏全屏视频会让主屏的字色自适应白白停摆。
    widget_monitor: RECT,
    /// 纯通知型 appbar 是否已注册成功（v1.5.6 / G3.5-A）。
    /// 失败时降级为「只靠 1s 心跳兜底」，靠 `TaskbarCreated` 重注册。
    appbar_registered: bool,
    /// 注册时用的窗口句柄（必须是 widget 主窗口；Explorer 重启后可换）。
    appbar_hwnd: Option<HWND>,
}

/// 小组件窗口矩形变化的**来源**（诊断日志用，v1.2.0 / G5 问题 2）。
///
/// 「截图时左移」这条缺陷唯一的线索就是：究竟哪条路径在遮罩期间改了窗口矩形。
/// 每个影响到 `target_rect` / 窗口位置的入口都必须显式带一个原因，
/// 不允许再出现 "reason=Unknown" 之外的模糊日志。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RectChangeReason {
    /// 任务栏几何探测结果变了（`on_timer` 心跳 / `TaskbarCreated`）
    TaskbarGeometry,
    /// 置顶轮询时发现**窗口实际位置**已经和 `target_rect` 不一致
    EnsureOnTop,
    /// 尺寸类变化：歌词开关宽度动画、配置变更、标题宽度变化
    Resize,
    /// `WM_DISPLAYCHANGE`（分辨率 / DPI / 显示器增删）
    DpiChange,
    /// 兜底：`Effect::Relayout` 之外的纯刷新入口（第二实例唤起等）。
    ///
    /// 日志里出现 `reason=Unknown` 不代表有 bug，但它**不提供线索**——
    /// 定位「左移」时应优先看 `TaskbarGeometry` / `EnsureOnTop`。
    Unknown,
}

impl RectChangeReason {
    /// 日志友好名（**稳定字符串**，日志检索依赖它）。
    pub fn as_str(self) -> &'static str {
        match self {
            RectChangeReason::TaskbarGeometry => "TaskbarGeometry",
            RectChangeReason::EnsureOnTop => "EnsureOnTop",
            RectChangeReason::Resize => "Resize",
            RectChangeReason::DpiChange => "DpiChange",
            RectChangeReason::Unknown => "Unknown",
        }
    }
}

/// 歌词区宽度过渡动画（v1.1：歌词区移入条带后，收合动画从高度改为宽度）。
#[derive(Debug, Clone, Copy)]
struct WidthAnim {
    from: f32,
    to: f32,
    start: Instant,
}

/// 宽度过渡时长（PRD P0-06：200ms）。
const LYRIC_ANIM_MS: f32 = 200.0;
/// 切歌转场总时长（M3 遗留 P2：120ms 淡出 + 150ms 上移，窗口取并集 150ms）。
pub const LYRIC_FADE_SECS: f32 = 0.150;
/// 转场里旧歌词的淡出段时长（T12 第 4 条原口径，保持观感不变）。
pub const LYRIC_FADE_OUT_SECS: f32 = 0.120;
/// 转场里旧歌词的上移总位移（逻辑像素，随 DPI 缩放；ease-out cubic）。
pub const LYRIC_SLIDE_PX: f32 = 6.0;

/// 进程内第一次打开设置页时停留的分区（用户裁决 2026-11-13：**一律第一个分区**，
/// 不再因为「当前没有播放器」而特殊跳到黑名单）。
///
/// 必须与 `assets/ui/index.html` 里 `<section id="...">` 一致：
/// v1.12.0 / G1 的空白页事故就是「Rust 传的分区名不是真实 DOM id」——
/// `activateNav()` 先把所有分区的 `active` 摘掉，再找不到目标，于是一个分区都没激活。
/// 「进程启动后第一次打开设置窗口」的两个默认落点（v1.19.0 / G1）。
///
/// 窗口没开过时没有 `last_section` 可恢复，落点只能按入口定：
/// * 双击小组件 → 主界面第一项（歌词）。**这是需求 1 的修复点**：
///   改版前这里写死 `group-appearance`，于是启动后第一次双击看到的是设置页。
/// * 托盘 / 右键菜单「设置」→ 设置页第一项（通用，2026-12-07 起排第一）。
///
/// 两个常量都必须真实存在于 [`SETTINGS_SECTIONS`]，否则
/// [`accept_section`] 会把 `openSection` 丢掉、页面退回 HTML 首帧。
const MAIN_FIRST_SECTION: &str = "group-lyrics";
const SETTINGS_FIRST_SECTION: &str = "group-general";

/// 设置页的全部分区 id（与 `index.html` 的 nav `data-group` / `<section id>` 一一对应）。
///
/// 用途有二：① 校验前端上报的「当前分区」（脏值不落到 [`App::last_section`]）；
/// ② 给 `settings_sections_all_exist_in_dom` 一份可枚举的清单，加分区忘了同步 HTML
/// 会直接测试变红。新增分区时**必须**同时改这里和 HTML。
///
/// 顺序与设置页左栏导航一致（通用 / 外观 / 快捷键 / 关于），功能页三项随后。
const SETTINGS_SECTIONS: [&str; 7] = [
    "group-general",
    "group-appearance",
    "group-hotkeys",
    "group-about",
    "group-lyrics",
    "group-volume",
    "group-blacklist",
];

/// 校验并归一化前端上报的分区名：只接受 [`SETTINGS_SECTIONS`] 里的值。
///
/// 抽成纯函数是为了能直接测：脏值（空串 / `"blacklist"` / `"group-unknown"`）
/// 必须被拒绝，否则会被记进 `last_section`，下次打开就成了错误的初始分区。
fn accept_section(group: &str) -> Option<&'static str> {
    SETTINGS_SECTIONS.iter().copied().find(|s| *s == group)
}

/// 全屏遮挡态对账的**来源**（v1.5.6 / G3.5-A）。
///
/// `AppbarClose` 是唯一的强制解冻分支：Explorer 明确广播「全屏应用已关闭」时，
/// 不再依赖本地 `foreground_info()` 是否已看到状态变化，立即恢复 `HWND_TOPMOST`。
/// 日志里统一标注 `trigger=appbar|timer`，真机验收据此判断事件有没有到。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FullscreenTrigger {
    /// `ABN_FULLSCREENAPP` 且 `lParam != 0`（全屏应用打开）
    AppbarOpen,
    /// `ABN_FULLSCREENAPP` 且 `lParam == 0`（全屏应用关闭）
    AppbarClose,
    /// 1s 心跳 / Explorer 重启 / 显示变化等兜底对账
    Timer,
}

impl FullscreenTrigger {
    /// 日志友好名（**稳定字符串**，真机验收 grep 用）。
    fn as_str(self) -> &'static str {
        match self {
            FullscreenTrigger::AppbarOpen | FullscreenTrigger::AppbarClose => "appbar",
            FullscreenTrigger::Timer => "timer",
        }
    }
}

impl WidthAnim {
    /// 当前时刻的插值宽度（ease-out cubic：收合时先快后慢，观感更自然）。
    fn value(&self, now: Instant) -> (f32, bool) {
        let t = now.saturating_duration_since(self.start).as_secs_f32() * 1000.0 / LYRIC_ANIM_MS;
        if t >= 1.0 {
            return (self.to, true);
        }
        let t = t.clamp(0.0, 1.0);
        let e = 1.0 - (1.0 - t).powi(3);
        (self.from + (self.to - self.from) * e, false)
    }
}

impl App {
    /// 启动期组装：配置 → 窗口类 / 消息窗 → 事件通道 → 渲染器 → 采样线程
    /// → 小组件窗口 → 媒体线程。
    ///
    /// 返回裸指针（不是 `Box`）：WndProc 需要在 `GWLP_USERDATA` 里存它，
    /// 而 `Box` 一旦移动地址就变。生命周期由 `main` 通过 [`App::shutdown`] 收尾。
    pub fn bootstrap() -> windows::core::Result<*mut App> {
        let mut config = Config::load();
        // 本轮（G2）：自启默认改为开启。只改默认常量不会真的写注册表——
        // 全新配置首次启动必须补写 Run 项，否则「开关显示开、开机不自启」；
        // 同时自愈 exe 移动后 Run 指向旧路径的情况（`is_enabled()` 会比对当前 exe）。
        // 配置为关时不查注册表、更不删除（任务管理器可能只禁用而保留 Run 值）。
        // 预览构建跳过：`1. 一键启动预览.ps1` 跑的是 target\release，写进去会污染自启项。
        let preview_build = std::env::var_os("BARLINE_PREVIEW").is_some();
        let wants_autostart = config.general.autostart;
        // 预览模式连注册表都不读：`is_enabled()` 对「缺 --autostart 的老值」会就地重写。
        let registry_enabled =
            wants_autostart && !preview_build && crate::config::autostart::is_enabled();
        if crate::config::autostart::needs_startup_write(
            wants_autostart,
            registry_enabled,
            preview_build,
        ) {
            if crate::config::autostart::set_enabled(true) {
                crate::log_info!("启动期对齐开机自启：Run 项已补写");
            } else {
                crate::log_warn!("启动期对齐开机自启失败（注册表写入被拒绝），开关仍显示为开");
            }
        } else if preview_build && wants_autostart {
            crate::log_info!("预览模式：跳过开机自启的 Run 项对齐");
        }
        // ---- 数据目录（v1.1.5 问题 3）：必须在任何缓存 / 歌词模块使用之前。
        // 从上次生效目录向新目录净搬旧缓存 / 歌词目录（含日志搬迁）。
        crate::storage::init_from_config(&mut config);
        let lang = Lang::from_serde(config.general.language);
        crate::log_info!(
            "启动：语言={:?} 歌词={} 背景={:?}",
            lang,
            config.lyrics.enabled,
            config.appearance.background_mode
        );

        // SAFETY: GetModuleHandleW(None) 取当前 exe 的模块句柄，永不失败（除非句柄无效）。
        let hmodule = unsafe {
            windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null())
        }?;
        let hinstance = HINSTANCE(hmodule.0);

        let msg_hwnd = crate::ui::install(hinstance)?;
        let (sink, rx) = EventSink::new(WakeHwnd(msg_hwnd));

        let geometry = probe_geometry(&config);
        match geometry.as_ref() {
            Some(g) => crate::log_info!("初始几何：{}", g.summary()),
            None => crate::log_warn!("初始几何探测失败（任务栏不可用），等待 1s 定时器重试"),
        }
        let dpi = geometry.as_ref().map(|g| g.dpi).unwrap_or(96);

        let renderer = match Renderer::new(dpi) {
            Ok(r) => Some(r),
            Err(e) => {
                crate::log_err!("渲染器创建失败（{e}），小组件将不可见");
                None
            }
        };

        let sampler = Sampler::spawn(sink.clone());

        let widget = match geometry.as_ref() {
            Some(g) => match TaskbarHost::attach(hinstance, g.target, 0) {
                Ok(h) => Some(h),
                Err(e) => {
                    crate::log_err!("小组件窗口创建失败：{e}");
                    None
                }
            },
            None => None,
        };

        let target_rect = geometry.as_ref().map(|g| g.target).unwrap_or_default();

        // v1.9.0（G7）：黑名单 / 真实名共享索引——在媒体线程 spawn **之前**构建，
        // 两个线程各持一份 Arc；判定阶段读副本、写路径只有 index.set。
        let index = MediaIndex::new(&config.media);

        // 歌词区初始宽度 = 配置对应的信息区最小宽（不做入场动画）
        let lyric_w = lyric_w_logical(&config);

        let mut app = Box::new(App {
            state: AppState {
                theme: Theme::default(),
                ..Default::default()
            },
            config,
            lang,
            sink: sink.clone(),
            rx,
            update_in_progress: false,
            msg_hwnd,
            widget,
            tray: None,
            tray_suppress_left_up: false,
            hotkeys: crate::hotkey::Hotkeys::default(),
            settings: crate::settings::SettingsService::new(),
            hinstance,
            renderer,
            media: None,
            lyric: None,
            index,
            last_section: None,
            sampler,
            geometry,
            target_rect,
            interact: Interaction::new(),
            started: Instant::now(),
            last_coverage: None,
            anim_timer_on: false,
            lyric_timer_on: false,
            lyric_w,
            lyric_anim: None,
            last_lyric_key: None,
            last_frame_hash: None,
            skipped_frames: 0,
            geom_failed: false,
            menu_open: false,
            menu_hwnd: HWND::default(),
            menu_origin: menu::MenuOrigin::Widget,
            pending_menu: None,
            capture_frozen: false,
            capture_name: crate::platform::capture::ProcessNameCache::new(),
            logged_rect: target_rect,
            drift_logged: false,
            // 启动时先当作「刚采过」：首帧背景由随后的 `relayout` → `request_backdrop`
            // 立即投递，不必再叠一次心跳。
            last_backdrop: Instant::now(),
            // 由紧随其后的 `relayout()` 填真值；全 0 时 `same_monitor` 判 false，
            // 也就是「继续采样」——安全方向。
            widget_monitor: RECT::default(),
            appbar_registered: false,
            appbar_hwnd: None,
        });

        // 歌词行不透明度与初始宽度同步（歌词默认开启时首帧就是实色）
        app.sync_lyric_alpha();

        let ptr = Box::into_raw(app);

        // 托盘图标（T14）：失败只记日志，不影响小组件
        unsafe {
            match crate::ui::tray::Tray::install(hinstance, 0) {
                Ok(t) => {
                    (*ptr).tray = Some(t);
                }
                Err(e) => crate::log_err!("托盘窗口创建失败：{e}"),
            }
        }

        // 绑定 App* 到三个窗口的 GWLP_USERDATA
        crate::ui::widget_wnd::bind_app(msg_hwnd, ptr);
        // SAFETY: ptr 由上一行的 Box::into_raw 产生，此刻还没有第二个持有者；
        // 只读地借用其中的 widget 字段（`as_ref` 不移动、不释放）。
        if let Some(w) = unsafe { (*ptr).widget.as_ref() } {
            crate::ui::widget_wnd::bind_app(w.hwnd(), ptr);
        }
        if let Some(t) = unsafe { (*ptr).tray.as_ref() } {
            crate::ui::widget_wnd::bind_app(t.hwnd(), ptr);
        }

        // v1.5.6 / G3.5-A：注册纯通知型 appbar（事件驱动主路径）。
        // 必须用 **widget 主窗口** hwnd：TaskbarCreated 是 HWND_BROADCAST，
        // HWND_MESSAGE 的消息窗收不到广播，appbar 通知同理只投递给 top-level 窗口。
        // 放在 bind_app 之后、消息泵启动之前，保证通知到达时 GWLP_USERDATA 已就绪。
        //
        // v1.15.0 / G3：**child 宿主不注册 appbar**——`ABM_NEW` 只接受 top-level 窗口，
        // 而且 child 被任务栏裁剪后本来就不需要「躲全屏」，改由 1s 心跳对账即可。
        // SAFETY: ptr 由上面的 Box::into_raw 独占；消息泵尚未启动，无并发别名。
        unsafe {
            let child_host = (*ptr).widget.as_ref().map(|h| h.mode()) == Some(HostMode::Taskbar);
            let hwnd = (*ptr).widget.as_ref().map(|h| h.hwnd());
            if child_host {
                crate::log_info!(
                    "appbar 注册跳过：child 宿主（全屏遮挡交给任务栏裁剪），改由 1s 心跳兜底"
                );
            } else if let Some(hwnd) = hwnd {
                let ok = crate::platform::appbar::register(hwnd, WM_BARLINE_APPBAR);
                (*ptr).appbar_registered = ok;
                (*ptr).appbar_hwnd = if ok { Some(hwnd) } else { None };
            } else {
                crate::log_warn!(
                    "appbar 注册跳过：小组件窗口尚未创建，降级为 1s 心跳兜底（TaskbarCreated 时重注册）"
                );
            }
        }

        // 启动媒体 / 歌词线程（MTA / 普通线程）。失败不阻塞启动。
        // SAFETY: 同上——`ptr` 是刚 `Box::into_raw` 出来的独占指针，且本函数还没返回，
        // 没有任何其它线程或窗口过程持有它（GWLP_USERDATA 刚写入，消息泵尚未启动）。
        unsafe {
            (*ptr).media = MediaService::spawn(sink.clone(), (*ptr).index.clone());
            (*ptr).lyric = LyricService::spawn(sink);
            if let Some(t) = (*ptr).tray.as_mut() {
                t.add((*ptr).lang);
            }
            let cfg = (*ptr).config.hotkeys;
            (*ptr).hotkeys.register_all((*ptr).msg_hwnd, &cfg);
            // 首启发现快捷键冲突 → 托盘气泡提示一次（不打断用户）
            if !(*ptr).hotkeys.conflicts.is_empty() && !(*ptr).config.hotkeys.conflict_notified {
                if let Some(t) = (*ptr).tray.as_ref() {
                    let title = i18n::t((*ptr).lang, "tray.conflict_title");
                    let text = i18n::t((*ptr).lang, "tray.conflict_text");
                    t.show_balloon((*ptr).lang, title, text, true);
                }
                (*ptr).config.hotkeys.conflict_notified = true;
                let cfg = (*ptr).config.clone();
                (*ptr).apply(vec![Effect::SaveConfig(Box::new(cfg))]);
            }
            (*ptr).relayout();

            // v1.19.0（G4 需求 12）：「启动时最小化」只对开机自启生效。
            // 默认开 → 自启拉起后只留托盘 + 任务栏小组件，不弹任何窗口（与旧版一致）；
            // 关掉 → 自启拉起时直接把主界面摊开，等价于「不最小化」。
            // 手动启动（无 `--autostart`）不看这个开关，保持「启动不弹窗」的旧行为。
            if crate::config::autostart::started_by_autostart()
                && !(*ptr).config.general.start_minimized
            {
                crate::log_info!("自启拉起且未勾选「启动时最小化」→ 启动即打开主界面");
                (*ptr).apply(vec![Effect::OpenSettings(SettingsEntry::Widget)]);
            }
        }

        crate::log_info!("启动完成，进入消息泵");
        Ok(ptr)
    }

    /// 收尾：停媒体线程 → 卸载钩子 → 停采样线程 → 销毁窗口 → 释放 `App`。
    ///
    /// # Safety
    /// 必须由 `main` 在消息泵退出后、UI 线程上调用**恰好一次**，
    /// 且此后不得再使用该指针。
    pub unsafe fn shutdown(ptr: *mut App) {
        if ptr.is_null() {
            return;
        }
        // SAFETY: 调用方保证独占所有权且只调用一次。
        let mut app = Box::from_raw(ptr);
        widget_wnd::uninstall_wheel_hook();
        if let Some(media) = app.media.as_mut() {
            media.shutdown();
        }
        if let Some(lyric) = app.lyric.as_mut() {
            lyric.shutdown();
        }
        app.hotkeys.unregister_all(app.msg_hwnd);
        if let Some(sampler) = app.sampler.as_mut() {
            sampler.shutdown();
        }
        // v1.5.6 / G3.5-A：必须在 host.destroy() **之前**注销 appbar——
        // ABM_REMOVE 需要注册时那个仍然有效的窗口句柄。
        if app.appbar_registered {
            if let Some(hwnd) = app.appbar_hwnd {
                crate::platform::appbar::unregister(hwnd);
            }
            app.appbar_registered = false;
            app.appbar_hwnd = None;
        }
        if let Some(host) = app.widget.take() {
            host.destroy();
        }
        crate::log_info!("已收尾（运行 {:?}）", app.started.elapsed());
        drop(app);
    }

    // ---------------------------------------------------------------- 事件入口

    /// `WM_BARLINE_WAKE`：把队列里的事件全部 drain 掉。
    pub fn on_wake(&mut self) {
        // 防御性上限：一次唤醒最多处理 512 条，避免异常情况下卡住消息泵。
        let mut budget = 512;
        while budget > 0 {
            let Ok(evt) = self.rx.try_recv() else {
                break;
            };
            budget -= 1;
            let effects = self.reduce(evt);
            self.apply(effects);
        }
        self.sync_lyric_timer();
    }

    /// 消息窗的 `WM_TIMER`：只有 `TIMER_GEOM`（1000ms）这一条常驻心跳。
    ///
    /// v1.5.6 / G3.5-A：心跳只作**兜底对账**，全屏切换由 appbar 事件驱动；
    /// 不再有一次性解冻定时器，进出全屏都没有等待期。
    pub fn on_timer(&mut self, id: usize) {
        // 防御性识别：消息窗上应该只有 1 号定时器。其它 id 一律忽略，
        // 不新增任何轮询 / 定时器频率。
        if id != widget_wnd::TIMER_GEOM {
            return;
        }

        // v1.15.0 / G4：child 窗口会随 Explorer 一起销毁，最长 1s 内自愈。
        // 放在冻结早返回之前——冻结态也必须能重建窗口（广播可能丢失）。
        if self.ensure_widget_alive() {
            self.relayout_with(RectChangeReason::TaskbarGeometry);
            self.ensure_on_top();
            self.sync_lyric_timer();
        }

        self.tick_optimistic();
        // G2 诊断：截图态探测要碰**前台进程**（OpenProcess + 查询镜像名），
        // 它有被安全软件挂钩拖慢的可能，单独计时。
        // v1.5.6：这一 tick 里 `reconcile_fullscreen` 只跑**一次**纯本地的
        // `foreground_info()`，截图态探测与全屏遮挡判定共用它的结果。
        {
            let _sp = crate::platform::perf::Span::new("tick.capture");
            self.sync_capture_freeze();
        }

        // v1.14.1（真人验收 Bug 1）：悬停态自愈兜底。
        // 放在冻结早返回**之前**：全屏遮挡时指针本来就不在小组件上，
        // 这一支正好把残留的悬停底板收掉。
        self.reconcile_hover_with_cursor();

        // ---- v1.5.6 / G3.5-A：全屏遮挡态 ----
        // 冻结期间这一 tick 只做上面那一次 `foreground_info()`（纯本地、微秒级）
        // 外加一次**只读**的 `GetWindowLongPtrW` Z 序对账。
        // 任务栏几何探测（FindWindow / 托盘遍历 / SHAppBarMessage）、ensure_on_top
        // （SetWindowPos）、静止态背景采样、任何重绘全部跳过。
        if self.state.frozen {
            self.reconcile_z_order_if_raised();
            return;
        }

        // ---- 截图态：冻结「跟屏幕变」的两件事（v1.2.0 / G5 问题 2）----
        //
        // 截图工具的置顶遮罩会改变抓屏内容（整屏压暗 / 十字线），也会让任务栏几何
        // 短暂抖动。这两样一旦跟着变，用户就会看到「截图时文字闪一下 / 小组件左移」。
        // 所以截图态期间：**不探测几何、不置顶、不采样**。
        // 播放进度、歌词、封面、动画帧全部照常（它们在 `on_tick` / `TIMER_ANIM` 里）。
        if !self.capture_frozen {
            // G2 诊断：probe 里有 FindWindowW / GetWindowRect / **SHAppBarMessage**
            // （后者是跨进程调用），是「随机卡一下」的头号嫌疑段。
            let probe_result = {
                let _sp = crate::platform::perf::Span::new("tick.probe");
                geometry::probe()
            };
            match probe_result {
                Some(g) => {
                    let changed = match self.geometry.as_ref() {
                        Some(old) => !old.same_shape(&g),
                        None => true,
                    };
                    let epoch_changed = self.geometry.as_ref().map(|o| o.epoch) != Some(g.epoch);
                    // 诊断（v1.2.0）：只说"几何变化"没法定位「左移」，必须列出变了的字段
                    let fields = self.geometry.as_ref().map(|old| old.diff(&g)).unwrap_or_default();

                    crate::log_debug!("geometry: {}", g.summary());
                    self.geometry = Some(g);
                    self.geom_failed = false;

                    if changed {
                        crate::log_info!(
                            "几何变化（字段={}）→ 重新布局：{}",
                            if fields.is_empty() { "?" } else { fields.as_str() },
                            g.summary()
                        );
                        self.relayout_with(RectChangeReason::TaskbarGeometry);
                    } else if epoch_changed {
                        self.state.geometry_epoch = g.epoch;
                    }
                }
                None => {
                    if !self.geom_failed {
                        crate::log_warn!("geometry: probe 失败（任务栏不可用，Explorer 可能在重启）");
                        self.geom_failed = true;
                    }
                }
            }

            // 风险 R1 的最小缓解：任务栏与小组件同为 WS_EX_TOPMOST，同层窗口按「最近置顶」排序。
            // 我们从不激活，所以任何被后来置顶的 topmost 窗口都会压住小组件。
            // v1.1.14 问题 12：右键菜单打开期间必须暂停——TrackPopupMenuEx 的模态
            // 循环会照常派发 WM_TIMER，每秒把小组件抬到菜单之上（菜单非 topmost）。
            if !self.menu_open {
                // G2 诊断：ensure_on_top 里有 GetWindowRect + **SetWindowPos**（每秒一次），
                // 后者会触发 z-order 重排与 DWM 重合成，是「整屏顿一下」的嫌疑段。
                let _sp = crate::platform::perf::Span::new("tick.ontop");
                self.ensure_on_top();
            }
        }

        // 背景兜底重采样（PRD P0-07「窗口移动时 300ms 内刷新」的近似）。
        //
        // 壁纸 / 主题变化有 `WM_SETTINGCHANGE` 精确通知，但**用户把窗口拖到小组件后面**
        // 不会有任何通知；只靠悬停才采样的话，静止态会一直用着旧背景算出来的文字颜色
        // （深色窗口滑到浅色壁纸后面 → 白字压在浅色上，直接看不清）。
        //
        // v1.4.4（G2-B1 / B2）：这条**只是兜底心跳**，所以两处降载——
        //   1. 间隔 1s → `limits::BACKDROP_IDLE_MS`（3s）：静止态晚 2 秒才更新字色，
        //      用户看不出来；抓屏次数直接降到 1/3（`BitBlt` 是残余卡顿的头号嫌疑）；
        //   2. 前台全屏应用（视频 / 游戏）时整个跳过：读桌面既贵又没意义。
        // **能感知的路径一律不受影响**：悬停进入、换壁纸 / 主题、几何变化、
        // 退出截图态、切播放器导致的几何重排都直接调 `request_backdrop()`，不等心跳。
        //
        // v1.4.4 补丁：跳过的前提是**全屏的那块屏就是小组件这块屏**。
        // 副屏全屏打游戏时主屏小组件仍要正常跟壁纸变字色——那条心跳存在的唯一理由
        // 就是「用户把窗口拖到小组件后面」，与别的显示器上的全屏毫无关系。
        if self.state.visible && !self.is_hovering() && !self.capture_frozen {
            let elapsed_ms = self.last_backdrop.elapsed().as_millis();
            let skip = should_skip_idle_backdrop(
                self.state.foreground_fullscreen,
                self.state.foreground_monitor,
                self.widget_monitor,
            );
            if idle_backdrop_due(elapsed_ms, skip) {
                // G2 诊断：这里只做「拷 Shared 状态 + mpsc 发送」，正常应是微秒级；
                // 一旦慢就说明 Arc clone / 采样请求槽成了瓶颈（对应采样线程的 capture 段）。
                let _sp = crate::platform::perf::Span::new("tick.backdrop");
                self.request_backdrop();
            }
        }
    }

    /// 截图态探测 + 进入/退出日志（v1.2.0 / G5 问题 2）。
    ///
    /// 只在**状态真的翻转**时记日志（1s 心跳下不能每秒刷一条）；
    /// 退出时立刻补一次 `request_backdrop()`——否则用户会看到字色慢一拍，
    /// 要等下一个心跳才恢复。
    ///
    /// v1.4.4（G2-B2）：**同一次** `foreground_info()` 查询顺带刷新「前台是否全屏」，
    /// 供心跳采样判断复用——全屏判定因此**没有新增任何跨进程调用**。
    ///
    /// v1.5.6 / G3.5-A：唯一一次 `foreground_info()` 由 [`App::reconcile_fullscreen`]
    /// 发起，本函数复用它返回的 `info` 做 `detect_capture_with()`——
    /// 1s 心跳内绝不重复查询。事件路径（appbar）不经过这里，也就绝不触发
    /// `detect_capture_with`（`OpenProcess` 跨进程）。
    fn sync_capture_freeze(&mut self) {
        let info = self.reconcile_fullscreen(FullscreenTrigger::Timer);

        // 冻结期间连截图态探测（OpenProcess + 查进程镜像名，跨进程）也跳过：
        // 这一 tick 只允许留下纯本地的 `foreground_info()`。退出后下一个 tick
        // 会照常重新判定截图态。
        if self.state.frozen {
            return;
        }

        let now = self.detect_capture_with(&info);
        if now == self.capture_frozen {
            return;
        }
        self.capture_frozen = now;
        if now {
            crate::log_info!("进入截图态：冻结背景采样与几何重排（媒体 / 歌词 / 动画照常）");
        } else {
            crate::log_info!("退出截图态：恢复刷新，立即补一次背景采样");
            self.request_backdrop();
        }
    }

    /// 全屏遮挡态的**唯一对账入口**（v1.5.6 / G3.5-A）。
    ///
    /// - 只调**一次** `foreground_info()`（纯本地窗口查询，无 `OpenProcess`）；
    /// - 无条件刷新 `foreground_monitor` / `foreground_fullscreen` + 既有翻转日志
    ///   （全屏窗口拖到另一块屏时 `fullscreen` 不变但 `monitor` 变了，不刷新会误判）；
    /// - `want` 由纯函数 [`occlusion_want`] 决定：`AppbarClose` 强制 `false`；
    /// - 返回 `info` 给 1s 心跳复用做 `detect_capture_with()`。
    ///   **事件路径绝不调 `detect_capture_with`**。
    fn reconcile_fullscreen(
        &mut self,
        trigger: FullscreenTrigger,
    ) -> crate::platform::capture::ForegroundInfo {
        let info = crate::platform::capture::foreground_info();
        self.state.foreground_monitor = info.monitor;
        // 全屏标记先落地（下面可能因「状态没变」提前 return，但标记必须是最新的）
        if info.fullscreen != self.state.foreground_fullscreen {
            self.state.foreground_fullscreen = info.fullscreen;
            if info.fullscreen {
                crate::log_info!(
                    "前台全屏 {}×{}（rect=({},{},{},{}) monitor=({},{},{},{})）→ 同屏时暂停静止态心跳采样（悬停/换壁纸仍立即采样）",
                    info.monitor.right - info.monitor.left,
                    info.monitor.bottom - info.monitor.top,
                    info.rect.left,
                    info.rect.top,
                    info.rect.right,
                    info.rect.bottom,
                    info.monitor.left,
                    info.monitor.top,
                    info.monitor.right,
                    info.monitor.bottom
                );
            } else {
                crate::log_info!("退出前台全屏 → 恢复 3s 心跳背景采样");
            }
        }

        let want = occlusion_want(trigger, info.fullscreen, info.monitor, self.widget_monitor);
        if want != self.state.frozen {
            crate::log_info!(
                "全屏遮挡态 {}：want={want} trigger={} fs={} fg=({},{},{},{}) widget=({},{},{},{})",
                if want { "进入" } else { "退出" },
                trigger.as_str(),
                info.fullscreen,
                info.monitor.left,
                info.monitor.top,
                info.monitor.right,
                info.monitor.bottom,
                self.widget_monitor.left,
                self.widget_monitor.top,
                self.widget_monitor.right,
                self.widget_monitor.bottom,
            );
        }
        self.apply_fullscreen_occlusion(want);
        info
    }

    /// 应用全屏遮挡态（v1.5.6 / G3.5-A）：只写状态 + 只调 Z 序，**永不隐藏窗口**。
    ///
    /// `occlusion_transition` 等价于 `want != self.state.frozen`，抽成纯函数便于
    /// 单测幂等性：连续同一个 `want` 只产生一组「进入 / 退出」副作用。
    /// `TaskbarHost::set_z_demoted` 自身也幂等，因此这里可以每帧重复调用。
    fn apply_fullscreen_occlusion(&mut self, want: bool) {
        let transition = occlusion_transition(self.state.frozen, want);
        // ① 先清逻辑门控（严格先于 ② 的 set_z_demoted / ③ 的 ensure_on_top）：
        //    否则 `frozen || z_demoted` 双保险会把恢复动作挡掉。
        let (frozen, z_demoted) = occlusion_flags(want);
        self.state.frozen = frozen;
        self.state.z_demoted = z_demoted;
        // ② 再按 want 调 Z 序（失败保持旧值，由对账 / 下次转换重试）。
        if let Some(h) = self.widget.as_mut() {
            if let Err(e) = h.set_z_demoted(want) {
                crate::log_warn!("全屏遮挡态切换 Z 序失败：{e}");
            }
        }
        match transition {
            Some(true) => self.enter_fullscreen_occlusion(),
            Some(false) => self.exit_fullscreen_occlusion(),
            None => {}
        }
    }

    /// 进入全屏遮挡态（false→true，只执行一次）。
    ///
    /// **窗口仍 visible**：Z 序已在 `apply_fullscreen_occlusion` 里降到
    /// `HWND_BOTTOM`，全屏窗口直接盖住它；退出时抬回 `HWND_TOPMOST` 即可，
    /// 没有「隐藏 → 等状态 → 显示」的等待期。冻结降载一律保留。
    fn enter_fullscreen_occlusion(&mut self) {
        // 1) 停掉两个会持续唤醒 UI 的定时器。`start_widget_timer` 里另有 frozen
        //    守卫，遮挡期间谁都别想再把它们挂回来。
        self.kill_widget_timer(TIMER_ANIM);
        self.kill_widget_timer(TIMER_LYRIC);
        self.last_lyric_key = None;
        // 2) 媒体线程完全停下：只 send，绝不等待媒体线程（不 join / 不 SendMessage）
        self.send_media(MediaCommand::SetPaused(true));
        let m = self.state.foreground_monitor;
        crate::log_info!(
            "进入全屏遮挡态：{}×{} 窗口仍 visible、Z 序 BOTTOM；媒体轮询暂停、渲染/采样/定时器静止",
            m.right - m.left,
            m.bottom - m.top
        );
    }

    /// 退出全屏遮挡态（true→false，只执行一次）——**严格顺序，不许调换**。
    ///
    /// ① / ② 已由 `apply_fullscreen_occlusion` 完成（先清 `state.frozen` /
    /// `state.z_demoted` 放行双保险，再 `set_z_demoted(false)` 回 `HWND_TOPMOST`）。
    /// 本函数接着执行 ③→⑥：
    /// ③ `ensure_on_top()`（此刻门控已放行，做位置漂移对账 + `raise()`）；
    /// ④ `sync_visibility()`（新版 `compute_visible()` 已无 frozen 分支 → true；
    ///    `TaskbarHost.visible` 本来就是 true → `set_visible(true)` 早退，
    ///    **不调 ShowWindow、不闪、不空白**）；
    /// ⑤ `SetPaused(false)` + `Refresh`（首轮 `Plan::full()`，只 send 不 join）；
    /// ⑥ `sync_lyric_timer()` + `request_backdrop()`。
    /// 仍**不做** `relayout_with`、不强制 `redraw`、不手工 `set_visible(true)`。
    fn exit_fullscreen_occlusion(&mut self) {
        // ③ 门控已在 apply_fullscreen_occlusion 里清空，ensure_on_top 此刻必然放行。
        self.ensure_on_top();
        // ④ 常规可见性门控：窗口全程 visible，host 幂等早退，不触发 ShowWindow。
        self.sync_visibility();
        // ⑤ 恢复媒体轮询，顺序不许改：SetPaused(false) → reset_for_resume() →
        //    首轮 Plan::full()，再由 Refresh 兜一次强制重读。
        for cmd in occlusion_resume_commands() {
            self.send_media(cmd);
        }
        // ⑥ 恢复歌词定时器 + 立即补采背景（request_backdrop 的 frozen 守卫已放行）。
        self.sync_lyric_timer();
        self.request_backdrop();
        crate::log_info!("退出全屏遮挡态：Z 序恢复 TOPMOST，窗口始终可见、无等待期");
    }

    // ---------------------------------------------------------------- appbar 事件

    /// `ABN_FULLSCREENAPP`（v1.5.6 / G3.5-A）：事件驱动主路径，**零延迟**。
    ///
    /// `open = true`：先把 Z 序压到 `BOTTOM` 作零延迟保险——事件到达时
    /// `foreground_info()` 可能还没看到刚创建的全屏窗口；随后做一次对账，
    /// 若判定「不是这块屏」，`apply_fullscreen_occlusion(false)` 会在**同一个
    /// WndProc 内**把 Z 序还原成 `TOPMOST`，副屏全屏绝不误降。
    ///
    /// `open = false`：`AppbarClose` 强制解冻，立即 `HWND_TOPMOST`。
    pub fn on_appbar_fullscreen(&mut self, open: bool) {
        crate::log_info!(
            "appbar: ABN_FULLSCREENAPP {} 到达（trigger=appbar）",
            if open { "open" } else { "close" }
        );
        if open {
            if let Some(h) = self.widget.as_mut() {
                if let Err(e) = h.set_z_demoted(true) {
                    crate::log_warn!("appbar: 预降 Z 序失败：{e}");
                }
            }
        }
        let trigger = if open {
            FullscreenTrigger::AppbarOpen
        } else {
            FullscreenTrigger::AppbarClose
        };
        let _ = self.reconcile_fullscreen(trigger);
    }

    /// `ABN_POSCHANGED` / `ABN_STATECHANGE`（v1.5.6 / G3.5-A）。
    ///
    /// **只**按当前 `z_demoted` 重发一次 Z 序：冻结期零新增跨进程调用，
    /// 绝不调 `geometry::probe()` / `relayout_with()`（冻结期本来就不跑几何探测、
    /// 位置未变，退出全屏后既有 1s 心跳会自然对账）。
    pub fn on_appbar_pos_changed(&mut self) {
        crate::log_debug!("appbar: ABN_POSCHANGED / ABN_STATECHANGE 到达 → 只重发 Z 序");
        if let Some(h) = self.widget.as_ref() {
            if let Err(e) = h.reassert_z_order() {
                crate::log_warn!("appbar: 重发 Z 序失败：{e}");
            }
        }
    }

    /// Explorer 重启后重注册 appbar（best-effort，v1.5.6 / G3.5-A）。
    ///
    /// 先用记录中的旧句柄 `unregister`，再用**当前** widget hwnd `register`，
    /// 更新 `appbar_registered` / `appbar_hwnd`，最后按当前状态重发一次 Z 序。
    fn appbar_reregister(&mut self) {
        // v1.15.0 / G3：child 宿主不参与 appbar（见 bootstrap 里的说明）。
        if self.widget.as_ref().map(|h| h.mode()) == Some(HostMode::Taskbar) {
            self.appbar_registered = false;
            self.appbar_hwnd = None;
            crate::log_debug!("appbar: child 宿主跳过重注册（1s 心跳兜底）");
            return;
        }
        if self.appbar_registered {
            if let Some(old) = self.appbar_hwnd {
                crate::platform::appbar::unregister(old);
            }
        }
        self.appbar_registered = false;
        self.appbar_hwnd = None;

        let Some(hwnd) = self.widget.as_ref().map(|h| h.hwnd()) else {
            crate::log_warn!("appbar: 重注册跳过（小组件窗口尚未创建）");
            return;
        };
        let ok = crate::platform::appbar::register(hwnd, WM_BARLINE_APPBAR);
        self.appbar_registered = ok;
        self.appbar_hwnd = if ok { Some(hwnd) } else { None };
        if let Some(h) = self.widget.as_ref() {
            if let Err(e) = h.reassert_z_order() {
                crate::log_warn!("appbar: 重注册后重发 Z 序失败：{e}");
            }
        }
    }

    /// 冻结期**只读** Z 序对账（v1.5.6 / G3.5-A）。
    ///
    /// 只有被外部（第三方 / Explorer）重新置顶、导致 `WS_EX_TOPMOST` 又被置位时，
    /// 才按当前 `z_demoted` 重发一次 `HWND_BOTTOM`。`GetWindowLongPtrW` 是纯本地
    /// 只读查询，不新增任何跨进程调用；正常情况一秒最多一次且基本不触发。
    fn reconcile_z_order_if_raised(&mut self) {
        if !self.state.z_demoted {
            return;
        }
        let Some(host) = self.widget.as_ref() else {
            return;
        };
        // 上次 `set_z_demoted` 的 SetWindowPos 失败时 Host 保持旧值（false），
        // 此时 `reassert_z_order()` 会误发 TOPMOST；交给下一次
        // `apply_fullscreen_occlusion` 的幂等重试，别在这里抬回去。
        if !host.z_demoted() {
            return;
        }
        let hwnd = host.hwnd();
        // SAFETY: GetWindowLongPtrW 只读窗口扩展样式位；hwnd 由 TaskbarHost 独占且有效。
        let ex_style = unsafe { GetWindowLongPtrW(hwnd, GWL_EXSTYLE) };
        let still_topmost = (ex_style & WS_EX_TOPMOST.0 as isize) != 0;
        if still_topmost {
            crate::log_debug!("appbar/timer: 检测到外部重新置顶 → 重发 BOTTOM");
            if let Some(h) = self.widget.as_ref() {
                if let Err(e) = h.reassert_z_order() {
                    crate::log_warn!("Z 序对账重发失败：{e}");
                }
            }
        }
    }

    /// 前景窗口是不是已知的截图工具（用**已经取好**的前台信息，不重复查询）。
    ///
    /// 进程名解析走 `ProcessNameCache`：同一 PID 在 TTL 内复用上次结果，
    /// 1s 心跳不再每秒 `OpenProcess`（跨进程调用，可能被安全软件拖慢）。
    fn detect_capture_with(&mut self, info: &crate::platform::capture::ForegroundInfo) -> bool {
        if info.pid == 0 {
            return false;
        }
        // 平台层不解析进程名（避免反向依赖 media），这里补上最后一步
        let process = self.capture_name.get(
            info.pid,
            Instant::now(),
            crate::media::launch::process_image_name,
        );
        crate::platform::capture::is_capture_tool(process, &info.class)
    }

    /// `WM_SETTINGCHANGE` / `WM_THEMECHANGED`：壁纸或主题变了 → 立即重新采样。
    ///
    /// PRD P0-07 要求「切换壁纸后 300ms 内完成黑白切换」，采样线程本身有 300ms 节流，
    /// 所以这里必须**立刻**投递请求，不能等兜底心跳（`limits::BACKDROP_IDLE_MS` = 3s）。
    pub fn on_setting_changed(&mut self) {
        crate::log_debug!("系统设置 / 主题变化 → 重新采样背景");
        self.request_backdrop();
        // 托盘图标同步换明暗版（v1.14.0）：明暗没变时 sync_theme 内部早退。
        if let Some(t) = self.tray.as_mut() {
            t.sync_theme(self.lang);
        }
    }

    /// 小组件当前是否是 child 宿主（供托盘窗口判断是否需要代收广播，v1.15.0 / G4）。
    ///
    /// 窗口尚未创建 / 已销毁时返回 `true`：此时托盘转发是幂等且安全的，
    /// 而漏转发会让 `TaskbarCreated` 永远到不了——child 模式下这是致命项。
    pub fn widget_is_child_host(&self) -> bool {
        self.widget
            .as_ref()
            .map(|h| h.mode() != HostMode::Popup)
            .unwrap_or(true)
    }

    /// 确保小组件窗口存在；返回是否发生了重建（v1.15.0 / G4）。
    ///
    /// child 窗口会随 `Shell_TrayWnd` 一起被 Explorer 销毁，而 `HWND` 句柄值
    /// 不会自动变成 `None`，因此必须主动 `IsWindow` 探测。两条入口都用它：
    ///
    /// * `TaskbarCreated` 广播（由托盘窗口代收后转发）；
    /// * 1s 心跳兜底（广播丢失 / 到达时任务栏尚未就绪）。
    ///
    /// 只负责创建窗口，不负责 relayout——调用方按各自流程对账。
    fn ensure_widget_alive(&mut self) -> bool {
        if self.widget.as_ref().map(|h| h.is_alive()).unwrap_or(false) {
            return false;
        }
        let had = self.widget.take().is_some();
        // 动画 / 歌词定时器挂在旧窗口上，窗口销毁时已被系统清理，
        // 这里必须把记账位复位，否则永远不会再启动。
        self.anim_timer_on = false;
        self.lyric_timer_on = false;

        let Some(g) = probe_geometry(&self.config) else {
            if had {
                crate::log_warn!(
                    "小组件窗口已失效，但任务栏暂不可用（Explorer 重启中？），下个心跳重试"
                );
            }
            return false;
        };
        let hinstance = current_hinstance();
        match TaskbarHost::attach(hinstance, g.target, self as *mut App as isize) {
            Ok(h) => {
                crate::log_info!("小组件窗口已重建（宿主={}）", h.mode().as_str());
                self.widget = Some(h);
                self.geometry = Some(g);
                true
            }
            Err(e) => {
                crate::log_err!("重新创建小组件窗口失败：{e}");
                false
            }
        }
    }

    /// `TaskbarCreated` 广播（Explorer 重启）。
    pub fn on_taskbar_created(&mut self) {
        crate::log_info!("收到 TaskbarCreated（Explorer 已重启），重新挂载");
        // v1.15.0 / G4：child 窗口随任务栏一起被销毁；popup 模式窗口还活着则保持原样。
        let rebuilt = self.ensure_widget_alive();
        // 托盘图标在 Explorer 重启后会消失，必须重新 NIM_ADD（T14 第 4 条）
        if let Some(t) = self.tray.as_mut() {
            t.add(self.lang);
        }
        self.relayout_with(RectChangeReason::TaskbarGeometry);
        self.ensure_on_top();
        if rebuilt {
            // 新窗口上没有旧定时器，按当前状态恢复歌词推进。
            self.sync_lyric_timer();
        }
        // v1.5.6 / G3.5-A：Explorer 重启期间 `SHAppBarMessage` 会失败，必须重注册；
        // 随后用新几何对账一次全屏遮挡态，并按当前状态重发 Z 序。
        self.appbar_reregister();
        let _ = self.reconcile_fullscreen(FullscreenTrigger::Timer);
        if let Some(h) = self.widget.as_ref() {
            if let Err(e) = h.reassert_z_order() {
                crate::log_warn!("TaskbarCreated 后重发 Z 序失败：{e}");
            }
        }
    }

    /// `WM_DISPLAYCHANGE`：分辨率 / DPI / 显示器增删。
    pub fn on_display_changed(&mut self) {
        crate::log_info!("WM_DISPLAYCHANGE：重建渲染目标");
        self.geometry = None;
        self.last_coverage = None;
        // `relayout_with(DpiChange)` 会刷新 `widget_monitor`，之后才能正确判断
        // 「全屏的那块屏是不是小组件这块屏」。
        self.relayout_with(RectChangeReason::DpiChange);
        let _ = self.reconcile_fullscreen(FullscreenTrigger::Timer);
    }

    /// `WM_HOTKEY`：全局快捷键按下。
    pub fn on_hotkey(&mut self, wparam: usize) {
        let Some(action) = crate::hotkey::action_of_wparam(wparam) else {
            return;
        };
        crate::log_info!("热键触发：{action:?}");
        let effects = self.reduce(AppEvent::Hotkey(action));
        self.apply(effects);
    }

    /// 托盘图标的回调消息（`WM_BARLINE_TRAY`）。
    ///
    /// 右键抬起 → 弹菜单；左键单击 / 双击 → 按「通用」里的两个托盘设置执行。
    /// 默认单击无操作、双击打开软件界面。
    pub fn on_tray_message(&mut self, lparam: LPARAM) -> Option<LRESULT> {
        if crate::ui::tray::mouse_event_of(lparam) == 0 {
            return Some(LRESULT(0));
        }
        if crate::ui::tray::is_right_up(lparam) {
            // 右键优先：取消尚未触发的单击，避免菜单弹出后又冒出窗口。
            self.cancel_tray_single_click_timer();
            // v1.20.0（G5）：托盘右键与小组件共用**同一套自绘菜单**（逐项一致），
            // 唯一差别是弹出锚点——这里取托盘图标上的光标位置。
            let mut pt = POINT::default();
            // SAFETY: 纯查询，无副作用；失败时 pt 保持 (0,0)，菜单会落左上角。
            let _ = unsafe { GetCursorPos(&mut pt) };
            crate::log_info!("托盘回调：右键抬起，弹菜单 @ ({},{})", pt.x, pt.y);
            self.show_menu_at((pt.x, pt.y), menu::MenuOrigin::Tray);
        } else if crate::ui::tray::is_double_click(lparam) {
            // 双击后系统还会补一条左键抬起；先置位，避免它又触发单击动作。
            self.tray_suppress_left_up = true;
            self.cancel_tray_single_click_timer();
            let effects = tray_double_click_effects(&self.config);
            if effects.is_empty() {
                crate::log_debug!("托盘图标双击：tray_double_click=none，零动作");
            } else {
                crate::log_info!(
                    "托盘图标双击 → 打开软件界面（tray_double_click={}）",
                    self.config.general.tray_double_click.as_str()
                );
            }
            self.apply(effects);
        } else if crate::ui::tray::is_left_down(lparam) {
            // 新的一轮点击开始，上一轮双击留下的“吞抬起”标记失效。
            self.tray_suppress_left_up = false;
        } else if crate::ui::tray::is_left_up(lparam) {
            if self.tray_suppress_left_up {
                self.tray_suppress_left_up = false;
            } else if self.config.general.tray_single_click != crate::config::ClickAction::None {
                // 只有「单击打开 + 双击无操作」需要等系统双击时限，才能区分
                // 用户到底是要单击还是双击；其余组合直接执行，避免单击延迟。
                if tray_single_click_should_defer(&self.config) {
                    self.start_tray_single_click_timer();
                } else {
                    crate::log_info!("托盘图标单击 → 打开软件界面");
                    let effects = tray_single_click_effects(&self.config);
                    self.apply(effects);
                }
            }
        }
        Some(LRESULT(0))
    }

    /// 托盘单击定时器到点：确认不是双击后执行单击动作。
    pub fn on_tray_single_click_timeout(&mut self) {
        self.cancel_tray_single_click_timer();
        let effects = tray_single_click_effects(&self.config);
        if effects.is_empty() {
            crate::log_debug!("托盘图标单击定时器到点：tray_single_click=none，零动作");
        } else {
            crate::log_info!(
                "托盘图标单击定时器到点 → 打开软件界面（tray_single_click={}）",
                self.config.general.tray_single_click.as_str()
            );
        }
        self.apply(effects);
    }

    /// 在托盘窗口上挂一次性单击判定定时器（系统双击时限）。
    fn start_tray_single_click_timer(&self) {
        let Some(t) = self.tray.as_ref() else {
            return;
        };
        // SAFETY: 纯查询，返回系统当前双击时限（毫秒）。
        let ms = unsafe { GetDoubleClickTime() }.max(1);
        // SAFETY: tray.hwnd() 在 Tray 生命周期内有效；定时器由 tray_proc 消费。
        unsafe {
            let _ = SetTimer(
                Some(t.hwnd()),
                crate::ui::tray::TIMER_SINGLE_CLICK,
                ms,
                None,
            );
        }
    }

    /// 取消托盘单击判定定时器（幂等）。
    fn cancel_tray_single_click_timer(&self) {
        if let Some(t) = self.tray.as_ref() {
            // SAFETY: 与 SetTimer 配对；窗口销毁时系统也会自动清理。
            unsafe {
                let _ = KillTimer(Some(t.hwnd()), crate::ui::tray::TIMER_SINGLE_CLICK);
            }
        }
    }

    /// 第二个实例请求唤起：打开（或前置）设置页。
    pub fn on_second_instance(&mut self) {
        crate::log_info!("第二个实例请求唤起 → 打开设置页");
        // 纯刷新（几何没变、窗口不该动）：用兜底原因，日志里不会被误当成位移来源
        self.relayout_with(RectChangeReason::Unknown);
        let effects = self.reduce(AppEvent::SettingsOpenRequest);
        self.apply(effects);
    }

    // ---------------------------------------------------------------- 小组件输入

    /// 小组件窗口的全部消息。返回 `Some` 表示已处理（不再交给 `DefWindowProcW`）。
    pub fn on_widget_message(
        &mut self,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        use windows::Win32::UI::WindowsAndMessaging as wam;

        // G2 诊断：只给**鼠标消息**计时（键盘 / 广播消息不在排查范围）。
        // 覆盖范围含消息处理里同步触发的重绘（`dispatch` → `redraw`），
        // 所以它与 `paint.frame` 会重叠：`msg.mouse` 明显更大就说明「重绘之外」
        // 还有别的活儿（命中测试 / 钩子安装 / 日志）。
        //
        // v1.4.4（G2-A1）：右键会同步进 `TrackPopupMenuEx` 的**模态消息循环**，
        // 菜单开着多久就被记成多慢（历史上那条 `450001ms` 是用户开着菜单 7.5 分钟，
        // 不是卡顿）。所以 `WM_RBUTTONUP` 分支在弹菜单前显式 `finish()`，
        // 见下面的 `sp.take()`。
        let mut sp = is_mouse_message(msg).then(|| crate::platform::perf::Span::new("msg.mouse"));

        let layout = self.state.layout.clone();
        match msg {
            wam::WM_MOUSEMOVE => {
                let (x, y) = client_xy(lparam);
                self.request_mouse_leave();
                let inputs = self.interact.on_move(&layout, x, y);
                self.dispatch(inputs);
                self.ensure_wheel_hook();
                Some(LRESULT(0))
            }
            widget_wnd::WM_MOUSELEAVE => {
                // v1.14.1（真人验收 Bug 1）：分层窗口在重设表面 / 每秒置顶之后会
                // 补投**假**的 WM_MOUSELEAVE（光标其实还在里面）。判据换成光标
                // 实际位置，假离开一律忽略 —— 否则悬停底板会「亮一下、约 1 秒后
                // 消失」，而鼠标不动就再也不会回来。
                let inside = self
                    .widget
                    .as_ref()
                    .map(|h| widget_wnd::cursor_in_widget(h.hwnd()))
                    .unwrap_or(false);
                if inside {
                    // 系统在投递 WM_MOUSELEAVE 时已经取消了 TME_LEAVE 跟踪，
                    // 忽略之后必须**重新武装**，否则真离开时这条消息就再也不来。
                    if !SPURIOUS_LEAVE_LOGGED.swap(true, Ordering::Relaxed) {
                        crate::log_info!(
                            "收到假的 WM_MOUSELEAVE（光标仍在窗口内）→ 已忽略并重新武装；\
                             这条只报一次，之后同类消息静默忽略"
                        );
                    }
                    self.request_mouse_leave();
                    return Some(LRESULT(0));
                }
                let inputs = self.interact.on_leave_checked(false);
                self.dispatch(inputs);
                widget_wnd::uninstall_wheel_hook();
                self.interact.wheel_hooked = false;
                Some(LRESULT(0))
            }
            wam::WM_LBUTTONDOWN => {
                let (x, y) = client_xy(lparam);
                let (inputs, capture) = self.interact.on_down(&layout, x, y);
                if capture {
                    if let Some(h) = self.widget.as_ref() {
                        // SAFETY: hwnd 有效；SetCapture 只影响鼠标路由，不抢焦点。
                        unsafe { SetCapture(h.hwnd()) };
                    }
                }
                self.dispatch(inputs);
                Some(LRESULT(0))
            }
            wam::WM_LBUTTONUP => {
                let (x, y) = client_xy(lparam);
                let (inputs, release) = self.interact.on_up(&layout, std::time::Instant::now(), x, y);
                if release {
                    // SAFETY: 与 SetCapture 配对。
                    unsafe {
                        let _ = ReleaseCapture();
                    }
                }
                self.dispatch(inputs);
                Some(LRESULT(0))
            }
            wam::WM_CAPTURECHANGED => {
                let inputs = self.interact.on_capture_lost();
                self.dispatch(inputs);
                Some(LRESULT(0))
            }
            wam::WM_RBUTTONUP => {
                // 菜单是同步模态循环：先把 span 结算掉，免得「用户开着菜单看很久」
                // 被记成 `msg.mouse` 慢记录。
                if let Some(sp) = sp.take() {
                    sp.finish();
                }
                // v1.20.0 / G4：这里只记锚点并投递 `WM_BARLINE_MENU`。
                // 任务栏 child 模式下 Explorer 的 UI 线程正卡在 `SendMessage` 等本次
                // 处理返回，如果在这里直接弹菜单并抢前台，两边会互相等——表现就是
                // 菜单弹出时整段界面卡住、180ms 动画被吃掉。先返回，再开菜单。
                let (cx, cy) = client_xy(lparam);
                let origin = (self.target_rect.left, self.target_rect.top);
                let screen = menu::client_to_screen(origin, (cx as i32, cy as i32));
                self.pending_menu = Some(screen);
                if let Some(h) = self.widget.as_ref() {
                    // SAFETY: hwnd 有效；PostMessage 只入队，不等待目标处理。
                    unsafe {
                        let _ = PostMessageW(Some(h.hwnd()), WM_BARLINE_MENU, WPARAM(0), LPARAM(0));
                    }
                }
                Some(LRESULT(0))
            }
            WM_BARLINE_MENU => {
                if let Some(screen) = self.pending_menu.take() {
                    self.show_menu_at(screen, menu::MenuOrigin::Widget);
                }
                Some(LRESULT(0))
            }
            WM_BARLINE_MENU_DONE => {
                self.on_menu_done(wparam, lparam);
                Some(LRESULT(0))
            }
            wam::WM_MOUSEWHEEL => {
                // 理论上 WS_EX_NOACTIVATE 收不到，这里是双保险（万一某天路由变了）
                let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let inputs = self.interact.on_wheel(delta);
                self.dispatch(inputs);
                Some(LRESULT(0))
            }
            crate::platform::wake::WM_BARLINE_WHEEL => {
                let delta = wparam.0 as i32;
                let inputs = self.interact.on_wheel(delta);
                self.dispatch(inputs);
                Some(LRESULT(0))
            }
            // 壁纸 / 主题 / 系统强调色变化 → 立即重新采样（PRD P0-07：300ms 内完成黑白切换）。
            //
            // **必须在这里接**：`WM_SETTINGCHANGE` 是广播消息，只发给 top-level 窗口。
            // 消息窗是 `HWND_MESSAGE`（message-only），永远收不到广播——只挂在
            // `msg_proc` 上等于没接。小组件窗口是 `WS_POPUP` top-level，才收得到。
            wam::WM_SETTINGCHANGE | wam::WM_THEMECHANGED => {
                self.on_setting_changed();
                Some(LRESULT(0))
            }
            wam::WM_TIMER => {
                let id = wparam.0;
                if id == TIMER_ANIM {
                    self.on_anim_timer();
                } else if id == TIMER_CLICK {
                    self.kill_widget_timer(TIMER_CLICK);
                    let inputs = self.interact.on_click_timer();
                    self.dispatch(inputs);
                } else if id == TIMER_LYRIC {
                    self.on_lyric_tick();
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    }

    /// 16ms 动画定时器。
    fn on_anim_timer(&mut self) {
        // 歌词区宽度过渡（v1.1：歌词开关在条带内收合/展开）
        let width_changed = self.advance_width_anim();
        // 切歌转场：150ms 到点就清空并补一帧
        let fade_done = self.expire_lyric_fade();

        let inputs = self
            .interact
            .on_anim_tick(crate::config::defaults::limits::ANIM_TIMER_MS);
        let mut redraw = false;
        for input in inputs {
            let effects = self.reduce(AppEvent::WidgetInput(input));
            for e in effects {
                if matches!(e, Effect::Redraw) {
                    redraw = true;
                } else {
                    self.apply(vec![e]);
                }
            }
        }
        self.sync_interaction();
        if width_changed {
            // 宽度变了必须整条重排（窗口尺寸 + 渲染目标 + 采样区域都要跟着变）
            self.relayout_with(RectChangeReason::Resize);
            return;
        }
        if redraw || fade_done || self.interact.animating() || self.lyric_fade_active() {
            self.redraw();
        }
    }

    /// 切歌转场是否还在进行（150ms 内）。
    fn lyric_fade_active(&self) -> bool {
        self.state
            .lyric_fade
            .as_ref()
            .map(|(_, t)| t.elapsed().as_secs_f32() < LYRIC_FADE_SECS)
            .unwrap_or(false)
    }

    /// 淡出到点就清空。返回 `true` 表示刚清空（需要补一帧）。
    fn expire_lyric_fade(&mut self) -> bool {
        if self.state.lyric_fade.is_some() && !self.lyric_fade_active() {
            self.state.lyric_fade = None;
            return true;
        }
        false
    }

    /// 推进歌词区宽度动画。返回 `true` 表示**取整后的宽度**变了，需要重排。
    fn advance_width_anim(&mut self) -> bool {
        let Some(anim) = self.lyric_anim else {
            return false;
        };
        let (value, done) = anim.value(Instant::now());
        let before = (self.lyric_w * 1000.0) as i32;
        self.lyric_w = value;
        self.sync_lyric_alpha();
        // 按物理像素取整比较：0.5px 以内的变化重排没有意义，只会抖
        let after = (self.lyric_w * 1000.0) as i32;
        if done {
            self.lyric_anim = None;
            self.lyric_w = anim.to;
            self.sync_lyric_alpha();
        }
        before != after
    }

    /// 由当前动画宽度推导歌词行不透明度（宽度展开越多，歌词越实）。
    fn sync_lyric_alpha(&mut self) {
        self.state.lyric_alpha = (self.lyric_w / crate::config::defaults::limits::LYRIC_W)
            .clamp(0.0, 1.0);
    }

    /// 推导本帧的跑马灯状态（v1.1.4：行时间窗口驱动 + 演唱结束前提前滚完）。
    ///
    /// 在每次 `redraw()` 开头调用——frame_hash 会把偏移量化进去，偏移不变
    /// （暂停 / 长窗口慢滚不足 0.5px）自动被去重跳过。
    ///
    /// 时间基准与扫光完全一致（`lyric_time()` 播放位置外推）：暂停冻结、
    /// 拖动跳转跟随、行切换天然从头开始——无需 v1.1.2 的行指纹归零机制。
    fn sync_lyric_scroll(&mut self) {
        let t = self.state.lyric_time();
        let d = self.state.lyrics.draw(t, self.lang);
        let viewport_w = self.state.layout.lyric_cur.w;
        let lyric_on = self.state.layout.form == WidgetForm::Lyric;
        // 歌词行自然宽来自渲染器缓存（上一帧建的 TextLayout——宽度只在换行时变，够用）
        let text_w = self.renderer.as_ref().and_then(|r| r.lyric_text_width());
        // 行内已播时长（行开始前钳 0）与滚动窗口（= 演唱窗口 − 提前量，见下）
        let elapsed_ms = (t - d.line_start_ms).max(0) as u32;
        let sing_window_ms = (d.line_sing_end_ms - d.line_start_ms).max(0);
        let window_ms = marquee_scroll_window_ms(sing_window_ms);
        let (marquee, offset) = marquee_frame(MarqueeInput {
            placeholder: d.placeholder,
            cur_empty: d.cur.is_empty(),
            lyric_on,
            text_w,
            viewport_w,
            elapsed_ms,
            window_ms,
        });
        self.state.lyric_marquee = marquee;
        self.state.lyric_scroll_offset = offset;
    }

    /// 让歌词区宽度平滑过渡到配置对应的目标值（v1.1：宽度而非高度）。
    fn animate_lyric_width(&mut self) {
        let target = lyric_w_logical(&self.config);
        if (target - self.lyric_w).abs() < 0.01 {
            self.lyric_anim = None;
            return;
        }
        crate::log_debug!(
            "歌词区宽度过渡：{:.0}px → {:.0}px（{}ms）",
            self.lyric_w,
            target,
            LYRIC_ANIM_MS as u32
        );
        self.lyric_anim = Some(WidthAnim {
            from: self.lyric_w,
            to: target,
            start: Instant::now(),
        });
        if !self.anim_timer_on {
            self.start_widget_timer(TIMER_ANIM, crate::config::defaults::limits::ANIM_TIMER_MS);
        }
    }

    /// 歌词推进定时器（40ms ≈ 25fps）的开关判定。
    ///
    /// 只在「小组件可见 + 歌词就绪 + 正在播放」时存在。暂停时立刻停掉：
    /// 扫光本来就该停住（PRD P0-09），继续 25fps 重绘纯属浪费 CPU。
    fn sync_lyric_timer(&mut self) {
        let want = self.state.visible
            && self.config.lyrics.enabled
            && self.state.lyrics.status == LyricStatus::Ready
            && self.state.effective_state() == PlaybackState::Playing;
        if want {
            if !self.lyric_timer_on {
                self.start_widget_timer(TIMER_LYRIC, widget_wnd::TIMER_LYRIC_MS);
            }
        } else if self.lyric_timer_on {
            self.kill_widget_timer(TIMER_LYRIC);
            self.last_lyric_key = None;
        }
    }

    /// 25fps 歌词推进：只有「行号或扫光位置真的变了」才重绘。
    ///
    /// 扫光位置量化到 1/4 码元（约 3px @13px 字号）再比较——比这更细的变化
    /// 人眼看不出来，却会让每一帧都重绘。
    fn on_lyric_tick(&mut self) {
        // v1.1.3：跑马灯偏移直接由播放位置推导（sync_lyric_scroll），tick 只负责
        // 25fps 重绘节拍；暂停时定时器已停，偏移自然冻结，与扫光一致。
        let prev_offset = self.state.lyric_scroll_offset;
        self.sync_lyric_scroll();
        // 偏移按 0.5px 量化比较：窗口驱动下长窗口每帧位移不足 0.5px 时自动去重，
        // 不产生无谓重绘
        let offset_moved = (self.state.lyric_scroll_offset * 2.0) as i32
            != (prev_offset * 2.0) as i32;
        // 先把要比较的量拷出来，结束对 `self.state` 的不可变借用
        let (key, preview) = {
            let draw = self.state.lyric_draw(self.lang);
            let key = (draw.line, (draw.sweep * 4.0) as i32);
            let cut = draw.cur.char_indices().nth(24).map(|(i, _)| i).unwrap_or(draw.cur.len());
            (key, draw.cur[..cut].to_string())
        };
        if self.last_lyric_key == Some(key) && !offset_moved {
            return;
        }
        let line_changed = self.last_lyric_key.map(|k| k.0) != Some(key.0);
        self.last_lyric_key = Some(key);
        self.state.lyrics.line_idx = key.0;
        if line_changed {
            crate::log_debug!("歌词行切换 → {:?}：{preview}", key.0);
        }
        self.redraw();
    }

    /// 组装一次歌词请求。
    fn lyric_request(&self) -> LyricRequest {
        LyricRequest {
            track_id: self.state.playing.track_id,
            track: self.state.playing.track.clone().unwrap_or_default(),
            dirs: self.config.lyrics.dirs.clone(),
            online_enabled: self.config.lyrics.online_enabled,
            write_back: self.config.lyrics.write_back,
            // v1.8.0：查询顺序随请求带上（每首歌重建一次请求 → 改动即时生效、无需重启）
            local_first: self.config.lyrics.local_first,
        }
    }

    // ---------------------------------------------------------------- reduce / apply

    /// 纯函数：事件 → 副作用列表。
    pub fn reduce(&mut self, evt: AppEvent) -> Vec<Effect> {
        match evt {
            AppEvent::NowPlaying(np) => {
                let entering_fallback = np.state.is_fallback();
                let was_fallback = self.state.playing.state.is_fallback();
                let fallback_app_changed = entering_fallback
                    && (self.state.playing.session.process_name != np.session.process_name
                        || self.state.playing.session.app_name != np.session.app_name);
                let track_changed = now_playing_track_changed(self.state.playing.track_id, &np);
                if track_changed && self.state.lyrics.status == LyricStatus::Ready {
                    // 旧歌词转场 150ms（120ms 淡出 + 上移，M3 遗留 P2），避免"啪"一下消失
                    let draw = self.state.lyric_draw(self.lang);
                    if !draw.cur.is_empty() {
                        self.state.lyric_fade = Some((draw.cur.to_string(), Instant::now()));
                    }
                }
                if entering_fallback {
                    // PRD P1-08：兜底态没有曲目元数据 / 歌词——立刻清空旧歌词，
                    // 也不发歌词请求（track_changed 已为 false）。
                    self.state.lyrics = LyricView::default();
                    self.state.lyric_fade = None;
                }
                self.state.playing = *np;
                self.state.optimistic = None;
                if track_changed || (entering_fallback && !was_fallback) || fallback_app_changed {
                    // PRD §5.3：切歌 / 进出兜底强制退出 Seeking / VolumeHUD
                    self.interact.reset();
                    self.sync_interaction();
                }
                // v1.5.6 / G3.5-A：窗口在全屏遮挡态下从未隐藏，没有「解冻等待期」，
                // 恢复为无条件 Relayout（与 v1.5.4 及更早版本完全一致）。
                let mut effects = vec![Effect::Relayout];
                if track_changed {
                    // 换歌 → 立刻发歌词请求（旧歌词由 `LyricLoading` 覆盖，不残留）
                    effects.push(Effect::Lyric(self.lyric_request()));
                }
                effects
            }
            AppEvent::SessionCleared => {
                // v1.14.3（真人验收 Bug 2）：**幂等**。这条事件是电平语义
                //（「现在没有会话」），不是边沿语义，收到第二次就该什么都不做。
                //
                // 现场：用户同时开着 Edge 和夸克，两者都有 SMTC 会话、又都不在
                // 白名单里。Windows 的「当前会话」每秒在两者之间翻一次，媒体线程
                // 每次翻都发一条 SessionCleared（日志实测 1 秒一条）。若无条件
                // Relayout，窗口就每秒重排一次——既白烧 CPU，又制造出假的
                // WM_MOUSELEAVE；更致命的是下面那句复位会把悬停态清掉。
                if self.state.playing.state == PlaybackState::NoSession
                    && self.state.layout.form.is_icon()
                {
                    return Vec::new();
                }
                // v1.14.0：会话清空不再隐藏小组件，而是切成双音符图标态。
                crate::log_info!("会话已清空，小组件切换为图标态");
                self.state.playing = NowPlaying::default();
                self.state.lyrics = LyricView::default();
                // v1.14.3：小组件并没有消失（只是切成图标态），所以只清「属于
                // 上一首歌」的指针状态，**悬停必须保留**——整份 `reset()` 会把
                // `hover_alpha` 归零，光标正压在图标上也会看到底板闪一下就没。
                self.interact.reset_session();
                self.sync_interaction();
                vec![Effect::Relayout]
            }
            AppEvent::BackdropReady { epoch, theme } => {
                // 代次不匹配 → 丢弃（尺寸 / 位置已变，采样对不上）
                if epoch != self.state.geometry_epoch {
                    crate::log_debug!(
                        "丢弃过期背景（epoch {epoch} ≠ {}）",
                        self.state.geometry_epoch
                    );
                    return Vec::new();
                }
                crate::log_debug!(
                    "主题更新：luma={:.3} on_light={} contrast={:.2}",
                    theme.backdrop_luma,
                    theme.on_light,
                    theme.text_contrast()
                );
                // 只有主题**真的变了**才重绘。
                //
                // 静止态心跳会周期性重新采样（`limits::BACKDROP_IDLE_MS` = 3s，
                // 见 `on_timer`），背景静止时结果完全一样；无脑重绘等于每 3 秒白跑
                // 一帧 D2D + WIC 回读 + UpdateLayeredWindow，空闲 CPU 会从 ~0 涨到
                // 0.5%（PRD P0-14 的硬指标就是 0.5%）。
                let changed = !theme.same_paint(&self.state.theme);
                self.state.theme = theme;
                if changed { vec![Effect::Redraw] } else { Vec::new() }
            }
            AppEvent::CommandResult { kind, ok } => {
                if !ok {
                    crate::log_info!("命令 {kind:?} 未被播放器接受，回滚乐观更新");
                    self.state.optimistic = None;
                    return vec![Effect::Redraw];
                }
                Vec::new()
            }
            AppEvent::WidgetInput(input) => self.reduce_input(input),
            AppEvent::SettingsOpenRequest => {
                vec![Effect::OpenSettings(SettingsEntry::Settings)]
            }
            AppEvent::SettingsClosed => {
                crate::log_info!("设置页已关闭");
                Vec::new()
            }
            AppEvent::SettingsWebViewReady => {
                self.settings.on_webview_ready();
                Vec::new()
            }
            AppEvent::SettingsWebViewFailed(reason) => {
                crate::log_err!("设置页不可用：{reason}");
                self.show_webview_missing();
                Vec::new()
            }
            AppEvent::SettingsMessage(msg) => self.reduce_settings_message(&msg),
            AppEvent::Update(evt) => self.reduce_update(*evt),
            // v1.9.0（G7）：枚举结果 → 学到的名字先合并再同步索引（顺序陷阱 §5.6）
            AppEvent::MediaApps(snap) => self.reduce_media_apps(&snap),
            // v1.9.0（G7）→ v1.20.0（G2）：媒体线程仍会广播被拉黑会话，
            // 但托盘已无「恢复当前应用」入口，UI 侧不再保存这份状态。
            AppEvent::IgnoredSession(_) => Vec::new(),
            AppEvent::Hotkey(action) => self.reduce_hotkey(action),
            // ---------------- 歌词（T2 → T0） ----------------
            AppEvent::LyricLoading { track_id } => {
                // 代次不符 = 用户已经切走了，丢弃（避免旧歌词覆盖新歌）
                if track_id != self.state.playing.track_id {
                    crate::log_debug!("丢弃过期 LyricLoading（track {track_id}）");
                    return Vec::new();
                }
                self.state.lyrics.status = LyricStatus::Loading;
                self.state.lyrics.track_id = track_id;
                self.state.lyrics.lyrics = None;
                self.state.lyrics.line_idx = None;
                vec![Effect::Redraw]
            }
            AppEvent::LyricReady { track_id, lyrics } => {
                if track_id != self.state.playing.track_id {
                    crate::log_debug!("丢弃过期 LyricReady（track {track_id}）");
                    return Vec::new();
                }
                crate::log_info!(
                    "歌词就绪：{} 行，kind={:?}",
                    lyrics.lines.len(),
                    lyrics.kind
                );
                self.state.lyrics.status = LyricStatus::Ready;
                self.state.lyrics.track_id = track_id;
                self.state.lyrics.lyrics = Some(lyrics);
                self.state.lyrics.retry = 0;
                self.state.lyrics.line_idx = None;
                self.sync_lyric_timer();
                vec![Effect::Redraw]
            }
            AppEvent::LyricMissing { track_id, reason } => {
                if track_id != self.state.playing.track_id {
                    return Vec::new();
                }
                crate::log_info!("歌词缺失：{reason:?}");
                self.state.lyrics.status = match reason {
                    crate::lyric::LyricMissReason::NetworkError => LyricStatus::NetworkError,
                    _ => LyricStatus::NotFound,
                };
                self.state.lyrics.track_id = track_id;
                self.state.lyrics.lyrics = None;
                self.state.lyrics.line_idx = None;
                self.sync_lyric_timer();
                vec![Effect::Redraw]
            }
            // v1.11.0：歌词缓存清空完成。三件事按顺序做：
            // ① 重推设置页统计（走 post，不碰 last_state）；
            // ② 提示用户「已清空」（toast 也走 post）；
            // ③ 当前歌**立刻重查**——内存与磁盘都空了，这次请求会真正走在线，
            //    否则用户要等下一首才看到效果，会以为按钮没生效。
            AppEvent::LyricCacheCleared => {
                let st = crate::lyric::cache::stats();
                self.settings
                    .post(&crate::settings::bridge::cache_stats_json(&st));
                self.settings.post(&crate::settings::bridge::toast_json(
                    "info",
                    i18n::t(self.lang, "toast.cache.cleared"),
                ));
                if self.state.playing.track.is_some() {
                    vec![Effect::Lyric(self.lyric_request())]
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// 设置页 JS 消息。
    fn reduce_settings_message(&mut self, msg: &str) -> Vec<Effect> {
        use crate::settings::bridge::{self, Incoming};
        let Some(inc) = bridge::parse(msg) else {
            crate::log_debug!("设置页消息无法解析：{}", &msg[..msg.len().min(80)]);
            return Vec::new();
        };
        match inc {
            Incoming::Record(start) => {
                // 录制期间挂起全局热键（PRD P1-02），否则按旧键会直接触发动作
                let cfg = self.config.hotkeys;
                if start {
                    self.hotkeys.suspend(self.msg_hwnd);
                } else {
                    self.hotkeys.resume(self.msg_hwnd, &cfg);
                }
                Vec::new()
            }
            Incoming::Action(a) => {
                self.run_settings_action(&a);
                Vec::new()
            }
            // v1.16.0（G4）：每节「恢复默认设置」
            Incoming::ResetSection(section) => self.reduce_reset_section(&section),
            // v1.16.0（G6）：下载、校验、静默安装新版本
            Incoming::InstallUpdate(req) => {
                self.start_update(req);
                Vec::new()
            }
            Incoming::Set { path, value } => {
                // v1.21.0（G2）：总开关走专属入口（同步索引 + 即时对账 + 限幅刷新）。
                // 掉进 apply_set 只会改配置，判定链读不到新值。
                if path == "media.enabled" {
                    return self.reduce_filter_enabled(&value);
                }
                // v1.13.0：筛选方式切换走专属入口（解析失败丢弃 + 幂等 + 即时对账）。
                // 必须在两条名单分流之前判——`media.mode` 与它们的判据不重叠，
                // 但放在前面能让「什么 path 走哪条路」一眼看清。
                if path == "media.mode" {
                    return self.reduce_filter_mode(&value);
                }
                // v1.9.0（G7）：黑名单三条走专属入口（归一化 + 分档 toast + KeyRecognition），
                // 不进 apply_set 的 bool 白名单。前置分流，防止旧页面/注入脚本绕过归一化。
                if path.starts_with("media.blacklist") || path.starts_with("media.whitelist") {
                    return self.reduce_filter_set(&path, &value);
                }
                if !bridge::apply_set(&mut self.config, &path, &value) {
                    return Vec::new();
                }
                // v1.16.0（G5 验收）：把设置变更落到日志，预览窗口 实时查看操作。
                crate::log_debug!("设置页：设置 {path} = {value}");
                // v1.16.0（G2）：设置窗口主题变了 → 原生边框 / Mica 同步换明暗。
                // 页面内部由 `data-theme` 即时切换，这里只补窗口外壳。
                if path == "ui.theme" {
                    self.settings.set_dark_mode(self.config.ui.theme.is_dark());
                }
                // 歌词开关要走宽度过渡；快捷键变化要重绑
                let hotkey_changed = path.starts_with("hotkeys.");
                if path == "lyrics.enabled" {
                    self.animate_lyric_width();
                }
                // 外观（背景模式/透明度）变了 → 立即重采样拿新主题 + 重绘，
                // 不能等兜底心跳（3s；v1.1.12：idle_mode/hover_alpha/idle_alpha 同样走这里）
                let appearance_changed = path.starts_with("appearance.");
                let mut effects = vec![
                    Effect::Relayout,
                    Effect::SaveConfig(Box::new(self.config.clone())),
                ];
                // v1.11.0：改语言必须**当窗生效**，两个窗口一个都不能落下。
                //
                // 设置页那侧本来就是即时的（前端每次收到 state 都按
                // `c.general.language` 重算文案，见 `assets/ui/index.html`），用户看到
                // 「立刻生效」指的就是它；但托盘菜单与小组件文案读的是 `self.lang`
                // （全仓只在 `bootstrap` 赋过一次），不补这一步就要重启才换语言。
                if path == "general.language" {
                    self.lang = crate::i18n::Lang::from_serde(self.config.general.language);
                    effects.push(Effect::RefreshTrayMenu);
                    effects.push(Effect::Redraw);
                }
                if hotkey_changed {
                    effects.push(Effect::RebindHotkeys);
                }
                if appearance_changed {
                    // 就地同步两态背景色：滑条 / 模式改动即时可见；
                    // 随后采样回来的主题按同一配置重算，same_paint 相等不闪
                    let a = &self.config.appearance;
                    self.state.theme.apply_bg_config(
                        a.background_mode,
                        a.idle_mode,
                        a.hover_alpha,
                        a.idle_alpha,
                    );
                    self.request_backdrop();
                    effects.push(Effect::Redraw);
                }
                // 改项成功后立刻把全量 state 回推给页面（M4 QA 回归缺陷）：
                // 语言切换等改动要当窗生效，不能等重开。push 同时更新 last_state，
                // 窗口重建后 on_webview_ready 也能补推到最新值。
                let json = self.settings_state_json();
                self.settings.push(&json);
                effects
            }
        }
    }

    /// 设置页点「立即更新」：校验 → 后台下载 → 校验哈希 → 启动安装器并退出（G6）。
    fn start_update(&mut self, req: crate::update::InstallUpdateRequest) {
        if self.update_in_progress {
            return;
        }
        if !crate::update::is_installed() {
            self.push_update_state("failed", "当前是便携版，请到发布页手动下载安装包");
            return;
        }
        if let Err(e) = crate::update::validate_request(&req, env!("CARGO_PKG_VERSION")) {
            crate::log_warn!("更新：拒绝请求（{e}）");
            self.push_update_state("failed", &e);
            return;
        }

        self.update_in_progress = true;
        self.push_update_state("downloading", "");
        crate::log_info!("更新：开始下载 v{}", req.version);

        let sink = self.sink.clone();
        std::thread::spawn(move || {
            let result = crate::update::prepare(&req, |stage| {
                sink.send(AppEvent::Update(Box::new(UpdateEvent::Stage(stage))));
            });
            let evt = match result {
                Ok(setup) => UpdateEvent::Ready(crate::update::ReadyUpdate { setup }),
                Err(e) => UpdateEvent::Failed(e),
            };
            sink.send(AppEvent::Update(Box::new(evt)));
        });
    }

    /// 后台更新线程的事件：阶段提示 / 安装包就绪 / 失败（G6）。
    fn reduce_update(&mut self, evt: UpdateEvent) -> Vec<Effect> {
        match evt {
            UpdateEvent::Stage(stage) => {
                self.push_update_state(stage.as_str(), "");
                Vec::new()
            }
            UpdateEvent::Ready(ready) => {
                self.push_update_state("installing", "");
                match crate::update::run_installer(&ready.setup) {
                    Ok(()) => {
                        crate::log_info!("更新：安装程序已启动，退出当前版本");
                        vec![Effect::Quit]
                    }
                    Err(e) => {
                        self.update_in_progress = false;
                        self.push_update_state("failed", &e);
                        crate::log_warn!("更新：{e}");
                        Vec::new()
                    }
                }
            }
            UpdateEvent::Failed(msg) => {
                self.update_in_progress = false;
                self.push_update_state("failed", &msg);
                crate::log_warn!("更新失败：{msg}");
                Vec::new()
            }
        }
    }

    fn push_update_state(&mut self, state: &str, detail: &str) {
        let json = serde_json::json!({
            "type": "updateState",
            "payload": { "state": state, "detail": detail },
        })
        .to_string();
        self.settings.post(&json);
    }

    /// 把某一节恢复默认（v1.16.0 / G4）。
    ///
    /// 配置只动这一节（见 `bridge::reset_section`）；这里负责系统侧副作用：
    /// 自启注册表、DWM、热键重绑、语言 / 托盘、小组件可见性、背景重采样。
    fn reduce_reset_section(&mut self, section: &str) -> Vec<Effect> {
        // 「通用」含开机自启动：先写注册表，失败就整体放弃，避免配置与系统不一致。
        //
        // v1.21.0（G6）：「通用」现在是整页判据，数据目录也在里面。自定义过目录时，
        // 走与「选择数据目录」完全相同的弹窗（迁移？删旧目录？），选项存进 pending，
        // 重启后由 `storage::init_from_config` 执行——运行中搬目录会损坏缓存。
        let mut storage_prompt: Option<(bool, bool, &'static str)> = None;
        if section == "group-general" {
            let default_autostart = Config::default().general.autostart;
            if self.config.general.autostart != default_autostart
                && !crate::config::autostart::set_enabled(default_autostart)
            {
                crate::log_warn!("恢复「通用」默认设置失败：写开机自启动注册表失败");
                return Vec::new();
            }
            // v1.19.0 / G4b：隐藏小组件功能已整体删除，这里不再需要复位运行期隐藏标记。
            if !self.config.storage.data_dir.is_empty() {
                let (caption, q_migrate, q_delete, done) = match self.lang {
                    Lang::Zh => (
                        "数据目录",
                        "是否把当前目录中的文件迁回默认目录？\n（选「否」则默认目录从空开始）",
                        "是否删除当前目录整个文件夹？\n（删干净；config.json 等配置文件永远保留）",
                        "已保存数据目录，重启曲栏后生效",
                    ),
                    Lang::En => (
                        "Data folder",
                        "Migrate files back to the default folder?\n(No = default starts empty)",
                        "Delete the current folder entirely?\n(config.json is always kept)",
                        "Data folder saved. Restart Barline to apply",
                    ),
                };
                let (migrate, delete) = self.ask_migrate_delete(caption, q_migrate, q_delete);
                storage_prompt = Some((migrate, delete, done));
            }
        }
        if !crate::settings::bridge::reset_section(&mut self.config, section) {
            crate::log_debug!("设置页请求了不可恢复的分区：{section}");
            return Vec::new();
        }
        crate::log_info!("设置页：恢复默认分区 {section}");

        if let Some((migrate, delete, done)) = storage_prompt {
            self.config.storage.pending_migrate = migrate;
            self.config.storage.pending_delete_old = delete;
            crate::log_info!(
                "恢复「通用」默认设置：数据目录改回默认（迁移={migrate} 删除原文件={delete}）"
            );
            // 与「选择数据目录」同序：先 toast，函数末尾再回推 state。
            self.settings
                .push(&crate::settings::bridge::toast_json("info", done));
        }

        let mut effects = vec![
            Effect::Relayout,
            Effect::SaveConfig(Box::new(self.config.clone())),
        ];
        match section {
            "group-appearance" => {
                // 窗口主题也回到「跟随系统」：页面 CSS 由 state 回推，原生边框在这里补。
                self.settings.set_dark_mode(self.config.ui.theme.is_dark());
                let a = &self.config.appearance;
                self.state.theme.apply_bg_config(
                    a.background_mode,
                    a.idle_mode,
                    a.hover_alpha,
                    a.idle_alpha,
                );
                self.request_backdrop();
                effects.push(Effect::Redraw);
            }
            "group-lyrics" => {
                self.animate_lyric_width();
                effects.push(Effect::Redraw);
            }
            "group-hotkeys" => effects.push(Effect::RebindHotkeys),
            "group-general" => {
                self.lang = crate::i18n::Lang::from_serde(self.config.general.language);
                effects.push(Effect::RefreshTrayMenu);
                effects.push(Effect::Redraw);
            }
            _ => {}
        }

        // 与 Set 分支一致：立刻回推全量 state（含新的 atDefaults），按钮即时置灰。
        let json = self.settings_state_json();
        self.settings.push(&json);
        effects
    }

    /// 设置页里的「动作」按钮。
    ///
    /// v1.9.0（G7）：`blacklistEnumerate` —— 进入黑名单分区（首次）或点「刷新」时
    /// 由页面发来。枚举跑在媒体线程，UI 线程零参与；`other =>` 仍然只 log_debug，
    /// 所以新 action **必须**在这里真的加一条分支（否则请求会静默消失）。
    fn run_settings_action(&mut self, action: &str) {
        // G1：自绘标题栏的三个窗口按钮。它们只操作设置窗口本身，
        // 与小组件、配置都没有关系，所以放在所有业务动作之前。
        match action {
            "windowMinimize" => {
                self.settings.minimize();
                return;
            }
            "windowMaximizeToggle" => {
                self.settings.toggle_maximize();
                return;
            }
            "windowDragStart" => {
                self.settings.begin_drag();
                return;
            }
            "windowClose" => {
                self.on_settings_close_request();
                return;
            }
            _ => {}
        }
        // v2.4.0：设置窗口边缘缩放。八个方向由页面热区上报，Rust 只认白名单
        // （`settings::resize_hit`），再走原生缩放循环。
        if let Some(edge) = action.strip_prefix("windowResizeStart:") {
            self.settings.begin_resize(edge);
            return;
        }
        // 歌词目录逐行「更改…」：browseLyricsDir:<idx>
        if let Some(idx) = action
            .strip_prefix("browseLyricsDir:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            self.relocate_lyrics_dir(idx);
            return;
        }
        // 设置页每次切换分区上报一次：`navEntered:<group-id>`（v1.12.0 / G1b）。
        //
        // 只记在内存里（不写 config）：用于「关窗再开恢复上次分区」，
        // 进程重启后自然回到第一个分区。未知值直接丢弃——把它记下来，
        // 下次打开就会拿它当初始分区，等于把用户送进空白页。
        if let Some(group) = action.strip_prefix("navEntered:") {
            match accept_section(group) {
                Some(section) => self.last_section = Some(section),
                None => crate::log_debug!("设置页上报了未知分区：{group}"),
            }
            return;
        }
        // 歌词目录路径链接：openLyricsDir:<idx> → 资源管理器打开该目录
        if let Some(idx) = action
            .strip_prefix("openLyricsDir:")
            .and_then(|s| s.parse::<usize>().ok())
        {
            if let Some(entry) = self.config.lyrics.dirs.get(idx) {
                let dir = entry.resolved();
                // 目录可能还没建（下载目录首次使用前），先建出来再打开
                let _ = std::fs::create_dir_all(&dir);
                let w = to_wide(&dir.to_string_lossy());
                // SAFETY: w 以 NUL 结尾且在本调用期间存活。
                unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            return;
        }
        // v1.19.0（需求 9）/ v2.0.0：打开**下载目录**（`<数据目录>\lyrics`）。
        // 设置页现在把下载目录画进列表（点路径走 `openLyricsDir:<idx>`），
        // 这条专用动作留给「关于页 / 旧页面残留」——保留了也无害，行为一致。
        if action == "openLyricsDefaultDir" {
            let dir = crate::platform::download_dir();
            let _ = std::fs::create_dir_all(&dir);
            let w = to_wide(&dir.to_string_lossy());
            // SAFETY: w 以 NUL 结尾且在本调用期间存活。
            unsafe {
                windows::Win32::UI::Shell::ShellExecuteW(
                    None,
                    windows::core::w!("open"),
                    windows::core::PCWSTR(w.as_ptr()),
                    windows::core::PCWSTR::null(),
                    windows::core::PCWSTR::null(),
                    windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                );
            }
            crate::log_info!("设置页：打开歌词下载目录 {}", dir.display());
            return;
        }
        match action {
            "openLogDir" => {
                let dir = crate::platform::data_dir();
                let w = to_wide(&dir.to_string_lossy());
                // SAFETY: w 以 NUL 结尾且在本调用期间存活。
                unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
                crate::log_info!("设置页：打开数据目录 {}", dir.display());
            }
            // v1.8.0 / R2：统计歌词磁盘缓存的路径与占用。
            // **只在这里扫一次**（PRD A5.5）：不建目录、不递归、不改任何文件，
            // 上限 `limits::CACHE_STATS_MAX_ENTRIES`。页面只在「切到歌词分区」时
            // 发这个动作，`render()` 与 `state` 回推都不重扫。
            "lyricsCacheStats" => {
                let st = crate::lyric::cache::stats();
                crate::log_info!(
                    "设置页：统计歌词缓存 {} → {} 个文件 / {} 字节{}",
                    st.dir.display(),
                    st.files,
                    st.bytes,
                    if st.truncated {
                        "（已达上限，早停）"
                    } else {
                        ""
                    }
                );
                // 必须走 post（不碰 last_state），否则窗口重建后补推的是统计而非 state
                self.settings
                    .post(&crate::settings::bridge::cache_stats_json(&st));
            }
            // v1.8.0 / R2：打开歌词缓存目录（与歌词线程同源，来自 `cache::dir()`）
            "openLyricsCacheDir" => {
                let dir = crate::lyric::cache::dir();
                let w = to_wide(&dir.to_string_lossy());
                // SAFETY: w 以 NUL 结尾且在本调用期间存活（与 openLogDir 同款）
                unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
                crate::log_info!("设置页：打开歌词缓存目录 {}", dir.display());
            }
            // v1.11.0：清空歌词缓存。
            //
            // 页面侧先弹 `window.confirm`（与黑名单清空同款），确认后才发这个动作。
            // 真正删除在歌词线程里做（`Cache` 由它独占，UI 线程直接删文件会和正在
            // 进行的落盘/读取抢路径）；清完线程回 `AppEvent::LyricCacheCleared`，
            // 由那条事件重推统计、提示用户、并重查当前歌。
            "lyricsCacheClear" => match self.lyric.as_ref() {
                Some(s) => s.clear_cache(),
                None => crate::log_warn!("歌词服务未启动，清空缓存请求丢弃"),
            },
            // v1.1.5 问题 3 / v1.1.7：选数据目录 → 弹窗问「迁移？删除原文件？」
            // → 选项记进配置，重启后由 storage::init_from_config 执行
            // （WebView2 / 日志句柄占用，运行中搬会损坏，必须延迟到启动）。
            "browseStorageDir" => {
                let parent = self.settings.hwnd().unwrap_or(self.msg_hwnd);
                let (caption, pick_t, q_migrate, q_delete, done, same) = match self.lang {
                    Lang::Zh => (
                        "数据目录",
                        "选择数据目录",
                        "是否把原目录中的文件同步迁移到新目录？\n（选「否」则新目录从空开始）",
                        "是否删除原目录整个文件夹？\n（删干净；config.json 等配置文件永远保留）",
                        "已保存数据目录，重启曲栏后生效",
                        "数据目录未变化",
                    ),
                    Lang::En => (
                        "Data folder",
                        "Choose data folder",
                        "Migrate files from the old folder to the new one?\n(No = start empty)",
                        "Delete the old folder entirely?\n(config.json is always kept)",
                        "Data folder saved. Restart Barline to apply",
                        "Data folder unchanged",
                    ),
                };
                match crate::platform::pick_folder(parent, pick_t) {
                    Some(p) => {
                        let v = serde_json::json!(p.to_string_lossy().to_string());
                        if crate::settings::bridge::apply_set(
                            &mut self.config,
                            "storage.data_dir",
                            &v,
                        ) {
                            let (migrate, delete) =
                                self.ask_migrate_delete(caption, q_migrate, q_delete);
                            self.config.storage.pending_migrate = migrate;
                            self.config.storage.pending_delete_old = delete;
                            if let Err(e) = self.config.save() {
                                crate::log_err!("保存数据目录配置失败：{e}");
                            }
                            let toast = crate::settings::bridge::toast_json("info", done);
                            self.settings.push(&toast);
                            let state = self.settings_state_json();
                            self.settings.push(&state);
                            crate::log_info!(
                                "数据目录已改为 {}（迁移={migrate} 删除原文件={delete}）",
                                p.display()
                            );
                        } else {
                            let toast = crate::settings::bridge::toast_json("info", same);
                            self.settings.push(&toast);
                        }
                    }
                    None => crate::log_debug!("设置页：取消选择数据目录"),
                }
            }
            // 恢复默认 = 把目录改回默认根，走同一套弹窗（迁移回默认 / 删除旧自定义目录）
            "resetStorageDir" => {
                if self.config.storage.data_dir.is_empty() {
                    let t = match self.lang {
                        Lang::Zh => "数据目录未变化",
                        Lang::En => "Data folder unchanged",
                    };
                    let toast = crate::settings::bridge::toast_json("info", t);
                    self.settings.push(&toast);
                    return;
                }
                let (caption, q_migrate, q_delete, done) = match self.lang {
                    Lang::Zh => (
                        "数据目录",
                        "是否把原目录中的文件同步迁移回默认目录？\n（选「否」则默认目录从空开始）",
                        "是否删除原目录整个文件夹？\n（删干净；config.json 等配置文件永远保留）",
                        "已恢复默认数据目录，重启曲栏后生效",
                    ),
                    Lang::En => (
                        "Data folder",
                        "Migrate files back to the default folder?\n(No = default starts empty)",
                        "Delete the old folder entirely?\n(config.json is always kept)",
                        "Data folder reset. Restart Barline to apply",
                    ),
                };
                let (migrate, delete) = self.ask_migrate_delete(caption, q_migrate, q_delete);
                self.config.storage.data_dir = String::new();
                self.config.storage.pending_migrate = migrate;
                self.config.storage.pending_delete_old = delete;
                if let Err(e) = self.config.save() {
                    crate::log_err!("保存数据目录配置失败：{e}");
                }
                let toast = crate::settings::bridge::toast_json("info", done);
                self.settings.push(&toast);
                let state = self.settings_state_json();
                self.settings.push(&state);
            }
            // v1.1.7 问题 4：「添加」改为系统目录选择对话框（新增目录无迁移语义）
            "addLyricsDirBrowse" => {
                let parent = self.settings.hwnd().unwrap_or(self.msg_hwnd);
                let (pick_t, dup) = match self.lang {
                    Lang::Zh => ("选择歌词目录", "该目录已在列表中"),
                    Lang::En => ("Choose lyrics folder", "Folder is already in the list"),
                };
                match crate::platform::pick_folder(parent, pick_t) {
                    Some(p) => {
                        let s = p.to_string_lossy().to_string();
                        if self
                            .config
                            .lyrics
                            .dirs
                            .iter()
                            .any(|d| d.path.eq_ignore_ascii_case(&s))
                        {
                            let toast = crate::settings::bridge::toast_json("info", dup);
                            self.settings.push(&toast);
                        } else {
                            // 新增的一律是「本地歌词目录」（只读）；下载目录唯一且不在此处添加
                            self.config.lyrics.dirs.push(crate::config::LyricDir::local(s));
                            if let Err(e) = self.config.save() {
                                crate::log_err!("保存歌词目录失败：{e}");
                            }
                            let state = self.settings_state_json();
                            self.settings.push(&state);
                        }
                    }
                    None => crate::log_debug!("设置页：取消选择歌词目录"),
                }
            }
            "openLrclib" => {
                let w = to_wide("https://lrclib.net");
                // SAFETY: 同上。
                unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            // v1.3.0（G6）：歌词来源现在有两个，「关于」页各给一个链接
            "openNetease" => {
                let w = to_wide("https://music.163.com");
                // SAFETY: 同上。
                unsafe {
                    windows::Win32::UI::Shell::ShellExecuteW(
                        None,
                        windows::core::w!("open"),
                        windows::core::PCWSTR(w.as_ptr()),
                        windows::core::PCWSTR::null(),
                        windows::core::PCWSTR::null(),
                        windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    );
                }
            }
            // v1.16.0（G5）：关于页的仓库 / 问题反馈 / 发布页
            "openRepo" => open_external("https://github.com/Yi-One1/Barline"),
            "openIssues" => open_external("https://github.com/Yi-One1/Barline/issues"),
            "openReleases" => {
                open_external("https://github.com/Yi-One1/Barline/releases/latest")
            }
            // v1.9.0（G7）：枚举"检测到的应用"（唯一两个触发点：
            // 首次进入黑名单分区 + 点「刷新」；零定时器、零轮询）
            "blacklistEnumerate" => {
                // v1.11.0 / D5：两条失败路径（服务根本没起来 / 线程已退出）走同一个
                // 收口——页面那个被置灰的刷新按钮必须能恢复，否则用户只能关窗重开。
                let delivered = self
                    .media
                    .as_ref()
                    .map(|m| m.send(MediaCommand::EnumerateApps))
                    .unwrap_or(false);
                if !delivered {
                    crate::log_warn!("媒体服务未就绪或已退出，枚举请求丢弃");
                    let toast = crate::settings::bridge::toast_json(
                        "info",
                        i18n::t(self.lang, "toast.blacklist.enum_failed"),
                    );
                    // post（不碰 last_state）：枚举结果是一次点查，不是配置快照
                    self.settings.post(&toast);
                    self.settings.post(&crate::settings::bridge::detect_failed_json());
                }
            }
            "ready" => {
                // 页面加载完了：补推一次全量状态
                self.settings.on_webview_ready();
            }
            other => crate::log_debug!("设置页未知动作：{other}"),
        }
    }

    // ------------------------------------------------ 黑名单（v1.9.0 / G7）

    /// 黑白名单 set 消息的**唯一**入口（`apply_set` 显式拒绝这六条 path）。
    ///
    /// 顺序（ARCH-G7 §6.4）：① `apply_blacklist` 归一化 + 改配置 → ② 失败只 toast
    /// → ③ `index.set` 同步共享索引 → ④ `sync_list_now` 命中当前播放立即回落
    /// → ⑤ toast（`Added(Unverified)` 再补一条温和提示）→ ⑥ 落盘 + 回推 state。
    ///
    /// v1.12.0：白名单与黑名单共用这一条链路，唯一的差别是文案前缀与
    /// 「冲突」结果（互斥，加入时直接拒绝）。
    fn reduce_filter_set(&mut self, path: &str, value: &serde_json::Value) -> Vec<Effect> {
        use crate::media::blacklist::NormError;
        use crate::settings::bridge::{apply_blacklist, toast_json, BlacklistOutcome as O};
        let outcome = apply_blacklist(&mut self.config, path, value, &self.index);
        // 文案键按目标表选：`t()` 只收 `&'static str`，所以这里不能拼字符串
        let white = path.starts_with("media.whitelist");
        let k = |black: &'static str, white_key: &'static str| if white { white_key } else { black };

        // ② 失败只 toast：不改状态、不写盘、不回推 state
        // （NotFound / BadPath 配置未变：静默记日志，不打扰用户）
        match &outcome {
            O::Added(_) | O::Removed | O::Cleared => {}
            O::Duplicate => {
                return self.toast_info(k("toast.blacklist.dup", "toast.whitelist.dup"))
            }
            O::Invalid(NormError::Empty) => {
                return self.toast_info(k("toast.blacklist.empty", "toast.whitelist.empty"))
            }
            O::Invalid(NormError::InvalidChar) => {
                return self.toast_info(k("toast.blacklist.invalid", "toast.whitelist.invalid"))
            }
            O::Invalid(NormError::TooLong) => {
                return self.toast_info(k("toast.blacklist.too_long", "toast.whitelist.too_long"))
            }
            O::Full => return self.toast_info(k("toast.blacklist.full", "toast.whitelist.full")),
            other => {
                crate::log_debug!("名单请求无效果：{other:?}");
                return Vec::new();
            }
        }
        // ③ 同步共享索引（三张表一起替换，媒体线程立即看到）
        self.index.set(&self.config.media);
        // ④ 名单变化可能让当前显示的会话失去接管资格 → 立即回落空态
        self.sync_list_now();
        // ⑤ toast：成功一条；Added(Unverified) 再补一条温和提示（U1=B 失败不静默）
        let ok_key = match outcome {
            O::Added(_) => k("toast.blacklist.added", "toast.whitelist.added"),
            O::Removed => k("toast.blacklist.removed", "toast.whitelist.removed"),
            O::Cleared => k("toast.blacklist.cleared", "toast.whitelist.cleared"),
            _ => k("toast.blacklist.added", "toast.whitelist.added"),
        };
        let toast = toast_json("info", i18n::t(self.lang, ok_key));
        self.settings.push(&toast);
        if let O::Added(crate::settings::bridge::KeyRecognition::Unverified) = outcome {
            let hint_key = k("toast.blacklist.unverified", "toast.whitelist.unverified");
            let hint = toast_json("info", i18n::t(self.lang, hint_key));
            self.settings.push(&hint);
        }
        // ⑥ 落盘 + 回推 state + 立即全量读一轮（解绑后媒体线程 ≤1s 内重新广播）
        let json = self.settings_state_json();
        self.settings.push(&json);
        vec![
            Effect::SaveConfig(Box::new(self.config.clone())),
            Effect::Relayout,
            Effect::Media(MediaCommand::Refresh),
        ]
    }

    /// **媒体筛选总开关**（v1.21.0 / G2）：`media.enabled` 的唯一入口。
    ///
    /// 「关闭」是「不做筛选」，不是「清空名单」：两份名单原样保留，只是判定一律放行。
    /// 收尾链与模式切换一致（幂等 → 改配置 → 同步索引 → 即时对账 → 落盘 + 回推）；
    /// 关闭时额外推一轮 `MediaCommand::Refresh`——范围突然放宽，媒体线程要尽快把
    /// 之前被排除的会话重新纳入选择，否则小组件要等更久才出现。
    fn reduce_filter_enabled(&mut self, value: &serde_json::Value) -> Vec<Effect> {
        let Some(on) = value.as_bool() else {
            crate::log_debug!("media.enabled 的值不是布尔，忽略");
            return Vec::new();
        };
        if on == self.config.media.enabled {
            // 幂等：重复拨同一个位置不写盘、不重推
            return Vec::new();
        }
        self.config.media.enabled = on;
        self.index.set(&self.config.media);
        self.sync_list_now();
        let json = self.settings_state_json();
        self.settings.push(&json);
        let effects = vec![
            Effect::SaveConfig(Box::new(self.config.clone())),
            Effect::Relayout,
            // 开关双向都推一轮 Refresh：WASAPI 兜底没有 SMTC 事件可依赖，
            // 筛选变化后要尽快重探一次，否则兜底条可能多停留一拍 / 迟迟不出现。
            Effect::Media(MediaCommand::Refresh),
        ];
        effects
    }

    /// **筛选方式切换**（v1.13.0）：`media.mode` 的唯一入口。
    ///
    /// 与名单写入同样是「改配置 → 同步索引 → 即时对账 → toast → 落盘 + 回推」，
    /// 但**不需要** `MediaCommand::Refresh`：模式变化不改变任何会话的身份，
    /// 媒体线程下一轮 tick 自己会按新判据重算；强制刷新反而会多打一轮 COM。
    ///
    /// 切到白名单且名单为空时会**直接进入空态**（v1.22.0 起：空白名单 = 一个都不接管）；
    /// 黑名单空表仍是放行全部，两档语义不再相同（见 `MediaIndex::is_filtered`）。
    fn reduce_filter_mode(&mut self, value: &serde_json::Value) -> Vec<Effect> {
        use crate::config::FilterMode;
        let Some(raw) = value.as_str() else {
            crate::log_debug!("media.mode 的值不是字符串，忽略");
            return Vec::new();
        };
        let Some(mode) = FilterMode::parse(raw) else {
            crate::log_debug!("media.mode 收到未知取值 {raw:?}，忽略");
            return Vec::new();
        };
        if mode == self.config.media.mode {
            // 幂等：连点同一个按钮不写盘、不重推
            return Vec::new();
        }
        self.config.media.mode = mode;
        self.index.set(&self.config.media);
        self.sync_list_now();
        let key = match mode {
            FilterMode::Blacklist => "toast.filter.mode.blacklist",
            FilterMode::Whitelist => "toast.filter.mode.whitelist",
        };
        let toast = crate::settings::bridge::toast_json("info", i18n::t(self.lang, key));
        self.settings.push(&toast);
        let json = self.settings_state_json();
        self.settings.push(&json);
        vec![
            Effect::SaveConfig(Box::new(self.config.clone())),
            Effect::Relayout,
        ]
    }

    /// 只弹一条提示、不做任何状态变更（名单写入校验失败时的统一出口）。
    fn toast_info(&mut self, key: &'static str) -> Vec<Effect> {
        let toast = crate::settings::bridge::toast_json("info", i18n::t(self.lang, key));
        self.settings.push(&toast);
        Vec::new()
    }

    /// 枚举结果落地（ARCH-G7 §5.6 三段式的 UI 线程侧 + §6.4）。
    ///
    /// ⚠️ **顺序陷阱**：`merge_learned` 必须先改 `config.media.app_names`，
    /// **再** `index.set(&config.media)`——反了会用旧表把刚学到的名字盖掉，
    /// 症状只在"重启后第一次枚举"显形。学到的名字没变就不写盘
    /// （反复点「刷新」不会反复写 config.json）。
    fn reduce_media_apps(&mut self, snap: &media::MediaAppsSnapshot) -> Vec<Effect> {
        let changed =
            crate::media::blacklist::merge_learned(&mut self.config.media.app_names, &snap.learned);
        self.index.set(&self.config.media); // merge 之后才 set
        let json = crate::settings::bridge::media_apps_json(snap);
        // post（不碰 last_state）：mediaApps 是一次点查的结果，
        // 混进 last_state 会让窗口重建后补推错内容（R8）
        self.settings.post(&json);
        if changed {
            vec![Effect::SaveConfig(Box::new(self.config.clone()))]
        } else {
            Vec::new()
        }
    }

    /// UI 线程的即时对账：只有**正在显示的会话**命中黑名单才立即回落空态。
    ///
    /// G8-①：判据统一走 [`displayed_session_hit`]（`state.playing.session`），
    /// 不再有第二套「系统当前会话」口径。媒体线程会在命中后低频枚举其它会话，
    /// 只要还有正常会话就改显示它；这里同帧复位只是避免残留旧快照，
    /// 随后的 NowPlaying 会立刻把小组件重新显示出来。
    fn sync_list_now(&mut self) {
        if displayed_session_hit(&self.index, &self.state.playing) {
            // 与 SessionCleared 同语义：playing/lyrics 复位，小组件立即隐藏
            self.state.playing = NowPlaying::default();
            self.state.lyrics = LyricView::default();
        }
    }

    /// 媒体筛选变更的共同收尾：同步索引 → 即时对账 → toast → 落盘 + 重排。
    fn after_filter_change(&mut self, ok_key: &'static str) -> Vec<Effect> {
        self.index.set(&self.config.media);
        self.sync_list_now();
        let toast =
            crate::settings::bridge::toast_json("info", i18n::t(self.lang, ok_key));
        self.settings.push(&toast);
        vec![
            Effect::SaveConfig(Box::new(self.config.clone())),
            Effect::Relayout,
        ]
    }

    /// 「迁移？删除原文件？」两个确认弹窗。返回 `(迁移, 删除)`——用户各自决定。
    fn ask_migrate_delete(&self, caption: &str, q_migrate: &str, q_delete: &str) -> (bool, bool) {
        let parent = self.settings.hwnd().unwrap_or(self.msg_hwnd);
        let migrate = crate::platform::confirm_dialog(parent, caption, q_migrate);
        let delete = crate::platform::confirm_dialog(parent, caption, q_delete);
        (migrate, delete)
    }

    /// 歌词目录逐行「更改…」：选新目录 → 问「迁移 .lrc？删除原 .lrc？」
    /// → **立即执行**（用户自己的文件，无句柄占用）→ 更新配置项。
    ///
    /// v2.0.0：**下载目录不问「删除原文件夹」**——那个目录是程序自己的产物，
    /// 里面除了下载的 `.lrc` 不该有别的东西；问「删整个文件夹」等于给它一个
    /// 误删用户文件的机会。
    fn relocate_lyrics_dir(&mut self, idx: usize) {
        let Some(entry) = self.config.lyrics.dirs.get(idx).cloned() else {
            return;
        };
        let is_download = entry.kind == crate::config::LyricDirKind::Download;
        let old = entry.resolved().to_string_lossy().to_string();
        let parent = self.settings.hwnd().unwrap_or(self.msg_hwnd);
        let (pick_t, dup, q_migrate, q_delete, done) = match self.lang {
            Lang::Zh => (
                "更改歌词目录",
                "新目录已在列表中",
                "是否把原目录中的 .lrc 歌词文件迁移到新目录？\n（只移动 .lrc，其他文件不动）",
                "是否删除原目录整个文件夹？\n（含未迁移的其他文件，删干净）",
                "歌词目录已更改",
            ),
            Lang::En => (
                "Change lyrics folder",
                "Folder is already in the list",
                "Move .lrc files from the old folder to the new one?\n(Only .lrc files are touched)",
                "Delete the old folder entirely?\n(including any non-migrated files)",
                "Lyrics folder changed",
            ),
        };
        match crate::platform::pick_folder(parent, pick_t) {
            Some(p) => {
                let new = p.to_string_lossy().to_string();
                let duplicated = self
                    .config
                    .lyrics
                    .dirs
                    .iter()
                    .enumerate()
                    .any(|(i, d)| i != idx && d.resolved().to_string_lossy().eq_ignore_ascii_case(&new));
                if new.eq_ignore_ascii_case(&old) || duplicated {
                    let toast = crate::settings::bridge::toast_json("info", dup);
                    self.settings.push(&toast);
                    return;
                }
                let old_path = std::path::PathBuf::from(&old);
                if is_download {
                    // 下载目录：只问「搬 .lrc」，不问删目录
                    if crate::platform::confirm_dialog(parent, pick_t, q_migrate) {
                        match crate::storage::move_lrc_files(&old_path, &p) {
                            Ok(n) if n > 0 => crate::log_info!(
                                "下载目录迁移：{} → {}（{n} 个 .lrc）",
                                old,
                                new
                            ),
                            Ok(_) => crate::log_info!("下载目录迁移：原目录没有 .lrc 文件"),
                            Err(e) => crate::log_err!("下载目录迁移失败：{e}"),
                        }
                    }
                } else {
                    let (migrate, delete) = self.ask_migrate_delete(pick_t, q_migrate, q_delete);
                    if migrate {
                        match crate::storage::move_lrc_files(&old_path, &p) {
                            Ok(n) if n > 0 => crate::log_info!(
                                "歌词目录迁移：{} → {}（{n} 个 .lrc）",
                                old,
                                new
                            ),
                            Ok(_) => crate::log_info!("歌词目录迁移：原目录没有 .lrc 文件"),
                            Err(e) => crate::log_err!("歌词目录迁移失败：{e}"),
                        }
                    }
                    if delete {
                        // 用户明确选择：原目录整个文件夹删干净
                        match std::fs::remove_dir_all(&old_path) {
                            Ok(()) => crate::log_info!("歌词原目录已删除：{old}"),
                            Err(e) => crate::log_err!("歌词原目录删除失败：{e}"),
                        }
                    }
                }
                self.config.lyrics.dirs[idx].path = new;
                if let Err(e) = self.config.save() {
                    crate::log_err!("保存歌词目录失败：{e}");
                }
                let toast = crate::settings::bridge::toast_json("info", done);
                self.settings.push(&toast);
                let state = self.settings_state_json();
                self.settings.push(&state);
            }
            None => crate::log_debug!("设置页：取消更改歌词目录"),
        }
    }

    /// 组装给设置页的全量状态 JSON。
    fn settings_state_json(&self) -> String {
        self.settings_state_json_with(None)
    }

    /// 带可选 `openSection` 的全量状态（v1.9.0 / G7 P1-03）：
    /// 托盘「设置」且当前 `NoSession` 时带 `"blacklist"`，页面首次收到 state 时
    /// 一次性导航到黑名单分区（`navInitialized` 守卫，走与 nav 点击同一条
    /// "分区激活 → 首次枚举" 路径，保证直达后列表不空）。
    fn settings_state_json_with(&self, open_section: Option<&str>) -> String {
        self.settings_state_json_for(open_section, false)
    }

    /// v1.20.0（G2/G3）：强制导航版——托盘 / 小组件菜单里的「主界面 / 设置」
    /// 即使窗口已经开着、停在其他分区，也要切到入口默认页。
    fn settings_state_json_with_forced(&self, open_section: Option<&str>) -> String {
        self.settings_state_json_for(open_section, true)
    }

    fn settings_state_json_for(&self, open_section: Option<&str>, force_nav: bool) -> String {
        let conflicts: Vec<(&str, u32)> = self
            .hotkeys
            .conflicts
            .iter()
            .map(|c| (crate::settings::bridge::action_name(c.action), c.code))
            .collect();
        if force_nav {
            crate::settings::bridge::state_json_with_section_forced(
                &self.config,
                env!("CARGO_PKG_VERSION"),
                &conflicts,
                open_section,
            )
        } else {
            crate::settings::bridge::state_json_with_section(
                &self.config,
                env!("CARGO_PKG_VERSION"),
                &conflicts,
                open_section,
            )
        }
    }

    /// v1.20.0（G2/G3）：按入口强制打开默认分区（忽略 `last_section`）。
    fn open_settings_at(&mut self, entry: SettingsEntry) {
        let default_section = match entry {
            SettingsEntry::Widget => MAIN_FIRST_SECTION,
            SettingsEntry::Settings => SETTINGS_FIRST_SECTION,
        };
        let json = self.settings_state_json_with_forced(Some(default_section));
        let dark = self.config.ui.theme.is_dark();
        self.settings
            .open(self.hinstance, self.sink.clone(), json, dark);
        if let Some(h) = self.settings.hwnd() {
            crate::settings::bind_app(h, self as *mut App);
        }
    }

    /// 设置窗口尺寸变化 → 同步 WebView2。
    pub fn on_settings_resize(&mut self, hwnd: HWND) {
        self.settings.resize(hwnd);
    }

    /// 设置窗口收到 WM_CLOSE / 页面发来 `windowClose` / 按 Esc：按「关闭窗口时」分流。
    ///
    /// - `HideToTray`（默认）：只销毁设置窗口、释放 WebView2，进程继续跑小组件；
    /// - `Quit`：关窗后退出整个程序（托盘与小组件一起退出）。
    ///
    /// 三种入口（点 × / Esc / Alt+F4）都走到这里，行为必须一致。
    pub fn on_settings_close_request(&mut self) {
        match self.config.general.close_action {
            CloseAction::HideToTray => {
                crate::log_info!("关闭设置窗口：隐藏到托盘（进程继续运行）");
                self.settings.close();
            }
            CloseAction::Quit => {
                crate::log_info!("关闭设置窗口：按「关闭窗口时=退出程序」结束进程");
                self.settings.close();
                self.apply(vec![Effect::Quit]);
            }
        }
    }

    /// 设置窗口 WM_DESTROY：兜底释放。
    pub fn on_settings_destroyed(&mut self) {
        self.settings.close();
        let effects = self.reduce(AppEvent::SettingsClosed);
        self.apply(effects);
    }

    /// WebView2 不可用时的原生兜底提示（不静默失败）。
    ///
    /// 顺带把 `webview::runtime_version` / `open_runtime_download` 两个兜底工具
    /// 接上（QA 复核发现它们原本是无调用点的死代码）：版本号进日志便于定位
    /// 「装了但创建失败」的情况；对话框问一句「是否打开下载页」。
    fn show_webview_missing(&self) {
        match crate::settings::webview::runtime_version() {
            Some(v) => crate::log_info!("WebView2 运行时存在（{v}）但创建失败，可能被策略拦截"),
            None => crate::log_warn!("未检测到 WebView2 运行时"),
        }
        let title = to_wide(i18n::t(self.lang, "settings.webview_missing_title"));
        let body = to_wide(i18n::t(self.lang, "settings.webview_missing_body"));
        // SAFETY: 两个缓冲都是 NUL 结尾且在本调用期间存活。
        let choice = unsafe {
            MessageBoxW(
                None,
                windows::core::PCWSTR(body.as_ptr()),
                windows::core::PCWSTR(title.as_ptr()),
                MB_ICONWARNING | MB_SETFOREGROUND | MB_YESNO,
            )
        };
        if choice == IDYES {
            crate::settings::webview::open_runtime_download();
        }
    }

    /// 全局快捷键 → 与小组件按钮完全相同的语义（复用 `reduce_input`，避免两套逻辑）。
    fn reduce_hotkey(&mut self, action: crate::event::HotkeyAction) -> Vec<Effect> {
        use crate::event::HotkeyAction as A;
        match action {
            A::PlayPause => self.reduce_input(WidgetInput::ClickPlayPause),
            A::Prev => self.reduce_input(WidgetInput::ClickPrev),
            A::Next => self.reduce_input(WidgetInput::ClickNext),
            A::ToggleLyrics => self.reduce_input(WidgetInput::ToggleLyricsFromMenu),
            A::Mute => {
                // 静音走 WASAPI：SMTC 的 Mute 只有部分播放器实现
                let muted = crate::media::wasapi::toggle_system_mute();
                crate::log_info!("热键：静音切换 → {muted}");
                Vec::new()
            }
        }
    }

    /// `WidgetInput` 的 16 个分支。
    fn reduce_input(&mut self, input: WidgetInput) -> Vec<Effect> {
        if self.state.playing.state.is_fallback() && fallback_blocks_input(input) {
            crate::log_debug!("WASAPI 兜底态：忽略置灰的播控/进度输入 {input:?}");
            return Vec::new();
        }
        match input {
            WidgetInput::HoverEnter => {
                self.request_backdrop();
                vec![Effect::Redraw]
            }
            WidgetInput::HoverLeave => vec![Effect::Redraw],
            WidgetInput::ClickPlayPause => {
                let playing = self.state.effective_state() == PlaybackState::Playing;
                let kind = if playing {
                    OptimisticKind::Paused
                } else {
                    OptimisticKind::Playing
                };
                self.set_optimistic(kind);
                vec![Effect::Media(MediaCommand::PlayPause), Effect::Redraw]
            }
            WidgetInput::ClickPrev => {
                self.set_optimistic(OptimisticKind::PrevTrack);
                vec![Effect::Media(MediaCommand::Prev), Effect::Redraw]
            }
            WidgetInput::ClickNext => {
                self.set_optimistic(OptimisticKind::NextTrack);
                vec![Effect::Media(MediaCommand::Next), Effect::Redraw]
            }
            WidgetInput::ClickCover => {
                let started = std::time::Instant::now();
                let activation = media::launch::activate_player(&self.state.playing.session);
                crate::log_info!(
                    "点击封面 → 激活结果={} 耗时={}ms",
                    activation.as_str(),
                    started.elapsed().as_millis()
                );
                Vec::new()
            }
            WidgetInput::SeekBegin => {
                self.state.seek_preview_ms = self.state.playing.position_now();
                vec![Effect::Redraw]
            }
            WidgetInput::SeekPreview(frac) => {
                let dur = self.state.playing.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
                self.state.seek_preview_ms = (frac as f64 * dur as f64).round() as Ms;
                vec![Effect::Redraw]
            }
            WidgetInput::SeekCommit(frac) => {
                let dur = self.state.playing.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
                let target = (frac as f64 * dur as f64).round() as Ms;
                self.state.seek_preview_ms = target;
                if dur <= 0 {
                    crate::log_debug!("无总时长，忽略跳转请求");
                    return vec![Effect::Redraw];
                }
                crate::log_info!("跳转 → {target}ms（{:.0}%）", frac * 100.0);
                vec![Effect::Media(MediaCommand::Seek(target)), Effect::Redraw]
            }
            WidgetInput::SeekCancel => vec![Effect::Redraw],
            WidgetInput::Wheel { delta } => self.on_wheel(delta),
            WidgetInput::VolumeHudExpired => vec![Effect::Redraw],
            WidgetInput::ToggleLyricsFromMenu => {
                self.config.lyrics.enabled = !self.config.lyrics.enabled;
                self.animate_lyric_width();
                self.commit_config()
            }
            WidgetInput::DoubleClickBlank => {
                // 双击小组件的开关只在 App 侧读一次；选「无操作」时零动作。
                let effects = double_click_effects(&self.config);
                if effects.is_empty() {
                    crate::log_debug!("双击空白区：general.widget_double_click=none，零动作");
                } else {
                    crate::log_info!(
                        "双击空白区 → 打开软件界面（general.widget_double_click={}）",
                        self.config.general.widget_double_click.as_str()
                    );
                }
                effects
            }
        }
    }

    /// 滚轮：音量 ±1 格 + HUD。
    ///
    /// v1.1.15（问题 6）：范围「当前播放器」走 `ISimpleAudioVolume` 会话音量，
    /// **不再碰系统主音量**；找不到匹配会话（播放器没出声 / 不认识）时不动作。
    fn on_wheel(&mut self, delta: i32) -> Vec<Effect> {
        if !self.config.volume.wheel_enabled {
            return Vec::new();
        }
        // 桥接层写入口径 clamp(0.01, 0.2)：这里必须同口径，否则设置页选的
        // 10% 会被静默钳成 5%（v1.1.10 修复；此前 0.01..=0.05 是笔误）。
        let step = self.config.volume.step.clamp(0.01, 0.2);
        let dir = if delta > 0 { 1.0 } else { -1.0 };

        // v2.2.0：会话音量恢复。会话链路改为「会话控制对象直接取
        // ISimpleAudioVolume」，不再绕 GetSessionIdentifier 的 GUID；
        // 找不到可调会话时保持 v1.1.15 契约：不碰系统音量、不弹 HUD。
        let current_player = self.config.volume.scope
            == crate::config::VolumeScope::CurrentPlayer;
        let next = if current_player {
            let s = self.state.playing.session.clone();
            match crate::media::wasapi::step_session_volume(
                &s.process_name,
                &s.aumid,
                dir * step,
                self.state.effective_state() == PlaybackState::Playing,
            ) {
                Some(v) => Some(v),
                None => {
                    // HUD 已在 interaction 层弹出（on_wheel 入口先置可见），
                    // 会话不可用时必须撤掉，否则会拿上一次（往往是系统音量）
                    // 的旧值一直显示（v1.1.16 修复）。
                    self.interact.cancel_volume_hud();
                    return Vec::new();
                }
            }
        } else {
            let base = media::wasapi::system_volume().unwrap_or(self.state.volume_hud);
            let next = (base + dir * step).clamp(0.0, 1.0);
            let ok = media::wasapi::set_system_volume(next);
            if !ok {
                return Vec::new();
            }
            Some(next)
        };

        if let Some(next) = next {
            self.state.volume_hud = next;
            crate::log_debug!(
                "滚轮 delta={delta} → {}音量 {:.0}%",
                if current_player { "会话" } else { "系统" },
                next * 100.0
            );
        }
        vec![Effect::Redraw]
    }

    /// 执行副作用。
    pub fn apply(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Relayout => self.relayout_with(RectChangeReason::Resize),
                Effect::Redraw => self.redraw(),
                Effect::Media(cmd) => match self.media.as_ref() {
                    Some(m) => {
                        // 播控命令的送达与否不影响状态机（乐观更新由 CommandResult 回滚），
                        // 显式丢弃返回值，避免后来者以为这里漏处理了失败。
                        let _ = m.send(cmd);
                    }
                    None => crate::log_warn!("媒体线程未启动，命令 {cmd:?} 丢弃"),
                },
                Effect::OpenSettings(entry) => {
                    // v1.12.0 / G1b（用户裁决）：窗口停在上次关窗时看的分区；
                    // 本进程还没打开过设置（或记录被丢弃）→ 按入口取默认落点
                    // （双击小组件 → 主界面，显式「设置」→ 设置页第一项）。
                    // 分区名一律来自 `SETTINGS_SECTIONS`，不会再把错误 id 送进
                    // `activateNav()`（G1 的空白页事故）。
                    let default_section = match entry {
                        SettingsEntry::Widget => MAIN_FIRST_SECTION,
                        SettingsEntry::Settings => SETTINGS_FIRST_SECTION,
                    };
                    let open_section = Some(self.last_section.unwrap_or(default_section));
                    let json = self.settings_state_json_with(open_section);
                    // v1.16.0（G2）：标题栏明暗来自设置窗口主题（follow 读系统，
                    // custom 固定浅色），与页面 `data-theme` 同源。
                    let dark = self.config.ui.theme.is_dark();
                    self.settings.open(
                        self.hinstance,
                        self.sink.clone(),
                        json,
                        dark,
                    );
                    // 设置窗口刚建好，把 App* 绑上去（WndProc 要用）
                    if let Some(h) = self.settings.hwnd() {
                        crate::settings::bind_app(h, self as *mut App);
                    }
                }
                Effect::OpenSettingsAt(entry) => self.open_settings_at(entry),
                Effect::RebindHotkeys => {
                    let cfg = self.config.hotkeys;
                    self.hotkeys.register_all(self.msg_hwnd, &cfg);
                }
                Effect::RefreshTrayMenu => {
                    if let Some(t) = self.tray.as_mut() {
                        t.refresh(self.lang);
                    }
                }
                Effect::Lyric(req) => match self.lyric.as_ref() {
                    Some(l) => l.send(req),
                    None => crate::log_warn!("歌词线程未启动，请求被丢弃"),
                },
                Effect::SaveConfig(cfg) => {
                    // v1.9.0（G7）：所有写配置路径的唯一收口——两张表一起替换
                    // （blacklist + app_names）。app_names 已在上游（枚举路径的
                    // merge_learned）合并好，这里**不要**再 merge 或清空缓存表。
                    self.index.set(&cfg.media);
                    if let Err(e) = cfg.save() {
                        crate::log_err!("保存配置失败：{e}");
                    }
                }
                Effect::Quit => {
                    crate::log_info!("收到 Quit，准备退出");
                    // SAFETY: PostQuitMessage 只投递一条 WM_QUIT，可在任意线程调用。
                    unsafe { PostQuitMessage(0) };
                }
            }
        }
    }

    // ---------------------------------------------------------------- 渲染

    /// 重算布局 → 应用几何 → 重建目标（如需）→ 填文本缓存 → 重绘 → 同步可见性。
    ///
    /// 不知道原因时用它（等价于 [`App::relayout_with`] + [`RectChangeReason::Unknown`]）；
    /// 有明确来源的入口请用 `relayout_with`，否则诊断日志里分不清是谁挪的窗口。
    pub fn relayout(&mut self) {
        self.relayout_with(RectChangeReason::Unknown);
    }

    /// 同 [`App::relayout`]，但显式声明**为什么**要重排（v1.2.0 诊断用）。
    pub fn relayout_with(&mut self, reason: RectChangeReason) {
        let Some(geo) = self.geometry else {
            // 没有几何信息（Explorer 未就绪）→ 隐藏，等下一次探测
            if let Some(h) = self.widget.as_mut() {
                h.set_visible(false);
            }
            return;
        };

        let scale = scale_for(geo.dpi);
        let bar_thickness = (geo.bar_rect.bottom - geo.bar_rect.top).max(1);
        // v1.1.1：行数固定单行，config 里的旧 two_line 字段只读不用于布局
        // 竖排任务栏（左右）在 M4 一律降级为紧凑态：内容旋转（§10.4）尚未实现，
        // 不降级的话两行信息区会沿条带厚度方向展开，直接压到桌面上。
        // v1.14.0：形态选择统一走 `form_for`（纯函数，可穷举验证）。
        // 图标态在最前面：完全没有媒体会话 → 34px 小方块，与任务栏朝向无关。
        // 有会话但暂停/停止时**不**走这里——用户拍板「暂停仍显示完整小组件」。
        let form = form_for(
            self.state.playing.state,
            geo.edge,
            self.config.lyrics.enabled,
        );

        // 文本自然宽度（歌名 / 歌手分开量）→ 决定信息区宽。
        // Fallback 态由 widget_labels 统一给出「正在播放」+ 来源应用名。
        let lang = self.lang;
        let (title, artist) = crate::render::widget_labels(&self.state.playing, lang);

        let (title_w, artist_w) = match self.renderer.as_ref() {
            Some(r) => (
                r.measure(TextKind::Title, &title),
                r.measure(TextKind::Artist, &artist),
            ),
            None => (0.0, 0.0),
        };

        let mut lay =
            layout::compute_full(geo.edge, form, scale, bar_thickness, title_w, artist_w, self.lyric_w);
        if let Some(r) = self.renderer.as_mut() {
            r.prepare_text(&mut lay, &title, &artist);
        }

        let (pw, ph) = if geo.edge.is_vertical() {
            (lay.height, lay.width)
        } else {
            (lay.width, lay.height)
        };

        self.state.layout = lay;
        self.state.geometry_epoch = geo.epoch;
        self.state.visible = self.state.compute_visible();

        if let Some(r) = self.renderer.as_mut() {
            if let Err(e) = r.ensure(pw, ph, geo.dpi) {
                crate::log_err!("渲染目标尺寸调整失败：{e}");
            }
        }

        self.target_rect = geometry::place_widget(
            geo.tray_rect,
            geo.bar_rect,
            geo.edge,
            scale,
            pw,
            ph,
        );
        // v1.4.4 补丁：记住「小组件在哪块屏」——心跳要不要因前台全屏而跳过，靠它判断。
        // `dpi::monitor_rect` 是 `MonitorFromWindow` + `GetMonitorInfoW`，纯本地查询，
        // 而且这里本来就在重排（几何 / DPI / 显示器变化驱动），不是新增热路径。
        //
        // **必须放在 `apply_geometry` 之后**：窗口搬到另一块屏后（任务栏换屏 / 多显示器
        // 重排），`MonitorFromWindow` 读的是窗口**当前**位置，先取会拿到旧屏。
        // 注意：`relayout_with` 在开头就按 `self.geometry` 提前 return 的路径不会刷新它，
        // 那种情况下 `widget_monitor` 保持旧值/全 0 —— 全 0 时 `same_monitor` 判 false，
        // 也就是「继续采样」，安全方向。
        // v1.2.0 诊断：窗口矩形每次变化都留痕（old / new / reason）。
        // 「截图时左移」只能靠这条日志定位是哪条路径在遮罩期间改了 rect。
        self.log_rect_change(reason);
        if let Some(h) = self.widget.as_mut() {
            if let Err(e) = h.apply_geometry(self.target_rect) {
                crate::log_warn!("应用窗口几何失败：{e}");
            }
        }
        self.widget_monitor = self
            .widget
            .as_ref()
            .and_then(|h| crate::platform::dpi::monitor_rect(h.hwnd()))
            .map(|m| m.monitor)
            .unwrap_or_default();

        crate::log_debug!(
            "布局：{}×{} form={:?} 文本宽={:.0}/{:.0} target=({},{} {}×{})",
            self.state.layout.width,
            self.state.layout.height,
            form,
            title_w,
            artist_w,
            self.target_rect.left,
            self.target_rect.top,
            self.target_rect.right - self.target_rect.left,
            self.target_rect.bottom - self.target_rect.top
        );

        self.redraw();
        self.sync_visibility();
        self.sync_lyric_timer();
        self.request_backdrop();
    }

    /// 只重绘（布局不变）。
    pub fn redraw(&mut self) {
        // v1.5.6 / G3.5-A：全屏遮挡态静止降载——窗口仍 visible 但被全屏窗口盖住，
        // 内容不会变化（动画 / 歌词定时器已停、媒体线程已暂停），任何绘制都跳过。
        if self.state.frozen {
            return;
        }
        if self.geometry.is_none() {
            return;
        }
        // ---- 像素指纹去重（架构 §11.1）----
        // 同一份指纹意味着「这一帧画出来和上一帧一模一样」，直接跳过
        // D2D 重绘 + WIC 回读 + UpdateLayeredWindow 三件套。
        // 这是「播放中空闲 CPU」能被压住的关键：进度条每秒才动一次、
        // 扫光在暂停时不动、悬停淡出结束后完全静止，这些情况都不该重绘。
        self.sync_lyric_scroll();
        let hash = self.frame_hash();
        if self.last_frame_hash == Some(hash) {
            self.skipped_frames = self.skipped_frames.saturating_add(1);
            return;
        }
        let Some(host) = self.widget.as_ref() else {
            return;
        };
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let t = self.target_rect;
        // G2 诊断：「D2D 绘制 + 位图上传 + UpdateLayeredWindow」整帧耗时。
        // UpdateLayeredWindow 是**同步**提交给 DWM 的，DWM 忙（播放视频 / 合成抖动）
        // 时这一句会阻塞，所以它和「鼠标同时卡」高度相关。
        let _sp = crate::platform::perf::Span::new("paint.frame");
        match renderer.render(&self.state, self.lang) {
            Ok((hdc, w, h, coverage)) => {
                if let Err(e) = host.present(hdc, t.left, t.top, w, h) {
                    crate::log_warn!("UpdateLayeredWindow 失败：{e}");
                }
                self.last_coverage = coverage;
                self.last_frame_hash = Some(hash);
            }
            Err(e) => crate::log_err!("绘制失败：{e}"),
        }
    }

    /// 本帧的「像素指纹」。
    ///
    /// 只喂**会影响像素**的量，而且全部先量化：
    /// - 进度按 1 秒量化（进度条宽度一秒才动 ~1px）；
    /// - 扫光按 1/60 行量化（13px 字号下 ~0.2px，肉眼不可辨）；
    /// - 悬停 alpha 按 1/32 量化（120ms 淡入在 16ms 定时器下也就 7 帧）；
    /// - 音量 HUD 按 1% 量化。
    ///
    /// 任何"多算了"的量都只会让去重失效（退化成每帧重绘），不会画错；
    /// 反过来漏算就会画错——所以宁可多算。
    fn frame_hash(&self) -> u64 {
        use std::hash::{Hash, Hasher};

        /// `Rgb` 没有 `Hash`，打包成 u32 再喂。
        fn rgb_key(c: crate::media::Rgb) -> u32 {
            ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)
        }
        fn hover_key(h: HoverState) -> u8 {
            match h {
                HoverState::Idle => 0,
                HoverState::Hover => 1,
                HoverState::Seeking => 2,
                HoverState::VolumeHud => 3,
            }
        }
        fn target_key(t: HitTarget) -> u8 {
            match t {
                HitTarget::None => 0,
                HitTarget::Cover => 1,
                HitTarget::Prev => 2,
                HitTarget::Toggle => 3,
                HitTarget::Next => 4,
                HitTarget::Progress => 5,
            }
        }

        let mut h = std::collections::hash_map::DefaultHasher::new();
        let st = &self.state;
        let lay = &st.layout;

        // ---- 几何 / 布局 ----
        let geo = [
            self.target_rect.left,
            self.target_rect.top,
            self.target_rect.right,
            self.target_rect.bottom,
            lay.width,
            lay.height,
        ];
        geo.hash(&mut h);
        (lay.text_key as i32).hash(&mut h);
        // 歌词区矩形（宽度动画期间每帧都变；v1.1 起是横向块）
        let lyric_rect = [
            lay.lyric_cur.x as i32,
            lay.lyric_cur.w as i32,
            lay.lyric_cur.h as i32,
        ];
        lyric_rect.hash(&mut h);

        // ---- 主题（只取影响像素的字段，忽略 luma 抖动）----
        // v1.2.0：`needs_outline` 已删除（描边整链移除），指纹里不再有它。
        let theme = [
            rgb_key(st.theme.text),
            rgb_key(st.theme.text_dim),
            rgb_key(st.theme.accent),
            st.theme.hover_bg.packed(),
            st.theme.idle_bg.packed(),
            st.theme.track_bg.packed(),
            st.theme.dim_alpha as u32,
            // v1.6.0 / G4：光晕影/光层由 on_light 决定，翻转必须重绘；
            // text / hover_bg 通常同时变，这一项是冗余防护（零额外重绘）。
            st.theme.on_light as u32,
        ];
        theme.hash(&mut h);

        // ---- 交互修饰态 ----
        hover_key(st.hover).hash(&mut h);
        ((st.hover_alpha.clamp(0.0, 1.0) * 32.0) as u32).hash(&mut h);
        st.pressed.map(target_key).hash(&mut h);
        // v1.5.0：悬停反馈（原为 × 的悬停变亮，G4 起是三键的光晕）必须进指纹，
        // 否则「悬停某个按钮」那一帧会被去重吞掉。
        // v1.6.0 / G4：三 target 共用双层光晕（alpha 随 hover_bg.a 缩放 + 极淡保底），
        // 透明档也有反馈，结论不变 —— hover_target 仍必须进指纹。
        st.hover_target.map(target_key).hash(&mut h);
        // v2.4.0：三键悬停放大进度。按 1/64 量化——16ms 一帧的步进远大于这个
        // 粒度，不会漏帧；又不至于让浮点尾数把「静止」误判成「还在动」。
        for p in st.button_hover {
            ((p.clamp(0.0, 1.0) * 64.0) as u32).hash(&mut h);
        }

        // ---- 播放态 ----
        st.playing.track_id.hash(&mut h);
        (st.effective_state() as u8).hash(&mut h);
        (st.playing.can_prev as u8).hash(&mut h);
        (st.playing.can_next as u8).hash(&mut h);
        // 封面按「有无 + 内容指纹」入指纹：同一首歌里播放器晚一步换封面
        // （TrackId 没变）也必须重画，否则像素指纹去重会把新封面吞掉。
        match &st.playing.cover {
            Some(c) => {
                1u8.hash(&mut h);
                c.fingerprint.hash(&mut h);
            }
            None => 0u8.hash(&mut h),
        }
        let duration = st.playing.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        ((duration > 0) as u8).hash(&mut h);
        // 进度按 1 秒量化；拖动中按预览位置
        let pos = if st.hover == HoverState::Seeking {
            st.seek_preview_ms
        } else {
            st.playing.position_now()
        };
        (pos / 1000).hash(&mut h);
        // 拖动气泡里的 mm:ss 也按秒
        if st.hover == HoverState::Seeking {
            (st.seek_preview_ms / 1000).hash(&mut h);
        }

        // ---- 音量 HUD ----
        (st.hover == HoverState::VolumeHud).hash(&mut h);
        ((st.volume_hud.clamp(0.0, 1.0) * 100.0) as u32).hash(&mut h);

        // ---- 歌词 ----
        let draw = st.lyric_draw(self.lang);
        draw.line.hash(&mut h);
        ((draw.sweep * 60.0) as u32).hash(&mut h);
        draw.placeholder.hash(&mut h);
        draw.cur.hash(&mut h);
        // 跑马灯偏移按 0.5px 量化（30px/s @25fps 每帧 1.2px，量化后逐帧进指纹）
        ((st.lyric_scroll_offset * 2.0) as i32).hash(&mut h);
        // 切歌转场：按 1/16 量化（150ms / 16 ≈ 9.4ms，仍在 25fps 步长内）
        if let Some((old_cur, started)) = &st.lyric_fade {
            let t = (started.elapsed().as_secs_f32() / LYRIC_FADE_SECS * 16.0) as u32;
            t.hash(&mut h);
            old_cur.hash(&mut h);
        }

        h.finish()
    }

    /// 可见性同步（PRD 5.2 门控，M2 起真的生效）。
    ///
    /// v1.19.0 / G4b：用户隐藏四条来源（配置 `widget_hidden`、托盘菜单项、
    /// `Ctrl+Alt+H`、右上角 ×）全部删除 —— 小组件常显，只剩任务栏自动收起一门。
    fn sync_visibility(&mut self) {
        self.state.taskbar_collapsed = self.geometry.map(|g| g.collapsed).unwrap_or(false);
        // v1.5.6 / G3.5-A：全屏遮挡态不参与可见性门控——窗口一直 visible，
        // 只靠 Z 序被盖住。`frozen` / `z_demoted` 都不改变这里的结论。
        self.state.visible = self.state.compute_visible();
        let vis = self.state.visible;
        if let Some(h) = self.widget.as_mut() {
            h.set_visible(vis);
        }
        if !vis {
            // PRD §5.3：隐藏时所有修饰态强制复位到 Idle
            self.interact.reset();
            self.sync_interaction();
            self.kill_widget_timer(TIMER_ANIM);
            widget_wnd::uninstall_wheel_hook();
            self.interact.wheel_hooked = false;
            self.kill_widget_timer(TIMER_LYRIC);
            self.last_lyric_key = None;
        }
    }

    /// 请求背景采样（亮度 → 文字对比度主题）。
    ///
    /// **所有采样入口都走这里**（悬停进入 / 换壁纸 / 几何变化 / 退出截图态 / 配置变更），
    /// 所以「上次采样时刻」只需在这里刷新一处（v1.4.4 / G2-B1 的心跳节流依赖它）。
    fn request_backdrop(&mut self) {
        // v1.5.6 / G3.5-A：全屏遮挡态不抓屏——窗口被遮挡、抓屏无意义，
        // BitBlt 还正是「后台占用」的大头。退出遮挡后由 exit_fullscreen_occlusion 补采。
        if self.state.frozen {
            return;
        }
        // v1.2.0（G5 问题 2）：截图态**不抓屏**。截图工具的置顶遮罩会把整屏压暗 /
        // 打上十字线，抓到的是被污染的像素 → 亮度突变 → 文字色可能翻一下。
        // 退出截图态时由 `sync_capture_freeze` 立刻补一次，不会漏采样。
        if self.capture_frozen {
            return;
        }
        if self.geometry.is_none() {
            return;
        }
        let Some(sampler) = self.sampler.as_ref() else {
            return;
        };
        let scale = self.state.layout.effective_scale();
        let req = SampleRequest {
            epoch: self.state.geometry_epoch,
            rect: self.target_rect,
            scale,
            mode: self.config.appearance.background_mode,
            idle_mode: self.config.appearance.idle_mode,
            hover_alpha: self.config.appearance.hover_alpha,
            idle_alpha: self.config.appearance.idle_alpha,
            accent: self.state.theme.accent,
            coverage: self.last_coverage.clone(),
            text_rects: vec![
                (
                    self.state.layout.title,
                    crate::config::defaults::limits::SAMPLE_TEXT_WEIGHT,
                ),
                (
                    self.state.layout.artist,
                    crate::config::defaults::limits::SAMPLE_TEXT_WEIGHT,
                ),
            ],
        };
        sampler.request(req);
        // 真的投递了才刷新（上面三条 return 都没发请求，心跳下次还会再试）
        self.last_backdrop = Instant::now();
    }

    /// 记一条「窗口矩形变化」诊断日志（v1.2.0 / G5 问题 2）。
    ///
    /// 格式固定为 `old=(l,t,r,b) new=(l,t,r,b) reason=...`，便于 grep
    /// 「截图前后到底是哪条路径改了 rect」。矩形没变则不记。
    fn log_rect_change(&mut self, reason: RectChangeReason) {
        let old = self.logged_rect;
        let new = self.target_rect;
        if old == new {
            return;
        }
        self.logged_rect = new;
        // 位置变了就必须允许下一次漂移再记一条（否则漂移只报一次就静默）
        self.drift_logged = false;
        crate::log_info!(
            "widget rect 变化：old=({},{},{},{}) new=({},{},{},{}) reason={}",
            old.left,
            old.top,
            old.right,
            old.bottom,
            new.left,
            new.top,
            new.right,
            new.bottom,
            reason.as_str()
        );
    }

    // ---------------------------------------------------------------- 交互辅助

    fn is_hovering(&self) -> bool {
        self.interact.hover != HoverState::Idle
    }

    /// 悬停态**自愈**：1s 心跳顺手对一次光标位置（v1.14.1 / 真人验收 Bug 1）。
    ///
    /// 为什么需要第二道：假 `WM_MOUSELEAVE` 被忽略之后要重新武装 `TME_LEAVE`，
    /// 万一那次武装失败，或者用户在「武装 → 真的移开」之间的空档里移开，
    /// `WM_MOUSELEAVE` 就永远不会再来，悬停底板会一直亮着。这里用一次
    /// `GetCursorPos`（纯本地、微秒级）把「亮着但光标早就不在」纠正回来。
    ///
    /// 拖动 / 按下期间不判：按下拖动本来就会把指针带出窗口，那不是离开。
    fn reconcile_hover_with_cursor(&mut self) {
        if !self.is_hovering() || self.interact.is_seeking() || self.interact.pointer_is_down() {
            return;
        }
        let inside = match self.widget.as_ref() {
            Some(h) => widget_wnd::cursor_in_widget(h.hwnd()),
            None => return,
        };
        if inside {
            return;
        }
        crate::log_debug!("悬停自愈：光标已不在小组件内 → 补发离开");
        let inputs = self.interact.on_leave();
        self.dispatch(inputs);
        widget_wnd::uninstall_wheel_hook();
        self.interact.wheel_hooked = false;
    }

    /// 把 `Interaction` 的内部状态同步进 `AppState`，并按需启停定时器。
    fn sync_interaction(&mut self) {
        let prev_hover = self.state.hover;
        self.state.hover = self.interact.hover;
        self.state.hover_alpha = self.interact.hover_alpha;
        self.state.pressed = self.interact.pressed;
        self.state.hover_target = self.interact.hover_target;
        self.state.button_hover = self.interact.button_hover;
        self.state.volume_hud_left_ms = self.interact.hud_left_ms;

        // v1.14.1（真人验收 Bug 1）诊断：图标态下「底板还亮着就掉了」是那条 bug
        // 的现场，值得留一条 INFO；正常态淡出是预期行为，不记（避免日志噪音）。
        if prev_hover != HoverState::Idle
            && self.interact.hover == HoverState::Idle
            && self.state.layout.form.is_icon()
            && self.interact.hover_alpha >= 0.9
        {
            crate::log_info!(
                "图标态悬停被清掉：alpha={:.2}（正常淡出是从 1.0 往下走的）",
                self.interact.hover_alpha
            );
        }

        // 16ms 动画定时器：只在真的需要推进时存在（悬停淡入淡出 / 歌词高度过渡）
        if self.interact.animating() || self.lyric_anim.is_some() || self.lyric_fade_active() {
            if !self.anim_timer_on {
                self.start_widget_timer(TIMER_ANIM, crate::config::defaults::limits::ANIM_TIMER_MS);
            }
        } else if self.anim_timer_on {
            self.kill_widget_timer(TIMER_ANIM);
        }

        // 250ms 单击判定定时器
        if self.interact.take_click_timer_wanted() {
            self.start_widget_timer(
                TIMER_CLICK,
                crate::config::defaults::limits::CLICK_DELAY_MS,
            );
        }
    }

    fn start_widget_timer(&mut self, id: usize, ms: u32) {
        // v1.5.6 / G3.5-A：全屏遮挡态下窗口被遮挡、抓屏无意义，ANIM / LYRIC
        // 一律不许再挂起（0 唤醒）。单点守卫而不是改每个调用点：
        // `sync_interaction` / `sync_lyric_timer` / `animate_lyric_width` /
        // `on_wake` 全都从这里过。
        if self.state.frozen && (id == TIMER_ANIM || id == TIMER_LYRIC) {
            return;
        }
        let Some(h) = self.widget.as_ref() else {
            return;
        };
        // SAFETY: hwnd 有效；SetTimer 在窗口销毁时会自动清理。
        unsafe {
            let _ = SetTimer(Some(h.hwnd()), id, ms, None);
        }
        match id {
            TIMER_ANIM => self.anim_timer_on = true,
            TIMER_LYRIC => self.lyric_timer_on = true,
            _ => {}
        }
    }

    fn kill_widget_timer(&mut self, id: usize) {
        if let Some(h) = self.widget.as_ref() {
            // SAFETY: 与 SetTimer 配对。
            unsafe {
                let _ = KillTimer(Some(h.hwnd()), id);
            }
        }
        match id {
            TIMER_ANIM => self.anim_timer_on = false,
            TIMER_LYRIC => self.lyric_timer_on = false,
            _ => {}
        }
    }

    /// 在**消息窗**上挂定时器。
    ///
    /// 消息窗是 `HWND_MESSAGE`，进程期常驻；`TIMER_GEOM`（1s）由
    /// `create_msg_window` 直接挂上，是唯一常驻心跳。这里保留一对幂等入口，
    /// 供后续需要在消息窗上重启 `TIMER_GEOM` 时使用，不新增任何轮询频率。
    fn start_msg_timer(&self, id: usize, ms: u32) {
        // SAFETY: msg_hwnd 由 bootstrap 创建且进程期有效。
        unsafe {
            let _ = SetTimer(Some(self.msg_hwnd), id, ms, None);
        }
    }

    /// 结束消息窗上的定时器（幂等；`WM_TIMER` 已入队也无害，
    /// `on_timer` 只认 `TIMER_GEOM`）。
    fn kill_msg_timer(&self, id: usize) {
        // SAFETY: 与 start_msg_timer 配对。
        unsafe {
            let _ = KillTimer(Some(self.msg_hwnd), id);
        }
    }

    /// 首次进入时注册 `TME_LEAVE`，这样离开窗口能收到 `WM_MOUSELEAVE`。
    fn request_mouse_leave(&self) {
        let Some(h) = self.widget.as_ref() else {
            return;
        };
        let mut tme = TRACKMOUSEEVENT {
            cbSize: core::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: h.hwnd(),
            dwHoverTime: 0,
        };
        // SAFETY: tme 是本地结构体，cbSize 已填。
        unsafe {
            let _ = TrackMouseEvent(&mut tme);
        }
    }

    /// 悬停期间挂 `WH_MOUSE_LL` 钩子（`WS_EX_NOACTIVATE` 窗口收不到滚轮）。
    ///
    /// 钩子跑在专用线程上（见 `widget_wnd::install_wheel_hook`），所以菜单动画
    /// 同步等待时也不会堵住整机鼠标；但菜单期间仍然不挂——菜单里不需要滚轮，
    /// 少一段全局钩子总归更干净。
    fn ensure_wheel_hook(&mut self) {
        if self.menu_open || self.interact.wheel_hooked || !self.config.volume.wheel_enabled {
            return;
        }
        if let Some(h) = self.widget.as_ref() {
            widget_wnd::install_wheel_hook(h.hwnd());
            self.interact.wheel_hooked = true;
        }
    }

    /// 把一批语义化输入送进 reduce，并在结束后同步交互态 + 重绘一次。
    fn dispatch(&mut self, inputs: Vec<WidgetInput>) {
        // v1.5.0（G3）：悬停目标变化本身不产生 `WidgetInput`，但它改变像素
        // （悬停光晕）——所以在这里对比一次，变化就补一帧重绘。
        //
        // v1.6.1（真人验收 Bug 1）：**按下目标变化同样不产生 `WidgetInput`**。
        // `Interaction::on_down` 设置 `pressed` 后返回空 `Vec`（按下那一刻没有
        // 语义动作），而 `Interaction::animating()` 只看 `hover_alpha` 差值与
        // `hud_left_ms` —— 按下不会让 16ms 定时器续命，于是「悬停淡入已结束
        // （≈150ms 后）再按下」时一次重绘都不会发生，`draw_button_feedback` 的
        // 按下分支根本没机会跑（用户看到的「按下反馈时而有一时而没有」）。
        // `on_up` / `on_capture_lost` 同理：松手也要有帧，否则按下态会残留到
        // 下一次无关重绘。判据统一走 [`interaction_needs_redraw`]。
        //
        // 注意：`prev_*` 必须在 `sync_interaction()` **之前**取（函数开头），
        // 因为它才是把 `interact.pressed` / `interact.hover_target` 写进
        // `state` 的那一步。
        let prev_hover_target = self.state.hover_target;
        let prev_pressed = self.state.pressed;
        if inputs.is_empty() {
            self.sync_interaction();
            if interaction_needs_redraw(prev_hover_target, prev_pressed, &self.state) {
                self.redraw();
            }
            return;
        }
        let mut needs_redraw = false;
        for input in inputs {
            let effects = self.reduce(AppEvent::WidgetInput(input));
            for e in effects {
                if matches!(e, Effect::Redraw) {
                    needs_redraw = true;
                } else {
                    self.apply(vec![e]);
                }
            }
        }
        self.sync_interaction();
        if needs_redraw || interaction_needs_redraw(prev_hover_target, prev_pressed, &self.state) {
            self.redraw();
        }
    }

    /// 乐观更新：设一个 1s 后到期的覆盖。
    fn set_optimistic(&mut self, kind: OptimisticKind) {
        self.state.optimistic = Some(OptimisticOverride {
            kind,
            until_ms: self.now_ms() + 1_000,
        });
    }

    /// 乐观更新对账：超时未收到会话更新 → 回滚（PRD P0-04）。
    fn tick_optimistic(&mut self) {
        let Some(o) = self.state.optimistic else {
            return;
        };
        if self.now_ms() >= o.until_ms {
            crate::log_info!("乐观更新 {:?} 超时未确认，回滚为真实状态", o.kind);
            self.state.optimistic = None;
            self.redraw();
        }
    }

    fn now_ms(&self) -> u64 {
        self.started.elapsed().as_millis() as u64
    }

    // ---------------------------------------------------------------- 菜单 / 对话框

    /// `WM_BARLINE_MENU`：在 `WM_RBUTTONUP` 返回之后创建并显示自绘菜单（v1.20.0 / G4）。
    ///
    /// `screen` 是右键点击点的屏幕坐标（`WM_RBUTTONUP` 当场算好存进 `pending_menu`）。
    /// 之所以不在 `WM_RBUTTONUP` 里直接弹：任务栏宿主模式下 Explorer 的 UI 线程正卡在
    /// `SendMessage` 等本次处理返回，先返回再弹能让任务栏先松手。
    ///
    /// **非模态**：`menu::open` 自己跑完入场动画就返回，
    /// 选中结果通过 `WM_BARLINE_MENU_DONE` 回来（见 [`Self::on_menu_done`]）。
    ///
    /// v1.20.0（G5）：托盘右键也走这里（`origin = Tray`），两处菜单因此逐项一致、
    /// 外观与动画完全同一份代码；差别只有宿主窗口与弹出锚点。
    fn show_menu_at(&mut self, screen: (i32, i32), origin: menu::MenuOrigin) {
        let Some(host) = self.widget.as_ref() else {
            return;
        };
        let hwnd = host.hwnd();
        // 菜单宿主只影响 Z 序归属与「点别处关闭」能否成立：任务栏 child 模式下小组件是
        // `WS_EX_NOACTIVATE`，挂到托盘那个隐藏的 top-level 上；桌面模式用小组件自己。
        let from_tray = origin == menu::MenuOrigin::Tray;
        let menu_owner = if from_tray || host.mode() == HostMode::Taskbar {
            self.tray.as_ref().map(|t| t.hwnd()).unwrap_or(hwnd)
        } else {
            hwnd
        };

        let Some(geometry) = self.geometry.as_ref() else {
            crate::log_debug!("右键菜单：任务栏几何尚未就绪，忽略本次弹出");
            return;
        };

        // 已经开着：**立刻关掉旧的**，再按这次的新锚点重开。
        //
        // v1.20.0 / G5 第三版：菜单不再 `SetCapture`，所以「开着时再右键」这一下
        // 会正常落到小组件 / 托盘图标上、进到这里；旧版靠菜单把落点回投，一旦那次
        // 被别的窗口吃掉就整条失效。
        if self.menu_open {
            crate::ui::flyout::close_now(self.menu_hwnd);
            self.menu_open = false;
            self.menu_hwnd = HWND::default();
        }

        // 托盘点击是 Explorer 转交给我们的回调消息：我们并不持有「最后的输入事件」，
        // 直接 `SetForegroundWindow` 会被系统拒绝，菜单虽然能靠捕获关闭，但 Esc / ↑↓
        // 收不到键。v1.19.0 的系统托盘菜单也是这么做的（同一处回调、同一时序，已长期
        // 验证不会与 Explorer 互锁），所以这里只对托盘来源沿用。
        if from_tray && !menu_owner.0.is_null() {
            crate::platform::force_foreground(menu_owner);
        }

        // v1.1.14 问题 12：菜单打开期间暂停 1s 心跳的 ensure_on_top（见 on_tick），
        // 关闭时在 `on_menu_done` 复位。
        //
        // v1.21.0（G4 回修 1）：菜单入场 / 收起动画都在 UI 线程上同步 sleep
        // （约 180ms / 110ms），这段时间若还挂着 WH_MOUSE_LL，系统要等我们这个线程
        // 回调钩子，鼠标就「卡住一段时间」——菜单里也不需要滚轮调音量，
        // 所以整段菜单期间摘钩子，收起后由 `on_menu_done` 按指针位置决定重挂。
        //
        // 2026-12 回修 2：钩子已经搬到自己那条专用线程（见 `install_wheel_hook`），
        // 动画再同步等待也不会堵住低级钩子回调；但菜单里用不到滚轮，仍保持整段菜单
        // 不挂全局钩子——少挂一秒是一秒。
        if self.interact.wheel_hooked {
            widget_wnd::uninstall_wheel_hook();
            self.interact.wheel_hooked = false;
        }
        let opened = menu::open(
            menu::MenuTarget {
                owner: menu_owner,
                notify: hwnd,
                origin,
            },
            screen,
            &self.config,
            self.lang,
            env!("CARGO_PKG_VERSION"),
            menu::MenuStyle {
                dark: self.config.ui.theme.is_dark(),
                accent: self.state.theme.accent,
            },
            geometry,
        );
        self.menu_open = opened.is_some();
        let menu_shown = self.menu_open;
        if let Some(hwnd) = opened {
            self.menu_hwnd = hwnd;
            self.menu_origin = origin;
            crate::log_debug!(
                "菜单已开：来源={:?} 句柄=0x{:X}",
                origin,
                hwnd.0 as usize
            );
        }
        // 菜单没弹起来（几何没就绪 / 建窗失败）：钩子不能就这么丢，指针还在
        // 小组件上就当场挂回去，不然滚轮要等下一次移进才恢复。
        if !menu_shown
            && self
                .widget
                .as_ref()
                .is_some_and(|h| widget_wnd::cursor_over(h.hwnd()))
        {
            self.ensure_wheel_hook();
        }
    }

    /// `WM_BARLINE_MENU_DONE`：自绘菜单关闭。`wparam` 是命令 ID（0 = 取消），
    /// `lparam` 是**哪一份菜单**关的（窗口句柄）。
    fn on_menu_done(&mut self, wparam: WPARAM, lparam: LPARAM) {
        let hwnd = HWND(lparam.0 as *mut core::ffi::c_void);
        // 对不上就是旧菜单迟到的「已关闭」（被 `close_now` 直接销毁那份），
        // 整条忽略——否则会把刚开的新菜单状态打回「已关闭」。
        if hwnd != self.menu_hwnd {
            return;
        }
        self.menu_open = false;
        self.menu_hwnd = HWND::default();
        // v1.21.0（G4 回修 1）：菜单期间摘掉的滚轮钩子补回来。指针还停在小组件上
        // （常见：菜单贴边弹出、点击点仍在条带上）就当场重挂，不用先移出去再移进来；
        // 已移走则等下一次 hover-enter 由 `ensure_wheel_hook` 正常挂。
        if !self.interact.wheel_hooked
            && self.widget.as_ref().is_some_and(|h| widget_wnd::cursor_over(h.hwnd()))
        {
            self.ensure_wheel_hook();
        }
        let id = wparam.0 as i32;
        let Some(cmd) = MenuCommand::from_id(id) else {
            return;
        };
        crate::log_info!("右键菜单：{}", menu::command_name(cmd));
        self.apply_menu_command(cmd);
    }

    /// 菜单命令的实际动作（小组件菜单与测试共用）。
    fn apply_menu_command(&mut self, cmd: MenuCommand) {
        match cmd {
            MenuCommand::ToggleLyrics => {
                self.config.lyrics.enabled = !self.config.lyrics.enabled;
                self.animate_lyric_width();
                let effects = self.commit_config();
                self.apply(effects);
            }
            // v1.20.0（G3）：与托盘同链路，显式入口强制落到主界面 / 设置页第一项；
            // 窗口已开且停在其他分区时也会切页。
            MenuCommand::OpenMain => self.apply(vec![Effect::OpenSettingsAt(SettingsEntry::Widget)]),
            MenuCommand::OpenSettings => {
                self.apply(vec![Effect::OpenSettingsAt(SettingsEntry::Settings)])
            }
            MenuCommand::Quit => self.apply(vec![Effect::Quit]),
            // 版本行永远禁用，正常不会走到这里；保留空臂让 match 完整。
            MenuCommand::ShowVersion => {}
        }
    }

    /// 配置改动后：重排 + 重绘 + 落盘。返回要执行的 Effect。
    fn commit_config(&mut self) -> Vec<Effect> {
        self.relayout_with(RectChangeReason::Resize);
        // v1.21.0（G4 回修）：菜单 / 快捷键也能改 `lyrics.enabled`，这里是它们唯一收口。
        // 只 SaveConfig 不推 state 的话，打开着的设置页会停在旧开关位置
        // （用户实测：右键菜单关掉「显示歌词」，设置页还亮着）。设置页没打开时
        // push 只更新 last_state，代价可忽略，下次开窗即最新。
        let json = self.settings_state_json();
        self.settings.push(&json);
        vec![Effect::SaveConfig(Box::new(self.config.clone()))]
    }

    /// 重新把小组件窗口放到 topmost 带的最前面（`SWP_NOACTIVATE`，不改焦点）。
    fn ensure_on_top(&mut self) {
        // v1.5.6 / G3.5-A：全屏遮挡态绝不 `raise()`——这正是「小组件盖在全屏窗口
        // 上方」的根因（本轮需求的原始动机）。`on_timer` 已提前 return，这里再兜
        // 一层双保险（frozen ∨ z_demoted），保证 TaskbarCreated 等其它入口也不会
        // 把它抬上去。
        if self.state.frozen || self.state.z_demoted {
            return;
        }
        // v1.2.0 诊断：置顶轮询顺便对账「窗口实际矩形 vs target_rect」。
        // 正常情况下两者恒等（`relayout` 用 `apply_geometry` 写、`redraw` 用
        // `present` 的 pptdst 再写一次，用的都是同一个 target_rect）。一旦不等，
        // 说明有第三方（截图遮罩 / DPI 虚拟化 / 系统贴靠）动过窗口——
        // 这是「截图时左移」唯一能落到日志上的直接证据。
        if let Some(actual) = self.widget.as_ref().and_then(|h| h.window_rect()) {
            if actual != self.target_rect {
                if !self.drift_logged {
                    self.drift_logged = true;
                    crate::log_info!(
                        "widget 实际位置漂移：actual=({},{},{},{}) target=({},{},{},{}) \
                         reason={}（下一次 present 会拉回目标位置）",
                        actual.left,
                        actual.top,
                        actual.right,
                        actual.bottom,
                        self.target_rect.left,
                        self.target_rect.top,
                        self.target_rect.right,
                        self.target_rect.bottom,
                        RectChangeReason::EnsureOnTop.as_str()
                    );
                }
            } else {
                self.drift_logged = false;
            }
        }

        if let Some(h) = self.widget.as_ref() {
            if let Err(e) = h.raise() {
                crate::log_debug!("重新置顶失败：{e}");
            }
        }
    }

    // ---------------------------------------------------------------- 诊断

    /// 向媒体线程发一条命令。
    pub fn send_media(&self, cmd: MediaCommand) {
        if let Some(m) = self.media.as_ref() {
            let _ = m.send(cmd);
        }
    }
}

// ------------------------------------------------------------------ 自由函数

/// G8-①：**「当前应用」= 小组件正在显示的那个会话**（`state.playing.session`）。
///
/// 托盘「拉黑 / 恢复当前应用」、设置页「检测到的应用」加黑后的即时对账、
/// 以及托盘菜单文案，三处都只认这一个口径。系统「当前会话」命中黑名单时，
/// 媒体线程会改显示 `GetSessions()` 里挑出的正常会话并广播新的 NowPlaying，
/// 所以这里看到的一定是**显示中**的那个；绝不能拿 `GetCurrentSession()`
/// （可能正指向被拉黑的应用）另立一套判据。
///
/// 抽成纯函数是为了可单测：只有显示的会话真的命中黑名单时才回落空态；
/// 拉黑一个「没在显示」的应用不该让小组件消失（G8-① 的核心场景）。
/// 形态选择：**唯一入口**（v1.14.0 起「图标态」也走这里）。
///
/// 抽成纯函数是为了能穷举，而不是只能通过 `App`（需要真实 Win32 句柄）间接验证：
/// - **完全没有媒体会话** → 图标态，与任务栏朝向无关（方块转置后仍是 34×厚度 一格）；
/// - 竖排任务栏 → 紧凑态（内容旋转 90° 未实现，一律降级）；
/// - 其它 → 按歌词开关。
///
/// 注意：**有会话但暂停/停止不走进图标态**——用户拍板暂停时仍显示完整小组件。
fn form_for(state: PlaybackState, edge: TaskbarEdge, lyrics_enabled: bool) -> WidgetForm {
    if state == PlaybackState::NoSession {
        WidgetForm::Icon
    } else if state.is_fallback() || edge.is_vertical() {
        // Fallback / FallbackPaused（WASAPI 兜底）没有曲目元数据与歌词：固定紧凑态，不占歌词区
        WidgetForm::Compact
    } else {
        WidgetForm::from_lyric_enabled(lyrics_enabled)
    }
}

/// 兜底态不产生「换歌」语义（PRD P1-08）：`track_id` 恒 0，不请求歌词、不做过场。
fn now_playing_track_changed(prev_track_id: crate::media::TrackId, next: &NowPlaying) -> bool {
    !next.state.is_fallback() && prev_track_id != next.track_id
}

/// 兜底态置灰的播控 / 进度输入：App 侧必须直接忽略，不能发 SMTC 命令
/// （对空会话发命令会失败，还会把乐观更新盖到兜底条上）。
fn fallback_blocks_input(input: WidgetInput) -> bool {
    matches!(
        input,
        WidgetInput::ClickPlayPause
            | WidgetInput::ClickPrev
            | WidgetInput::ClickNext
            | WidgetInput::SeekBegin
            | WidgetInput::SeekPreview(_)
            | WidgetInput::SeekCommit(_)
    )
}

fn displayed_session_hit(index: &MediaIndex, playing: &NowPlaying) -> bool {
    let s = &playing.session;
    // v1.12.0：判据统一为 `is_filtered`（拉黑 ∪ 白名单外）——白名单变更后同样要
    // 立即回落空态，不能只认"被拉黑"。
    !s.aumid.is_empty() && index.is_filtered(&s.process_name, &s.aumid)
}

/// 「打开软件界面」统一落到 [`SettingsEntry::Widget`]：首次打开落主界面，
/// 进程内已打开过则沿用 `last_section`（关窗前的页面）。重启后 `last_section`
/// 为空，因此自然回到主界面。
fn click_effects(action: crate::config::ClickAction) -> Vec<Effect> {
    use crate::config::ClickAction as C;
    match action {
        C::None => Vec::new(),
        C::OpenApp => vec![Effect::OpenSettings(SettingsEntry::Widget)],
    }
}

/// **双击小组件要做的事**（纯函数，可单测）。
///
/// 由 [`crate::config::GeneralConfig::widget_double_click`] 决定：
/// `None` → 空 `Vec`（零动作）；`OpenApp` → 打开软件界面并恢复上次页面。
fn double_click_effects(config: &Config) -> Vec<Effect> {
    click_effects(config.general.widget_double_click)
}

/// 托盘左键单击要做的事。
fn tray_single_click_effects(config: &Config) -> Vec<Effect> {
    click_effects(config.general.tray_single_click)
}

/// 托盘左键双击要做的事。
fn tray_double_click_effects(config: &Config) -> Vec<Effect> {
    click_effects(config.general.tray_double_click)
}

/// 托盘单击是否需要等一个系统双击时限。
///
/// 只有「单击 = 打开软件界面」且「双击 = 无操作」时才有歧义：立即执行会让
/// 双击也打开。其余组合要么单击无动作，要么双击也是同一个打开动作，直接执行
/// 不会产生可见错误，还能避免单击延迟。
fn tray_single_click_should_defer(config: &Config) -> bool {
    use crate::config::ClickAction as C;
    config.general.tray_single_click == C::OpenApp
        && config.general.tray_double_click == C::None
}

/// 交互态（悬停目标 / 按下目标）变化是否**必须**补一帧重绘。
///
/// 这两类变化都**不产生** `WidgetInput`：悬停由 `WM_MOUSEMOVE` 的
/// `Interaction::on_move` 直接改内部状态，按下 / 抬起由 `on_down` / `on_up`
/// 改 `pressed` 后返回空 `Vec`。但两者都改变像素（双层光晕的 alpha、图标
/// 下沉 `BUTTON_PRESSED_SINK`、等比缩放 `BUTTON_PRESSED_SCALE`），所以必须由
/// App 层补帧 —— 重绘决策属于 App，`Interaction` 只负责纯状态机（v1.6.1）。
///
/// 抽成纯函数是为了可单测：`dispatch()` 的两条分支（空输入早退 / 正常 reduce）
/// 共用同一份判据，避免两处条件各写一遍而漂移。
///
/// 只比较这两项、不比别的：`hover_alpha` / `hud_left_ms` 由 16ms 动画定时器
/// 持续推进，不属于「无定时器也要重绘」的范畴；多比会让空闲态每帧无谓重绘。
fn interaction_needs_redraw(
    prev_hover: Option<HitTarget>,
    prev_pressed: Option<HitTarget>,
    state: &AppState,
) -> bool {
    prev_hover != state.hover_target || prev_pressed != state.pressed
}

/// 按当前配置探测几何。
fn probe_geometry(config: &Config) -> Option<TaskbarGeometry> {
    let _ = config;
    geometry::probe()
}

/// 是不是「鼠标类」窗口消息（G2 诊断：`msg.mouse` 只给这类消息计时）。
///
/// 只挑真正由鼠标输入驱动的消息：定时器 / 广播 / 唤醒消息的耗时另有 `tick.*`
/// 与 `paint.frame` 覆盖，混进来会让「鼠标卡」这条线索失真。
///
/// ## ⚠️ 别被历史记录误导（v1.4.4 / G2-A1）
///
/// v1.4.1~v1.4.3 的日志里 `msg.mouse` 有三条慢记录，**全是假阳性**：
/// `843ms` / `882ms` 与同一毫秒的 `[app] 收到 Quit` / `[app] 右键菜单：Quit` 重合，
/// 而 `450001ms` 那条是**用户把右键菜单开着放了 7.5 分钟**——
/// v1.4.4 时 `WM_RBUTTONUP` 会同步进 `TrackPopupMenuEx` 的**模态消息循环**，
/// 菜单开着的每一毫秒都被算进了这个 span。
///
/// 这不是卡顿。v1.4.4 起 `WM_RBUTTONUP` 分支在弹菜单**之前**就显式
/// `Span::finish()`；v1.20.0（G4）起菜单改为投递 `WM_BARLINE_MENU` 后再跑，
/// 菜单模态时间同样不计入；看到 `msg.mouse` 慢记录时请先确认
/// 日志里没有菜单相关行，再怀疑真的卡。
/// v1.14.1（真人验收 Bug 1）诊断：假 `WM_MOUSELEAVE` 是否已经报过。
///
/// 只报**第一次**：这个事件如果成立就是每秒一次的频率，全报会把日志刷满；
/// 报一次足以证明「这条消息真的会假」，之后安静地忽略即可。
static SPURIOUS_LEAVE_LOGGED: AtomicBool = AtomicBool::new(false);

fn is_mouse_message(msg: u32) -> bool {
    use windows::Win32::UI::WindowsAndMessaging as wam;
    matches!(
        msg,
        wam::WM_MOUSEMOVE
            | wam::WM_LBUTTONDOWN
            | wam::WM_LBUTTONUP
            | wam::WM_RBUTTONUP
            | wam::WM_MOUSEWHEEL
            | wam::WM_CAPTURECHANGED
            | widget_wnd::WM_MOUSELEAVE
            | crate::platform::wake::WM_BARLINE_WHEEL
    )
}

/// 静止态心跳是否该补一次背景采样（v1.4.4 / G2-B1 + B2）——**纯函数**，可单测。
///
/// * `elapsed_ms`：距上次真的投递采样请求过了多久；
/// * `skip`：这次心跳是否该**整段跳过**（当前唯一的来源是「前台全屏且与小组件同屏」，
///   见 [`same_monitor`]）。
///
/// 只有「静止态心跳」用它；用户能感知的采样路径（悬停进入 / 换壁纸 / 几何变化 /
/// 退出截图态）直接调 `request_backdrop()`，**不经过这个判定**。
fn idle_backdrop_due(elapsed_ms: u128, skip: bool) -> bool {
    if skip {
        return false;
    }
    elapsed_ms >= crate::config::defaults::limits::BACKDROP_IDLE_MS as u128
}

/// 两个显示器矩形是不是**同一块屏**（v1.4.4 补丁）——**纯函数**，可单测。
///
/// 判据：四个字段完全相等。**任一方全 0 一律判 `false`**——
/// 拿不到数据时必须走「继续采样」这个安全方向：宁可多抓一次屏，
/// 也不要因为一次查询失败就让字色自适应永久停摆。
fn same_monitor(a: RECT, b: RECT) -> bool {
    if a == RECT::default() || b == RECT::default() {
        return false;
    }
    a == b
}

/// 这次心跳要不要**因前台全屏而跳过**（v1.4.4 补丁）——**纯函数**，可单测。
///
/// 两个条件必须同时成立：
/// 1. 前台窗口是全屏应用（读桌面既贵又没意义）；
/// 2. **那块全屏的屏就是小组件所在的屏**。
///
/// 第 2 条是本轮补的缺口：副屏全屏打游戏 / 看视频时，主屏小组件的字色自适应
/// 不该跟着停摆——那条心跳存在的唯一理由就是「用户把窗口拖到小组件后面」，
/// 与别的显示器上的全屏毫无关系。
fn should_skip_idle_backdrop(fullscreen: bool, fg_monitor: RECT, widget_monitor: RECT) -> bool {
    fullscreen && same_monitor(fg_monitor, widget_monitor)
}

/// 是否进入「全屏冻结」（v1.5.5 / G3.5）——**纯函数**，可单测。
///
/// 判据与 [`should_skip_idle_backdrop`] **完全同源**（直接复用，不复制逻辑）：
/// 前台窗口全屏 **且** 全屏的那块屏就是小组件所在的屏。于是「同屏全屏」这一个
/// 事实同时驱动两件事：v1.4.4 的静止态心跳跳过、v1.5.5 的整个小组件冻结。
///
/// 安全方向：副屏全屏、任一显示器矩形取不到（全 0）时都判 `false`（不冻结），
/// 与 v1.4.4 多显示器补丁一致——宁可多跑一次心跳，也不能让主屏小组件被误冻。
fn frozen_decision(foreground_fullscreen: bool, fg_monitor: RECT, widget_monitor: RECT) -> bool {
    should_skip_idle_backdrop(foreground_fullscreen, fg_monitor, widget_monitor)
}

/// 全屏遮挡态的目标值（v1.5.6 / G3.5-A，R1 定点修正）——**纯函数**，可单测。
///
/// - `AppbarClose` **强制 `false`**：Explorer 明确广播「全屏应用已关闭」，
///   不再等本地 `foreground_info()` 看见状态变化，退出全屏零延迟。
/// - `Timer` 走 [`frozen_decision`]（**逐字不动**）：前台全屏 **且** 同屏才降级，
///   副屏全屏、任一显示器矩形全 0 一律不降级（安全方向不变）。
/// - `AppbarOpen` **信任事件、仅明确异屏才还原**（v1.5.6-R1 契约）：
///   shell 的 `ABN_FULLSCREENAPP` 判定本身基于前台窗口是否覆盖整屏，判据与本地
///   `foreground_info()` 同源；事件可能早于前台窗口完成切换，此时本地仍报
///   `fs=false`。若沿用 `frozen_decision`，`apply_fullscreen_occlusion(false)`
///   会把 `on_appbar_fullscreen` 刚预降的 `HWND_BOTTOM` 在**同一个 WndProc 内**
///   还原成 `TOPMOST`，只能等 1s 心跳补冻——正是用户否定的 v1.5.5 症状。
///   故改为 `!(fs && !same_monitor(fg, wm))`：
///     * `fs=true && 异屏 / 任一侧全 0` → `false`（保住副屏与 monitor 全 0 安全方向）；
///     * `fs=true && 同屏`               → `true`；
///     * `fs=false`（竞态）              → `true`（保留预降并正常进入遮挡 / 降载，
///       随后 1s 心跳按 `frozen_decision` 自然对账：真全屏则保持，否则恢复）。
///
/// 「副屏全屏但前台是主屏普通窗口」时 shell 通常根本不发 TRUE，不存在误降；
/// 「副屏全屏且该窗口是前台」时本地 `fs=true` 且 `same_monitor=false` → 立即还原。
fn occlusion_want(trigger: FullscreenTrigger, fs: bool, fg: RECT, wm: RECT) -> bool {
    match trigger {
        FullscreenTrigger::AppbarClose => false,
        FullscreenTrigger::AppbarOpen => !(fs && !same_monitor(fg, wm)),
        FullscreenTrigger::Timer => frozen_decision(fs, fg, wm),
    }
}

/// 幂等闸门（v1.5.6 / G3.5-A）——**纯函数**，可单测。
///
/// `Some(want)` = 需要执行一组「进入 / 退出全屏遮挡态」副作用；`None` = 状态未翻转，
/// 什么都不做。等价于 `want != current_frozen`；抽出来是为了让
/// [`App::apply_fullscreen_occlusion`] 的「连续同 want 只一组副作用」可被纯单测钉死。
fn occlusion_transition(current_frozen: bool, want: bool) -> Option<bool> {
    (want != current_frozen).then_some(want)
}

/// 全屏遮挡态要写入 `AppState` 的两个标记（v1.5.6 / G3.5-A）——**纯函数**，可单测。
///
/// `apply_fullscreen_occlusion` 用它保证 `frozen` 与 `z_demoted` 永远同步，且**都先于**
/// `set_z_demoted` / `ensure_on_top` 落地——退出时 ① 先清门控放行双保险，
/// ② 才恢复 `HWND_TOPMOST`。抽成纯函数是为了让「副屏不误降 / AppbarClose 强制解冻
/// → `z_demoted == false`」能被单测直接钉在生产代码上。
fn occlusion_flags(want: bool) -> (bool, bool) {
    (want, want)
}

/// 退出全屏遮挡态时下发给媒体线程的**有序命令**（v1.5.6 / G3.5-A）。
///
/// 抽成纯函数便于单测：UI 只 `send`、绝不等待；`SetPaused(false)` 让 smtc 侧
/// `reset_for_resume()` 把**首轮**设成 `Plan::full()`（三组跨进程调用全读），
/// `Refresh` 再兜一次强制重读。顺序不许改，否则首轮可能只走分层节奏。
fn occlusion_resume_commands() -> [MediaCommand; 2] {
    [MediaCommand::SetPaused(false), MediaCommand::Refresh]
}

/// 从 `LPARAM` 里取客户区坐标（`GET_X_LPARAM` / `GET_Y_LPARAM` 的等价实现）。
fn client_xy(lp: LPARAM) -> (f32, f32) {
    let v = lp.0 as u32;
    let x = (v & 0xFFFF) as u16 as i16 as i32 as f32;
    let y = ((v >> 16) & 0xFFFF) as u16 as i16 as i32 as f32;
    (x, y)
}

/// 用系统默认浏览器打开一个固定 https 链接（关于页的仓库 / 问题 / 发布页）。
fn open_external(url: &str) {
    crate::log_info!("关于页：打开 {url}");
    let w = to_wide(url);
    // SAFETY: w 以 NUL 结尾且在本调用期间存活。
    unsafe {
        windows::Win32::UI::Shell::ShellExecuteW(
            None,
            windows::core::w!("open"),
            windows::core::PCWSTR(w.as_ptr()),
            windows::core::PCWSTR::null(),
            windows::core::PCWSTR::null(),
            windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
        );
    }
}

fn current_hinstance() -> HINSTANCE {
    // SAFETY: 纯查询；失败时返回无效句柄，CreateWindowExW 会报错并被上层记录。
    match unsafe {
        windows::Win32::System::LibraryLoader::GetModuleHandleW(windows::core::PCWSTR::null())
    } {
        Ok(h) => HINSTANCE(h.0),
        Err(_) => HINSTANCE::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::layout::TaskbarEdge;

    /// G8-①：「当前应用」= 小组件正在显示的那个会话。
    /// 拉黑一个**没在显示**的应用（例如系统当前会话命中黑名单、但小组件
    /// 正在显示另一个正常播放器）绝不该让小组件消失。
    #[test]
    fn displayed_session_hit_only_when_the_shown_app_is_blacklisted() {
        let index = MediaIndex::new(&crate::config::MediaConfig {
            enabled: true, // v1.21.0：总开关默认关，判据测试显式打开
            blacklist: vec!["cloudmusic.exe".to_string()],
            ..Default::default()
        });
        let mut playing = NowPlaying::default();
        playing.session.aumid = "Spotify.exe".to_string();
        playing.session.process_name = "spotify.exe".to_string();
        playing.state = PlaybackState::Playing;
        assert!(
            !displayed_session_hit(&index, &playing),
            "显示的 Spotify 没被拉黑 → 小组件必须保持显示"
        );

        // 显示的会话自己被拉黑 → 才回落空态
        playing.session.aumid = "NeteaseCloudMusic!App".to_string();
        playing.session.process_name = "cloudmusic.exe".to_string();
        assert!(displayed_session_hit(&index, &playing));
    }

    /// **v1.12.0**：白名单同样是「立即回落」的理由——显示的会话在名单外时，
    /// 改完配置那一拍小组件就该消失，不能等媒体线程下一轮（≤1s 的可见残留）。
    #[test]
    fn displayed_session_hit_follows_whitelist_too() {
        let index = MediaIndex::new(&crate::config::MediaConfig {
            enabled: true,
            mode: crate::config::FilterMode::Whitelist,
            whitelist: vec!["cloudmusic.exe".to_string()],
            ..Default::default()
        });
        let mut playing = NowPlaying::default();
        playing.session.aumid = "Spotify.exe".to_string();
        playing.session.process_name = "spotify.exe".to_string();
        playing.state = PlaybackState::Playing;
        assert!(
            displayed_session_hit(&index, &playing),
            "白名单非空 + 显示的 Spotify 不在名单内 → 必须立即回落空态"
        );

        playing.session.aumid = "NeteaseCloudMusic!App".to_string();
        playing.session.process_name = "cloudmusic.exe".to_string();
        assert!(!displayed_session_hit(&index, &playing), "名单内 → 继续显示");
    }

    /// **v1.12.0 接线锁**：`media.whitelist*` 必须和 `media.blacklist*` 走同一条
    /// 专属入口。漏了这条分流，写入会掉进 `apply_set` 被纵深防御拒绝——症状是
    /// 「点按钮毫无反应、连 toast 都没有」，而所有纯函数测试照样全绿。
    #[test]
    fn settings_dispatch_routes_whitelist_through_the_filter_entry() {
        let src = include_str!("app.rs");
        // **必须切片到 `Incoming::Set` 臂内**：整份文件里也包含这条测试自己写的
        // 那些字符串，全文 `contains` 会被自身满足（假绿）。
        let start = src.find("Incoming::Set { path, value } =>").expect("找不到 Set 分支");
        let end = src[start..].find("bridge::apply_set(").expect("找不到 apply_set 调用");
        let arm = &src[start..start + end];
        assert!(
            arm.contains("media.whitelist"),
            "Incoming::Set 的分流必须同时覆盖 media.whitelist*"
        );
        assert!(
            arm.contains("self.reduce_filter_set(&path, &value)"),
            "两条名单都必须走 reduce_filter_set（唯一的名单写入入口）"
        );
    }

    /// **v1.16.0 / G2 接线锁**：设置窗口主题必须同时驱动页面与原生边框。
    ///
    /// - 写入 `ui.theme` 后调用 `set_dark_mode`；
    /// - 打开设置窗口时 `dark` 来自 `config.ui.theme`，而不是系统。
    ///
    /// 少任一条：页面换了深浅、DWM 边框还是旧色（或反过来）。
    #[test]
    fn settings_window_theme_drives_both_page_and_dwm() {
        let src = include_str!("app.rs");
        // 1) Set 分支：apply_set 之后必须同步 DWM（取后续 800 字符，避免跨进下一个臂）
        let set_start = src
            .find("Incoming::Set { path, value } =>")
            .expect("找不到 Set 分支");
        let after = &src[set_start..];
        let apply = after.find("bridge::apply_set(").expect("找不到 apply_set 调用");
        let tail: String = after[apply..].chars().take(800).collect();
        assert!(
            tail.contains("set_dark_mode(self.config.ui.theme.is_dark())"),
            "ui.theme 写入后必须调用 settings.set_dark_mode(...)"
        );
        // 2) OpenSettings 臂：dark 必须来自配置
        let open_start = src
            .find(concat!("Effect::", "OpenSettings(entry) =>"))
            .expect("找不到 OpenSettings 臂");
        let rest = &src[open_start..];
        let open_end = rest
            .find("\n                }")
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        assert!(
            rest[..open_end].contains("self.config.ui.theme.is_dark()"),
            "OpenSettings 必须用 config.ui.theme 解析原生明暗"
        );
    }

    /// **v1.16.0 / G4 接线锁**：恢复默认不仅要改配置，还要把系统侧副作用补齐。
    ///
    /// 少任一条都会出现「界面写着已恢复，实际没生效」：
    /// 自启注册表、窗口主题、热键重绑、托盘语言、小组件可见性、state 回推。
    #[test]
    fn reset_section_wiring_handles_system_side_effects() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("Incoming::ResetSection(section) => self.reduce_reset_section(&section)"),
            "ResetSection 消息没有进入 reduce_reset_section"
        );
        let start = src
            .find("fn reduce_reset_section")
            .expect("找不到 reduce_reset_section");
        let end = src[start..]
            .find("\n    /// 设置页里的「动作」按钮。")
            .map(|i| start + i)
            .unwrap_or(src.len());
        let body = &src[start..end];
        for needle in [
            "autostart::set_enabled(default_autostart)",
            "self.settings.set_dark_mode(self.config.ui.theme.is_dark())",
            "Effect::RebindHotkeys",
            "Effect::RefreshTrayMenu",
            "self.settings.push(&json)",
        ] {
            assert!(body.contains(needle), "恢复默认缺少系统副作用：{needle}");
        }
        // v1.19.0 / G4b：隐藏小组件功能已删除，恢复默认不再复位任何「隐藏标记」
        assert!(
            !body.contains("dismissed"),
            "恢复默认里不该再出现 dismissed（隐藏功能已整体删除）"
        );
    }

    /// **v1.16.0 / G5 接线锁**：关于页三个固定外链必须真的有分支，
    /// 否则点了没反应（action 未命中只会 log_debug）。
    #[test]
    fn about_external_links_are_wired() {
        let src = include_str!("app.rs");
        for action in ["\"openRepo\"", "\"openIssues\"", "\"openReleases\""] {
            assert!(src.contains(action), "缺少 {action} 分支");
        }
        assert!(src.contains("https://github.com/Yi-One1/Barline/releases/latest"));
        assert!(src.contains("fn open_external(url: &str)"));
        // 预览窗口 跟着日志看操作：设置变更 / 恢复默认 / 外链都要落日志
        assert!(src.contains("设置页：设置 {path} = {value}"));
        assert!(src.contains("设置页：恢复默认分区 {section}"));
        assert!(src.contains("关于页：打开 {url}"));
    }

    /// **v1.13.0 接线锁**：`media.mode` 必须走自己的入口，且入口内四件事都在。
    ///
    /// 这四步少任何一步，症状都是"切了没反应"或"切了要等一秒"：
    /// ① 脏值丢弃（不猜）；② 幂等（同值不写盘）；③ `index.set` 同步媒体线程；
    /// ④ `sync_list_now` 立即回落（不等下一轮 tick）。
    #[test]
    fn settings_dispatch_routes_filter_mode_through_its_own_entry() {
        let src = include_str!("app.rs");
        let start = src.find("Incoming::Set { path, value } =>").expect("找不到 Set 分支");
        let end = src[start..].find("bridge::apply_set(").expect("找不到 apply_set 调用");
        let arm = &src[start..start + end];
        assert!(
            arm.contains("if path == \"media.mode\""),
            "Incoming::Set 必须把 media.mode 单独分流"
        );
        assert!(
            arm.contains("self.reduce_filter_mode(&value)"),
            "media.mode 必须走 reduce_filter_mode"
        );

        // 入口函数体：切片到下一个 `fn ` 之前
        let fstart = src.find("fn reduce_filter_mode(").expect("找不到 reduce_filter_mode");
        let rest = &src[fstart + 1..];
        let fend = rest.find("\n    fn ").expect("reduce_filter_mode 没有下一个函数");
        let body = &rest[..fend];
        for needle in [
            "FilterMode::parse(raw)",
            "if mode == self.config.media.mode",
            "self.index.set(&self.config.media)",
            "self.sync_list_now()",
            "Effect::SaveConfig",
        ] {
            assert!(body.contains(needle), "reduce_filter_mode 缺少：{needle}");
        }
        // 模式变化不改变任何会话身份 → 不该强推一轮 COM 刷新
        assert!(
            !body.contains("MediaCommand::Refresh"),
            "切模式不需要 Refresh；多推一轮 COM 只是白花时间"
        );
    }

    /// **v1.21.0（G2）接线锁**：`media.enabled` 必须走自己的入口。
    ///
    /// 掉进 apply_set 的症状是「开关拨了没反应」：配置改了、页面也重新渲染了，
    /// 但 MediaIndex 没同步，媒体线程照旧按旧值筛。这条把分流与四步收尾都锁住。
    #[test]
    fn settings_dispatch_routes_filter_enabled_through_its_own_entry() {
        let src = include_str!("app.rs");
        let start = src.find("Incoming::Set { path, value } =>").expect("找不到 Set 分支");
        let end = src[start..].find("bridge::apply_set(").expect("找不到 apply_set 调用");
        let arm = &src[start..start + end];
        assert!(
            arm.contains("if path == \"media.enabled\""),
            "Incoming::Set 必须把 media.enabled 单独分流"
        );
        assert!(
            arm.contains("self.reduce_filter_enabled(&value)"),
            "media.enabled 必须走 reduce_filter_enabled"
        );

        let fstart = src.find("fn reduce_filter_enabled(").expect("找不到 reduce_filter_enabled");
        let rest = &src[fstart + 1..];
        let fend = rest.find("\n    fn ").expect("reduce_filter_enabled 没有下一个函数");
        let body = &rest[..fend];
        for needle in [
            "self.config.media.enabled = on",
            "self.index.set(&self.config.media)",
            "self.sync_list_now()",
            "Effect::SaveConfig",
            "Effect::Media(MediaCommand::Refresh)",
        ] {
            assert!(body.contains(needle), "reduce_filter_enabled 缺少：{needle}");
        }
    }

    /// **v1.20.0（G5）接线锁**：托盘右键不许再走系统原生菜单——它必须和小组件
    /// 一样调用 `show_menu_at(..., Tray)`，共用同一份自绘菜单；「主界面 / 设置 /
    /// 退出」由 `apply_menu_command` 负责，且强制落默认页。
    #[test]
    fn tray_right_click_opens_the_shared_flyout() {
        let src = include_str!("app.rs");
        let start = src
            .find("pub fn on_tray_message(&mut self, lparam: LPARAM)")
            .expect("必须有托盘回调入口");
        let end = src[start..]
            .find("/// 第二个实例请求唤起")
            .map(|i| start + i)
            .unwrap_or(src.len());
        let body = &src[start..end];
        assert!(
            body.contains("show_menu_at") && body.contains("MenuOrigin::Tray"),
            "托盘右键必须弹共用的自绘菜单"
        );
        assert!(
            !body.contains("t.show_menu("),
            "不许回到系统原生 TrackPopupMenuEx 链路"
        );
        assert!(
            body.contains("tray_single_click_effects(&self.config)")
                && body.contains("tray_double_click_effects(&self.config)"),
            "托盘单击 / 双击必须读取各自的配置项"
        );
        assert!(
            body.contains("tray_single_click_should_defer(&self.config)")
                && body.contains("start_tray_single_click_timer"),
            "单击打开 + 双击无操作时必须延迟判定，避免双击误触"
        );
        assert!(
            !body.contains("TrayCommand::OpenSettings"),
            "托盘双击不得再强制打开设置页"
        );

        let apply = src
            .find("fn apply_menu_command(&mut self, cmd: MenuCommand)")
            .expect("必须有菜单命令执行点");
        let apply_body: String = src[apply..].chars().take(700).collect();
        assert!(
            apply_body.contains("Effect::OpenSettingsAt(SettingsEntry::Widget)"),
            "「主界面」必须强制落主界面"
        );
        assert!(
            apply_body.contains("Effect::OpenSettingsAt(SettingsEntry::Settings)"),
            "「设置」必须强制落设置页第一项"
        );
        assert!(
            src.contains("Effect::OpenSettingsAt(entry) => self.open_settings_at(entry)"),
            "OpenSettingsAt 必须在 apply 里有真实执行点"
        );
        assert!(
            !src.contains(concat!("fn toggle_", "ignore_current(")),
            "托盘「拉黑/恢复」代码必须删干净"
        );
    }

    /// **v1.20.0（G5）接线锁**：菜单不再抢鼠标捕获，所以「开着时再右键」由 App
    /// 自己处理——`show_menu_at` 必须先把旧菜单 `close_now` 掉，再按新锚点开新的；
    /// 旧菜单那条迟到的「已关闭」必须因为句柄对不上被整条丢掉。
    #[test]
    fn reopening_the_menu_closes_the_previous_one_first() {
        let src = include_str!("app.rs");
        let start = src
            .find("fn show_menu_at(&mut self, screen: (i32, i32), origin: menu::MenuOrigin)")
            .expect("必须有 show_menu_at");
        let body: String = src[start..].chars().take(1200).collect();
        assert!(
            body.contains("if self.menu_open {"),
            "菜单开着时必须走关旧开新"
        );
        assert!(
            body.contains("crate::ui::flyout::close_now(self.menu_hwnd)"),
            "关旧必须用 close_now（不跑动画，避免和新的入场叠在一起）"
        );
        assert!(
            !body.contains("if self.menu_open {\n            return;"),
            "不许像旧版那样把第二次右键直接忽略"
        );

        let done = src
            .find("fn on_menu_done(&mut self, wparam: WPARAM, lparam: LPARAM)")
            .expect("必须有 on_menu_done");
        let done_body: String = src[done..].chars().take(600).collect();
        assert!(
            done_body.contains("if hwnd != self.menu_hwnd"),
            "迟到的旧菜单「已关闭」必须按句柄过滤掉"
        );
        assert!(
            done_body.contains("menu_open = false"),
            "关闭必须复位 menu_open"
        );

        // 捕获是这两个真机问题（任务栏失灵 / 进程退出）的同一个根因，直接钉死。
        let flyout = include_str!("ui/flyout.rs");
        let head = &flyout[..flyout.find("#[cfg(test)]").expect("必须有测试模块")];
        let code: String = head
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !code.contains("SetCapture"),
            "菜单绝不能再抢鼠标捕获：会把整机鼠标都交给菜单窗口"
        );
    }


    #[test]
    fn widget_menu_runs_from_the_posted_message() {
        let src = include_str!("app.rs");
        let start = src.find("wam::WM_RBUTTONUP =>").expect("必须有右键分支");
        let end = src[start..]
            .find("WM_BARLINE_MENU =>")
            .map(|i| start + i)
            .expect("必须有 WM_BARLINE_MENU 分支");
        let body = &src[start..end];
        assert!(body.contains("PostMessageW"), "右键必须投递菜单消息");
        assert!(body.contains("WM_BARLINE_MENU"), "右键必须用 WM_BARLINE_MENU");
        assert!(
            !body.contains("show_menu_at"),
            "右键处理里不许同步弹菜单（会卡住 Explorer 的 SendMessage）"
        );
    }

    /// **v1.20.0（G4）接线锁**：非模态菜单的选中结果必须从 `WM_BARLINE_MENU_DONE`
    /// 回来，不能靠 `menu::show` 的返回值（那就又变成模态循环了）。
    #[test]
    fn menu_result_returns_as_a_message() {
        let src = include_str!("app.rs");
        assert!(
            src.contains("WM_BARLINE_MENU_DONE =>"),
            "必须处理菜单关闭消息"
        );
        let start = src
            .find("fn on_menu_done(&mut self, wparam: WPARAM)")
            .expect("必须有 on_menu_done");
        let body: String = src[start..].chars().take(600).collect();
        assert!(body.contains("menu_open = false"), "关闭必须复位 menu_open");
        assert!(
            body.contains("MenuCommand::from_id"),
            "必须把 wparam 还原成命令"
        );

        let open_start = src
            .find("fn show_menu_at(&mut self, screen: (i32, i32), origin: menu::MenuOrigin)")
            .expect("必须有 show_menu_at");
        let open_body: String = src[open_start..].chars().take(2600).collect();
        assert!(
            open_body.contains("menu::open("),
            "菜单必须走非模态 menu::open"
        );
        assert!(
            !open_body.contains("menu::show("),
            "不许回到阻塞式 menu::show"
        );
    }

    /// **v1.20.0（G3/G4）接线锁**：小组件菜单的「主界面 / 设置」必须走强制切页；
    /// 4 个背景项与「关于」的代码必须删干净。
    #[test]
    fn widget_menu_commands_open_forced_pages() {
        let src = include_str!("app.rs");
        let start = src
            .find("fn apply_menu_command(&mut self, cmd: MenuCommand)")
            .expect("必须处理小组件右键菜单");
        let body: String = src[start..].chars().take(1400).collect();
        assert!(
            body.contains("MenuCommand::OpenMain"),
            "小组件菜单必须处理「主界面」"
        );
        assert!(
            body.contains("Effect::OpenSettingsAt(SettingsEntry::Widget)"),
            "「主界面」必须强制落主界面"
        );
        assert!(
            body.contains("Effect::OpenSettingsAt(SettingsEntry::Settings)"),
            "「设置」必须强制落设置页第一项"
        );
        assert!(
            !body.contains(concat!("MenuCommand::Show", "About")),
            "「关于」入口必须删干净"
        );
        assert!(
            !body.contains(concat!("bg_", "target(")),
            "背景项分派必须删干净"
        );
    }

    /// 没有会话（空态）时不许把「空身份」误判成命中黑名单。
    #[test]
    fn displayed_session_hit_is_false_without_a_session() {
        let index = MediaIndex::new(&crate::config::MediaConfig {
            blacklist: vec!["cloudmusic.exe".to_string()],
            ..Default::default()
        });
        assert!(!displayed_session_hit(&index, &NowPlaying::default()));
        // 空黑名单下任何身份都不命中
        let empty = MediaIndex::new(&crate::config::MediaConfig::default());
        let mut playing = NowPlaying::default();
        playing.session.aumid = "NeteaseCloudMusic!App".to_string();
        playing.session.process_name = "cloudmusic.exe".to_string();
        assert!(!displayed_session_hit(&empty, &playing));
    }

    /// **左键双击小组件**默认打开软件界面，首次落主界面。
    ///
    /// 断言"恰好"一个 `Effect::OpenSettings(Widget)`：多一个 `Redraw` 之类的
    /// 副作用都算偏离。
    #[test]
    fn widget_double_click_opens_app_by_default() {
        let cfg = Config::default();
        let effects = double_click_effects(&cfg);
        assert!(
            matches!(
                effects.as_slice(),
                [Effect::OpenSettings(SettingsEntry::Widget)]
            ),
            "默认配置下小组件双击必须恰好产生 OpenSettings(Widget)：{effects:?}"
        );
    }

    /// **点击行为真值表**：托盘双击与小组件双击都只有两档。
    ///
    /// `None` → 零动作；`OpenApp` → `SettingsEntry::Widget`（首次落主界面，
    /// 进程内恢复 `last_section`）。
    #[test]
    fn click_action_truth_table_for_tray_and_widget() {
        use crate::config::ClickAction as C;
        for action in [C::None, C::OpenApp] {
            let mut cfg = Config::default();
            cfg.general.widget_double_click = action;
            cfg.general.tray_double_click = action;
            let effects = double_click_effects(&cfg);
            let tray = tray_double_click_effects(&cfg);
            if action == C::None {
                assert!(effects.is_empty(), "小组件双击 none 必须零动作：{effects:?}");
                assert!(tray.is_empty(), "托盘双击 none 必须零动作：{tray:?}");
            } else {
                for (name, effects) in [("小组件", effects), ("托盘", tray)] {
                    assert!(
                        matches!(
                            effects.as_slice(),
                            [Effect::OpenSettings(SettingsEntry::Widget)]
                        ),
                        "{name}双击 open_app 必须产生 OpenSettings(Widget)：{effects:?}"
                    );
                }
            }
        }
    }

    /// 托盘单击默认无操作；只有「单击打开 + 双击无操作」才需要延迟判定。
    #[test]
    fn tray_single_click_defaults_off_and_defers_only_when_needed() {
        use crate::config::ClickAction as C;
        let mut cfg = Config::default();
        assert_eq!(cfg.general.tray_single_click, C::None);
        assert!(!tray_single_click_should_defer(&cfg));

        cfg.general.tray_single_click = C::OpenApp;
        cfg.general.tray_double_click = C::OpenApp;
        assert!(
            !tray_single_click_should_defer(&cfg),
            "双击也会打开时无须延迟单击"
        );

        cfg.general.tray_double_click = C::None;
        assert!(
            tray_single_click_should_defer(&cfg),
            "双击无操作时必须等双击时限，避免双击误触单击"
        );
        assert!(matches!(
            tray_single_click_effects(&cfg).as_slice(),
            [Effect::OpenSettings(SettingsEntry::Widget)]
        ));
    }

    /// **G8-③ 接线静态断言**：`reduce_input` 的 `DoubleClickBlank` 臂**必须**
    /// 经 `double_click_effects(&self.config)` 派发。
    ///
    /// 为什么必须有这条（v1.9.2「测试全绿但功能没做」同款陷阱）：主理人 RV 实测——
    /// 把该臂改成 `Vec::new()` 后，633 条测试**仍然全绿**：`double_click_effects()`
    /// 沦为死码（本 crate 无 `deny(dead_code)`，编译器不报），它自己的两条单测
    /// 照常通过，而功能静默失效。单测锁的是"决策函数对不对"，这条锁的是
    /// "**接线**还在不在"。
    ///
    /// 做法照搬 `smtc.rs` 的 `tick_wires_state_jump_into_snapshot_inputs`：
    /// 读自身源码 → 锚定 `fn reduce_input` → 圈定函数体 → 定位目标臂。
    /// 两个负向断言防两种绕法：
    /// ① 臂内**不得**直接构造 `Effect::OpenSettings`（绕过开关，开关会静默失效）；
    /// ② 臂内**不得**先 `return Vec::new()` 再留死调用（写死零动作）。
    ///
    /// 鉴别力（已实测）：把该臂整个改成 `Vec::new()` → 本断言红。
    #[test]
    fn reduce_input_wires_blank_double_click_through_the_toggle() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app.rs"
        ))
        .expect("必须能读到 app.rs 自身源码");
        let start = src
            .find("    fn reduce_input(&mut self, input: WidgetInput) -> Vec<Effect> {")
            .expect("reduce_input 函数必须存在");
        let rest = &src[start..];
        // 方法体语句在 8+ 空格缩进，第一个 4 空格缩进的 `}` 就是 reduce_input
        // 的收尾（与 tick_wires... 同一启发式，已人工核对函数体内无 4 空格 `}`）。
        let end = rest
            .find("\n    }\n")
            .map(|i| i + "\n    }\n".len())
            .unwrap_or(rest.len());
        let body = &rest[..end];

        let arm_start = body
            .find(concat!("WidgetInput::", "DoubleClickBlank =>"))
            .unwrap_or_else(|| panic!("reduce_input 必须处理 DoubleClickBlank（G8-③ 接线被拆了）"));
        // 臂体到第一个 12 空格缩进的 `}` 为止（臂内更深的块都是 16+ 缩进）
        let arm_close = body[arm_start..]
            .find("\n            }")
            .map(|i| arm_start + i)
            .unwrap_or(body.len());
        let arm = &body[arm_start..arm_close];

        assert!(
            arm.contains(concat!("double_click_", "effects(&self.config)")),
            "DoubleClickBlank 臂必须经 double_click_effects(&self.config) 派发，\
             否则开关与设置打开的决策被绕过"
        );
        assert!(
            !arm.contains("Effect::OpenSettings"),
            "DoubleClickBlank 臂不得直接构造 Effect::OpenSettings（必须让开关说了算）"
        );
        assert!(
            !arm.contains("return Vec::new()"),
            "DoubleClickBlank 臂不得写死零动作（开关关掉的零动作由 double_click_effects 决定）"
        );
    }

    /// **QA（G8-③ 独立验证补测）**：`Effect::OpenSettings` 必须在 `App::apply`
    /// 里有**真实执行点**，且通往 `SettingsService::open`。
    ///
    /// 为什么需要这条：`reduce_input_wires_blank_double_click_through_the_toggle`
    /// 只锁到「reduce_input 发出 Effect」为止——若有人把 `apply` 的
    /// `OpenSettings` 臂改成 no-op，reduce_input 照常发 Effect、633 条测试
    /// **照常全绿**，而双击空白静默失效（与 v1.9.2「功能没做」同款陷阱）。
    /// 既有用例没有一条锁「Effect → 执行」这最后一环；本条补上后，链路
    /// reduce_input → double_click_effects → Effect::OpenSettings → apply →
    /// `SettingsService::open`（复用分支由
    /// `settings::tests::second_open_reuses_the_existing_window` 盯）全部闭合。
    ///
    /// 做法：锚定 `pub fn apply(&mut self, effects: Vec<Effect>)`，在其函数体
    /// 内（首个 8 空格缩进 `}` 之前）定位 `OpenSettings` 臂，断言它调用
    /// `self.settings.open(`。`apply` 在文件前部、tests 模块在末尾，所以
    /// 锚点之后的首个命中必是生产代码。
    ///
    /// 鉴别力（QA 实测）：把 `Effect::OpenSettings` 臂整个删掉 / 改成空块 →
    /// 本用例红；`apply` 里换成别的（比如只打日志不 open）→ 本用例红。
    #[test]
    fn open_settings_effect_is_executed_in_apply() {
        let src = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src/app.rs"
        ))
        .expect("必须能读到 app.rs 自身源码");
        let start = src
            .find("    pub fn apply(&mut self, effects: Vec<Effect>) {")
            .expect("App::apply 必须存在");
        let rest = &src[start..];
        let end = rest
            .find("\n    }\n")
            .map(|i| i + "\n    }\n".len())
            .unwrap_or(rest.len());
        let body = &rest[..end];

        let arm_start = body
            .find(concat!("Effect::", "OpenSettings(entry) =>"))
            .unwrap_or_else(|| {
                panic!("App::apply 必须处理 Effect::OpenSettings（执行点被拆了）")
            });
        // 臂体到第一个 16 空格缩进的 `}` 为止（臂内更深的块都是 20+ 缩进）
        let arm_close = body[arm_start..]
            .find("\n                }")
            .map(|i| arm_start + i)
            .unwrap_or(body.len());
        let arm = &body[arm_start..arm_close];

        assert!(
            arm.contains(concat!("self.settings.", "open(")),
            "Effect::OpenSettings 必须通往 SettingsService::open，\
             否则双击空白（以及托盘「设置」）会静默失效"
        );
    }

    /// v1.14.0：形态选择真值表——`NoSession` 一律图标态，其余状态绝不进图标态。
    #[test]
    fn form_for_truth_table() {
        use crate::render::layout::TaskbarEdge;
        // 无会话：不论任务栏朝向、不论歌词开关，都是图标态
        for edge in [
            TaskbarEdge::Bottom,
            TaskbarEdge::Top,
            TaskbarEdge::Left,
            TaskbarEdge::Right,
        ] {
            for lyrics in [false, true] {
                assert_eq!(
                    form_for(PlaybackState::NoSession, edge, lyrics),
                    WidgetForm::Icon,
                    "无会话必须是图标态：edge={edge:?} lyrics={lyrics}"
                );
            }
        }
        // 暂停 / 播放：横向非图标态，按歌词开关切紧凑 / 歌词形态
        for state in [PlaybackState::Paused, PlaybackState::Playing] {
            assert_eq!(
                form_for(state, TaskbarEdge::Bottom, false),
                WidgetForm::Compact,
                "{state:?} 不该进图标态"
            );
            assert_eq!(
                form_for(state, TaskbarEdge::Bottom, true),
                WidgetForm::Lyric
            );
            // 竖排任务栏一律降级紧凑态（内容旋转未实现）
            assert_eq!(
                form_for(state, TaskbarEdge::Left, true),
                WidgetForm::Compact
            );
        }
        // WASAPI 兜底态：没有歌名与歌词，无论歌词开关 / 任务栏朝向都固定紧凑态
        for edge in [
            TaskbarEdge::Bottom,
            TaskbarEdge::Top,
            TaskbarEdge::Left,
            TaskbarEdge::Right,
        ] {
            for lyrics in [false, true] {
                for state in [PlaybackState::Fallback, PlaybackState::FallbackPaused] {
                assert_eq!(
                    form_for(state, edge, lyrics),
                    WidgetForm::Compact,
                    "兜底态（含暂停态）固定紧凑形态：state={state:?} edge={edge:?} lyrics={lyrics}"
                );
            }
            }
        }
    }

    /// 兜底态的 `track_id` 恒 0：Even 与上一首曲目 id 不同，也不触发换歌语义
    /// （不请求歌词、不做歌词过场）；切回普通歌曲才恢复换歌判定。
    #[test]
    fn fallback_track_change_never_requests_lyrics() {
        let mut np = NowPlaying::default();
        np.state = PlaybackState::Fallback;
        np.track_id = 0;
        assert!(!now_playing_track_changed(12345, &np), "进入兜底不算换歌");
        assert!(!now_playing_track_changed(0, &np), "兜底之间切换不算换歌");
        np.state = PlaybackState::FallbackPaused;
        assert!(!now_playing_track_changed(12345, &np), "兜底暂停态也不算换歌");
        np.state = PlaybackState::Playing;
        np.track_id = 777;
        assert!(now_playing_track_changed(0, &np), "兜底 → 歌曲算换歌");
        assert!(!now_playing_track_changed(777, &np));
    }

    /// 兜底态只有置灰的播控 / 进度输入被拦；封面点击、滚轮、双击、歌词开关照常。
    #[test]
    fn fallback_blocks_control_and_seek_inputs_only() {
        for blocked in [
            WidgetInput::ClickPlayPause,
            WidgetInput::ClickPrev,
            WidgetInput::ClickNext,
            WidgetInput::SeekBegin,
            WidgetInput::SeekPreview(0.5),
            WidgetInput::SeekCommit(0.5),
        ] {
            assert!(fallback_blocks_input(blocked), "{blocked:?} 在兜底态必须拦截");
        }
        for allowed in [
            WidgetInput::ClickCover,
            WidgetInput::Wheel { delta: 1 },
            WidgetInput::DoubleClickBlank,
            WidgetInput::ToggleLyricsFromMenu,
            WidgetInput::HoverEnter,
            WidgetInput::HoverLeave,
            WidgetInput::SeekCancel,
        ] {
            assert!(!fallback_blocks_input(allowed), "{allowed:?} 不应被兜底态拦截");
        }
    }

    /// 接线锁：reduce 的 NowPlaying 分支必须清空兜底态歌词且不走歌词请求；
    /// reduce_input 必须真的调用 fallback_blocks_input。
    #[test]
    fn fallback_ui_wiring_is_locked() {
        let src = include_str!("app.rs");
        let start = src.find("AppEvent::NowPlaying(np) =>").expect("缺 NowPlaying 分支");
        let end = src[start..]
            .find("AppEvent::SessionCleared =>")
            .expect("缺 SessionCleared 分支");
        let arm = &src[start..start + end];
        assert!(arm.contains("now_playing_track_changed("), "必须用兜底感知的换歌判定");
        assert!(arm.contains("self.state.lyrics = LyricView::default()"), "兜底态必须清空旧歌词");

        let rstart = src.find("fn reduce_input(").expect("缺 reduce_input");
        let rest = &src[rstart + 1..];
        let rend = rest.find("\n    fn ").expect("reduce_input 没有下一个函数");
        assert!(
            rest[..rend].contains("fallback_blocks_input(input)"),
            "reduce_input 必须在兜底态拦截置灰播控/进度输入"
        );
        assert!(
            rest[..rend].contains(".is_fallback()"),
            "兜底播放态与兜底暂停态都必须拦截置灰输入"
        );
    }

    /// v1.14.0 接线锁：`relayout_with` 必须经 `form_for` 决定形态。
    ///
    /// 这条是**源码静态断言**：把 `form_for(...)` 换回手写 if 链、或把 `NoSession`
    /// 分支删掉，图标态就会静默消失（而所有纯函数单测仍全绿）。
    #[test]
    fn relayout_wires_the_form_through_form_for() {
        let src = include_str!("app.rs");
        let at = src
            .find("fn relayout_with(")
            .expect("relayout_with 必须存在");
        let body = &src[at..];
        let end = body.find("\n    pub fn ").unwrap_or(body.len().min(6000));
        let body = &body[..end];
        assert!(
            body.contains("form_for("),
            "relayout_with 必须通过 form_for 选形态，否则图标态不会生效"
        );
        assert!(
            !body.contains("WidgetForm::from_lyric_enabled("),
            "relayout_with 里不许再直接调 from_lyric_enabled（绕过了图标态判定）"
        );
    }

    /// v1.14.0：没有媒体会话时**不再隐藏**，改为显示双音符图标态（用户拍板）。
    ///
    /// v1.19.0 / G4b：隐藏小组件功能已整体删除，常人可见性只受「任务栏自动收起」影响。
    #[test]
    fn no_session_shows_the_icon_instead_of_hiding() {
        let s = AppState::default();
        assert_eq!(s.playing.state, PlaybackState::NoSession);
        assert!(s.compute_visible(), "无会话时必须显示图标态，而不是隐藏");
    }

    /// 小组件常显：只有任务栏自身收起才能让它不可见。
    #[test]
    fn playing_is_visible_unless_taskbar_collapsed() {
        let mut s = AppState::default();
        s.playing.state = PlaybackState::Playing;
        assert!(s.compute_visible());

        s.taskbar_collapsed = true;
        assert!(!s.compute_visible());
    }

    #[test]
    fn paused_stays_visible() {
        let mut s = AppState::default();
        s.playing.state = PlaybackState::Paused;
        assert!(s.compute_visible(), "暂停必须保持显示（PRD P0-02）");
    }

    #[test]
    fn optimistic_overrides_playback_state() {
        let mut s = AppState::default();
        s.playing.state = PlaybackState::Paused;
        assert_eq!(s.effective_state(), PlaybackState::Paused);

        s.optimistic = Some(OptimisticOverride {
            kind: OptimisticKind::Playing,
            until_ms: u64::MAX,
        });
        assert_eq!(s.effective_state(), PlaybackState::Playing);
    }

    #[test]
    fn layout_rects_are_sane() {
        // v1.8.1（G6）：`layout::compute` / `compute_ex` 两个「只服务单测」的包装层已删除，
        // 全仓（含测试）统一走正式路径 `compute_full`——这里显式传「文本宽 0 + 形态默认
        // 信息区最小宽」，即原 `compute(...)` 的等价入参。
        let l = layout::compute_full(
            TaskbarEdge::Bottom,
            WidgetForm::Compact,
            1.0,
            48,
            0.0,
            0.0,
            WidgetForm::Compact.lyric_w(),
        );
        assert_eq!(l.width, 200);
        assert_eq!(l.height, 48);
        assert!(l.title.x > l.cover.right());
        assert_eq!(crate::render::layout::RectF::EMPTY.w, 0.0);
    }

    #[test]
    fn client_coords_decode_signed() {
        // x = 100, y = 40
        let lp = LPARAM(((40u32 << 16) | 100u32) as isize);
        assert_eq!(client_xy(lp), (100.0, 40.0));
        // 负坐标（拖出窗口左边界）
        let lp = LPARAM(((-5i32 as u32 & 0xFFFF) | ((-3i32 as u32 & 0xFFFF) << 16)) as isize);
        assert_eq!(client_xy(lp), (-5.0, -3.0));
    }

    #[test]
    fn progress_fraction_uses_preview_while_seeking() {
        use crate::media::Track;
        let mut s = AppState::default();
        s.playing.track = Some(Track {
            title: String::from("t"),
            duration_ms: 100_000,
            ..Default::default()
        });
        s.playing.state = PlaybackState::Paused;
        s.playing.position_ms = 10_000;
        assert!((s.progress_fraction() - 0.1).abs() < 1e-4);

        s.hover = HoverState::Seeking;
        s.seek_preview_ms = 50_000;
        assert!((s.progress_fraction() - 0.5).abs() < 1e-4);
    }

    #[test]
    fn progress_fraction_is_zero_without_duration() {
        let s = AppState::default();
        assert_eq!(s.progress_fraction(), 0.0);
    }

    /// **v2.2.0**：音量提示改成独立胶囊后，进度条**永远**是歌曲进度——
    /// 滚轮调音量不许再让横条跳成音量值（旧契约 `progress_fraction` 的
    /// 第一个分支就是干这个的，已删除）。
    #[test]
    fn progress_fraction_is_never_borrowed_by_volume_hud() {
        use crate::media::Track;
        let mut s = AppState::default();
        s.playing.track = Some(Track {
            title: String::from("t"),
            duration_ms: 100_000,
            ..Default::default()
        });
        s.playing.state = PlaybackState::Paused;
        s.playing.position_ms = 10_000;
        s.seek_preview_ms = 50_000;
        s.hover = HoverState::VolumeHud;
        s.volume_hud = 0.42;
        assert!(
            (s.progress_fraction() - 0.10).abs() < 1e-4,
            "音量 HUD 态下横条必须仍是歌曲进度（10%），不能变成音量值"
        );

        // 播放器不报时长（网易云）时，进度条隐藏，比例恒 0
        s.playing.track = None;
        assert_eq!(s.progress_fraction(), 0.0);
    }

    /// **v1.11.0 / D-6 接线锁**：渲染层只许向唯一出处取比例，不许再内联一份公式。
    ///
    /// 纯函数测试抓不住「有人又在 painter 里抄一遍」——两份副本会各自演化，
    /// 结果就是测试全绿、屏幕画错。这里直接读渲染层源码钉住。
    ///
    /// **断言必须切片到 `draw_progress` 函数体**（QA 实测教训）：第一版是在整份
    /// `painter.rs` 上做子串匹配，而 `draw_seek_bubble` 也调 `state.progress_fraction()`，
    /// 于是把 `draw_progress` 里的调用改成写死 `0.5`（进度条永远半满）测试照样绿。
    #[test]
    fn progress_bar_frac_comes_from_the_single_source() {
        let src = include_str!("render/painter.rs");
        let start = src
            .find("fn draw_progress(")
            .expect("draw_progress 必须存在");
        let rest = &src[start..];
        let end = rest[1..]
            .find("\nfn ")
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        let body = &rest[..end];

        assert!(
            body.contains("state.progress_fraction()"),
            "draw_progress 必须调用 AppState::progress_fraction()"
        );
        assert!(
            !body.contains("seek_preview_ms as f32 /"),
            "draw_progress 不得再内联拖动预览公式（D-6 已合并到 app.rs）"
        );
        assert!(
            !body.contains("volume_hud.clamp"),
            "音量优先分支只许存在于 AppState::progress_fraction"
        );
    }

    /// **接线锁**：同一首歌里封面被播放器晚一步换掉时（track_id 不变），
    /// 帧指纹与渲染位图缓存都必须按封面内容指纹区分，否则新封面会被去重吞掉。
    #[test]
    fn cover_fingerprint_is_in_frame_hash_and_render_cache_key() {
        let app_src = include_str!("app.rs");
        let start = app_src
            .find("fn frame_hash(&self)")
            .expect("frame_hash 必须存在");
        let rest = &app_src[start..];
        let end = rest[1..]
            .find("\n    fn ")
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        let body = &rest[..end];
        assert!(
            body.contains("c.fingerprint.hash(&mut h)"),
            "frame_hash 必须把封面指纹算进去，不能只算 cover.is_some()"
        );
        let painter = include_str!("render/painter.rs");
        assert!(
            painter.contains("covers.get(&rt_clone, &wic, slot, cover.fingerprint, cover)"),
            "封面位图缓存必须按 cover.fingerprint 取，不能按 track_id 取"
        );
    }

    /// **v1.12.0 / G1b**：分区清单必须与设置页 DOM 一一对应。
    ///
    /// 这条同时守住两件事：① G1 那次空白页事故（Rust 传的分区名不是真实 DOM id）；
    /// ② 以后加分区时改了 HTML 却忘了改 `SETTINGS_SECTIONS`（或反之）——
    /// 前者会让 `navEntered` 上报被丢弃、关窗再开丢失分区；后者会让初始分区指空。
    #[test]
    fn settings_sections_all_exist_in_dom() {
        let html = include_str!("../assets/ui/index.html");
        for section in SETTINGS_SECTIONS {
            assert!(
                html.contains(&format!("id=\"{section}\"")),
                "index.html 里没有 id=\"{section}\" 的 <section>"
            );
            assert!(
                html.contains(&format!("data-group=\"{section}\"")),
                "index.html 里没有 data-group=\"{section}\" 的导航按钮"
            );
        }
        assert!(
            SETTINGS_SECTIONS.contains(&SETTINGS_FIRST_SECTION),
            "设置页默认分区 {SETTINGS_FIRST_SECTION:?} 不在分区清单里"
        );
    }

    /// **v1.12.0 / G1b**：脏分区名必须被拒绝。
    ///
    /// `last_section` 存的是「下次打开时的初始分区」，一旦存进脏值，下次开窗就会
    /// 拿它去 `activateNav()`，最坏情况是空白内容区（正是 G1 的现象）。
    /// 所以只接受清单内的值，其余一律丢弃。
    #[test]
    fn accept_section_rejects_dirty_values() {
        assert_eq!(accept_section("group-lyrics"), Some("group-lyrics"));
        assert_eq!(accept_section("group-about"), Some("group-about"));
        for bad in ["", "blacklist", "group-unknown", "group-lyrics ", "GROUP-LYRICS"] {
            assert_eq!(accept_section(bad), None, "{bad:?} 必须被拒绝");
        }
    }

    /// **v1.12.0 / G1b 接线锁**：写入侧与读取侧都必须真的接上。
    ///
    /// 只测 `accept_section()` 这种纯函数抓不到「记了但没用」——例如有人在
    /// `OpenSettings` 里图省事直接写 `FIRST_SECTION`，功能就悄悄退化成「每次都第一页」，
    /// 而所有单元测试依然全绿。所以这里读源码钉住两句话。
    #[test]
    fn last_section_is_written_and_read_back() {
        let src = include_str!("app.rs");

        // ① 前端上报 → 写进 last_section
        let w = src
            .find("if let Some(group) = action.strip_prefix(\"navEntered:\")")
            .expect("必须处理 navEntered 上报");
        let wbody = &src[w..(w + 500).min(src.len())];
        assert!(
            wbody.contains("self.last_section = Some(section)"),
            "分区上报必须落进 last_section，否则关窗再开恢复不了"
        );

        // ② 打开设置 → 读 last_section，缺省按入口取默认落点
        let o = src
            .find("Effect::OpenSettings(entry) =>")
            .expect("必须有打开设置分支");
        let rest = &src[o..];
        let end = rest
            .find("self.settings.open(")
            .expect("分支里必须真的开窗");
        let obody = &rest[..end];
        assert!(
            obody.contains("self.last_section.unwrap_or(default_section)"),
            "打开设置必须优先用 last_section，缺省才按入口取默认落点"
        );
        assert!(
            obody.contains("SettingsEntry::Widget => MAIN_FIRST_SECTION")
                && obody.contains("SettingsEntry::Settings => SETTINGS_FIRST_SECTION"),
            "双击小组件必须落主界面、显式「设置」必须落设置页第一项"
        );
    }

    /// **v1.19.0 / G1 需求 1**：两个默认落点常量与 HTML 首帧必须一致。
    ///
    /// 「启动后第一次双击打开主界面」是三处联动的结果：双击入口 → `Widget` →
    /// `MAIN_FIRST_SECTION`；以及 HTML 首帧 `section.active`（页面还没收到 state
    /// 时的第一眼）也必须是同一个分区。少一处就会出现「首帧闪一下设置页」。
    #[test]
    fn first_open_lands_on_main_page_and_defaults_exist() {
        assert!(
            SETTINGS_SECTIONS.contains(&MAIN_FIRST_SECTION),
            "主界面默认分区 {MAIN_FIRST_SECTION:?} 不在分区清单里"
        );
        assert!(
            SETTINGS_SECTIONS.contains(&SETTINGS_FIRST_SECTION),
            "设置页默认分区 {SETTINGS_FIRST_SECTION:?} 不在分区清单里"
        );
        let html = include_str!("../assets/ui/index.html");
        assert!(
            html.contains(&format!("<section id=\"{MAIN_FIRST_SECTION}\" class=\"active\">")),
            "HTML 首帧激活分区必须是 {MAIN_FIRST_SECTION}（双击后看到的就是主界面）"
        );
        assert!(
            !html.contains(&format!("<section id=\"{SETTINGS_FIRST_SECTION}\" class=\"active\">")),
            "设置页默认分区不得是 HTML 首帧激活分区"
        );
    }

    /// **G1 接线锁**：自绘标题栏的三个按钮必须在 `run_settings_action` 里有分支。
    ///
    /// 这类动作一旦漏接，点击就是「静默消失」——页面上看不出异常，
    /// 只有用户发现最小化/关闭没反应。needle 用 `concat!` 拆开，防自喂。
    #[test]
    fn settings_window_controls_are_wired() {
        let src = include_str!("app.rs");
        for needle in [
            concat!("\"windowMini", "mize\""),
            concat!("\"windowMaximize", "Toggle\""),
            concat!("\"windowDrag", "Start\""),
            concat!("\"windowResize", "Start:\""),
            concat!("\"window", "Close\""),
        ] {
            assert!(src.contains(needle), "设置页窗口控制缺少分支：{needle}");
        }
        let at = src
            .find("fn run_settings_action(")
            .expect("找不到 run_settings_action");
        let body = &src[at..(at + 1600).min(src.len())];
        assert!(
            body.contains("self.settings.minimize()")
                && body.contains("self.settings.toggle_maximize()")
                && body.contains("self.settings.begin_drag()")
                && body.contains("self.settings.begin_resize(edge)"),
            "窗口控制动作必须真的调到 SettingsService 的入口"
        );
    }

    // ======================================= v1.19.0（G4b）小组件常显（隐藏功能已删除）
    //
    // `sync_visibility` 是 `App` 的方法（依赖 HWND、托盘、渲染器），单测构造不了；
    // 这里只覆盖它依赖的纯数据前提（`compute_visible` 的真值表）。

    /// 默认状态：可见性还没算过（`visible=false`），但门控本身不拦人。
    ///
    /// 旧版这里还断言 `dismissed/user_hidden` 两个隐藏标记为 `false`——
    /// v1.19.0 / G4b 连字段一起删掉了，所以只剩「门控基线」和「字段确已消失」两条。
    #[test]
    fn default_state_has_no_hidden_flags() {
        let s = AppState::default();
        assert!(s.compute_visible(), "默认（任务栏未收起）必须可见");
        assert!(!s.visible, "首帧未 sync 前 visible 默认 false");

        // 断言「字段确已删除」——字符串拆开拼接，免得本条测试自己匹配到自己
        let src = include_str!("app.rs");
        let dead = [
            ["pub ", "user_hidden"].concat(),
            ["pub ", "dismissed"].concat(),
        ];
        for needle in dead {
            assert!(
                !src.contains(&needle),
                "隐藏字段必须彻底删除（用户裁决：不存在隐藏小组件的需求）：{needle}"
            );
        }
    }

    /// 可见性真值表：**只有**任务栏自动收起能让小组件不可见。
    #[test]
    fn visibility_truth_table_is_collapsed_only() {
        for collapsed in [false, true] {
            for state in [
                PlaybackState::Playing,
                PlaybackState::Paused,
                PlaybackState::NoSession,
            ] {
                let mut s = AppState::default();
                s.playing.state = state;
                s.taskbar_collapsed = collapsed;
                assert_eq!(
                    s.compute_visible(),
                    !collapsed,
                    "collapsed={collapsed} state={state:?}"
                );
            }
        }
    }

    /// **Bug 1 回归**：按下 / 抬起本身不产生 `WidgetInput`，但必须补一帧重绘。
    ///
    /// 真值表钉死 [`interaction_needs_redraw`] 的五格：
    /// ① 悬停不变、只有 `pressed` 由 `None` → `Some`（**本 Bug 的核心格**）；
    /// ② 松手 `Some` → `None`（否则按下态残留到下一次无关重绘）；
    /// ③ 两者都不变 → `false`（空闲态绝不每帧重绘，否则白烧 CPU）；
    /// ④ `hover_target` 变化 → `true`（v1.5.0 既有行为不回退）；
    /// ⑤ 三 target（Prev / Toggle / Next）逐个重跑 ①。
    #[test]
    fn pressed_change_requests_redraw() {
        let targets = [HitTarget::Prev, HitTarget::Toggle, HitTarget::Next];

        // ① 核心格：悬停目标保持不变，只有按下目标出现
        for &t in &targets {
            let st = AppState {
                hover_target: Some(t),
                pressed: Some(t),
                ..Default::default()
            };
            assert!(
                interaction_needs_redraw(Some(t), None, &st),
                "{t:?}：悬停不变、按下出现必须补一帧（Bug 1 核心格）"
            );
        }

        // ② 松手：`Some` → `None` 也必须有帧
        for &t in &targets {
            let st = AppState {
                hover_target: Some(t),
                ..Default::default()
            };
            assert!(
                interaction_needs_redraw(Some(t), Some(t), &st),
                "{t:?}：松手必须补一帧，否则按下态残留"
            );
        }

        // ③ 两者都不变 → 不重绘（空闲态不得每帧重绘）
        let st = AppState {
            hover_target: Some(HitTarget::Toggle),
            pressed: Some(HitTarget::Toggle),
            ..Default::default()
        };
        assert!(
            !interaction_needs_redraw(Some(HitTarget::Toggle), Some(HitTarget::Toggle), &st),
            "交互态未变时不得重绘（影响空闲 CPU）"
        );
        // 全无态同样不重绘
        let idle = AppState::default();
        assert!(
            !interaction_needs_redraw(None, None, &idle),
            "全无态不得重绘"
        );

        // ④ 悬停目标变化 → 必须重绘（v1.5.0 行为不回退）
        assert!(
            interaction_needs_redraw(None, None, &st),
            "悬停目标由 None → Some 必须重绘"
        );
        let back = AppState::default();
        assert!(
            interaction_needs_redraw(Some(HitTarget::Next), None, &back),
            "悬停目标由 Some → None 必须重绘"
        );
        // 悬停目标换格也重绘
        let swapped = AppState {
            hover_target: Some(HitTarget::Prev),
            ..Default::default()
        };
        assert!(
            interaction_needs_redraw(Some(HitTarget::Next), None, &swapped),
            "悬停目标换格必须重绘"
        );

        // ⑤ 独立交叉：按下与悬停指向不同 target 时同样要重绘
        let cross = AppState {
            hover_target: Some(HitTarget::Prev),
            pressed: Some(HitTarget::Toggle),
            ..Default::default()
        };
        assert!(
            interaction_needs_redraw(Some(HitTarget::Prev), None, &cross),
            "按下目标与悬停目标不同也必须补帧"
        );
    }

    /// **v1.11.0**：`dispatch` 的「按下态重绘」**接线**锁。
    ///
    /// [`pressed_change_requests_redraw`] 钉的是纯函数，抓不到接线坏掉：
    /// ① 空输入早退分支与正常 reduce 分支**都要**调用它（少一个就是「松手留下
    /// 按下态」回归）；② `prev_*` 必须在 `sync_interaction()` **之前**捕获——
    /// 那一步正是把 `interact.pressed` 写进 `state` 的地方，取晚了就变成
    /// 「拿同步后的自己跟自己比」，恒等、永不重绘，而纯函数测试照样全绿。
    ///
    /// `App` 依赖真实 HWND，单测造不出来，所以这里读源码钉住（G8-② 同一手法）。
    #[test]
    fn dispatch_wires_pressed_state_redraw_in_both_branches() {
        let src = include_str!("app.rs");
        let start = src
            .find("fn dispatch(&mut self")
            .expect("dispatch() 必须存在");
        let rest = &src[start..];
        let end = rest[1..]
            .find("\n    fn ")
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        let body = &rest[..end];

        assert_eq!(
            body.matches("interaction_needs_redraw(").count(),
            2,
            "空输入早退分支与正常 reduce 分支都必须判一次，少一个就是「松手不重绘」回归"
        );
        assert!(
            body.contains("if inputs.is_empty()"),
            "空输入必须早退（按下 / 抬起本来就不产生 WidgetInput）"
        );

        let prev_hover = body
            .find("let prev_hover_target = self.state.hover_target;")
            .expect("必须在函数开头捕获 prev_hover_target");
        let prev_pressed = body
            .find("let prev_pressed = self.state.pressed;")
            .expect("必须在函数开头捕获 prev_pressed");
        let first_sync = body
            .find("self.sync_interaction();")
            .expect("dispatch 必须同步交互态");
        assert!(
            prev_hover < first_sync && prev_pressed < first_sync,
            "prev_* 必须在 sync_interaction() 之前捕获，否则比的是同步后的自己"
        );
    }

    /// **v1.11.0 / D5 接线锁**：枚举失败必须真的回一条 `detectFailed` 给设置页。
    ///
    /// 这条路径单测造不出来（要 `App` + 真实 HWND，还得让媒体线程恰好不在），
    /// 所以读源码钉两件事：
    /// ① 失败值必须按 `false` 处理（`unwrap_or(false)`——手滑成 `true`，
    ///    刷新按钮就再也不会复位）；
    /// ② 失败分支必须真的 post `detect_failed_json()`。
    #[test]
    fn enumerate_failure_wires_detect_failed_back_to_settings() {
        let src = include_str!("app.rs");
        let start = src
            .find("\"blacklistEnumerate\" =>")
            .expect("设置页动作 blacklistEnumerate 必须存在");
        let rest = &src[start..];
        // 切到该臂的收尾大括号（12 空格缩进），别把后面的动作也算进来
        let end = rest
            .find("\n            }\n")
            .map(|i| i + 1)
            .unwrap_or(rest.len());
        let body = &rest[..end];

        assert!(
            body.contains(".unwrap_or(false)"),
            "媒体服务缺席必须当作「未送达」，否则置灰的按钮永不复位"
        );
        assert!(
            body.contains("detect_failed_json()"),
            "枚举失败分支必须回 detectFailed，否则设置页刷新按钮永久灰死"
        );
    }

    /// **v1.21.0（G4 回修）接线锁**：菜单 / 快捷键改歌词开关后要回推设置页。
    ///
    /// `commit_config` 是 `ToggleLyricsFromMenu` 与 `MenuCommand::ToggleLyrics`
    /// 唯一的收口。只 `SaveConfig` 不推 state 的话，打开着的设置页会停在旧位置
    /// （用户实测：右键菜单关掉「显示歌词」，设置页还亮着）。
    /// 单测造不出窗口，所以读源码钉住这两步。
    #[test]
    fn menu_and_hotkey_lyrics_toggle_push_settings_state() {
        let src = include_str!("app.rs");
        let start = src.find("fn commit_config").expect("缺 commit_config");
        let rest = &src[start..];
        let end = rest.find("\n    }\n").expect("commit_config 没有闭合");
        let body = &rest[..end];

        assert!(
            body.contains("settings_state_json()"),
            "commit_config 必须重新生成设置页 state"
        );
        assert!(
            body.contains("settings.push("),
            "commit_config 必须把 state 推给设置页，否则界面开关不同步"
        );
    }

    /// **v1.21.0（G4 回修 1）鼠标卡顿回归**：菜单动画期间必须摘掉 `WH_MOUSE_LL`。
    ///
    /// 入场 / 收起动画都在 UI 线程上同步 `sleep`（约 180ms / 110ms）。低级鼠标钩子
    /// 的回调必须由**安装它的线程**取消息执行——所以钩子本体必须待在专用线程
    /// （`widget_wnd` 的回归锁负责），否则动画一跑，整机鼠标输入就得排队。
    ///
    /// 这条测试锁的是菜单侧的第二道保险：
    /// ① `show_menu_at` 必须在 `menu::open` 之前摘钩子；
    /// ② 菜单开着时 `ensure_wheel_hook` 不能把钩子又挂回去；
    /// ③ `on_menu_done` 要在指针仍停在小组件上时立刻挂回去。
    #[test]
    fn context_menu_pauses_wheel_hook_while_animating() {
        let src = include_str!("app.rs");

        let show = src.find("fn show_menu_at").expect("缺 show_menu_at");
        let show_rest = &src[show..];
        let show_end = show_rest.find("fn on_menu_done").expect("缺 on_menu_done");
        let show_body = &show_rest[..show_end];
        let off = show_body
            .find("uninstall_wheel_hook()")
            .expect("show_menu_at 必须在弹菜单前摘掉滚轮钩子");
        let open = show_body.find("menu::open(").expect("show_menu_at 缺 menu::open");
        assert!(off < open, "摘钩子必须在 menu::open 之前（动画才能不堵鼠标）");

        let ensure = src.find("fn ensure_wheel_hook").expect("缺 ensure_wheel_hook");
        let ensure_rest = &src[ensure..];
        let ensure_end = ensure_rest
            .find("\n    }\n")
            .expect("ensure_wheel_hook 没有闭合");
        assert!(
            ensure_rest[..ensure_end].contains("self.menu_open"),
            "菜单开着时 ensure_wheel_hook 不得把钩子重新挂回 UI 可达路径"
        );

        let done_rest = &show_rest[show_end..];
        let done_end = done_rest
            .find("fn apply_menu_command")
            .expect("缺 apply_menu_command");
        let done_body = &done_rest[..done_end];
        assert!(
            done_body.contains("cursor_over("),
            "菜单收起后要按指针位置判断是否重挂钩子"
        );
        assert!(
            done_body.contains("ensure_wheel_hook()"),
            "菜单收起后必须把滚轮钩子挂回去，否则要移出去再进来才恢复"
        );
    }

    /// **v1.21.0（G6）接线锁**：通用页「恢复默认设置」也要把数据目录带回默认。
    ///
    /// 数据目录运行中搬会损坏缓存，所以不能只改配置：必须复用「选择数据目录」那套
    /// 迁移 / 删旧目录弹窗，把选项写进 pending，重启后由存储层执行。
    #[test]
    fn general_reset_prompts_for_storage_migration() {
        let src = include_str!("app.rs");
        let start = src.find("fn reduce_reset_section").expect("缺 reduce_reset_section");
        let rest = &src[start..];
        let end = rest.find("\n    }\n").expect("函数没有闭合");
        let body = &rest[..end];

        assert!(
            body.contains("data_dir"),
            "通用页恢复默认必须判断数据目录"
        );
        assert!(
            body.contains("ask_migrate_delete"),
            "自定义过数据目录时必须弹迁移 / 删旧目录选项"
        );
        assert!(
            body.contains("pending_migrate") && body.contains("pending_delete_old"),
            "弹窗结果要写进 pending，重启后执行"
        );
    }

    /// **Bug 1 回归**：down → up 一次完整按压必须产生**两帧**，且不残留按下态。
    ///
    /// 复刻 `WM_LBUTTONDOWN` → `Interaction::on_down`（设 `pressed`、返回空
    /// `Vec<WidgetInput>`）→ `dispatch(Vec::new())` 与随后 `WM_LBUTTONUP` →
    /// `on_up`（清 `pressed`、同样返回空 `Vec`）→ `dispatch(Vec::new())`。
    #[test]
    fn press_release_cycle_never_leaves_stale_pressed() {
        let target = HitTarget::Toggle;
        // 指针已经停在该按钮上（悬停目标稳定，不参与变化）
        let mut st = AppState {
            hover_target: Some(target),
            ..Default::default()
        };
        let prev_hover = st.hover_target;

        // ---- 帧 1：按下 ----
        let prev_pressed = st.pressed;
        assert_eq!(prev_pressed, None, "按下之前必须没有按下态");
        st.pressed = Some(target); // `on_down` 的效果
        assert!(
            interaction_needs_redraw(prev_hover, prev_pressed, &st),
            "按下必须产生一帧，否则按下反馈不会显示"
        );

        // ---- 帧 2：松手 ----
        let prev_pressed = st.pressed;
        st.pressed = None; // `on_up` 的效果
        assert!(
            interaction_needs_redraw(prev_hover, prev_pressed, &st),
            "松手必须再产生一帧，否则按下态残影留在屏上"
        );
        assert_eq!(st.pressed, None, "松手后不得残留按下态");

        // ---- 帧 3：之后无任何变化 → 不再重绘 ----
        assert!(
            !interaction_needs_redraw(prev_hover, st.pressed, &st),
            "按压结束后交互态稳定，不得继续重绘"
        );

        // 捕获丢失（`WM_CAPTURECHANGED` → `on_capture_lost`）同样要清态并补帧
        st.pressed = Some(target);
        assert!(
            interaction_needs_redraw(prev_hover, None, &st),
            "按下中丢捕获要有帧"
        );
        st.pressed = None;
        assert!(
            interaction_needs_redraw(prev_hover, Some(target), &st),
            "丢捕获清掉按下态后必须再有帧"
        );
    }
}

/// 配置 → 信息区最小宽（**逻辑像素**，未乘 scale；v1.1.1：行数固定单行，
/// 开关只切 0 ↔ 160；config 里的旧 `mode` / `lyrics_two_line` 字段忽略不迁移）。
///
/// 与 `WidgetForm::lyric_w()` 必须保持一致：一个是"当前动画值"，
/// 一个是"形态默认值"，两者在动画结束时相等。
fn lyric_w_logical(config: &Config) -> f32 {
    if !config.lyrics.enabled {
        return 0.0;
    }
    crate::config::defaults::limits::LYRIC_W
}

/// 演唱窗口（毫秒）→ 滚动窗口（毫秒）的**纯函数**（v1.1.4）。
///
/// 滚动在「最后一个字唱完」之前 [`limits::MARQUEE_LEAD_MS`] 提前完成，
/// 提前量同时钳到演唱窗口的 1/4——行尾 + 行间间歇留给用户读最后一个字，
/// 短句也不会因为提前太多而滚得过快。
fn marquee_scroll_window_ms(sing_window_ms: i64) -> u32 {
    if sing_window_ms <= 0 {
        return 0;
    }
    let lead = crate::config::defaults::limits::MARQUEE_LEAD_MS.min(sing_window_ms / 4);
    (sing_window_ms - lead) as u32
}

/// 跑马灯本帧输入（v1.1.3，便于单测）。字段语义见 [`marquee_frame`] 文档。
#[derive(Debug, Clone, Copy)]
struct MarqueeInput {
    /// 当前行是占位文案
    placeholder: bool,
    /// 当前行文本为空
    cur_empty: bool,
    /// 当前形态是歌词形态
    lyric_on: bool,
    /// 歌词行自然宽（渲染器缓存；`None` 表示尚无布局）
    text_w: Option<f32>,
    /// 歌词行视口宽
    viewport_w: f32,
    /// 行内已播时长（毫秒）
    elapsed_ms: u32,
    /// 行时间窗口（毫秒）
    window_ms: u32,
}

/// 跑马灯本帧判定的**纯函数**（v1.1.3，便于单测）：返回 `(是否激活, 偏移)`。
///
/// 激活条件：歌词形态 + 非占位 + 非空行 + 歌词行自然宽超出视口 > 0.5px，
/// 且行时间窗口不小于 [`limits::MARQUEE_MIN_WINDOW_SECS`]（短窗口滚完一圈快到看不清，只显示行首）。
/// v2.4.0 起「长歌词滚动」固定开启，不再有开关入参。
/// 激活时偏移由 [`crate::render::painter::marquee_offset`] 按**行内进度**给出
/// （行时间窗口驱动：唱完该句时刚好滚到尾）。
fn marquee_frame(i: MarqueeInput) -> (bool, f32) {
    let usable = i.lyric_on && !i.placeholder && !i.cur_empty;
    let excess = if usable {
        i.text_w.map_or(0.0, |tw| (tw - i.viewport_w).max(0.0))
    } else {
        0.0
    };
    let window = i.window_ms as f32 / 1000.0;
    if excess > 0.5 && window >= crate::config::defaults::limits::MARQUEE_MIN_WINDOW_SECS {
        (
            true,
            crate::render::painter::marquee_offset(excess, i.elapsed_ms as f32 / 1000.0, window),
        )
    } else {
        (false, 0.0)
    }
}

#[cfg(test)]
mod marquee_tests {
    use super::*;

    /// 构造输入的便捷函数：默认超宽 400px / 视口 160px / 长窗口 10s。
    fn input(
        placeholder: bool,
        cur_empty: bool,
        lyric_on: bool,
        text_w: Option<f32>,
        elapsed_ms: u32,
        window_ms: u32,
    ) -> MarqueeInput {
        MarqueeInput {
            placeholder,
            cur_empty,
            lyric_on,
            text_w,
            viewport_w: 160.0,
            elapsed_ms,
            window_ms,
        }
    }

    #[test]
    fn marquee_placeholder_or_off_means_no_scroll() {
        // 占位 / 空行 / 歌词关：都不滚（v2.4.0 起没有开关，滚动固定开启）
        for (ph, empty, on) in [(true, false, true), (false, true, true), (false, false, false)] {
            let (m, o) = marquee_frame(input(ph, empty, on, Some(500.0), 50_000, 10_000));
            assert!(!m && o == 0.0, "ph={ph} empty={empty} on={on}");
        }
    }

    #[test]
    fn marquee_active_only_when_overflowing() {
        // 恰好放得下：不滚
        let (m, o) = marquee_frame(input(false, false, true, Some(160.0), 5_000, 10_000));
        assert!(!m && o == 0.0);
        // 超出 0.5px 以内：不滚（去抖）
        let (m, _) = marquee_frame(input(false, false, true, Some(160.4), 5_000, 10_000));
        assert!(!m);
        // 超宽：激活，行首（进度 0）偏移为 0
        let (m, o) = marquee_frame(input(false, false, true, Some(400.0), 0, 10_000));
        assert!(m);
        assert_eq!(o, 0.0);
    }

    #[test]
    fn marquee_offset_tracks_window_progress() {
        let excess = 400.0 - 160.0;
        // 行窗口 10s，行内播到一半 → 滚一半
        let (_, o) = marquee_frame(input(false, false, true, Some(400.0), 5_000, 10_000));
        assert!((o - excess * 0.5).abs() < 0.5, "o = {o}");
        // 行唱完（窗口尽头）→ 刚好滚到尾（快歌慢歌都不再截断）
        let (_, o) = marquee_frame(input(false, false, true, Some(400.0), 10_000, 10_000));
        assert!((o - excess).abs() < 0.01, "o = {o}");
        // 唱完之后（最后一行常驻屏幕）→ 钳在尾部
        let (_, o) = marquee_frame(input(false, false, true, Some(400.0), 30_000, 10_000));
        assert!((o - excess).abs() < 0.01, "o = {o}");
    }

    #[test]
    fn marquee_short_window_falls_back_to_fade() {
        // 行窗口 < MARQUEE_MIN_WINDOW_SECS：不激活（只显示行首），偏移 0
        let min = crate::config::defaults::limits::MARQUEE_MIN_WINDOW_SECS;
        let (m, o) = marquee_frame(input(
            false,
            false,
            true,
            Some(400.0),
            1_000,
            ((min - 0.1) * 1000.0) as u32,
        ));
        assert!(!m && o == 0.0);
    }

    #[test]
    fn marquee_scroll_window_subtracts_lead() {
        // 长句（10s）：提前 1.2s 滚完，行尾留给读最后一个字
        assert_eq!(marquee_scroll_window_ms(10_000), 8_800);
        // 短句（2s）：提前量钳到窗口 1/4（0.5s），滚动窗口 1.5s
        assert_eq!(marquee_scroll_window_ms(2_000), 1_500);
        // 更短（0.4s）：提前 0.1s；零 / 负窗口：0（不滚）
        assert_eq!(marquee_scroll_window_ms(400), 300);
        assert_eq!(marquee_scroll_window_ms(0), 0);
        assert_eq!(marquee_scroll_window_ms(-5), 0);
    }

    #[test]
    fn marquee_freezes_without_ticks() {
        // 同一播放位置必然同一偏移（暂停冻结）：同一入参必然同一输出
        let a = marquee_frame(input(false, false, true, Some(400.0), 7_777, 10_000));
        let b = marquee_frame(input(false, false, true, Some(400.0), 7_777, 10_000));
        assert_eq!(a, b);
    }

    // ------------------------------------------------ v1.4.4：心跳降载（B1 / B2）

    /// 心跳间隔常量就是 3s（验收口径，改它等于改「降载 2/3」这个承诺）。
    // 刻意比较常量：这两条常量不许被改回「>= 3s」的量级。
    #[allow(clippy::assertions_on_constants)]
    #[test]
    fn idle_backdrop_interval_is_three_seconds() {
        assert_eq!(crate::config::defaults::limits::BACKDROP_IDLE_MS, 3_000);
        // 采样线程自己的节流更短，所以 3s 心跳不会被它吃掉
        assert!(crate::config::defaults::limits::SAMPLE_THROTTLE_MS < 3_000);
    }

    /// 静止态：不到 3s 不补采，到点才补（边界含等号）。
    #[test]
    fn idle_backdrop_due_only_after_three_seconds() {
        let ms = crate::config::defaults::limits::BACKDROP_IDLE_MS as u128;
        assert!(!idle_backdrop_due(0, false));
        assert!(!idle_backdrop_due(999, false), "1s 心跳时代的那次补采必须被吃掉");
        assert!(!idle_backdrop_due(ms - 1, false));
        assert!(idle_backdrop_due(ms, false), "恰好 3s 就要补（≥ 不是 >）");
        assert!(idle_backdrop_due(10_000, false));
    }

    /// 前台全屏：无论过多久都不补（读桌面既贵又没意义）。
    #[test]
    fn idle_backdrop_never_due_when_foreground_is_fullscreen() {
        assert!(!idle_backdrop_due(0, true));
        assert!(!idle_backdrop_due(3_000, true));
        assert!(!idle_backdrop_due(600_000, true), "全屏 10 分钟也不许补采");
    }

    /// 全屏标记默认必须是 `false`：拿不到前台信息时不能永久停掉采样。
    #[test]
    fn fullscreen_flag_defaults_to_false() {
        assert!(!AppState::default().foreground_fullscreen);
        assert_eq!(
            AppState::default().foreground_monitor,
            RECT::default(),
            "默认必须是全 0（`same_monitor` 会因此判 false → 继续采样）"
        );
    }

    // ------------------------------------------- v1.4.4 补丁：多显示器误伤（B2）

    /// 一台 1920×1080 主显示器 / 一块偏移到右边的副屏。
    fn mon_primary() -> RECT {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    }

    fn mon_secondary() -> RECT {
        RECT {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1080,
        }
    }

    /// 完全相同才算同一块屏；差 1px 就不算（矩形是整数物理像素，不该有"近似同屏"）。
    #[test]
    fn same_monitor_requires_exact_match() {
        assert!(same_monitor(mon_primary(), mon_primary()));
        assert!(same_monitor(mon_secondary(), mon_secondary()), "副屏偏移坐标同样成立");
        for other in [
            RECT {
                left: 1,
                ..mon_primary()
            },
            RECT {
                left: -1,
                ..mon_primary()
            },
            RECT {
                right: 1921,
                ..mon_primary()
            },
            RECT {
                top: 1,
                ..mon_primary()
            },
            RECT {
                bottom: 1079,
                ..mon_primary()
            },
        ] {
            assert!(!same_monitor(mon_primary(), other), "差 1px 不算同屏：{other:?}");
        }
        assert!(!same_monitor(mon_primary(), mon_secondary()), "左右两块屏不是同屏");
    }

    /// 任一方全 0 → 一律判 false（安全方向：继续采样）。
    #[test]
    fn same_monitor_is_false_when_either_side_is_unknown() {
        let zero = RECT::default();
        assert!(!same_monitor(zero, zero), "两个都拿不到 ≠ 同一块屏");
        assert!(!same_monitor(zero, mon_primary()));
        assert!(!same_monitor(mon_primary(), zero));
    }

    /// **本轮核心断言**：前台全屏但在**别的**显示器上 → 小组件这块屏必须继续心跳采样。
    #[test]
    fn fullscreen_on_another_monitor_must_not_skip_sampling() {
        let ms = crate::config::defaults::limits::BACKDROP_IDLE_MS as u128;
        // 副屏全屏、小组件在主屏 → 不在同一块屏 → 不跳过 → 到点照常补采
        let skip = should_skip_idle_backdrop(true, mon_secondary(), mon_primary());
        assert!(!skip, "副屏全屏不该让主屏小组件跳过采样");
        assert!(
            idle_backdrop_due(ms, skip),
            "到 3s 必须补采（这是 v1.4.4 补丁的修复点）"
        );

        // 对照：同一块屏全屏 → 跳过 → 永不补采
        let skip_same = should_skip_idle_backdrop(true, mon_primary(), mon_primary());
        assert!(skip_same);
        assert!(!idle_backdrop_due(ms, skip_same));
        assert!(!idle_backdrop_due(600_000, skip_same));
    }

    /// 组合矩阵：`foreground_fullscreen × same_monitor` 四格都要对。
    #[test]
    fn skip_matrix_covers_all_four_cases() {
        let ms = crate::config::defaults::limits::BACKDROP_IDLE_MS as u128;
        // (fullscreen, 前台屏, 小组件屏) → 到点时是否仍该补采
        let cases = [
            (false, mon_primary(), mon_primary(), true, "非全屏：同屏也照常补"),
            (false, mon_secondary(), mon_primary(), true, "非全屏：不同屏照常补"),
            (true, mon_primary(), mon_primary(), false, "同屏全屏：跳过"),
            (true, mon_secondary(), mon_primary(), true, "异屏全屏：照常补"),
        ];
        for (fullscreen, fg, widget, want_due, why) in cases {
            let skip = should_skip_idle_backdrop(fullscreen, fg, widget);
            assert!(
                idle_backdrop_due(ms, skip) == want_due,
                "{why}（skip={skip}）"
            );
        }
    }

    /// `widget_monitor` 还没填（全 0，例如启动早期 / 重排失败）→ 必须继续采样。
    #[test]
    fn unknown_widget_monitor_keeps_sampling() {
        let ms = crate::config::defaults::limits::BACKDROP_IDLE_MS as u128;
        let skip = should_skip_idle_backdrop(true, mon_primary(), RECT::default());
        assert!(!skip);
        assert!(
            idle_backdrop_due(ms, skip),
            "拿不到小组件所在屏时必须继续采样（安全方向）"
        );
    }

    // ---------------------------------------------- v1.5.6 / G3.5-A：全屏遮挡

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：旧契约钉死
    /// 「隐藏 + 解冻等待态」两个标记默认为 false；新契约把等待态换成
    /// Z 序降级态 `z_demoted`（窗口仍 visible，只降 Z 序、无等待期）。
    /// 断言强度不变：仍逐项检查两个标记默认为 false。
    ///
    /// 两个标记默认必须是 `false`：启动时不该莫名其妙处于遮挡 / Z 序降级态。
    #[test]
    fn freeze_flags_default_to_false() {
        let s = AppState::default();
        assert!(!s.frozen);
        assert!(!s.z_demoted);
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：旧契约逐格断言
    /// `want_visible = !hidden && !collapsed && !frozen`（frozen 恒隐藏）；
    /// 新契约改为 `!hidden && !collapsed`，并为**删掉的每条 frozen 隐藏断言**
    /// 补上等强度替代「同组合下翻转 frozen，compute_visible() 恒等」，
    /// 16 格一格不少、三条门控方向不变。
    ///
    /// **冻结判定真值表**：`(foreground_fullscreen, same_monitor, taskbar_collapsed)`
    /// 共 8 格，逐格断言 `frozen` 与 `compute_visible()`。同时点名两条安全方向：
    /// 副屏全屏、monitor 全 0。
    /// v1.5.6：`compute_visible()` 不受 `frozen` 影响，新增「frozen 不改变
    /// compute_visible()」的等强度断言（窗口仍 visible，只降 Z 序）。
    /// v1.19.0 / G4b：用户隐藏维度整条删除（没有隐藏小组件这回事），16 格 → 8 格。
    #[test]
    fn frozen_decision_matrix() {
        for fullscreen in [false, true] {
            for same in [false, true] {
                for collapsed in [false, true] {
                    let fg_mon = if same { mon_primary() } else { mon_secondary() };
                    let frozen = frozen_decision(fullscreen, fg_mon, mon_primary());
                    assert_eq!(
                        frozen,
                        fullscreen && same,
                        "fullscreen={fullscreen} same={same} → frozen 应为 {}",
                        fullscreen && same
                    );

                    let mut s = AppState::default();
                    s.playing.state = PlaybackState::Playing; // 有会话
                    s.taskbar_collapsed = collapsed;
                    s.frozen = frozen;
                    let want_visible = !collapsed;
                    assert_eq!(
                        s.compute_visible(),
                        want_visible,
                        "fullscreen={fullscreen} same={same} collapsed={collapsed} frozen={frozen}"
                    );
                    // 新契约：frozen 不参与可见性门控——翻转它结论必须不变。
                    let mut unfrozen = s.clone();
                    unfrozen.frozen = false;
                    assert_eq!(
                        s.compute_visible(),
                        unfrozen.compute_visible(),
                        "frozen 不得改变 compute_visible()：collapsed={collapsed}"
                    );
                }
            }
        }

        // 点名 1：同屏全屏才冻结
        assert!(frozen_decision(true, mon_primary(), mon_primary()));
        assert!(!frozen_decision(false, mon_primary(), mon_primary()));
        // 点名 2：**副屏全屏不得冻结主屏**（v1.4.4 多显示器补丁口径）
        assert!(!frozen_decision(true, mon_secondary(), mon_primary()));
        // 点名 3：任一 monitor 全 0 → 不冻结（安全方向）
        assert!(!frozen_decision(true, RECT::default(), mon_primary()));
        assert!(!frozen_decision(true, mon_primary(), RECT::default()));
        assert!(!frozen_decision(true, RECT::default(), RECT::default()));
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：原 `compute_visible_is_false_whenever_frozen`
    /// 钉死「frozen 时 12 格恒 false」；新契约是「frozen 前后 12 格恒等」。
    /// 原 12 条 `assert!(!compute_visible())` 全部替换为
    /// 「置位前 / 置位后 / 复位后」三条 `assert_eq!` 加一条门控方向断言，
    /// 每格由 1 条断言增到 3 条，等强度且更强；函数改名不删函数。
    ///
    /// v1.5.6：**`frozen` 前后 `compute_visible()` 恒等**（6 格全组合）。
    /// 窗口在全屏遮挡态下仍 visible，只靠 Z 序被盖住——这正是「退出全屏时还在」
    /// 的实现前提。三条安全方向回归逐字保留（门控仍是唯一决定因素）。
    #[test]
    fn compute_visible_ignores_frozen() {
        for collapsed in [false, true] {
            for state in [
                PlaybackState::NoSession,
                PlaybackState::Paused,
                PlaybackState::Playing,
            ] {
                let mut s = AppState::default();
                s.playing.state = state;
                s.taskbar_collapsed = collapsed;
                let before = s.compute_visible();
                s.frozen = true;
                assert_eq!(
                    s.compute_visible(),
                    before,
                    "frozen 前后 compute_visible() 必须恒等：collapsed={collapsed} state={state:?}"
                );
                s.frozen = false;
                assert_eq!(
                    s.compute_visible(),
                    before,
                    "取消 frozen 后也必须恒等：collapsed={collapsed} state={state:?}"
                );
                // 安全方向回归：结论仍只由门控决定。
                // v1.14.0：`NoSession` 已从门控里摘掉（改为图标态），
                // 可见性因此与播放态无关。
                let want = !collapsed;
                assert_eq!(
                    before, want,
                    "门控结论只由 taskbar_collapsed 决定（v1.19.0 起无用户隐藏）"
                );
            }
        }
        // 回归 1：有会话 + 无遮挡 → 可见
        let mut s = AppState::default();
        s.playing.state = PlaybackState::Playing;
        assert!(s.compute_visible());
        // 回归 2：frozen=true 仍必须可见（绝不 SW_HIDE）
        s.frozen = true;
        assert!(s.compute_visible(), "全屏遮挡态窗口仍 visible");
        // 回归 3：NoSession 也必须可见（v1.14.0 起它是图标态，不再隐藏）
        s.playing.state = PlaybackState::NoSession;
        assert!(s.compute_visible(), "无会话 = 图标态，必须可见");
    }

    /// 冻结判定与 v1.4.4 心跳跳过判据**同源**（不许两套逻辑漂移）。
    #[test]
    fn frozen_decision_shares_backdrop_skip_criterion() {
        for fullscreen in [false, true] {
            for fg in [mon_primary(), mon_secondary(), RECT::default()] {
                for widget in [mon_primary(), mon_secondary(), RECT::default()] {
                    assert_eq!(
                        frozen_decision(fullscreen, fg, widget),
                        should_skip_idle_backdrop(fullscreen, fg, widget),
                        "fg={fg:?} widget={widget:?}"
                    );
                }
            }
        }
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：原
    /// `resume_fallback_timeout_is_within_bounds` 钉死「400ms 一次性兜底定时器 +
    /// 隐藏等待期」；新契约是「**无解冻等待**」——窗口全程 visible，进出
    /// 全屏都没有等待期。删掉的 5 条断言（200ms 下界 / 1000ms 上界 /
    /// `==400` / 6 号定时器 id / 心跳上限）由本测试里的 4 个定时器 id 值、
    /// 两个周期、无 6 号兜底定时器、无隐藏等待态、命令序列共 12 条断言等强度替代。
    ///
    /// v1.5.6「**无 resume 等待**」契约：
    /// - 1s 心跳与 40ms 歌词周期一字未变，没有新增更快轮询；
    /// - 不存在隐藏等待态（`frozen` / `z_demoted` 默认 false，且 `frozen=true`
    ///   时 `compute_visible()` 仍为 true）；
    /// - 退出遮挡的命令序列保证 smtc 首轮 `Plan::full()`（`SetPaused(false)` →
    ///   `reset_for_resume()` → `Plan::full()`，再 `Refresh` 兜底）。
    #[test]
    fn no_resume_wait_contract_and_timer_periods_unchanged() {
        assert_eq!(widget_wnd::TIMER_GEOM_MS, 1_000, "1s 心跳不许调快");
        assert_eq!(widget_wnd::TIMER_LYRIC_MS, 40, "歌词定时器周期不许被改");
        assert_eq!(widget_wnd::TIMER_GEOM, 1);
        assert_eq!(widget_wnd::TIMER_ANIM, 2);
        assert_eq!(widget_wnd::TIMER_CLICK, 3);
        assert_eq!(widget_wnd::TIMER_LYRIC, 5);

        // 无隐藏等待态：默认无标记；遮挡态下窗口仍 visible。
        let mut s = AppState::default();
        assert!(!s.frozen);
        assert!(!s.z_demoted);
        s.playing.state = PlaybackState::Playing;
        assert!(s.compute_visible());
        s.frozen = true;
        s.z_demoted = true;
        assert!(
            s.compute_visible(),
            "遮挡态窗口仍 visible，不存在「隐藏 → 等状态 → 显示」的等待期"
        );

        // 首轮 Plan::full() 的命令链：只 send、不 join、顺序不许改。
        assert_eq!(
            occlusion_resume_commands(),
            [MediaCommand::SetPaused(false), MediaCommand::Refresh],
            "SetPaused(false) → reset_for_resume() → 首轮 Plan::full() → Refresh"
        );
        assert_ne!(MediaCommand::SetPaused(false), MediaCommand::SetPaused(true));
        assert_ne!(MediaCommand::SetPaused(false), MediaCommand::Refresh);
    }

    /// v1.5.6 / R1：`occlusion_want` 的 `Trigger × (fs × 同屏 / 副屏 / 全 0)` 真值表。
    ///
    /// **v1.5.6-R1 契约：事件优先、明确异屏才还原**。`AppbarOpen` 不再与 `Timer`
    /// 共用 `frozen_decision`：`fs=false` 是「事件早于前台窗口完成切换」的竞态窗口，
    /// 信任事件保留预降（期望 `true`），由 1s 心跳按 `frozen_decision` 纠正；
    /// 只有 `fs=true && !same_monitor(fg, wm)`（明确异屏 / 任一侧全 0）才还原。
    /// `AppbarClose` 强制 false、`Timer` 各格期望值**逐字不变**。
    #[test]
    fn occlusion_want_truth_table() {
        let monitors: [(&str, RECT, bool); 5] = [
            ("same", mon_primary(), true),
            ("secondary", mon_secondary(), false),
            ("fg_zero", RECT::default(), false),
            ("left_monitor", RECT { left: -1920, top: 0, right: 0, bottom: 1080 }, false),
            ("diff_by_1px", RECT { right: 1921, ..mon_primary() }, false),
        ];
        let triggers = [
            FullscreenTrigger::AppbarOpen,
            FullscreenTrigger::AppbarClose,
            FullscreenTrigger::Timer,
        ];
        let mut cells = 0;
        let mut appbar_open_cells = 0;
        for trigger in triggers {
            for fullscreen in [false, true] {
                for (name, fg, is_same) in monitors {
                    let got = occlusion_want(trigger, fullscreen, fg, mon_primary());
                    // v1.5.6-R1 契约：事件优先、明确异屏才还原。
                    // AppbarOpen → !fs || same_monitor；AppbarClose → false；
                    // Timer → frozen_decision（逐字不变）。
                    let expected = match trigger {
                        FullscreenTrigger::AppbarClose => false,
                        FullscreenTrigger::AppbarOpen => !fullscreen || is_same,
                        FullscreenTrigger::Timer => fullscreen && is_same,
                    };
                    assert_eq!(
                        got, expected,
                        "trigger={trigger:?} fs={fullscreen} fg={name}"
                    );
                    // 独立推导：不复用表里的 is_same 标志，直接调 same_monitor /
                    // frozen_decision，避免「测试和实现错到一起去」。
                    let independent = match trigger {
                        FullscreenTrigger::AppbarClose => false,
                        FullscreenTrigger::AppbarOpen => {
                            !(fullscreen && !same_monitor(fg, mon_primary()))
                        }
                        FullscreenTrigger::Timer => frozen_decision(fullscreen, fg, mon_primary()),
                    };
                    assert_eq!(
                        got, independent,
                        "trigger={trigger:?} fs={fullscreen} fg={name} 独立推导不一致"
                    );
                    // v1.5.6-R1 契约：事件优先、明确异屏才还原。
                    // 只有「本地确实看到全屏窗口且明确异屏」才要求不降级；
                    // fs=false 属竞态，AppbarOpen 信任事件，由 1s 心跳纠正。
                    if fullscreen && !is_same {
                        assert!(
                            !got,
                            "明确异屏（fs=true）不得降级：{name} trigger={trigger:?}"
                        );
                    }
                    if trigger == FullscreenTrigger::AppbarOpen {
                        appbar_open_cells += 1;
                        if !fullscreen {
                            assert!(got, "R1 竞态：AppbarOpen × fs=false × {name} 必须保留预降");
                        }
                    }
                    cells += 1;
                }
                // monitor 全 0 安全方向：v1.5.6-R1 契约：事件优先、明确异屏才还原。
                // AppbarOpen × fs=false 是竞态 → true；其余（AppbarClose / Timer /
                // AppbarOpen × fs=true × 任一侧全 0）一律不降级。
                let zero_cases = [
                    ("widget_zero", mon_primary(), RECT::default()),
                    ("both_zero", RECT::default(), RECT::default()),
                ];
                for (case, fg0, wm0) in zero_cases {
                    let race = trigger == FullscreenTrigger::AppbarOpen && !fullscreen;
                    assert_eq!(
                        occlusion_want(trigger, fullscreen, fg0, wm0),
                        race,
                        "trigger={trigger:?} fs={fullscreen} {case}"
                    );
                }
            }
        }
        assert_eq!(cells, 30);
        assert_eq!(appbar_open_cells, 10);

        // ---- v1.5.6-R1 契约：事件优先、明确异屏才还原（命名清楚的独立竞态用例）----
        // v1.5.6-R1 契约：事件优先、明确异屏才还原。
        // 1) AppbarOpen × fs=false × (同屏 / 副屏 / 全 0 / 差 1px) 一律 true。
        for (name, fg, _) in monitors {
            assert!(
                occlusion_want(FullscreenTrigger::AppbarOpen, false, fg, mon_primary()),
                "R1 竞态：AppbarOpen × fs=false × {name} 必须保留预降"
            );
        }
        assert!(occlusion_want(
            FullscreenTrigger::AppbarOpen, false, mon_primary(), RECT::default()
        ), "R1 竞态：widget monitor 全 0 时也保留预降");
        assert!(occlusion_want(
            FullscreenTrigger::AppbarOpen, false, RECT::default(), RECT::default()
        ), "R1 竞态：两侧全 0 时也保留预降");
        // v1.5.6-R1 契约：事件优先、明确异屏才还原。
        // 2) AppbarOpen × fs=true × 明确异屏 → false（副屏不变量）。
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true, mon_secondary(), mon_primary()
        ), "AppbarOpen × fs=true × 副屏必须还原");
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true,
            RECT { left: -1920, top: 0, right: 0, bottom: 1080 }, mon_primary()
        ), "AppbarOpen × fs=true × 左屏必须还原");
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true,
            RECT { right: 1921, ..mon_primary() }, mon_primary()
        ), "AppbarOpen × fs=true × 差 1px 必须还原");
        // v1.5.6-R1 契约：事件优先、明确异屏才还原。
        // 3) AppbarOpen × fs=true × 同屏 → true。
        assert!(occlusion_want(
            FullscreenTrigger::AppbarOpen, true, mon_primary(), mon_primary()
        ), "AppbarOpen × fs=true × 同屏必须降级");
        // v1.5.6-R1 契约：事件优先、明确异屏才还原。
        // 4) AppbarOpen × fs=true × 任一侧全 0 → false（安全方向）。
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true, RECT::default(), mon_primary()
        ), "fg monitor 全 0 不得降级");
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true, mon_primary(), RECT::default()
        ), "widget monitor 全 0 不得降级");
        assert!(!occlusion_want(
            FullscreenTrigger::AppbarOpen, true, RECT::default(), RECT::default()
        ), "两侧全 0 不得降级");
        // v1.5.6-R1 契约：事件优先、明确异屏才还原（Close 分支不变，仍强制 false）。
        // 5) AppbarClose 任意组合强制 false。
        for fullscreen in [false, true] {
            for (name, fg, _) in monitors {
                assert!(
                    !occlusion_want(FullscreenTrigger::AppbarClose, fullscreen, fg, mon_primary()),
                    "AppbarClose 强制解冻：fs={fullscreen} fg={name}"
                );
            }
            assert!(!occlusion_want(
                FullscreenTrigger::AppbarClose, fullscreen, mon_primary(), RECT::default()
            ));
            assert!(!occlusion_want(
                FullscreenTrigger::AppbarClose, fullscreen, RECT::default(), RECT::default()
            ));
        }
        // v1.5.6-R1 契约：事件优先、明确异屏才还原（Timer 分支不变）。
        // 6) Timer 各格期望值逐字不变，且与 frozen_decision 同源。
        for fullscreen in [false, true] {
            for (name, fg, is_same) in monitors {
                let want = fullscreen && is_same;
                assert_eq!(
                    occlusion_want(FullscreenTrigger::Timer, fullscreen, fg, mon_primary()),
                    want,
                    "Timer 期望值不许改：fs={fullscreen} fg={name}"
                );
                assert_eq!(
                    occlusion_want(FullscreenTrigger::Timer, fullscreen, fg, mon_primary()),
                    frozen_decision(fullscreen, fg, mon_primary()),
                    "Timer 必须与 frozen_decision 同源：fs={fullscreen} fg={name}"
                );
            }
        }

        // AppbarClose 强制解冻：即使本地仍报告「同屏全屏」也必须 false，
        // 且 `apply_fullscreen_occlusion` 会把 z_demoted 同步设为 false。
        let close_want = occlusion_want(
            FullscreenTrigger::AppbarClose,
            true,
            mon_primary(),
            mon_primary(),
        );
        assert!(!close_want, "ABN_FULLSCREENAPP(FALSE) 必须强制解冻");
        let (close_frozen, close_z_demoted) = occlusion_flags(close_want);
        assert!(!close_frozen, "强制解冻时 frozen 必须为 false");
        assert!(!close_z_demoted, "强制解冻时 z_demoted 必须为 false（恢复 TOPMOST）");
        // v1.5.6-R1 契约：事件优先、明确异屏才还原。
        // 明确异屏情景（fs=true，本地确实看到全屏窗口）下三种 trigger 都不降级，
        // z_demoted 必须为 false；fs=false 属竞态，AppbarOpen 信任事件保留预降，
        // 由 1s 心跳按 frozen_decision 纠正——不是静默删断言，而是把情景钉清楚。
        for trigger in triggers {
            let explicit_secondary_want =
                occlusion_want(trigger, true, mon_secondary(), mon_primary());
            assert!(!explicit_secondary_want, "明确异屏全屏不得降级：{trigger:?}");
            let (_, explicit_secondary_z_demoted) = occlusion_flags(explicit_secondary_want);
            assert!(
                !explicit_secondary_z_demoted,
                "明确异屏全屏时 z_demoted 必须为 false：{trigger:?}"
            );
        }
        // 同屏全屏降级时两个标记必须同步为 true。
        let (same_frozen, same_z_demoted) = occlusion_flags(true);
        assert!(same_frozen);
        assert!(same_z_demoted);
        assert_eq!(occlusion_flags(false), (false, false));
        // AppbarOpen / Timer 同屏全屏必须降级。
        assert!(occlusion_want(
            FullscreenTrigger::AppbarOpen,
            true,
            mon_primary(),
            mon_primary()
        ));
        assert!(occlusion_want(
            FullscreenTrigger::Timer,
            true,
            mon_primary(),
            mon_primary()
        ));
        assert_eq!(FullscreenTrigger::AppbarOpen.as_str(), "appbar");
        assert_eq!(FullscreenTrigger::AppbarClose.as_str(), "appbar");
        assert_eq!(FullscreenTrigger::Timer.as_str(), "timer");
    }

    /// v1.5.6：`compute_visible()` 在 `frozen=true` 下仍为 true（独立点名回归）。
    #[test]
    fn compute_visible_stays_true_while_frozen() {
        let mut s = AppState::default();
        s.playing.state = PlaybackState::Playing;
        s.frozen = true;
        s.z_demoted = true;
        assert!(s.compute_visible());
        // 既有门控仍然生效，一条都不放宽（v1.19.0 起只剩任务栏收起一门）。
        s.taskbar_collapsed = true;
        assert!(!s.compute_visible());
        s.taskbar_collapsed = false;
        // v1.14.0：NoSession 不再隐藏（改为图标态），frozen 下同样可见
        s.playing.state = PlaybackState::NoSession;
        assert!(s.compute_visible());
    }

    /// v1.5.6：`apply_fullscreen_occlusion` 幂等（连续同 want 只一组副作用）。
    ///
    /// `App` 依赖真实 Win32 句柄，无法在纯单测里构造；这里对它**委托**的幂等闸门
    /// `occlusion_transition` 做等价状态机验证——`apply_fullscreen_occlusion` 里
    /// 唯一决定是否执行 enter/exit 的就是它，`TaskbarHost::set_z_demoted` 自身也幂等。
    #[test]
    fn apply_fullscreen_occlusion_is_idempotent() {
        let mut frozen = false;
        let mut side_effect_groups = 0;
        let mut last_action: Option<bool> = None;
        for want in [true, true, false, false, true, true, false, false] {
            match occlusion_transition(frozen, want) {
                Some(action) => {
                    side_effect_groups += 1;
                    last_action = Some(action);
                    assert_eq!(Some(action), Some(want));
                }
                None => {
                    assert_eq!(
                        Some(want), last_action,
                        "连续同一个 want 不得产生第二组副作用"
                    );
                }
            }
            frozen = want;
            assert_eq!(
                occlusion_transition(frozen, want),
                None,
                "状态写入后同 want 必须幂等"
            );
        }
        assert_eq!(side_effect_groups, 4);
        assert_eq!(occlusion_transition(false, false), None);
        assert_eq!(occlusion_transition(true, true), None);
        assert_eq!(occlusion_transition(false, true), Some(true));
        assert_eq!(occlusion_transition(true, false), Some(false));
    }

    /// v1.5.6：`z_demoted` 幂等真值表 —— `(current_frozen, want)` 4 格 × 重复调用。
    ///
    /// 逐格核对生产代码里的 `occlusion_flags` / `occlusion_transition`：
    /// 两个标记永远同步写 `want`，连续同一个 `want` 不再产生第二组 enter/exit；
    /// `z_insert_after` 的锚点也随 `z_demoted` 稳定映射（BOTTOM / TOPMOST）。
    #[test]
    fn z_demoted_idempotence_truth_table() {
        let mut cells = 0;
        for current_frozen in [false, true] {
            for want in [false, true] {
                let (frozen, z_demoted) = occlusion_flags(want);
                assert_eq!(frozen, want, "current={current_frozen} want={want}");
                assert_eq!(z_demoted, want, "两个标记必须同步：current={current_frozen} want={want}");
                assert_eq!(frozen, z_demoted);
                assert_eq!(
                    occlusion_transition(current_frozen, want),
                    (want != current_frozen).then_some(want),
                    "转换闸门真值表：current={current_frozen} want={want}"
                );
                // 幂等：写入后同 want 不再翻转，两个标记仍是 (want, want)。
                assert_eq!(occlusion_transition(want, want), None);
                assert_eq!(occlusion_flags(want), (want, want));
                assert_eq!(
                    windows::Win32::UI::WindowsAndMessaging::HWND_BOTTOM.0 as isize,
                    1,
                    "HWND_BOTTOM 常量映射（降级锚点）"
                );
                assert_eq!(
                    windows::Win32::UI::WindowsAndMessaging::HWND_TOPMOST.0 as isize,
                    -1,
                    "HWND_TOPMOST 常量映射（恢复锚点）"
                );
                cells += 1;
            }
        }
        assert_eq!(cells, 4);
        assert_eq!(occlusion_flags(false), (false, false));
        assert_eq!(occlusion_flags(true), (true, true));
    }

    /// v1.5.6：事件路径**不新增定时器 id**。
    ///
    /// appbar 通知走 `WM_BARLINE_APPBAR`（`WM_APP + 5` 消息号），不是定时器；
    /// 消息窗上仍只有 `TIMER_GEOM` 一条 1s 常驻心跳，四个 id 保持 {1,2,3,5}。
    #[test]
    fn appbar_event_path_adds_no_timer_id() {
        let timers = [
            widget_wnd::TIMER_GEOM,
            widget_wnd::TIMER_ANIM,
            widget_wnd::TIMER_CLICK,
            widget_wnd::TIMER_LYRIC,
        ];
        assert_eq!(timers, [1, 2, 3, 5]);
        assert_eq!(timers.len(), 4, "事件路径不得新增定时器 id");
        for t in timers {
            assert_ne!(
                t as u32, WM_BARLINE_APPBAR,
                "appbar 回调消息号不得被当成定时器 id"
            );
        }
        assert_eq!(WM_BARLINE_APPBAR, windows::Win32::UI::WindowsAndMessaging::WM_APP + 5);
        assert_eq!(widget_wnd::TIMER_GEOM_MS, 1_000);
        assert_eq!(widget_wnd::TIMER_LYRIC_MS, 40);
        assert!(!timers.contains(&6), "不得存在 6 号一次性兜底定时器");
    }
}

// ============================================================================
// QA 独立回归验证（Edward / G3.5 v1.5.5）
// 只新增测试代码；不复用工程师的 mon_primary / mon_secondary helper，
// 全部数据独立构造，期望值独立推导，避免「测试和实现错到一起去」。
// ============================================================================
#[cfg(test)]
mod qa_g35_regression {
    use super::*;

    /// QA 自造的显示器矩形：主屏（含 0 字段但非全 0）、副屏、差 1px、
    /// 左屏（含 0 字段）、取不到（全 0）。
    fn qa_rects() -> Vec<(&'static str, RECT)> {
        vec![
            ("primary", RECT { left: 0, top: 0, right: 1920, bottom: 1080 }),
            ("secondary", RECT { left: 1920, top: 0, right: 3840, bottom: 1080 }),
            ("primary_1px_off", RECT { left: 0, top: 0, right: 1921, bottom: 1080 }),
            ("left_monitor", RECT { left: -1920, top: 0, right: 0, bottom: 1080 }),
            ("unknown_zero", RECT::default()),
        ]
    }

    /// 独立期望：全屏 + 两块矩形严格相等 + 都不是全 0，才冻结。
    fn qa_expected(fullscreen: bool, fg: RECT, widget: RECT) -> bool {
        let unknown = fg == RECT::default() || widget == RECT::default();
        fullscreen && !unknown && fg == widget
    }

    /// B1 + B2：2 × 5 × 5 = 50 格真值表，逐格对照独立期望；
    /// 并逐格确认 frozen_decision 与 should_skip_idle_backdrop 同值（防判据漂移）。
    #[test]
    fn qa_frozen_decision_full_truth_table_and_no_criterion_drift() {
        let rects = qa_rects();
        let mut cells = 0;
        for fullscreen in [false, true] {
            for (fname, fg) in &rects {
                for (wname, widget) in &rects {
                    let want = qa_expected(fullscreen, *fg, *widget);
                    let got = frozen_decision(fullscreen, *fg, *widget);
                    assert_eq!(
                        got,
                        want,
                        "fullscreen={fullscreen} fg={fname}({fg:?}) widget={wname}({widget:?})"
                    );
                    assert_eq!(
                        got,
                        should_skip_idle_backdrop(fullscreen, *fg, *widget),
                        "判据漂移：fullscreen={fullscreen} fg={fname} widget={wname}"
                    );
                    cells += 1;
                }
            }
        }
        assert_eq!(cells, 50);
    }

    /// B1 点名：同屏才冻结、副屏不冻结主屏、任一侧取不到一律不冻结（安全方向）。
    #[test]
    fn qa_safety_direction_never_freezes_on_unknown_or_secondary_monitor() {
        let p = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let s = RECT { left: 1920, top: 0, right: 3840, bottom: 1080 };
        let z = RECT::default();
        assert!(frozen_decision(true, p, p), "同屏全屏必须冻结");
        assert!(!frozen_decision(true, s, p), "副屏全屏不得冻结主屏");
        assert!(!frozen_decision(true, p, s), "主屏全屏不得冻结副屏");
        assert!(!frozen_decision(true, z, p), "fg monitor 取不到 → 不冻结");
        assert!(!frozen_decision(true, p, z), "widget monitor 取不到 → 不冻结");
        assert!(!frozen_decision(true, z, z), "两边都取不到 ≠ 同屏");
        assert!(!frozen_decision(false, p, p), "没全屏一律不冻结");
        // 含 0 字段但不是全 0 的合法显示器仍应能判同屏（别把主屏误当「取不到」）
        let left = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(frozen_decision(true, left, left), "含 0 字段的合法矩形仍算同屏");
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：旧契约逐格钉死
    /// `want = !hidden && !collapsed && !frozen && state != NoSession`，并有
    /// 「frozen 时必须恒不可见」的额外断言；新契约去掉 `&& !frozen`，把这两处
    /// 删掉的断言替换为「逐格比对同组合未冻结副本」+「frozen 时仍等于独立期望」，
    /// 24 格一格不少、三条既有门控方向逐字保留，断言数由每格 1~2 条增到 2~3 条。
    ///
    /// B3：compute_visible 门控全组合（2 × 2 × 3 = 12 格）。
    /// v1.5.6：改为「`frozen` 时 compute_visible() 与不冻结时相等」，
    /// 断言强度不降——12 格逐格对照独立期望，再逐格比对同组合的未冻结副本。
    /// v1.19.0 / G4b：用户隐藏维度删除（该功能整体删除），矩阵 24 格 → 12 格。
    #[test]
    fn qa_compute_visible_gate_order_full_matrix() {
        let states = [
            PlaybackState::NoSession,
            PlaybackState::Paused,
            PlaybackState::Playing,
        ];
        let mut cells = 0;
        for collapsed in [false, true] {
            for frozen in [false, true] {
                for state in states {
                    let mut st = AppState {
                        taskbar_collapsed: collapsed,
                        frozen,
                        ..Default::default()
                    };
                    st.playing.state = state;
                    // v1.14.0：`NoSession` 已从门控摘掉（改为图标态），
                    // 可见性只由 taskbar_collapsed 决定。
                    let want = !collapsed;
                    assert_eq!(
                        st.compute_visible(),
                        want,
                        "collapsed={collapsed} frozen={frozen} state={state:?}"
                    );
                    // 新契约：frozen 不改变门控结论（窗口仍 visible，只降 Z 序）。
                    let mut unfrozen = st.clone();
                    unfrozen.frozen = false;
                    assert_eq!(
                        st.compute_visible(),
                        unfrozen.compute_visible(),
                        "frozen 时 compute_visible() 必须与不冻结时相等：collapsed={collapsed} \
                         state={state:?}"
                    );
                    if frozen {
                        assert_eq!(st.compute_visible(), want, "frozen=true 不得把窗口藏起来");
                    }
                    cells += 1;
                }
            }
        }
        assert_eq!(cells, 12);
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：原 E2/E6 测试钉死
    /// 「旧等待态标记不参与门控、隐藏靠 sync_visibility 里的额外取反」；
    /// 新契约删掉隐藏等待态，改为「`z_demoted` 不参与门控、遮挡靠 Z 序不靠隐藏」。
    /// 4 组组合 × (置位前 / 置位后 / 复位后) 断言一条不少，强度不降。
    ///
    /// E2/E6（v1.5.6）：`z_demoted` **不**参与 compute_visible()——
    /// 可见性只由 taskbar_collapsed 决定（v1.19.0 起不再有用户隐藏 / NoSession 两维）；
    /// 全屏遮挡靠 `TaskbarHost::set_z_demoted` 调 Z 序，绝不靠隐藏窗口。
    #[test]
    fn qa_z_demoted_is_not_part_of_compute_visible_gate() {
        let mut st = AppState::default();
        st.playing.state = PlaybackState::Playing;
        for collapsed in [false, true] {
            st.taskbar_collapsed = collapsed;
            let base = st.compute_visible();
            st.z_demoted = true;
            assert_eq!(
                st.compute_visible(),
                base,
                "z_demoted 不得改变门控结论；遮挡靠 Z 序，不靠隐藏"
            );
            st.z_demoted = false;
            assert_eq!(st.compute_visible(), base);
        }
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：原 E6 测试钉死
    /// 「完成解冻函数」的「几何就绪 && compute_visible()」显示门控；该函数已随
    /// 「无等待期」整体删除，本测试改为等价的**常规可见性门控**验证：
    /// 原 4 条阻断断言（用户隐藏 / 任务栏收起 / 无会话 / 几何不可用）逐条保留，
    /// 并新增遮挡态下 4 条同强度断言，断言数只增不减。
    ///
    /// E6（v1.5.6）：等价的可见性门控测试。
    /// 几何不可用 / 任务栏收起时不得显示（v1.19.0 / G4b 起「用户隐藏」这一条随功能删除）；
    /// 全屏遮挡态（frozen=true）不改变任何一条结论。
    ///
    /// **v1.14.0 改写**：「无会话 → 不得显示」这一条被用户拍板推翻——无会话现在
    /// 显示双音符图标态，所以这里改为「无会话 → 仍允许显示」。阻断项由 4 条
    /// 降为 2 条（任务栏收起 / 几何不可用），并新增一条「无会话仍显示」
    /// 的正向断言。
    #[test]
    fn qa_visibility_gate_blocks_collapsed_and_missing_geometry() {
        fn gate(geometry_present: bool, st: &AppState) -> bool {
            geometry_present && st.compute_visible()
        }

        let mut st = AppState::default();
        st.playing.state = PlaybackState::Playing;
        assert!(gate(true, &st), "基线：几何就绪 + 有会话 → 允许显示");

        st.taskbar_collapsed = true;
        assert!(!gate(true, &st), "任务栏收起时不得显示");
        st.taskbar_collapsed = false;

        st.playing.state = PlaybackState::NoSession;
        assert!(gate(true, &st), "无会话时显示图标态（v1.14.0），不得隐藏");
        st.playing.state = PlaybackState::Playing;

        assert!(!gate(false, &st), "几何不可用时不得显示");

        // 遮挡态不是「隐藏等待态」：门控一条都不许被 frozen 绕过或改写。
        st.frozen = true;
        st.z_demoted = true;
        assert!(gate(true, &st), "全屏遮挡态窗口仍 visible（只降 Z 序）");
        st.taskbar_collapsed = true;
        assert!(!gate(true, &st), "遮挡态下任务栏收起仍然生效");
        st.taskbar_collapsed = false;
        st.playing.state = PlaybackState::NoSession;
        assert!(
            gate(true, &st),
            "遮挡态下无会话同样显示图标态（v1.14.0）"
        );
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：旧契约钉死
    /// 「5 个定时器 id（含 6 号一次性兜底）+ 400ms 等待期」；新契约是
    /// 「4 个 id 互异、周期不变、**事件路径不新增任何定时器 id**」。
    /// 删掉的 4 条断言（6 号 id / 400ms 值 / 上下界 / 周期）由
    /// 「ids.len()==4」「所有 id≠6」「4 个 id 精确值」「1s 心跳仍是唯一常驻」
    /// 等强度替代，并补 appbar 消息号与定时器 id 不混淆的断言。
    ///
    /// D4/E4（v1.5.6）：4 个定时器 id 互异且值未变；1s 心跳、40ms 歌词周期未改。
    /// 「无一次性解冻兜底定时器」等价约束：消息窗上只剩 TIMER_GEOM 一条常驻心跳，
    /// 不存在 6 号解冻兜底定时器，也不存在 400ms 隐藏等待期。
    #[test]
    fn qa_timer_ids_and_periods_are_unchanged() {
        let ids = [
            ("GEOM", widget_wnd::TIMER_GEOM),
            ("ANIM", widget_wnd::TIMER_ANIM),
            ("CLICK", widget_wnd::TIMER_CLICK),
            ("LYRIC", widget_wnd::TIMER_LYRIC),
        ];
        for i in 0..ids.len() {
            for j in (i + 1)..ids.len() {
                assert_ne!(ids[i].1, ids[j].1, "{} 与 {} 定时器 id 冲突", ids[i].0, ids[j].0);
            }
        }
        assert_eq!(ids.len(), 4, "只剩 4 个定时器 id");
        assert_eq!(widget_wnd::TIMER_GEOM, 1);
        assert_eq!(widget_wnd::TIMER_ANIM, 2);
        assert_eq!(widget_wnd::TIMER_CLICK, 3);
        assert_eq!(widget_wnd::TIMER_LYRIC, 5);
        assert_eq!(widget_wnd::TIMER_GEOM_MS, 1_000, "1s 心跳不许调快");
        assert_eq!(widget_wnd::TIMER_LYRIC_MS, 40, "歌词定时器周期不许被改");
        // 无 6 号兜底定时器；也不存在任何落在 6 / 400ms 上的等待态。
        assert!(
            ids.iter().all(|(_, id)| *id != 6),
            "不得存在 6 号一次性解冻兜底定时器"
        );
        assert_eq!(
            widget_wnd::TIMER_GEOM_MS, 1_000,
            "唯一常驻心跳仍是 1s，没有新增更快的轮询"
        );
        // 事件路径不新增定时器 id：appbar 通知是 WM_APP+5 消息号，不是定时器；
        // 消息窗上仍只有 TIMER_GEOM 一条常驻心跳。
        assert_eq!(WM_BARLINE_APPBAR, windows::Win32::UI::WindowsAndMessaging::WM_APP + 5);
        for (_, id) in ids {
            assert_ne!(
                id as u32, WM_BARLINE_APPBAR,
                "appbar 回调消息号不得被当成定时器 id"
            );
        }
        let st = AppState::default();
        assert!(!st.frozen);
        assert!(!st.z_demoted);
    }

    /// 改写理由（**v1.5.5 契约 → v1.5.6 契约**）：旧契约钉死
    /// `frozen` 与「旧等待态标记」两个标记默认 false 且互不联动；新契约把
    /// 「解冻等待态」换成「Z 序降级态」`z_demoted`。4 条断言逐条等强度迁移，
    /// 一条不删（默认 false ×2、互不暗改 ×2）。
    ///
    /// 两个标记默认 false 且互不联动（防止某处顺手把另一个也置位）。
    #[test]
    fn qa_freeze_flags_default_false_and_independent() {
        let mut st = AppState::default();
        assert!(!st.frozen);
        assert!(!st.z_demoted);
        st.frozen = true;
        assert!(!st.z_demoted, "置 frozen 不得暗改 z_demoted");
        st.z_demoted = true;
        assert!(st.frozen, "置 z_demoted 不得暗改 frozen");
    }

    /// G3 接线锁：关闭设置窗口必须按「关闭窗口时」分流，退出走 `Effect::Quit`。
    ///
    /// 三个入口（点 × / Esc / Alt+F4）都落到 `WM_CLOSE` → 这里；漏掉任一分支
    /// 就会出现「设置里选了退出程序，点 × 却只在托盘里躲起来」。
    #[test]
    fn close_request_respects_close_action() {
        let src = include_str!("app.rs");
        let start = src
            .find("pub fn on_settings_close_request")
            .expect("找不到 on_settings_close_request");
        let rest = &src[start..];
        let end = rest
            .find("/// 设置窗口 WM_DESTROY")
            .expect("找不到 on_settings_close_request 的结尾");
        let body = &rest[..end];
        assert!(body.contains("CloseAction::HideToTray"), "缺「隐藏到托盘」分支");
        assert!(body.contains("CloseAction::Quit"), "缺「退出程序」分支");
        assert_eq!(
            body.matches("self.settings.close();").count(),
            2,
            "两个分支都要先销毁设置窗口（释放 WebView2）"
        );
        assert!(
            body.contains("self.apply(vec![Effect::Quit])"),
            "「退出程序」必须走 Effect::Quit，不能只关设置窗"
        );
    }
}
