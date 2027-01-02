# 曲栏 Barline — 系统架构设计

| 项目 | 内容 |
| --- | --- |
| 文档 | `docs/ARCHITECTURE.md` |
| 版本 | 文档基线 v1.0；2026-12-28 同步至产品 **v2.7.1**（v2.0–v2.2 见历史；v2.3.x 统一 Fluent 字体与组件几何；v2.3.2 修正光标语义与恢复默认按钮；v2.4.0 窗口缩放、缓存占用合并、移除长歌词滚动开关、三键悬停；v2.5.0 发布文件名带 x64、便携版改 zip、更新器只认新资产名；v2.5.1 静默更新隐藏 taskkill 控制台；v2.6.0 托盘单击 / 双击设置、作者统一为「毅One」、设置页打开消除白闪并精简 WebView2 启动；v2.6.1 无 AUMID 会话灰态行、滑块对齐统一标准；v2.7.0 WASAPI 兜底与忽略态探测、系统应用目录 + 全设备音频会话 / 媒体会话按真实进程合并识别；v2.7.1 多播放器显示锁定、暂停粘性、1 秒兜底探测与 SMTC / 兜底完全对称切换） |
| 作者 | 毅One |
| 上游输入 | `docs/PRD.md`（543 行 / 30 条需求 / P0 16 条） |
| 下游产出 | `docs/TASKS.md`（20 个任务 / 5 个里程碑） |
| 语言/框架 | Rust 2021 + `windows` 0.62.2 + `webview2-com` 0.39.1 |
| 交付形态 | **per-user 安装版（NSIS）+ 便携版 zip**（根目录 `barline.exe` / `README.txt` / `LICENSE.txt`）；`barline.exe` 目标 ≤ 8 MB，硬上限 10 MB，常驻 ≤ 40 MB |

> 本文档中所有 Win32 / WinRT / COM 签名均已在 **windows 0.62.2 与 webview2-com-sys 0.39.1 的
> 真实源码**中逐条核对（见 §2.3 验证清单），不是凭记忆书写。标注 `【实测】` 的结论有编译/运行证据。

---

## 目录

1. [设计前提与已锁定决策](#1-设计前提与已锁定决策)
2. [实测验证记录](#2-实测验证记录)
3. [实现路径与难点分析](#3-实现路径与难点分析)
4. [体积与内存预算](#4-体积与内存预算)
5. [模块划分与文件树](#5-模块划分与文件树)
6. [线程模型与 COM 初始化](#6-线程模型与-com-初始化)
7. [核心数据结构](#7-核心数据结构)
8. [消息枚举（模块间唯一耦合点）](#8-消息枚举模块间唯一耦合点)
9. [关键 Win32 / WinRT API 清单](#9-关键-win32--winrt-api-清单)
10. [任务栏内嵌技术方案](#10-任务栏内嵌技术方案)
11. [渲染管线、亮度自适应与悬停模糊](#11-渲染管线亮度自适应与悬停模糊)
12. [歌词引擎](#12-歌词引擎)
13. [WebView2 设置页桥接](#13-webview2-设置页桥接)
14. [横切关注点](#14-横切关注点)
15. [构建链路与 Git Bash 坑](#15-构建链路与-git-bash-坑)
16. [风险清单](#16-风险清单)
17. [待确认与假设](#17-待确认与假设)

---

## 1. 设计前提与已锁定决策

以下为**不可推翻**的约束，本设计全部据此展开，不再讨论替代方案。

| # | 项 | 决策 |
| --- | --- | --- |
| D1 | 语言/框架 | Rust 2021 edition，`windows` crate 0.62.2 |
| D2 | 小组件渲染 | Direct2D + DirectWrite 逐像素透明自绘；`WS_EX_LAYERED` + `UpdateLayeredWindow` |
| D3 | 小组件定位 | 覆盖在任务栏条带内、贴 `TrayNotifyWnd` 左侧 8px；**不是浮窗、不是 deskband** |
| D4 | 设置主页面 | WebView2 + 本地 HTML/CSS（Fluent 风格，中英双语） |
| D5 | 媒体识别 | SMTC 为主 + WASAPI 会话枚举兜底 |
| D6 | 歌词 | 本地 .lrc 优先 → lrclib.net → 行内插值逐字 |
| D7 | 交付 | 便携版 zip（根目录 `barline.exe` / `README.txt` / `LICENSE.txt`），`barline.exe` ≤ 8 MB（硬上限 10 MB），常驻 ≤ 40 MB |
| D8 | 开机自启 | HKCU Run 键（Win32 Registry API，**不用 `reg.exe`**） |
| D9 | 快捷键 | `RegisterHotKey`，6 组可自定义 |

主理人对 PRD §10 待确认问题的拍板（已转化为设计约束）：

| # | 拍板结论 | 落地方式 |
| --- | --- | --- |
| R1 | 在线歌词仅 lrclib.net，必须抽象 `LyricProvider` trait | §12.4，默认 `LrclibProvider`，失败降级"暂无歌词"，不阻塞 UI |
| R2 | WebView2 缺失 → 小组件照常工作；打开设置页时弹原生提示框引导下载；**绝不内置运行时** | §13.6，`GetAvailableCoreWebView2BrowserVersionString` 预检 |
| R3 | 点击封面回退 → 内置主流播放器映射表（AUMID + 进程名双路），未命中走 Bing 兜底 | §14.5 |
| R4 | 快捷键冲突 → 提示标红但允许保留 | §14.6 |
| R5 | 体积目标 8 MB，硬上限 10 MB | §4 |

---

## 2. 实测验证记录

### 2.1 环境

| 项 | 值 |
| --- | --- |
| Rust | 1.99.1，`stable-x86_64-pc-windows-msvc` |
| Cargo registry | `rsproxy-sparse` 镜像（`<CARGO_HOME>`，本机路径不入库） |
| MSVC | `14.52.37025`（VS2026，`<VS2026 安装路径>\VC\Tools\MSVC\14.52.37025`）；`build.ps1` 按目录探测最新版本，不依赖 `vswhere` |
| Windows SDK | `10.0.26100.0` |
| WebView2 Runtime | `156.0.4314.58`（`GetAvailableCoreWebView2BrowserVersionString` 实测返回） |
| 主屏 | 2560×1440 |

### 2.2 关键实测结论【实测】

1. **`IAsyncOperation::get()` 在 0.62.2 中不存在。** `windows` 0.62 把异步类型迁到了独立 crate
   `windows-future` 0.3.2，阻塞取值的方法叫 **`.join()`**，不是 `.get()`。
   > `impl<T: RuntimeType> IAsyncOperation<T> { pub fn join(&self) -> Result<T> }`
   > 内部实现：若状态为 `Started`，创建一个 COM 可等待事件 + `SetCompleted` 回调，然后阻塞等待。
   > **这条是本项目最容易踩的第一个坑**——网上 90% 的 SMTC 示例代码用的是 `get()`，直接抄会编译不过。
2. **事件订阅方法不带 `Add` 前缀。** 是 `PlaybackInfoChanged(handler)` / `MediaPropertiesChanged(handler)`
   / `CurrentSessionChanged(handler)` / `SessionsChanged(handler)`，不是 `AddPlaybackInfoChanged`。
3. **`webview2-com-sys` 在 MSVC 下静态链接 `WebView2LoaderStatic`**（`src/lib.rs` 里
   `link(name = "WebView2LoaderStatic", kind = "static")`）→ **不需要外带 `WebView2Loader.dll`**，
   便携单 exe 成立。所有 WebView2 API 都在 `webview2_com_sys::Microsoft::Web::WebView2::Win32::*`
   路径下，不是 crate 根。
4. **`webview2-com` 的 COM 方法名是 PascalCase，不是 `get_/put_`**：
   `CoreWebView2()`、`SetBounds(rect)`、`SetIsVisible(bool)`、`SetParentWindow(hwnd)`、`Close()`。
5. **体积实测**：把本设计要用的**全部** windows feature + `webview2-com` + `serde` + `serde_json`
   写进一个冒烟程序，用本文 §4.3 的 release profile 编译 → **`featcheck.exe` = 143,360 字节（140 KB）**。
   → 8 MB 预算有 ~55 倍余量，**体积不是本项目的真实瓶颈**，工程重点应放在渲染流畅度与稳定性上。
6. **SMTC 实跑通过**：同一冒烟程序成功 `RequestAsync().join()` 拿到 manager，读到当前曲目标题
   （实跑时读到 "爱不会绝迹"），说明 `Media_Control` feature 与 MTA 线程模型成立。
7. **D2D / DWrite / WIC 全部实跑通过**：`D2D1CreateFactory`、`DWriteCreateFactory`、
   `CoCreateInstance(&CLSID_WICImagingFactory)` 均成功。
8. **`vswhere.exe` 在本机查不到任何 VS 实例**（`-products *` 返回空，因为 BuildTools 未写入
   VS Installer 数据库 / `%ProgramData%\Microsoft\VisualStudio\Packages` 为空）。
   → 构建脚本**不能**依赖 vswhere 作为主路径，必须用目录探测。见 §15。
9. **`CreateWicBitmapRenderTarget` 需要额外开 `Win32_Graphics_Dxgi_Common` feature**，
   否则该方法整个不存在（源码上是 `#[cfg(all(feature="Win32_Graphics_Direct2D_Common",
   feature="Win32_Graphics_Dxgi_Common", feature="Win32_Graphics_Imaging"))]`）。
10. **`HWND` 不实现 `Send`/`Sync`**（`#[repr(transparent)] pub struct HWND(pub *mut c_void)`，
    只有 `Clone/Copy/Debug/PartialEq/Eq`）。跨线程持有窗口句柄必须自己包一层 newtype + `unsafe impl Send`。

### 2.3 已逐条核对的 API 签名

见 §9 完整清单。核对方式：直接读取
`<CARGO_HOME>\registry\src\rsproxy.cn-*\windows-0.62.2\src\Windows\...\mod.rs` 与
`webview2-com-sys-0.39.1\src\bindings.rs` 中的真实生成代码。

---

## 3. 实现路径与难点分析

### 3.1 核心难点（按风险降序）

| # | 难点 | 本质 |
| --- | --- | --- |
| H1 | **在任务栏条带内做逐像素透明自绘，且不能遮挡托盘图标** | 任务栏是 Explorer 的私有窗口，没有任何官方"插件位"；v1.15.0 起把小组件挂成 `Shell_TrayWnd` 的 child 分层窗口（`WS_CHILD` + `SetParent`），并实时跟随托盘区几何；找不到任务栏时回退 top-level 覆盖 |
| H2 | **分层窗口无法用 DWM acrylic 做模糊背景** | `SetWindowCompositionAttribute` 的 ACCENT_ENABLE_ACRYLICBLURBEHIND 对 `UpdateLayeredWindow` 窗口无效（该路径要求窗口有 DWM 背景，分层窗口没有）。必须自己在 CPU 上抓屏 + box blur 出背景图 |
| H3 | **亮度自适应时抓屏会抓到自己** | `GetDC(NULL)` + `BitBlt` 拿到的是**已合成**的桌面，包含我们自己的文字与封面。直接取平均亮度会被自己的内容污染 |
| H4 | **`WS_EX_NOACTIVATE` 窗口收不到滚轮消息** | `WM_MOUSEWHEEL` 按焦点路由，不激活的窗口拿不到 |
| H5 | **WinRT 异步 + COM 套间** | SMTC 的 `RequestAsync().join()` 会阻塞调用线程；在 STA（UI 线程）上阻塞会卡死消息泵 |
| H6 | **Explorer 重启 / 托盘图标增减 / 任务栏四方位 / 自动隐藏 / 多 DPI** 的组合爆炸 | 几何探测必须做成"任何输入变化 → 重新计算 → 幂等应用"的纯函数 |
| H7 | **体积与内存** | 已实测证明体积充裕（140 KB）；内存才是真约束（D2D/WIC 资源 + 封面缓存 + 歌词缓存 + WebView2 峰值 150 MB） |

### 3.2 技术选择与理由

| 能力 | 选择 | 理由 / 排除项 |
| --- | --- | --- |
| 窗口与系统 API | `windows` 0.62.2 | 唯一官方绑定；按 feature 裁剪可把未用 API 全部编掉（实测 140 KB 含全部所需 feature） |
| 逐像素透明 | `WS_EX_LAYERED` + `UpdateLayeredWindow` | 唯一能同时做到「真逐像素 alpha」+「alpha=0 处鼠标穿透」的方案。排除 `SetLayeredWindowAttributes`（只支持整窗 alpha 或色键，做不出抗锯齿圆角与柔边） |
| 绘制 | Direct2D（`ID2D1RenderTarget` from WIC bitmap）+ DirectWrite | 硬件加速抗锯齿文字/图形；`CreateWicBitmapRenderTarget` 直接画进一张 32bpp 位图，正好喂给 `UpdateLayeredWindow` 的 `hdcSrc` |
| 封面解码 | WIC（`IWICImagingFactory`） | 系统自带，零体积。排除 `image`/`imageproc`（+1.5 MB 且需自己实现缩放） |
| 模糊 | 自研 3 次 box blur（可分离，整数累加） | 分层窗口用不了 acrylic（H2）。box blur ×3 ≈ 高斯，CPU 成本可忽略（见 §11.4） |
| 媒体 | SMTC（`Windows.Media.Control`）+ WASAPI | 唯一能拿到全系统任意播放器元数据 + 播控的官方通道 |
| 网络 | WinHTTP（`Win32_Networking_WinHttp`） | 系统自带、支持系统代理、零体积。排除 `reqwest`（+tokio + TLS 栈，+3 MB） |
| JSON | `serde` + `serde_json` | 配置 + lrclib 响应 + WebView2 桥接协议三处共用，一套就够 |
| 设置页 | WebView2 + 内联 HTML/CSS/JS | 系统自带运行时（Win11 预装），`webview2-com-sys` 静态链接 loader，零外部 DLL |
| 单实例 | `CreateMutexW` 命名互斥体 + `FindWindowW` + `PostMessageW` | 跨会话隔离用 `Local\` 前缀（PRD P0-13 要求"跨会话不互相干扰"） |
| 热键 | `RegisterHotKey` | 系统级、零轮询、零 CPU |
| 自启 | `RegSetValueExW` / `RegDeleteValueW`（HKCU） | 无需管理员；本机 `reg.exe` 被沙箱禁，必须走 API |

### 3.3 架构模式

**分层 + 单向数据流（Elm 风格）**，而不是 MVC/MVVM：

```
   ┌──────────── 采集层（工作线程，只产出事实） ────────────┐
   │  media::smtc   media::wasapi   lyric::*   taskbar::watcher  │
   └───────────────────────┬──────────────────────────────┘
                           │ AppEvent（std::sync::mpsc）
                           ▼
   ┌──────────── 状态层（UI 线程，唯一真相源） ──────────────┐
   │  app::App::state: AppState   （纯数据，无 Win32 句柄）      │
   │  app::App::reduce(evt) -> Vec<Effect>                    │
   └───────────────────────┬──────────────────────────────┘
                           │ Effect（需要产生副作用时才出现）
                           ▼
   ┌──────────── 表现层（UI 线程，有句柄，无状态） ───────────┐
   │  render::painter   ui::widget_wnd   settings::*  ui::tray  │
   └──────────────────────────────────────────────────────┘
```

- **状态层**只做纯计算：`AppState` 里没有任何 `HWND`/COM 指针，可单测。
- **表现层**接收 `&AppState` 后渲染，不持有业务状态。
- **采集层**只发事件，不知道 UI 存在。
- 唯一跨模块耦合点是 `AppEvent`（§8）与 `AppState`（§7）。

**为什么不用 MVVM**：没有 XAML、没有数据绑定引擎，引入 ViewModel 层只是多一层转发。
**为什么不用 actor 模型**：线程只有 5 条（4 条常驻 + 1 条按需的滚轮钩子线程），`mpsc` + 单一消息枚举足够，额外抽象只增加体积与心智负担。

---

## 4. 体积与内存预算

### 4.1 依赖白名单（最终版）

```toml
[dependencies]
windows        = "0.62.2"   # 必须，feature 按 §4.2 精确裁剪
webview2-com   = "0.39.1"   # 设置页；间接依赖 webview2-com-sys（静态链接 WebView2Loader）
serde          = { version = "1", features = ["derive"] }
serde_json     = "1"

[build-dependencies]
embed-resource = "3.0.12"   # 编译 assets/barline.rc（图标 + VERSIONINFO + manifest）
```

**不加**（本设计已证明不需要）：

| 候选 | 结论 | 原因 |
| --- | --- | --- |
| `once_cell` / `parking_lot` | 不加 | `std::sync::OnceLock`（1.70+）与 `std::sync::Mutex` 已足够；`parking_lot` 只省几 ns，对 60 fps 自绘无意义 |
| `anyhow` / `thiserror` | 不加 | 内部错误用 `Result<T, AppError>`（自定义枚举）+ `windows::core::Error`，日志只需 `Display` |
| `log` / `tracing` | 不加 | 自研 `log.rs`（约 120 行）写 `<数据目录>\barline.log`（默认 `<exe 同级>\data`），可控轮转 |
| `rand` | 不加 | 不需要随机数 |
| `unicode-width` / `unicode-segmentation` | 不加 | 歌词切分只需"CJK 单字 / 拉丁词"两级判断，`char::is_ascii_alphabetic` + 码点区间足够（§12.3） |

### 4.2 `windows` feature 清单（已核对存在性）

> **v1.8.1（G6）**：本节已与 `Cargo.toml` **逐条对齐**（此前漏了 `Win32_Security` /
> `Win32_System_Diagnostics_ToolHelp` / `Win32_Globalization` / `Foundation_Numerics`，
> 多列了 `Win32_UI_Accessibility` / `Foundation_Collections`）。
>
> 摘掉 `Win32_UI_Accessibility` 是**实测**结论（单独摘掉后 `build.ps1 -Task build` 全绿）：
> - `Win32_UI_Accessibility`：全仓零 import（没有 `SetWinEventHook` / `WINEVENTPROC`；
>   自动隐藏跟随走 500ms 轮询 + appbar 回调，不靠 WinEvent 钩子）。
>
> **v1.9.0（G7）**：`Foundation_Collections` **加回**——黑名单「检测到的应用」枚举
> 走 `mgr.GetSessions()` → `IVectorView`，其 `GetCount()` / `GetAt()` 方法由该 feature
> 门控（G6 时代媒体层只用 `GetCurrentSession()`，故当时摘掉；G7 重新需要）。
> windows crate 的 feature 是依赖图统一叠加（additive），与 `webview2-com-sys` 无冲突。
>
> `Win32_UI_Accessibility` **不是**传递依赖——若是，`webview2-com-sys` 会自行
> `features = [...]` 打开，与我们是否显式声明无关。

```toml
windows = { version = "0.62.2", features = [
  # ---- 基础 ----
  "Win32_Foundation",
  "Win32_Security",                       # CreateMutexW 的 SECURITY_ATTRIBUTES（单实例必需）
  "Win32_System_Threading",
  "Win32_System_LibraryLoader",
  "Win32_System_SystemInformation",
  "Win32_System_Diagnostics_ToolHelp",    # AUMID 拿不到 pid 时按进程名反查

  # ---- COM / WinRT ----
  "Win32_System_Com",
  "Win32_System_Com_StructuredStorage",   # PROPVARIANT（IMMDevice::Activate 需要）
  "Win32_System_Ole",
  "Win32_System_Variant",
  "Win32_System_WinRT",

  # ---- 窗口 / 任务栏 ----
  "Win32_UI_WindowsAndMessaging",
  "Win32_UI_Shell",
  "Win32_UI_Shell_Common",
  "Win32_UI_HiDpi",
  "Win32_UI_Input_KeyboardAndMouse",      # RegisterHotKey / HOT_KEY_MODIFIERS

  # ---- 图形 ----
  "Win32_Graphics_Gdi",                   # BitBlt / CreateDIBSection / BLENDFUNCTION
  "Win32_Graphics_Dwm",                   # DwmFlush / DwmGetWindowAttribute
  "Win32_Graphics_Direct2D",
  "Win32_Graphics_Direct2D_Common",
  "Win32_Graphics_Dxgi_Common",           # 【必需】CreateWicBitmapRenderTarget 的 cfg 条件
  "Win32_Graphics_DirectWrite",
  "Win32_Graphics_Imaging",               # WIC

  # ---- 音频 ----
  "Win32_Media_Audio",                    # IMMDeviceEnumerator / IAudioSessionManager2 / IAudioSessionControl2
  "Win32_Media_Audio_Endpoints",          # IAudioEndpointVolume / IAudioMeterInformation

  # ---- 网络 / 注册表 / 本地化 ----
  "Win32_Networking_WinHttp",
  "Win32_System_Registry",
  "Win32_Globalization",                  # GetUserDefaultUILanguage（§14.6 系统语言探测）

  # ---- WinRT ----
  "Foundation",
  "Foundation_Numerics",                  # D2D1_ELLIPSE 的 Vector2
  "Foundation_Collections",               # G7（v1.9.0）：mgr.GetSessions() → IVectorView 的 GetCount()/GetAt()
  "Media",
  "Media_Control",
  "Storage",
  "Storage_Streams",
  "Graphics_Imaging",
] }
```

> **不要**开 `Win32_UI_Controls`、`Win32_Graphics_Direct3D*`、`Win32_Media_MediaFoundation`、
> `Web_*`、`Data_*`、`Devices_*`。每多开一个顶层 feature，编译期与二进制都会长。
> 校验方法：`cargo tree -e features -p windows` 确认没有意外引入。

### 4.3 `Cargo.toml` 全文

```toml
[package]
name         = "barline"
version      = "0.0.1"
edition      = "2021"
rust-version = "1.82"
description  = "曲栏 Barline — Windows 11 任务栏媒体播控小组件"
authors      = ["毅One"]

[[bin]]
name = "barline"
path = "src/main.rs"

[dependencies]
windows = { version = "0.62.2", features = [
  # ...（同 §4.2，此处省略以节省篇幅，实际文件必须逐条列全）
] }
webview2-com = "0.39.1"
serde        = { version = "1", features = ["derive"] }
serde_json   = "1"

[build-dependencies]
embed-resource = "3.0.12"

[profile.release]
opt-level     = "s"      # 见下方说明
lto           = "fat"
codegen-units = 1
panic         = "abort"
strip         = true
incremental   = false
overflow-checks = false

[profile.release.package."*"]
opt-level = "s"

[profile.dev]
opt-level = 0
debug     = 1            # 行号级调试信息，不进 release
```

**`opt-level` 选型结论：用 `"s"` 而不是 `"z"`。**

理由（基于实测，不是偏好）：
- 实测全 feature 冒烟程序在 `"z"` + `lto=fat` + `codegen-units=1` + `panic=abort` + `strip` 下是 **140 KB**。
- 真实程序预计 600 KB – 1.2 MB（多出的是业务逻辑 + 内联 HTML/CSS/JS 约 60–80 KB + 图标 20 KB），
  距离 8 MB 有 7 倍以上余量。
- 本项目 CPU 热点是**每秒 30–60 次的 D2D 绘制**与**每帧的歌词插值二分查找**，`"z"` 会关闭向量化并
  倾向体积优化，对浮点布局计算有可感知损失；`"s"` 在体积上只比 `"z"` 大 3–8%，但运行时明显更好。
- **降级预案**：若 M5 实测 > 8 MB（极不可能），把 `opt-level` 改 `"z"` 即可回退，无需改架构。

**`panic = "abort"`**：本项目无 `catch_unwind` 需求，abort 省掉 unwind 表（约 100–200 KB）。
注意：所有可能 panic 的位置（`unwrap`）在代码规范里被禁止（§4.6）。

### 4.4 内存预算分解（常驻 ≤ 40 MB 的达成路径）

| 项 | 预算 | 说明 |
| --- | --- | --- |
| 进程基线（Rust runtime + 已加载 DLL 私有页） | 3–5 MB | 无 GC、无运行时 |
| Direct2D / DirectWrite 工厂 + 文本格式 | 2–4 MB | 工厂全局单例；`IDWriteTextFormat` 只建 4 个（标题/歌手/歌词/按钮） |
| 双缓冲位图（最大 340×90 @ 150% = 510×135 × 4B × 2） | 0.6 MB | 只在尺寸变化时重建 |
| 封面位图缓存 | ≤ 1.5 MB | 64×64 BGRA × 8 张 = 128 KB + WIC 解码器开销 |
| 模糊背景缓冲 | ≤ 0.5 MB | 降采样后 170×45 |
| 歌词内存 LRU | ≤ 1 MB | 8 首 × 平均 60 行 × ~80 B |
| 采样 DIB | 0.2 MB | 复用同一块 |
| 栈 × 4 线程 | 4 MB | 媒体/歌词线程显式 `stack_size(256 * 1024)` |
| **小计（设置页未开）** | **≈ 12–16 MB** | 目标 40 MB，余量充足 |
| WebView2 进程（设置页打开时，独立进程） | 80–140 MB | **不计入常驻**（PRD P0-14 允许峰值 ≤ 150 MB，且 WebView2 是独立进程） |

**关键约束**：
- 设置窗口关闭时必须 `controller.Close()` + 释放全部 WebView2 COM 引用 + 删除宿主窗口，
  确保下一次打开是冷启动而不是泄漏累积。**不允许**隐藏窗口保留 WebView2 实例（会常驻 80 MB+）。
- 封面位图与歌词缓存都必须走 LRU，容量写死为常量（§7.6）。

### 4.5 禁用清单（硬性）

| 禁用 | 原因 |
| --- | --- |
| `reqwest` / `hyper` / `tokio` / `async-std` / `futures` | +2–4 MB，且引入完整 async 运行时；本项目只有 1 个 HTTP GET，WinHTTP 足够 |
| `image` / `imageproc` / `png` / `jpeg-decoder` | +1.5 MB；WIC 已覆盖全部格式 |
| `wry` / `tao` / `egui` / `slint` / `iced` / `druid` / `fltk` | 体积杀手（wry ≈ +3 MB，egui ≈ +2 MB），且与本项目的分层窗口自绘模型冲突 |
| `windows-sys` | 与 `windows` 重复绑定，二者不可混用（符号冲突 + 双份体积） |
| `rayon` / `crossbeam` | 5 条线程（含 1 条按需钩子线程）用 `std::sync::mpsc` 足够 |
| `rodio` / `cpal` | 不需要播放音频 |
| `dirs` / `directories` | 路径拼接用 `SHGetKnownFolderPath`（已在 `Win32_UI_Shell` 内） |
| `regex` | 歌词解析用手写状态机（§12.1），比 regex 快且省 ~300 KB |
| 任何 GUI 框架 | 小组件是 D2D 自绘，设置页是 WebView2 |

### 4.6 代码规范（体积与稳定性）

1. **禁止 `unwrap()` / `expect()`**（`main` 启动期与测试除外）。统一用 `?` + `AppError`。
2. **禁止 `format!` 在渲染热路径**（每帧字符串分配会拖 GC-free 的优势）。歌词文本在解析期就切成 `Vec<LyricWord>`，渲染期只做切片。
3. **禁止在 `WM_PAINT` / 定时器回调里做 IO**。
4. 所有 `unsafe` 块必须带 `// SAFETY:` 注释说明不变式。
5. 单文件 ≤ 500 行；超过就拆（§5 已按此切分）。

---

## 5. 模块划分与文件树

```text
曲栏Barline/
├── Cargo.toml
├── Cargo.lock
├── build.rs                          # embed-resource 编译 barline.rc
├── rust-toolchain.toml               # channel = "stable-x86_64-pc-windows-msvc"
├── .gitignore
├── assets/
│   ├── barline.rc                    # 图标 + VERSIONINFO + manifest 引用
│   ├── app.manifest                  # supportedOS / DPI 声明 / 长路径
│   ├── icon.ico                      # 多尺寸 16/20/24/32/48/256
│   └── ui/
│       ├── index.html                # 内联 CSS/JS 的 Fluent 设置页（include_str!）
│       └── (style.css / app.js 可选拆分，构建期拼成单文件)
├── scripts/
│   ├── build.ps1                     # 【已交付】MSVC 环境注入 + cargo + 体积报告
│   └── size-report.ps1               # 发布前体积/内存核对
├── docs/
│   ├── PRD.md
│   ├── ARCHITECTURE.md               # 本文
│   └── TASKS.md
└── src/
    ├── main.rs                       # 入口：DPI、单实例、COM、消息泵、异常兜底
    ├── app.rs                        # AppState + reduce() + Effect 执行
    ├── event.rs                      # AppEvent / MediaCommand / EventSink
    ├── log.rs                        # 文件日志 + 轮转 + panic hook
    ├── i18n.rs                       # 中英词条表 + 系统语言探测
    │
    ├── config/
    │   ├── mod.rs                    # Config 结构 + load/save + 原子写
    │   ├── defaults.rs               # 全部默认值（含 6 组默认热键）
    │   └── autostart.rs              # HKCU Run 读写（Win32 Registry API）
    │
    ├── platform/
    │   ├── mod.rs                    # 重导出
    │   ├── com.rs                    # CoInitializeEx 封装 + WinRT join 封装
    │   ├── wide.rs                   # &str ↔ Vec<u16> / PCWSTR 工具
    │   ├── dpi.rs                    # DPI_AWARENESS_CONTEXT、缩放换算、显示器枚举
    │   ├── wake.rs                   # WakeHwnd（Send 包装）+ EventSink 唤醒
    │   └── single_instance.rs        # CreateMutexW + 唤起已有实例
    │
    ├── media/
    │   ├── mod.rs                    # MediaService 线程入口
    │   ├── smtc.rs                   # SMTC manager、事件订阅、轮询、命令执行
    │   ├── wasapi.rs                 # 会话枚举兜底 + 系统/应用音量 + peak 门控
    │   ├── cover.rs                  # SMTC 缩略图 → BGRA + 主色提取
    │   ├── launch.rs                 # 点击封面：激活播放器窗口
    │   ├── appname.rs               # 运行时显示名解析（系统应用目录本地化名 / exe 版本信息 / 父进程宿主 / 映像名，无静态表）
    │   ├── shellapps.rs             # Windows 应用目录：开始菜单本地化名、AppID/exe 路径、快捷方式目标 exe
    │   └── appid.rs                  # AUMID → (pid, 进程映像名) 运行时反查（v2.2.0 / 2026-12-28）
    │
    ├── taskbar/
    │   ├── mod.rs                    # TaskbarService 门面
    │   ├── geometry.rs               # 纯函数：探测 → TaskbarGeometry
    │   ├── host.rs                   # 分层窗口创建/挂载/移动/显隐
    │   └── watcher.rs                # SetWinEventHook + 500ms 轮询 + TaskbarCreated
    │
    ├── render/
    │   ├── mod.rs                    # Renderer 门面：present(&AppState)
    │   ├── d2d.rs                    # D2D/DWrite 工厂与设备资源生命周期
    │   ├── text.rs                   # 文本格式、测量、省略号截断、逐字切片
    │   ├── layout.rs                 # 纯函数：AppState + 尺寸 + DPI → WidgetLayout
    │   ├── painter.rs                # 按 WidgetLayout 绘制各元素
    │   ├── cover_cache.rs            # WIC 解码 + D2D 位图缓存（LRU 8）
    │   ├── sampler.rs                # BitBlt 采样 → 亮度 → Theme（含自遮挡剔除）
    │   ├── blur.rs                   # 3×box blur + 边缘填充
    │   └── theme.rs                  # Theme 结构与对比度计算
    │
    ├── lyric/
    │   ├── mod.rs                    # LyricEngine 线程入口 + 状态机
    │   ├── parser.rs                 # LRC / 增强 LRC 解析（手写状态机）
    │   ├── interp.rs                 # 逐字切分与时间插值
    │   ├── provider.rs               # LyricProvider trait + 调度
    │   ├── lrclib.rs                 # LrclibProvider 实现
    │   ├── net.rs                    # WinHTTP GET 封装
    │   ├── cache.rs                  # 内存 LRU + 磁盘缓存 + 负缓存
    │   └── locate.rs                 # 本地 .lrc 查找（歌词目录匹配）
    │
    ├── ui/
    │   ├── mod.rs
    │   ├── widget_wnd.rs             # 小组件窗口过程（消息分发）
    │   ├── hit.rs                    # 纯函数：点 → HitTarget
    │   ├── interaction.rs            # 悬停/拖动/HUD/双击防抖 状态机
    │   ├── tray.rs                   # 托盘图标 + 消息处理
    │   ├── menu.rs                   # 菜单模型：文案 / 图标 / 尺寸 / 定位 / 命中 / 键盘遍历
    │   ├── flyout.rs                 # Win11 jump list 风格自绘弹出层（分层窗口 + 非模态）
    │   └── hotkey.rs                 # RegisterHotKey 注册/注销/冲突检测
    │
    └── settings/
        ├── mod.rs                    # SettingsService 门面
        ├── window.rs                 # 设置宿主窗口 + 布局 + 关闭语义
        ├── webview.rs                # WebView2 环境/控制器初始化与预检
        ├── bridge.rs                 # JS↔Rust 消息协议（serde）
        └── assets.rs                 # 内嵌 HTML 组装（含 i18n 注入）
```

### 5.1 每个文件的职责（摘要）

| 文件 | 职责 | 预估行数 |
| --- | --- | --- |
| `main.rs` | `SetProcessDpiAwarenessContext` → 日志 → 单实例 → `CoInitializeEx(STA)` → 构建 `App` → `GetMessageW` 泵 | 160 |
| `app.rs` | 持有 `AppState`，`reduce(AppEvent) -> Vec<Effect>`，执行 Effect（调渲染/调服务/存配置） | 420 |
| `event.rs` | `AppEvent` / `MediaCommand` / `LyricRequest` / `Effect` 定义；`EventSink` 封装 mpsc + PostMessage 唤醒 | 200 |
| `log.rs` | 全局 `OnceLock<Mutex<File>>`，`log_info!/log_warn!/log_err!` 宏，10 MB 轮转，panic hook 落盘 | 140 |
| `i18n.rs` | `Lang` 枚举、`t(key)` 查表、`detect_system_lang()` | 120 |
| `config/mod.rs` | `Config::load()`（缺失/损坏 → 默认值 + 备份损坏文件）、`save()`（写 `.tmp` 后 `MoveFileExW` 原子替换） | 200 |
| `config/defaults.rs` | 所有 `Default` 实现 + 6 组默认热键 + 版本迁移 | 180 |
| `config/autostart.rs` | `RegOpenKeyExW(HKCU, Run)` / `RegSetValueExW` / `RegDeleteValueW` / `RegQueryValueExW` 校验真实状态 | 110 |
| `platform/com.rs` | `ComApartment`（RAII，Drop 时 `CoUninitialize`）、`winrt_join()` 薄封装 + 超时日志 | 90 |
| `platform/wide.rs` | `to_wide(&str) -> Vec<u16>`、`from_wide(&[u16]) -> String`、`pcwstr!` | 60 |
| `platform/dpi.rs` | `EnumDisplayMonitors` → `Vec<MonitorInfo>`、`GetDpiForWindow`、`scale_for(dpi)` | 130 |
| `platform/wake.rs` | `WakeHwnd(HWND)` + `unsafe impl Send/Sync`、`EventSink::send()` | 70 |
| `platform/single_instance.rs` | `CreateMutexW(Local\Barline.SingleInstance)`、`ERROR_ALREADY_EXISTS` → 找已有窗口 → `PostMessageW(WM_BARLINE_SHOW_SETTINGS)` → 退出 | 100 |
| `media/smtc.rs` | MTA 线程主循环：manager 获取、4 个事件订阅、500ms 轮询、命令执行、元数据 diff | 460 |
| `media/wasapi.rs` | 全活动渲染设备音频会话枚举（检测列表）、默认设备全部在出声应用 + 会话仍在应用（兜底 / 暂停粘性 / 暂停抑制）、`GetProcessId` → 进程名、peak 门控、系统/应用音量设置 | 340 |
| `media/cover.rs` | `IRandomAccessStreamReference::OpenReadAsync().join()` → `DataReader` → `Vec<u8>` → WIC 缩放解码 → BGRA + 主色 | 240 |
| `media/launch.rs` | AUMID/进程名 → 枚举顶层窗口（`EnumWindows` + `GetWindowThreadProcessId`）→ `ShowWindow(SW_RESTORE)` + `SetForegroundWindow`；失败 → Bing | 200 |
| `media/shellapps.rs` | `shell:AppsFolder` 枚举开始菜单应用（本地化名 / AppID / exe 路径）、解析 `{已知文件夹}\相对路径`、开始菜单快捷方式 AppID → 目标 exe；5 分钟缓存 | 430 |
| `media/appname.rs` | 运行时显示名解析：系统应用目录本地化名 → 通用容器宿主 → exe 版本资源 `ProductName`/`FileDescription` → 父进程宿主 → 映像名；`(pid,image)` 缓存 300s；`mediaNames` 动态生成 | 360 |
| `media/appid.rs` | AUMID → `(pid, 映像名)`：窗口属性 `PKEY_AppUserModel.ID` + 进程 AUMID 扫描，多条目 30s 缓存 | 270 |
| `taskbar/geometry.rs` | 纯函数 `probe() -> Option<TaskbarGeometry>`（含四方位、自动隐藏、DPI、多屏） | 260 |
| `taskbar/host.rs` | 窗口类注册、`CreateWindowExW`、`UpdateLayeredWindow` 呈现、定位、显隐、z-order 维持 | 320 |
| `taskbar/watcher.rs` | `SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE)` + `SetTimer(500ms)` + `TaskbarCreated` 处理 | 220 |
| `render/d2d.rs` | 工厂单例、WIC bitmap render target 创建/重建、资源释放顺序 | 260 |
| `render/text.rs` | 4 个 `IDWriteTextFormat`、`measure()`、`ellipsis()`、`slice_by_word()` | 240 |
| `render/layout.rs` | 纯函数布局（三种形态 + 四方位旋转矩阵 + 命中区外扩） | 340 |
| `render/painter.rs` | 逐元素绘制（封面/标题/歌手/按钮/进度/歌词扫光/HUD/占位） | 480 |
| `render/cover_cache.rs` | `HashMap<CoverKey, ID2D1Bitmap>` + LRU 淘汰 | 180 |
| `render/sampler.rs` | 抓屏、自遮挡剔除（alpha 掩码）、加权亮度、300ms 节流 | 260 |
| `render/blur.rs` | 可分离 box blur ×3、掩码空洞填充 | 160 |
| `render/theme.rs` | `Theme` 计算、WCAG 对比度、强调色回退 | 140 |
| `lyric/mod.rs` | 请求代次管理、状态机（Loading/Ready/Missing/Failed）、重试退避 | 300 |
| `lyric/parser.rs` | LRC 状态机（行标签/字标签/多标签/offset/元数据） | 320 |
| `lyric/interp.rs` | 切分单元、等分插值、二分查找当前行/当前字 | 220 |
| `lyric/provider.rs` | `LyricProvider` trait、`ProviderChain` | 90 |
| `lyric/lrclib.rs` | `/api/get` 请求构造 + 响应解析 + 错误分类 | 180 |
| `lyric/net.rs` | WinHTTP：open/connect/openrequest/send/receive/read + 超时 + UA | 220 |
| `lyric/cache.rs` | 内存 LRU(8) + 磁盘 `<数据目录>\lyrics-cache`（默认 `<exe 同级>\data\lyrics-cache`） + 负缓存 24h | 240 |
| `lyric/locate.rs` | 歌词目录扫描、文件名归一化匹配 | 160 |
| `ui/widget_wnd.rs` | WndProc：鼠标/滚轮/定时器/`WM_APP_BARLINE`/`TaskbarCreated` | 420 |
| `ui/hit.rs` | 纯函数 `hit_test(&WidgetLayout, x, y) -> HitTarget` | 90 |
| `ui/interaction.rs` | Hover/Seeking/VolumeHUD/双击防抖 状态机 | 260 |
| `ui/tray.rs` | `Shell_NotifyIconW` 增删改 + `WM_APP` 回调分发（v1.20.0 G5：不再自带菜单，右键转给共用的 flyout） | 437 |
| `ui/menu.rs` | 菜单模型（小组件与托盘共用）：五项文案 + 图标字形 + `MenuMetrics` / `card_width` / `place_menu`（贴任务栏四方位）/ `place_menu_at_cursor`（右下>右上>左下>左上）/ 命中与键盘遍历 + `MenuOrigin` + 命令映射 + i18n（v1.20.0 G3/G4/G5） | 845 |
| `ui/flyout.rs` | Win11 jump list 风格自绘分层窗口：圆角卡片 / 贴边轻阴影 / 图标列 / hover、180ms 滑入 + 110ms 下滑淡出、动画同步逐帧（不挂计时器 / 不靠消息泵推帧）、结果用消息回投；小组件与托盘两处共用；不抢鼠标捕获、失焦关闭、阴影环穿透、`close_now` 关旧开新（v1.20.0 G4/G5） | 1237 |
| `ui/hotkey.rs` | 注册 6 组、注销、冲突检测（`RegisterHotKey` 返回 `Err` 判定） | 180 |
| `settings/window.rs` | 宿主窗口、`WM_SIZE` → `SetBounds`、关闭即销毁 | 260 |
| `settings/webview.rs` | 预检 → 环境 → 控制器 → 导航 → 事件挂载 | 300 |
| `settings/bridge.rs` | `Incoming`（JS→Rust）serde 定义 + `state_json()`（Rust→JS）+ 白名单校验 | 280 |
| `settings/assets.rs` | `include_str!` 拼装 HTML、注入初始配置与语言 | 100 |

**总计约 11,000 行 Rust + 约 1,200 行 HTML/CSS/JS。**

---

## 6. 线程模型与 COM 初始化

### 6.1 线程清单（共 5 条，T4 按需启停）

| # | 名称 | 套间 | 职责 | 生命周期 |
| --- | --- | --- | --- | --- |
| T0 | `main` / UI | **STA**（`COINIT_APARTMENTTHREADED`） | 消息泵、所有窗口（小组件/消息窗/托盘/设置）、D2D 渲染、采样、交互状态机、配置读写 | 进程全程 |
| T1 | `media` | **MTA**（`COINIT_MULTITHREADED`） | SMTC manager 持有、事件订阅回调、500ms 轮询、播控命令执行、WASAPI 会话枚举与音量 | 进程全程，`stack_size(512 KB)` |
| T2 | `lyric` | **MTA** | 本地 .lrc 扫描、WinHTTP 请求、解析、缓存读写 | 进程全程，`stack_size(256 KB)` |
| T3 | `bg-sample` | **MTA** | 抓屏 + 亮度 + 模糊背景生产（仅在"需要背景"时活跃） | 进程全程，`stack_size(256 KB)`，空闲时 `recv()` 阻塞（0 CPU） |
| T4 | `barline-wheel-hook` | —（不初始化 COM） | 悬停期间安装 `WH_MOUSE_LL` 低级鼠标钩子、跑自己的消息循环、把滚轮转成 `WM_BARLINE_WHEEL` | **按需**：指针进入小组件时创建，离开 / 菜单弹出前 `WM_QUIT` + `join` 退出 |

**为什么 T0 必须是 STA**：WebView2 的 `ICoreWebView2Controller` 要求宿主线程是 STA，
且必须与承载窗口在同一线程（`SetParentWindow` 与消息泵耦合）。SMTC 若也在 STA 上
`join()` 会死锁（见 H5），所以媒体必须独立到 MTA。

**为什么 T3 单独存在**：`BitBlt` 全屏区域 + box blur 单次约 0.3–0.8 ms，但会**阻塞 UI 线程**。
放在独立线程后，UI 线程只做 `UpdateLayeredWindow`，帧时间稳定。T3 通过 `EventSink` 回送
`AppEvent::BackdropReady`。

**为什么 T4 单独存在**：`WH_MOUSE_LL` 的回调由**安装它的线程**取消息执行。挂在 T0 上时，
菜单入场 / 收起那 180 / 110ms 的同步 `sleep` 会让钩子回调无法返回，系统按
`LowLevelHooksTimeout` 等待，整机鼠标输入一起被拖住（2026-12 G4 修复，详见 §10.7 / §13.15）。
T4 只碰 `WIDGET_HWND` 原子量与 `PostMessageW`，不读 `App` 状态，也不初始化 COM。

### 6.2 线程间通信

```
                 ┌──────────────────────────────┐
   T1 media ────►│                              │
   T2 lyric ────►│   EventSink (mpsc + PostMessage)  ───► T0 UI 线程
   T3 sample ───►│                              │
   T0 自身 ─────►│                              │
                 └──────────────────────────────┘

   T0 ──(MediaCommand mpsc)──► T1
   T0 ──(LyricRequest mpsc)──► T2
   T0 ──(SampleRequest mpsc)─► T3
```

**关键设计：mpsc 无法唤醒消息泵**，所以每条回传通道都要"投递 + PostMessage"：

```rust
// src/platform/wake.rs
use std::sync::mpsc::{channel, Receiver, Sender};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_BARLINE_WAKE: u32 = WM_APP + 1;

/// HWND 不实现 Send/Sync（见 §2.2 第 10 条），必须显式包装。
/// SAFETY: PostMessageW 是线程安全 API，Windows 保证可跨线程向窗口投递消息；
/// 句柄失效（窗口销毁）时 PostMessageW 返回 Err，调用方忽略即可。
#[derive(Clone, Copy)]
pub struct WakeHwnd(pub HWND);
unsafe impl Send for WakeHwnd {}
unsafe impl Sync for WakeHwnd {}

#[derive(Clone)]
pub struct EventSink<T: Send + 'static> {
    tx: Sender<T>,
    wake: WakeHwnd,
}

impl<T: Send + 'static> EventSink<T> {
    pub fn new(wake: WakeHwnd) -> (Self, Receiver<T>) {
        let (tx, rx) = channel();
        (Self { tx, wake }, rx)
    }

    /// 从任意线程投递事件并唤醒 UI 线程。永不 panic。
    pub fn send(&self, evt: T) {
        if self.tx.send(evt).is_err() {
            return; // UI 线程已退出，静默丢弃
        }
        // SAFETY: 见 WakeHwnd 注释
        unsafe {
            let _ = PostMessageW(Some(self.wake.0), WM_BARLINE_WAKE, WPARAM(0), LPARAM(0));
        }
    }
}
```

UI 线程侧：建一个 `HWND_MESSAGE` 的隐藏消息窗（`CreateWindowExW(.., HWND_MESSAGE, ..)`），
它的 WndProc 收到 `WM_BARLINE_WAKE` 时执行 `while let Ok(e) = rx.try_recv() { app.reduce(e) }`。

### 6.3 COM 初始化与 `join()` 的正确位置

| 线程 | 初始化 | 释放 |
| --- | --- | --- |
| T0 | `CoInitializeEx(None, COINIT_APARTMENTTHREADED)` | 消息泵退出后 `CoUninitialize()` |
| T1 | `CoInitializeEx(None, COINIT_MULTITHREADED)` | 线程结束前 `CoUninitialize()` |
| T2 | 不需要 COM（WinHTTP 不是 COM） | — |
| T3 | `CoInitializeEx(None, COINIT_MULTITHREADED)`（WIC 需要） | 线程结束前 |

**规则（写进代码注释，工程师必须遵守）：**

1. **`IAsyncOperation::join()` 只允许在 MTA 线程调用。**
   - 允许：T1（SMTC `RequestAsync` / `TryGetMediaPropertiesAsync` / `TryPlayAsync`…）、T3（WIC 异步操作）。
   - **禁止**：T0。在 STA 上 `join()` 会等待一个需要消息泵派发的完成回调 → 死锁。
2. 若 T0 必须发起 WinRT 异步（例如 WebView2 的 `CreateCoreWebView2EnvironmentWithOptions`），
   **不要用 `join()`**，改用 WebView2 的完成回调 handler（`ICoreWebView2CreateCoreWebView2EnvironmentCompletedHandler`），
   它在 STA 上通过消息泵自然回调——这是 WebView2 设计的用法。
3. `join()` 外层必须包一层计时日志：若单次 > 2s 记 `WARN`，> 5s 视为异常（见 §16 风险 R6）。
4. SMTC 的事件回调（`TypedEventHandler`）由系统线程池在 **MTA** 上派发，因此回调里可以安全地
   读取属性并发事件；**但不要在回调里做重活**（> 1 ms），只投递事件，重活在 T1 主循环做。

### 6.4 媒体线程主循环伪代码

```text
fn media_thread(cmd_rx, evt) {
    let _com = ComApartment::mta();
    let mgr  = loop {                       // 启动重试，最多 5 次指数退避
        match GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
            Ok(op) => match op.join() { Ok(m) => break m, Err(e) => { log_warn!(e); sleep(backoff) } },
            Err(e) => { log_warn!(e); sleep(backoff) }
        }
    };
    // 事件订阅（4 个），回调内只 send(AppEvent::SessionDirty)
    mgr.CurrentSessionChanged(handler_a)?;
    mgr.SessionsChanged(handler_b)?;
    // 会话级事件在会话出现/切换时挂载/卸载

    let mut last_poll = Instant::now();
    loop {
        match cmd_rx.recv_timeout(Duration::from_millis(50)) {
            Ok(MediaCommand::Quit) => break,
            Ok(cmd)                => execute(cmd, &mgr, &evt),   // 乐观更新已在 T0 做
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
        if last_poll.elapsed() >= Duration::from_millis(500) {
            last_poll = Instant::now();
            poll_once(&mgr, &evt);            // 读 PlaybackInfo / Timeline / 必要时 MediaProperties
        }
    }
}
```

`poll_once` 只在**字段实际变化**时发事件（diff），避免 500ms 一次的无意义重绘。

---

## 7. 核心数据结构

> **以下代码块是跨模块契约，工程师必须逐字段照抄，不得改名、不得改类型、不得省略字段。**
> 所有结构均放在对应模块的 `pub` 位置，`src/app.rs` 统一 `pub use`。

### 7.1 基础类型与媒体模型（`src/event.rs` 与 `src/media/mod.rs`）

```rust
use std::sync::Arc;
use std::time::Instant;

/// 毫秒。全项目时间统一用 i64 毫秒，禁止混用秒/f32。
pub type Ms = i64;

/// 曲目代次。单调递增，用于丢弃过期的歌词/封面异步结果。
pub type TrackId = u64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlaybackState {
    #[default]
    NoSession, // 无会话：小组件完全隐藏
    Paused,    // 暂停：保持显示，进度与扫光静止
    Playing,   // 播放中
    Fallback,        // 仅 WASAPI：显示"正在播放"+来源应用名，播控置灰
    FallbackPaused,  // 仅 WASAPI：停止出声但音频会话仍在，显示"已暂停"+来源应用名，播控置灰
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MediaSource {
    #[default]
    None,
    Smtc,
    Wasapi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RepeatMode {
    #[default]
    None,
    Track,
    List,
}

/// 曲目元数据。作为歌词缓存 key 使用（见 key()）。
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

/// 会话来源信息（用于"来自网易云音乐"与点击封面激活）。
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
    /// 原始缩略图字节的 FNV-1a 64 指纹（渲染位图缓存与帧指纹的键，见 §9.7）
    pub fingerprint: u64,
}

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
    pub const SYSTEM_ACCENT_FALLBACK: Rgb = Rgb::new(0x00, 0x78, 0xD4);
}

/// 小组件渲染所需的完整"当前播放"快照。UI 线程只读它，不再访问 COM。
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
    pub can_shuffle: bool,
    pub can_repeat: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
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
            can_shuffle: false,
            can_repeat: false,
            shuffle: false,
            repeat: RepeatMode::None,
            cover: None,
        }
    }
}

impl NowPlaying {
    /// UI 线程使用：按单调时钟外推到"此刻"的播放位置。
    /// 暂停/兜底态直接返回采样值，保证扫光停住（PRD P0-09）。
    pub fn position_now(&self) -> Ms {
        if self.state != PlaybackState::Playing {
            return self.position_ms;
        }
        let dur = self.track.as_ref().map(|t| t.duration_ms).unwrap_or(0);
        let elapsed = self.position_at.elapsed().as_millis() as Ms;
        let p = self.position_ms + elapsed;
        if dur > 0 { p.min(dur) } else { p }
    }
}
```

### 7.2 歌词模型（`src/lyric/mod.rs`）

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricKind {
    /// 无歌词（占位）
    #[default]
    None,
    /// 行级时间戳，逐字靠插值
    Line,
    /// 增强 LRC，带字级时间戳，真逐字
    Word,
}

#[derive(Debug, Clone, Default)]
pub struct LyricWord {
    /// 该字/词的文本（已切分，不含分隔符；分隔符并入前一个 unit）
    pub text: String,
    pub start_ms: Ms,
    pub end_ms: Ms,
}

#[derive(Debug, Clone, Default)]
pub struct LyricLine {
    pub start_ms: Ms,
    /// 下一行的 start_ms；最后一行 = start_ms + 5000
    pub end_ms: Ms,
    /// 整行纯文本（用于无扫光时的静态显示与测量）
    pub text: String,
    /// 切分后的单元序列。Word 类型来自 LRC 字标签；Line 类型由 interp 生成。
    pub words: Vec<LyricWord>,
}

#[derive(Debug, Clone, Default)]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub kind: LyricKind,
    /// 来自 [offset:] 标签，单位毫秒（正值表示歌词提前）
    pub offset_ms: Ms,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub by: String,
}

impl Lyrics {
    /// 二分查找当前行下标。t 已含 offset。
    /// 返回 None 表示还没到第一行。
    pub fn line_at(&self, t: Ms) -> Option<usize> {
        if self.lines.is_empty() {
            return None;
        }
        let idx = self.lines.partition_point(|l| l.start_ms <= t);
        if idx == 0 { None } else { Some(idx - 1) }
    }

    // v1.8.1（G6）：这里的 `word_progress(line_idx, t) -> (f32, usize)` 已删除——
    // 它算出来的进度**从来没有被画到屏幕上**（painter 另有一份内联实现），
    // 只剩 2 条单测在自证。扫光位置现在统一由渲染侧的
    // `lyric::sweep_offset(line, t) -> f32`（UTF-16 码元、连续值）给出，见 §12.3。
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LyricStatus {
    #[default]
    Idle,
    Loading,
    Ready,
    NotFound,
    NetworkError,
}

/// UI 线程持有的歌词状态。高度由 mode 决定，与 status 无关（PRD P0-16 无抖动）。
#[derive(Debug, Clone)]
pub struct LyricView {
    pub status: LyricStatus,
    pub track_id: TrackId,
    pub lyrics: Option<Arc<Lyrics>>,
    pub line_idx: Option<usize>,
    /// 已尝试重试次数（v1.4.0：0..=1）
    pub retry: u8,
}
```

### 7.3 布局模型（`src/render/layout.rs`）

```rust
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl RectF {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self { Self { x, y, w, h } }
    pub fn right(&self)  -> f32 { self.x + self.w }
    pub fn bottom(&self) -> f32 { self.y + self.h }
    pub fn center(&self) -> (f32, f32) { (self.x + self.w * 0.5, self.y + self.h * 0.5) }
    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && px < self.right() && py >= self.y && py < self.bottom()
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, (self.w - 2.0 * d).max(0.0), (self.h - 2.0 * d).max(0.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TaskbarEdge {
    #[default]
    Bottom,
    Top,
    Left,
    Right,
}

/// 小组件形态：决定信息区最小宽度（v1.1 起不再决定高度——高度恒为条带厚度；
/// v1.1.1 起行数固定单行，原 LyricMode 枚举删除）
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WidgetForm {
    /// 无歌词：信息区宽 = 歌名+歌手自然宽（不加长）
    #[default]
    Compact,
    /// 歌词开启：信息区宽至少 160 * scale，下行显示当前行歌词
    Lyric,
    /// 图标态（v1.14.0）：**完全没有媒体会话**时，整条小组件收成一个 34px 小方块，
    /// 里面只有双音符图标。除 `icon` / `icon_plate` 外所有矩形都是空矩形 ——
    /// 于是命中测试天然返回「空白区」，右键菜单 / 双击开设置 / 悬停背景
    /// 全部复用既有逻辑，不需要任何「图标态专用」分支。
    Icon,
}

impl WidgetForm {
    /// 是否图标态。**唯一判定入口**：绘制、布局、命中、可见性都从这里分流，
    /// 不要在各处写 `form == WidgetForm::Icon`（历史上分散判定栽过跟头）。
    pub fn is_icon(self) -> bool {
        matches!(self, WidgetForm::Icon)
    }
}

/// 布局结果。所有坐标都是**窗口客户区逻辑坐标**（未乘 DPI 的部分已乘好 scale）。
/// 当任务栏在左右两侧时，逻辑坐标仍是"水平布局"，由渲染层施加旋转变换。
#[derive(Debug, Clone, Default)]
pub struct WidgetLayout {
    pub form: WidgetForm,
    pub edge: TaskbarEdge,
    pub scale: f32,
    /// 逻辑宽高（已含 scale），= 物理像素尺寸（因为 DPI 感知下 1 逻辑像素 = 1 物理像素）
    pub width: i32,
    pub height: i32,
    /// 主行区域（封面+文本+按钮）
    pub main_row: RectF,
    pub cover: RectF,
    /// 上行歌名（歌手名在其右侧同排）
    pub title: RectF,
    /// 上行歌手名（自然宽超信息区一半时省略）
    pub artist: RectF,
    pub btn_prev: RectF,
    pub btn_toggle: RectF,
    pub btn_next: RectF,
    /// 进度条（悬停时 4px，否则 2px；这里给的是悬停态完整矩形，绘制时按高度收缩）
    pub progress: RectF,
    /// 下行单行歌词（form == Compact 或宽度动画未展开时为空矩形；v1.1.1 起无 lyric_next）
    pub lyric_cur: RectF,
    /// 命中区（比视觉区大，保证 ≥ 28×28 * scale，PRD §4.3 通用误触保护）
    pub hit_prev: RectF,
    pub hit_toggle: RectF,
    pub hit_next: RectF,
    pub hit_progress: RectF,
    pub hit_cover: RectF,
    // ---- 图标态（v1.14.0，其余形态下为空矩形）----
    /// 双音符图标外框：正方形，边长 `ICON_SIDE`（24）* scale，居中于底板
    pub icon: RectF,
    /// 悬停底板：图标态下占**整条**宽度 × `ICON_PLATE_SIDE`（34）* scale，垂直居中
    pub icon_plate: RectF,
}
```

**图标态的不变式**（`layout.rs` 的单测钉死）：除 `icon` / `icon_plate` 外，
`main_row` / `cover` / `title` / 三按钮 / `progress` / `lyric_cur` / 全部 `hit_*`
**必须是空矩形**。这是「图标态零专用分支」的实现基础 —— 命中测试落在空矩形上
自然返回 `HitTarget::None`，右键菜单与双击开设置因此直接复用既有逻辑。

**造型的唯一来源是 `src/render/icon_geom.rs`**，它被**双编译**：

```rust
// src/render/icon.rs
#[path = "icon_geom.rs"]
mod icon_geom;          // 运行时绘制（D2D）

// build.rs
include!("src/render/icon_geom.rs");   // 构建期生成 assets/icon.ico / icon_light.ico
```

同一份几何既画小组件、又生成 exe 资源与托盘用的多尺寸 ICO，所以「所有出口造型
一致」是编译期保证的，不靠人工对齐。几何参数（符头旋转椭圆、符干、平行四边形
符杠、下方横线、视觉居中平移 `NOTE_SHIFT_X`）与全部约束单测都在该文件里。

**v1.14.0 图标态 + 2026-12-06 换新**：图标为**白色满幅圆角方块**（圆角 = 22% 边长）
+ **紫 → 蓝 → 青 → 绿 → 黄 → 橙 → 红七档平滑渐变**；字形占白底边长的 **72%**，四周各留
14% 白边。静态出口由 `icon_geom::rasterize` 分层合成（白底不透明 + 字形混色），运行时由
`Frame::linear_gradient` 以同一组 `GRADIENT_STOPS` / `gradient_span()` 绘制；设置页品牌
SVG 同源，并加 1px `#E5E7EB` 非缩放描边。改图标只动 `src/render/icon_geom.rs`
（换色改 `GRADIENT_STOPS`，改比例改 `GLYPH_RATIO` / `BG_RADIUS`）。

### 7.4 主题与背景（`src/render/theme.rs`、`src/render/sampler.rs`）

```rust
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rgba {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Rgba {
    pub const TRANSPARENT: Rgba = Rgba { r: 0, g: 0, b: 0, a: 0 };
    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self { Self { r, g, b, a } }
    pub fn from_rgb(c: Rgb, a: u8) -> Self { Self { r: c.r, g: c.g, b: c.b, a } }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackgroundMode {
    #[default]
    Blur,
    Translucent,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Theme {
    /// 背景平均相对亮度（0..=1），调试用
    pub backdrop_luma: f32,
    /// 背景偏亮 → 文字/图标用深色
    pub on_light: bool,
    /// 主文字色（纯黑 0x0A0A0A 或纯白 0xFAFAFA）
    pub text: Rgb,
    /// 次要文字色（歌手、占位、非当前歌词）
    pub text_dim: Rgb,
    /// 强调色（封面主色或系统强调色或自定义）
    pub accent: Rgb,
    /// 悬停背景色（含 alpha）
    pub hover_bg: Rgba,
    /// 进度条轨道色
    pub track_bg: Rgba,
    /// 是否使用模糊背景
    pub use_blur: bool,
}

/// 背景模糊结果。由 T3 生产，UI 线程只读。
#[derive(Debug, Clone)]
pub struct BlurBuffer {
    pub width: u32,
    pub height: u32,
    /// 预乘 alpha 的 BGRA，尺寸 = 窗口物理尺寸（未降采样，模糊后再放大）
    pub bgra: Vec<u8>,
    /// 该缓冲对应的曲目/几何代次，避免用到过期背景
    pub geometry_epoch: u64,
}
```

### 7.5 配置（`src/config/mod.rs`）

```rust
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// 配置结构版本，用于未来迁移
    pub version: u32,
    pub appearance: AppearanceConfig,
    pub lyrics: LyricsConfig,
    pub volume: VolumeConfig,
    pub hotkeys: HotkeyConfig,
    pub general: GeneralConfig,
    pub window: WindowStateConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AppearanceConfig {
    pub background_mode: BackgroundMode,
    /// 强调色来源：封面 / 系统 / 自定义
    pub accent_source: AccentSource,
    /// 自定义强调色，形如 "#0078D4"
    pub accent_custom: String,
    // v1.2.2：`ui_scale` 已删除（死配置：渲染/布局层从未读取；高度锁死 48px 无法放大）
    /// 显示显示器：0 = 主显示器，否则为显示器序号
    pub monitor_index: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccentSource {
    #[default]
    Cover,
    System,
    Custom,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsConfig {
    pub enabled: bool,
    pub mode: LyricModeSerde,
    pub karaoke_sweep: bool,
    pub online_enabled: bool,
    /// 本地歌词搜索目录（绝对路径）。空数组表示只用默认目录。
    pub local_dirs: Vec<String>,
}

/// 独立的 serde 枚举，避免 render 层类型泄漏到配置层
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LyricModeSerde {
    #[default]
    TwoLine,
    OneLine,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct VolumeConfig {
    pub wheel_enabled: bool,
    pub scope: VolumeScope,
    /// 每格步进：0.01 / 0.02 / 0.05
    pub step: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VolumeScope {
    #[default]
    System,
    CurrentPlayer,
}

/// 一组热键绑定。modifiers 使用 MOD_* 位；vk 为虚拟键码；两者都为 0 表示未绑定。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub modifiers: u32,
    pub vk: u32,
}

impl HotkeyBinding {
    pub const NONE: Self = Self { modifiers: 0, vk: 0 };
    pub fn is_bound(&self) -> bool { self.vk != 0 }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct HotkeyConfig {
    pub enabled: bool,
    pub play_pause: HotkeyBinding,
    pub prev: HotkeyBinding,
    pub next: HotkeyBinding,
    pub toggle_lyrics: HotkeyBinding,
    pub mute: HotkeyBinding,
}

/// v1.19.0（G4）：`widget_hidden` 与 `double_click_open_settings` 均删除。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    /// v1.23.0（G2）：默认 `true`；只影响全新配置，老配置落盘值原样保留。
    pub autostart: bool,
    /// v1.19.0（G4 需求 12）：只对开机自启生效——开 = 自启拉起不弹任何窗口。
    pub start_minimized: bool,
    /// v1.23.0（G3）：关闭设置窗口时隐藏到托盘 / 退出程序；serde 短字符串 `hide` / `quit`。
    pub close_action: CloseAction,
    pub language: LangSerde,
    /// v2.6.0：托盘单击 / 双击与小组件双击共用 `ClickAction{none,open_app}`。
    /// 旧 `double_click` / `double_click_open_settings` 由 alias + Visitor 接住：
    /// 旧 `true` / `open_main` / `open_settings` 统一迁移为 `open_app`，`false` → `none`。
    pub tray_single_click: ClickAction,
    pub tray_double_click: ClickAction,
    #[serde(alias = "double_click", alias = "double_click_open_settings")]
    pub widget_double_click: ClickAction,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LangSerde {
    #[default]
    System,
    Zh,
    En,
}

/// 记忆的窗口/交互状态，重启后恢复
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowStateConfig {
    pub settings_w: i32,
    pub settings_h: i32,
    pub settings_x: i32,
    pub settings_y: i32,
    pub lyrics_visible: bool,
    pub lyrics_two_line: bool,
}
```

### 7.6 容量常量（写死，禁止散落魔法数）

```rust
// src/config/defaults.rs
pub mod limits {
    /// 封面解码目标尺寸（超过则缩放）。64×64 BGRA = 16 KB
    pub const COVER_DECODE_PX: u32 = 64;
    /// 封面位图缓存条数
    pub const COVER_CACHE_CAP: usize = 8;
    /// 歌词内存 LRU 条数
    pub const LYRIC_LRU_CAP: usize = 8;
    /// 磁盘歌词缓存保留天数
    pub const LYRIC_DISK_TTL_DAYS: i64 = 30;
    /// 负缓存保留小时数（PRD 6.2：同一曲目失败后 24h 内不再请求）
    pub const LYRIC_MISS_TTL_HOURS: i64 = 24;
    /// 在线歌词重试退避（毫秒）。**v1.4.0：表长即重试上限**，只留一次 3s
    pub const LYRIC_RETRY_BACKOFF_MS: [u64; 1] = [3_000];
    /// 小组件宽度范围（100% DPI 逻辑像素）
    pub const WIDGET_MIN_W: f32 = 200.0;
    pub const WIDGET_MAX_W: f32 = 340.0;
    /// 与托盘区左边缘的间距
    pub const TRAY_GAP: f32 = 8.0;
    /// 信息区最小宽度（逻辑像素；v1.1.1：信息区宽 = max(歌名+歌手自然宽, 此值)）
    pub const LYRIC_W: f32 = 160.0;
    /// 上行 / 下行行高（逻辑像素；48px 条带 = 8 + 16 + 16 + 8，文字块与 32px 封面同高）
    pub const LYRIC_LINE_H: f32 = 16.0;
    /// 上行内歌名与歌手名的横向间隔（逻辑像素）
    pub const TITLE_ARTIST_GAP: f32 = 6.0;
    /// 长歌词滚动（跑马灯）：两端停留时长（秒）/ 匀速速度（像素每秒）
    pub const MARQUEE_HOLD_SECS: f32 = 1.5;
    pub const MARQUEE_SPEED_PX: f32 = 30.0;
    /// 命中区最小边长
    pub const HIT_MIN: f32 = 28.0;
    /// 双击判定窗口
    pub const DOUBLE_CLICK_MS: u64 = 250;
    /// 拖动进入 Seeking 的阈值
    pub const SEEK_DRAG_PX: f32 = 3.0;
    pub const SEEK_DRAG_MS: u64 = 100;
    /// 背景采样节流
    pub const SAMPLE_THROTTLE_MS: u64 = 300;
    /// 任务栏轮询兜底周期
    pub const TASKBAR_POLL_MS: u32 = 500;
    /// 媒体轮询周期
    pub const MEDIA_POLL_MS: u64 = 500;
    /// 日志单文件上限
    pub const LOG_MAX_BYTES: u64 = 10 * 1024 * 1024;
}
```

### 7.7 应用状态（`src/app.rs`）

```rust
use crate::lyric::LyricView;
use crate::render::theme::Theme;
use crate::render::sampler::BlurBuffer;
use crate::render::layout::WidgetLayout;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HoverState {
    #[default]
    Idle,
    Hover,
    Seeking,
    VolumeHud,
}

#[derive(Debug, Clone, Default)]
pub struct AppState {
    pub playing: NowPlaying,
    pub lyrics: LyricView,
    pub theme: Theme,
    pub layout: WidgetLayout,
    /// 交互修饰态（PRD 机器 C）
    pub hover: HoverState,
    /// 任务栏自动隐藏且已收起（门控 1）
    /// v1.19.0 / G4b：原 `user_hidden`（用户隐藏小组件）已随功能整体删除
    pub taskbar_collapsed: bool,
    /// 最终可见性
    pub visible: bool,
    /// 拖动中的临时位置（毫秒），仅 Seeking 态有意义
    pub seek_preview_ms: Ms,
    /// 音量 HUD 当前值 0..=1
    pub volume_hud: f32,
    /// 音量 HUD 剩余毫秒
    pub volume_hud_left_ms: u32,
    /// 乐观更新的临时覆盖（1s 内未收到会话更新则回滚）
    pub optimistic: Option<OptimisticOverride>,
    /// 几何代次，尺寸/位置变化时 +1，用于丢弃过期背景
    pub geometry_epoch: u64,
    /// 模糊背景（仅 Hover 且 mode=Blur 时非 None）
    pub blur: Option<Arc<BlurBuffer>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptimisticOverride {
    pub kind: OptimisticKind,
    pub until_ms: u64, // 相对于启动的单调毫秒
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptimisticKind {
    Playing,
    Paused,
    NextTrack,
    PrevTrack,
}

impl AppState {
    /// PRD 5.2 可见性门控（v1.19.0 / G4b：小组件常显，只剩「任务栏收起」一门；
    /// `NoSession` 自 v1.14.0 起显示图标态，不再隐藏）
    pub fn compute_visible(&self) -> bool {
        if self.taskbar_collapsed { return false; }
        true
    }
}
```

### 7.8 类图

```mermaid
classDiagram
    class AppState {
        +NowPlaying playing
        +LyricView lyrics
        +Theme theme
        +WidgetLayout layout
        +HoverState hover
        +bool taskbar_collapsed
        +bool visible
        +Ms seek_preview_ms
        +f32 volume_hud
        +u32 volume_hud_left_ms
        +Option~OptimisticOverride~ optimistic
        +u64 geometry_epoch
        +Option~Arc~BlurBuffer~~ blur
        +compute_visible() bool
    }

    class NowPlaying {
        +TrackId track_id
        +Option~Track~ track
        +MediaSessionInfo session
        +PlaybackState state
        +Ms position_ms
        +Instant position_at
        +bool can_prev
        +bool can_next
        +bool can_seek
        +bool can_shuffle
        +bool can_repeat
        +bool shuffle
        +RepeatMode repeat
        +Option~Arc~CoverImage~~ cover
        +position_now() Ms
    }

    class Track {
        +String title
        +String artist
        +String album
        +Ms duration_ms
        +key() String
    }

    class MediaSessionInfo {
        +String aumid
        +String app_name
        +u32 process_id
        +String process_name
        +MediaSource source
    }

    class CoverImage {
        +u32 width
        +u32 height
        +Vec~u8~ bgra
        +Rgb dominant
    }

    class Lyrics {
        +Vec~LyricLine~ lines
        +LyricKind kind
        +Ms offset_ms
        +String title
        +String artist
        +line_at(t) Option~usize~
    }

    class LyricLine {
        +Ms start_ms
        +Ms end_ms
        +String text
        +Vec~LyricWord~ words
    }

    class LyricWord {
        +String text
        +Ms start_ms
        +Ms end_ms
    }

    class LyricView {
        +LyricStatus status
        +TrackId track_id
        +Option~Arc~Lyrics~~ lyrics
        +Option~usize~ line_idx
        +u8 retry
    }

    class WidgetLayout {
        +WidgetForm form
        +TaskbarEdge edge
        +f32 scale
        +i32 width
        +i32 height
        +RectF main_row
        +RectF cover
        +RectF title
        +RectF artist
        +RectF progress
        +RectF lyric_cur
        +RectF hit_prev
        +RectF hit_toggle
        +RectF hit_next
    }

    class Theme {
        +f32 backdrop_luma
        +bool on_light
        +Rgb text
        +Rgb text_dim
        +Rgb accent
        +Rgba hover_bg
        +Rgba track_bg
        +bool use_blur
    }

    class Config {
        +u32 version
        +AppearanceConfig appearance
        +LyricsConfig lyrics
        +VolumeConfig volume
        +HotkeyConfig hotkeys
        +GeneralConfig general
        +WindowStateConfig window
    }

    class HotkeyConfig {
        +bool enabled
        +HotkeyBinding play_pause
        +HotkeyBinding prev
        +HotkeyBinding next
        +HotkeyBinding toggle_lyrics
        +HotkeyBinding mute
    }

    class EventSink~T~ {
        +send(evt)
    }

    class MediaService {
        +spawn(EventSink) JoinHandle
        +cmd() Sender~MediaCommand~
    }

    class LyricEngine {
        +spawn(EventSink) JoinHandle
        +request() Sender~LyricRequest~
    }

    class TaskbarHost {
        +attach() Result
        +apply_geometry(TaskbarGeometry)
        +present(HDC, x, y, w, h)
        +set_visible(bool)
    }

    class Renderer {
        +resize(w, h, dpi)
        +render(AppState) HDC
    }

    class Sampler {
        +request(rect, epoch)
        +apply_theme()
    }

    class SettingsWindow {
        +open(Config, json)
        +push(json: &str)
        +push_last()
    }

    AppState "1" *-- "1" NowPlaying
    AppState "1" *-- "1" LyricView
    AppState "1" *-- "1" Theme
    AppState "1" *-- "1" WidgetLayout
    NowPlaying "1" *-- "0..1" Track
    NowPlaying "1" *-- "1" MediaSessionInfo
    NowPlaying "1" *-- "0..1" CoverImage
    LyricView "1" *-- "0..1" Lyrics
    Lyrics "1" *-- "*" LyricLine
    LyricLine "1" *-- "*" LyricWord
    Config "1" *-- "1" HotkeyConfig
    MediaService ..> EventSink : 发送 AppEvent
    LyricEngine ..> EventSink : 发送 AppEvent
    Sampler ..> EventSink : 发送 AppEvent
    TaskbarHost ..> Renderer : 呈现位图
    Renderer ..> AppState : 只读
```

---

## 8. 消息枚举（模块间唯一耦合点）

### 8.1 `AppEvent`（所有工作线程 → UI 线程）

> **v1.8.1（G6 清理）**：本节与 §8.2 已按**代码现状**重写。原文列着一批
> `M1 时代的接口预留`，其中 9 个 `AppEvent` 变体与 6 个 `Effect` 变体**一个发射 / 构造点
> 都没有**（对应行为早已改成方法直调，例如 `widget_wnd` 直接调
> `App::on_taskbar_created`）。「文档与代码不一致」比死代码更危险——下一轮会把它当成
> 契约引用，所以本轮随代码一起收口。
>
> 删掉的 9 个 `AppEvent` 变体：`FallbackSession` / `LyricRetryDue` / `TaskbarGeometry` /
> `TaskbarCreated` / `DisplayChanged` / `ConfigChanged` / `SecondInstanceLaunched` /
> `Tick` / `Quit`（24 → **15**）。删掉后 `App::reduce()` **没有兜底臂**：新增变体会
> 直接编译失败，逼着实现方补齐语义。

```rust
// src/event.rs
use std::sync::Arc;
use crate::config::Config;
use crate::lyric::{LyricMissReason, Lyrics};
use crate::media::{Ms, NowPlaying, Track, TrackId};
use crate::render::theme::Theme;

#[derive(Debug, Clone)]
pub enum AppEvent {
    // ---------------- 媒体（T1 → T0） ----------------
    /// 当前播放快照变化（已做 diff，字段无变化不会发）
    NowPlaying(Box<NowPlaying>),
    /// 会话全部消失
    SessionCleared,
    /// 播控命令执行结果（用于回滚乐观更新）
    CommandResult { kind: MediaCommandKind, ok: bool },

    // ---------------- 歌词（T2 → T0） ----------------
    LyricLoading { track_id: TrackId },
    LyricReady { track_id: TrackId, lyrics: Arc<Lyrics> },
    LyricMissing { track_id: TrackId, reason: LyricMissReason },

    // ---------------- 背景（T3 → T0） ----------------
    /// 背景采样结果（`blur` 字段 v1.1.11 随模糊背景整链删除）
    BackdropReady { epoch: u64, theme: Theme },

    // ---------------- 用户输入 ----------------
    Hotkey(HotkeyAction),
    TrayCommand(TrayCommand),
    /// 小组件窗口内产生的交互（由 widget_wnd 内部状态机产出）
    WidgetInput(WidgetInput),

    // ---------------- 配置 / 设置页 ----------------
    /// 设置页请求打开 / 关闭
    SettingsOpenRequest,
    SettingsClosed,
    /// WebView2 就绪（controller 已拿到）
    SettingsWebViewReady,
    /// WebView2 创建失败（未安装运行时等）
    SettingsWebViewFailed(String),
    /// 设置页 JS 发来的一条 JSON
    SettingsMessage(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    PlayPause,
    Prev,
    Next,
    ToggleLyrics,
    Mute,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayCommand {
    OpenMain,
    OpenSettings,
    Quit,
}

/// 小组件窗口内部状态机产出、需要进入 reduce 的语义化输入
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WidgetInput {
    HoverEnter,
    HoverLeave,
    ClickPlayPause,
    ClickPrev,
    ClickNext,
    ClickCover,
    SeekBegin,
    SeekPreview(f32),   // 0.0..=1.0
    SeekCommit(f32),
    SeekCancel,
    Wheel { delta: i32 },
    VolumeHudExpired,
    ToggleLyricsFromMenu,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommandKind {
    PlayPause,
    Next,
    Prev,
    Seek,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LyricMissReason {
    /// 本地与在线都没有
    NotFound,
    /// 网络失败（会重试）
    NetworkError,
    /// 用户关闭了在线歌词且无本地文件
    OnlineDisabled,
    /// 播放器未上报足够元数据（无标题/无时长）
    InsufficientMetadata,
}
```

### 8.2 `Effect`（UI 线程需要产生的副作用）

`reduce()` 保持纯函数，返回 `Vec<Effect>` 由 `App::apply()` 执行。

> **v1.8.1（G6 清理）**：删掉 6 个**零构造**的变体（`SetVisible` / `MoveWindow` /
> `ResizeTarget` / `RequestBackdrop` / `SettingsPush` / `CloseSettings`）与从来不存在于代码里的
> `DropBackdrop`。窗口可见性 / 几何由 `relayout_with()` 内部直接调
> `TaskbarHost::set_visible` / `apply_geometry`；背景采样由 `request_backdrop()` 直接调；
> 设置页关闭由 `SettingsService::close()` 直接调。`apply()` 也**没有兜底臂**。
>
> `SaveConfig` 的注释也一并纠正：它**不做去抖**（全仓没有 300ms 去抖实现，另一处
> 300ms 是 `SAMPLE_THROTTLE_MS`，与落盘无关），是 **tmp + 原子 rename 的同步写盘**。

```rust
#[derive(Debug, Clone)]
pub enum Effect {
    /// 重新计算并应用布局 + 重绘
    Relayout,
    /// 只重绘（布局不变）
    Redraw,
    /// 向媒体线程发命令
    Media(MediaCommand),
    /// 向歌词线程发请求
    Lyric(LyricRequest),
    /// 保存配置（同步写盘：tmp + 原子 rename；不做去抖）
    SaveConfig(Box<Config>),
    /// 打开设置页（附入口；已开过优先上次分区）
    OpenSettings(SettingsEntry),
    /// 打开设置页并强制落到入口默认分区（托盘/小组件「主界面 / 设置」）
    OpenSettingsAt(SettingsEntry),
    /// 重新注册热键
    RebindHotkeys,
    /// 更新托盘菜单语言
    RefreshTrayMenu,
    /// 退出进程
    Quit,
}

/// v1.8.1（G6）：`Mute` 变体删除——静音一直走 WASAPI（`App::reduce_hotkey`），
/// SMTC 侧的 `Mute` 分支只是记一条 debug 日志后 return，从未被构造过。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaCommand {
    PlayPause,
    Next,
    Prev,
    Seek(Ms),
    /// 强制重新读取一次会话（用于乐观更新回滚校验）
    Refresh,
    /// 全屏冻结（v1.5.5 / G3.5）：暂停 / 恢复媒体线程的分层轮询
    SetPaused(bool),
    Quit,
}

#[derive(Debug, Clone)]
pub struct LyricRequest {
    pub track_id: TrackId,
    pub track: crate::media::Track,
    /// 已知的本地歌词目录（来自 Config）
    pub local_dirs: Vec<String>,
    pub online_enabled: bool,
    /// 在线歌词落盘（v1.7.0）
    pub write_back: bool,
    /// 歌词查询顺序（v1.8.0 引入；本轮设置页改为两档）：true = 本地歌词目录优先，false = 内存/磁盘缓存优先
    pub local_first: bool,
    /// 是否为重试
    pub retry: bool,
}
```

### 8.3 事件流总览

```mermaid
sequenceDiagram
    autonumber
    participant U as 用户
    participant W as widget_wnd (T0)
    participant A as App::reduce (T0)
    participant M as media thread (T1)
    participant L as lyric thread (T2)
    participant S as sampler (T3)
    participant H as TaskbarHost (T0)

    Note over M: 启动时 RequestAsync().join()
    M-->>A: AppEvent::NowPlaying(snapshot)
    A->>A: 更新 state.playing / 计算 visible
    A->>L: Effect::Lyric(request)
    A->>S: request_backdrop()（直调；v1.8.1 起不再是 Effect）
    A->>H: relayout_with() → Host::apply_geometry / set_visible
    A->>A: Effect::Redraw → Renderer::render
    H->>H: UpdateLayeredWindow

    L-->>A: AppEvent::LyricLoading
    A->>A: state.lyrics.status = Loading（高度不变）
    L->>L: locate() → parse() → provider() → cache.put()
    L-->>A: AppEvent::LyricReady
    A->>A: state.lyrics = Ready
    A->>H: Effect::Redraw

    S-->>A: AppEvent::BackdropReady{epoch, theme}
    A->>A: state.theme
    A->>H: Effect::Redraw

    U->>W: WM_MOUSEMOVE 进入
    W->>W: TrackMouseEvent + 启动 120ms 淡入定时器
    W->>A: WidgetInput::HoverEnter
    A->>A: state.hover = Hover
    A->>S: request_backdrop()（直调）
    A->>H: Effect::Redraw

    U->>W: WM_LBUTTONDOWN 在 ⏸
    W->>W: hit_test → HitTarget::PlayPause
    W->>A: WidgetInput::ClickPlayPause
    A->>A: optimistic = Playing(until +1000ms)
    A->>H: Effect::Redraw（图标立即变 ▶）
    A->>M: Effect::Media(PlayPause)
    M->>M: session.TryPauseAsync().join()
    M-->>A: AppEvent::CommandResult{ok}
    M-->>A: AppEvent::NowPlaying(新快照)
    A->>A: 清除 optimistic

    U->>W: WM_MOUSEWHEEL
    W->>A: WidgetInput::Wheel{delta}
    A->>A: hover = VolumeHud, volume_hud_left_ms = 1500
    A->>M: Effect::Media(SetPaused) / WASAPI 音量直调（无 Mute 命令）
    A->>H: Effect::Redraw（HUD 浮层）
```

---

## 9. 关键 Win32 / WinRT API 清单

> 全部签名来自 `windows-0.62.2` 与 `webview2-com-sys-0.39.1` 生成源码，**已核对**。
> 表中 `feature` 列是使用该 API 必须开启的 `windows` feature。

### 9.1 任务栏几何

| 能力 | API | 签名要点 | feature |
| --- | --- | --- | --- |
| 找任务栏 | `FindWindowW(Some(w!("Shell_TrayWnd")), PCWSTR::null())` | 返回 `Result<HWND>` | `Win32_UI_WindowsAndMessaging` |
| 找托盘区 | `FindWindowExW(Some(tray), None, w!("TrayNotifyWnd"), PCWSTR::null())` | `P2,P3: Param<PCWSTR>`，返回 `Result<HWND>` | 同上 |
| 任务栏矩形 | `GetWindowRect(tray_or_taskbar, &mut RECT)` | `-> Result<()>` | 同上 |
| 任务栏方位/自动隐藏 | `SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd)` → `abd.uEdge`、`abd.rc`；`SHAppBarMessage(ABM_GETSTATE, &mut abd)` → `ABS_AUTOHIDE`(1) / `ABS_ALWAYSONTOP`(2) | `APPBARDATA { cbSize, hWnd, uCallbackMessage, uEdge, rc, lParam }`，**必须先 `cbSize = size_of::<APPBARDATA>()`** | `Win32_UI_Shell` |
| 显示器信息 | `MonitorFromWindow` / `MonitorFromPoint` / `GetMonitorInfoW(hmon, &mut MONITORINFO)` | `MONITORINFO.cbSize` 必须设置 | `Win32_Graphics_Gdi` |
| DPI | `GetDpiForWindow(hwnd) -> u32`；`GetDpiForMonitor` | — | `Win32_UI_HiDpi` |
| 进程 DPI 感知 | `SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) -> Result<()>` | 必须在创建任何窗口前调用 | `Win32_UI_HiDpi` |
| 窗口物理边界（无 DWM 阴影） | `DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, ptr, 16)` | — | `Win32_Graphics_Dwm` |

### 9.2 分层窗口与呈现

| 能力 | API | 签名要点 |
| --- | --- | --- |
| 创建窗口 | `CreateWindowExW(exstyle, class, name, style, x, y, w, h, parent: Option<HWND>, hmenu: Option<HMENU>, hinst: Option<HINSTANCE>, lpparam: Option<*const c_void>) -> Result<HWND>` | 返回 `Result`，非空指针 |
| 呈现 | `UpdateLayeredWindow(hwnd, hdcdst: Option<HDC>, pptdst: Option<*const POINT>, psize: Option<*const SIZE>, hdcsrc: Option<HDC>, pptsrc: Option<*const POINT>, crkey: COLORREF, pblend: Option<*const BLENDFUNCTION>, dwflags: UPDATE_LAYERED_WINDOW_FLAGS) -> Result<()>` | **`crkey` 不是 Option**；`dwflags = ULW_ALPHA`(2) |
| 混合函数 | `BLENDFUNCTION { BlendOp: AC_SRC_OVER(0), BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA(1) }` | `AC_SRC_ALPHA = 1u32`，字段是 `u8` |
| 窗口样式常量 | `WS_CHILD`（v1.15.0 默认）、`WS_POPUP`（回退）、`WS_EX_LAYERED`、`WS_EX_TOOLWINDOW`、`WS_EX_NOACTIVATE`、`WS_EX_TOPMOST`（仅 popup）、`WS_EX_TRANSPARENT`(不用) | `WINDOW_EX_STYLE` / `WINDOW_STYLE` newtype |
| 挂成任务栏子窗口 | `FindWindowW(w!("Shell_TrayWnd"), None)` → `SetParent(hwnd, Some(tray))` | 创建时同时传父窗口 + `WS_CHILD`，`SetParent` 再写一次意图（v1.15.0） |
| 查找子窗口 | `FindWindowExW(Some(parent), None, class, PCWSTR::null()) -> Result<HWND>` | 单实例唤起 child 小组件用；`FindWindowW` 不搜子窗口 |
| 窗口存活探测 | `IsWindow(Some(hwnd)) -> BOOL` | Explorer 重启后 child 句柄失效，重建前必须先探测（v1.15.0） |
| 客户区坐标换算 | `ClientToScreen(hwnd, &mut POINT) -> BOOL` | 取父客户区原点，供 `to_parent_client` 把屏幕坐标转成 child 坐标 |
| z-order 维持 | `SetWindowPos(hwnd, Some(HWND_TOPMOST), x, y, cx, cy, flags) -> Result<()>` | `SET_WINDOW_POS_FLAGS`，用 `SWP_NOACTIVATE \| SWP_SHOWWINDOW \| SWP_NOMOVE \| SWP_NOSIZE` 组合；child 模式改用 `HWND_TOP`（v1.15.0） |
| 鼠标追踪 | `TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize, dwFlags: TME_LEAVE, hwndTrack, dwHoverTime })` | 收到 `WM_MOUSELEAVE` 后需重新调用 |
| 消息投递 | `PostMessageW(Option<HWND>, msg, WPARAM, LPARAM) -> Result<()>` | 跨线程安全 |
| 广播注册 | `RegisterWindowMessageW(w!("TaskbarCreated")) -> u32` | 返回 0 表示失败 |
| 长指针 | `GetWindowLongPtrW(hwnd, GWLP_USERDATA) -> isize` / `SetWindowLongPtrW` | 用 `GWLP_USERDATA` 存 `*mut App` |

### 9.3 Direct2D / DirectWrite / WIC

| 能力 | API | 签名要点 |
| --- | --- | --- |
| D2D 工厂 | `D2D1CreateFactory::<ID2D1Factory>(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)` | 也可用 `D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)` 带类型注解 |
| DWrite 工厂 | `DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) -> Result<IDWriteFactory>` | — |
| 文本格式 | `factory.CreateTextFormat(font_family: PCWSTR, font_collection: Option<IDWriteFontCollection>, weight, style, stretch, size: f32, locale: PCWSTR) -> Result<IDWriteTextFormat>` | 注意 `localename` 是 `PCWSTR`（`w!("zh-CN")`） |
| 文本测量 | `IDWriteTextLayout::GetMetrics(&mut DWRITE_TEXT_METRICS)` | 用于省略号与宽度自适应 |
| WIC 工厂 | `CoCreateInstance::<_, IWICImagingFactory>(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)` | — |
| WIC 从内存流解码 | `wic.CreateDecoderFromStream(stream: &IStream, vendor: *const GUID (可 null), WICDecodeMetadataCacheOnLoad) -> Result<IWICBitmapDecoder>` | 配合 `SHCreateMemStream(Some(&bytes)) -> Option<IStream>` |
| WIC 格式转换 | `wic.CreateFormatConverter() -> Result<IWICFormatConverter>` → `Initialize(src, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)` | **必须转成 PBGRA（预乘）**，否则 D2D 颜色发灰 |
| WIC 缩放 | `wic.CreateBitmapScaler()` → `Initialize(src, COVER_DECODE_PX, COVER_DECODE_PX, WICBitmapInterpolationModeFant)` | — |
| 渲染目标位图 | `wic.CreateBitmap(w, h, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad) -> Result<IWICBitmap>` | — |
| WIC → D2D 渲染目标 | `d2d_factory.CreateWicBitmapRenderTarget(&wic_bitmap, &D2D1_RENDER_TARGET_PROPERTIES { type_: D2D1_RENDER_TARGET_TYPE_DEFAULT, pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX, dpiY, usage: D2D1_RENDER_TARGET_USAGE_NONE, minLevel: D2D1_FEATURE_LEVEL_DEFAULT }) -> Result<ID2D1RenderTarget>` | **需要 `Win32_Graphics_Dxgi_Common`**（见 §2.2 第 9 条） |
| 画封面 | `rt.CreateBitmapFromWicBitmap(&wic_bmp, None) -> Result<ID2D1Bitmap>` | 缓存在 `cover_cache` |
| 画文字 | `rt.DrawText(string: &[u16], &text_format, &layout_rect, &brush, D2D1_DRAW_TEXT_OPTIONS_CLIP, DWRITE_MEASURING_MODE_NATURAL)` | **`string` 是 `&[u16]`**，不是 `&HSTRING` |
| 圆角矩形 | `rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: D2D_RECT_F, radiusX, radiusY }, &brush)` | — |
| 裁剪 | `rt.PushAxisAlignedClip(&rect, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE)` / `PopAxisAlignedClip()` | 歌词扫光用 |
| 清屏 | `rt.Clear(Some(&D2D1_COLOR_F { r:0.,g:0.,b:0.,a:0. }))` | **必须 clear 成全透明**，否则有残影 |

### 9.4 SMTC（`Windows.Media.Control`）

| 能力 | API | 签名要点 |
| --- | --- | --- |
| 取 manager | `GlobalSystemMediaTransportControlsSessionManager::RequestAsync() -> Result<IAsyncOperation<Manager>>` | 静态方法 |
| **阻塞取值** | **`op.join() -> Result<Manager>`** | **不是 `.get()`**（§2.2 第 1 条） |
| 当前会话 | `mgr.GetCurrentSession() -> Result<Session>` | 无会话时返回 `Err` |
| 全部会话 | `mgr.GetSessions() -> Result<IVectorView<Session>>` | 需要 `Foundation_Collections`。**v1.9.0（G7）起使用**：黑名单「检测到的应用」枚举（`docs/ARCH-G7-黑名单.md` §5） |
| 会话变化事件 | `mgr.CurrentSessionChanged(TypedEventHandler::new(..)) -> Result<i64>` | **无 `Add` 前缀** |
| 会话列表变化 | `mgr.SessionsChanged(..)` | — |
| 媒体属性变化 | `session.MediaPropertiesChanged(..)` | 会话级 |
| 播放状态变化 | `session.PlaybackInfoChanged(..)` | 会话级 |
| 时间轴变化 | `session.TimelinePropertiesChanged(..)` | 会话级 |
| 取元数据 | `session.TryGetMediaPropertiesAsync() -> Result<IAsyncOperation<MediaProperties>>` → `.join()` | `Title()`, `Artist()`, `AlbumTitle()`, `AlbumArtist()`, `TrackNumber()`, `Thumbnail()` 均返回 `Result<HSTRING>` / `Result<IRandomAccessStreamReference>` |
| 取播放信息 | `session.GetPlaybackInfo() -> Result<PlaybackInfo>` | `PlaybackStatus()` → `GlobalSystemMediaTransportControlsSessionPlaybackStatus`；常量是 **`Self::Playing`/`Self::Paused`/`Self::Closed`/`Self::Opened`/`Self::Changing`/`Self::Stopped`**（PascalCase！不是 `PLAYING`） |
| 取时间轴 | `session.GetTimelineProperties() -> Result<TimelineProperties>` | `StartTime()`/`EndTime()`/`Position()`/`MinSeekTime()`/`MaxSeekTime()` 均返回 `Result<TimeSpan>`；**`TimeSpan.Duration` 是 100ns 单位**，转 ms 要 `/ 10_000` |
| 能力探测 | `playback_info.Controls()?` → `IsPlayPauseToggleEnabled()` / `IsNextEnabled()` / `IsPreviousEnabled()` / `IsShuffleEnabled()` / `IsRepeatEnabled()` | 用于置灰按钮（PRD P1-04） |
| 随机/循环 | `playback_info.IsShuffleActive() -> Result<IReference<bool>>`；`AutoRepeatMode() -> Result<IReference<MediaPlaybackAutoRepeatMode>>`；`MediaPlaybackAutoRepeatMode::{None, Track, List}` | `IReference` 用 `Value()?` 取值 |
| 播控 | `session.TryPlayAsync()` / `TryPauseAsync()` / `TryTogglePlayPauseAsync()` / `TrySkipNextAsync()` / `TrySkipPreviousAsync()` / `TryChangePlaybackPositionAsync(position: i64 /*100ns*/) -> Result<IAsyncOperation<bool>>` | 全部 `.join()`，返回 `bool` 表示播放器是否接受 |
| 来源 AUMID | `session.SourceAppUserModelId() -> Result<HSTRING>` | 用于运行时身份解析（`appid` 反查进程 + `appname` 显示名） |
| 封面流 | `props.Thumbnail()?.OpenReadAsync()?.join()?` → `IRandomAccessStreamWithContentType` → `DataReader::CreateDataReader(&stream)?` → `reader.LoadAsync(size)?.join()` → `reader.ReadBytes(&mut buf)` | 见 §9.7 |

### 9.5 WASAPI

| 能力 | API | feature |
| --- | --- | --- |
| 设备枚举器 | `CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL)` | `Win32_Media_Audio` + `Win32_System_Com` |
| 默认渲染设备 | `enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) -> Result<IMMDevice>` | 同上 |
| 激活会话管理器 | `device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) -> Result<IAudioSessionManager2>` | 签名 `Activate<T>(dwclsctx: CLSCTX, pactivationparams: Option<*const PROPVARIANT>)` |
| 枚举会话 | `mgr2.GetSessionEnumerator() -> Result<IAudioSessionEnumerator>` → `GetCount(&mut i32)` / `GetSession(i, &mut IAudioSessionControl)` | — |
| 会话状态 | `ctrl.cast::<IAudioSessionControl2>()` → `GetState() -> Result<AudioSessionState>`（`AudioSessionStateActive = 1`） | — |
| 会话进程 | `ctrl2.GetProcessId(&mut u32)` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `QueryFullProcessImageNameW` | `Win32_System_Threading` |
| 会话峰值 | `ctrl.cast::<IAudioMeterInformation>()?.GetPeakValue(&mut f32)` | `Win32_Media_Audio_Endpoints` |
| 应用音量 | `ctrl.cast::<ISimpleAudioVolume>()?.SetMasterVolume(v, ptr::null())` / `GetMasterVolume` | — |
| 系统音量 | `device.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None)` → `SetMasterVolumeLevelScalar(f32, ptr::null())` / `GetMasterVolumeLevelScalar` | `Win32_Media_Audio_Endpoints` |
| 静音 | `IAudioEndpointVolume::SetMute(bool, ptr::null())` | — |
| 会话事件 | `mgr2.RegisterSessionNotification(IAudioSessionNotification impl)` | 需要自己实现 COM 接口（`windows::core::implement`），**本项目改用 1s 轮询**，避免实现 COM 类的复杂度与体积 |

> **设计决策**：WASAPI 兜底**不实现 `IAudioSessionNotification`**（需 `#[implement]` 宏 + 手写 vtable，
> 增加复杂度与风险），改用 **1 秒轮询**（所有状态都启用：无 SMTC 会话 / 忽略态 / SMTC 暂停 / SMTC 正在播放 / 显示兜底时），
> 与 SMTC 全会话复核同节奏（第 6 组用户裁决统一）。
>
> **实现（2026-12-28；第 6 组跨类型对称更新）**：`wasapi::audio_probe()` 枚举默认渲染设备上的音频会话，
> 返回两组：`audible` = `AudioSessionState == Active` 且音频峰值 ≥ `AUDIBLE_PEAK`（0.003）的
> 在出声应用（有的播放器暂停时仍保持 Active 但峰值 0，不算在出声）；`present` = 仍有音频会话
> （Active 或 Inactive，不含 Expired）的应用——用于兜底暂停粘性判断「会话是否还在」。两者都先经
> `appname::host_identity_for` 把助手 / 嵌入式运行时进程归到宿主（如 `steamwebhelper.exe` →
> `steam.exe`），再按 `(pid, 映像名)` 去重，返回**全部**应用（不再要求「唯一在出声」——多个兜底
> 应用同时在响是合法状态，如腾讯视频和 Steam 同时播）。`fallback_candidates(apps, index, excluded)`
> 对新出声列表统一做小写映像名去重（保留第一个代表）、`MediaIndex::is_filtered(process, "")` 过滤、
> 并排除有正常 SMTC 会话的应用（`PollState::fallback_exclusions()` = 1s 全会话复核维护的 `smtc_images`
> + 当前 SMTC 显示应用的映像名；如正在播放的汽水音乐有完整 SMTC 快照，不能被当成没有歌名 /
> 封面 / 播控的兜底条）。`present_images` 用同一套名单 / SMTC 排除条件判断当前显示的兜底应用是否仍存在。
> 媒体线程在**所有状态**（无 SMTC 会话、忽略态、SMTC 暂停、SMTC 正在播放、兜底显示期间）都每 1s
> （`limits::MEDIA_FALLBACK_POLL_MS`）调用 `poll_fallback(sink, now, probe, smtc_displayed)` 探测一次；
> `PollState::known_audible` 保存上一次探测时已经在出声的兜底候选映像名（基线），规则与 SMTC 的
> `known_playing` 一致，两个方向完全对称、没有跨类型优先级：
> - 当前兜底应用仍在出声：只有不在旧基线里的**新开始出声**应用（且未被 `fallback_hold`
>   抑制）才切换；已在出声的其它兜底应用不抢焦点（显示锁定）；
> - 当前兜底应用停止出声但 `present` 仍包含它：**暂停粘性**——广播
>   `PlaybackState::FallbackPaused` 停在它上面显示「已暂停 + 应用名」，只有新开始出声的其它
>   应用才切换；重新出声则恢复 `Fallback` 播放态；
> - 当前兜底应用进程退出 / 音频会话消失（`present` 不再包含它）：从其余可显示的在出声候选里
>   选第一个切过去（同 SMTC 显示会话消失时从其余在播会话里挑一个），没有才结束兜底并清空 /
>   回暂停 SMTC；
> - 没有兜底显示且当前显示的是正常 SMTC 会话（`smtc_displayed = true`，无论播放还是暂停）：
>   只接受不在旧基线 `known_audible` 且未被 `fallback_hold` 抑制的**新开始出声**候选
>   （首次探测先建立基线，不因启动时已在响的兜底应用抢焦点）；当前无正常 SMTC 显示
>   （`smtc_displayed = false`，忽略态 / 无会话）时取第一个可显示候选。
> - 兜底显示期间 `rescan_sessions` 的决策是 `ScanDecision::KeepFallback`：普通 SMTC 会话若已在
>   `known_playing` 基线里（已播放 / 已暂停）不得抢焦点，`refresh_underlying_smtc` 只静默刷新
>   底层 `display_session` / 属性（会话消失则清空，不广播 `SessionCleared`）；只有不在旧基线里的
>   普通 SMTC 会话**新开始播放**才返回 `Switch(i)`，`switch_display_session` 清掉兜底并退出到完整快照。
>
> 命中则广播 `NowPlaying{ state: Fallback | FallbackPaused, track: None, session.source: Wasapi, process_id: 音频会话 pid }`
> （应用名来自 `appname::display_name_for_process`）；兜底画面保持，不因其它被过滤的 SMTC
> 会话身份翻转而发 `SessionCleared`；忽略态只有在兜底本身结束（音频会话 / 进程消失且无其它
> 在出声兜底）时才回到 SMTC 快照或空态。兜底显示期间 `tick` 的发布点统一守卫
> `if self.fallback.is_some() { return; }`，SMTC 快照不得覆盖兜底条。兜底应用与 SMTC 播放器的
> 决策规则完全一致（1s 探测、显示锁定、新开始播放 / 出声切换、双向切换、暂停粘性、暂停抑制、
> 筛选）；界面仍保持兜底条（用户确认不引入 UI 自动化 / 模拟媒体键），暂停时只显示「已暂停 +
> 应用名」、无元数据 / 播控——这是仅剩的系统接口能力 / 界面差异，**不存在「同时在响时 SMTC
> 优先」的规则**（第 6 组按用户要求删除）。
>
> **跨类型切换全状态接线（2026-12-28 第 6 组）**：旧实现只在 SMTC 暂停时调用 `poll_fallback`，
> 且正常 SMTC 发布点会无条件 `self.fallback.take()`，导致「兜底暂停态 → 其他 SMTC 开始播 → 再播回
> 兜底」时兜底探测已停、SMTC 永远优先。现在 `tick` 在 props 读取失败分支调用 `poll_fallback(..., false)`，
> 在正常路径经过 `filtered_now()` 拦截后、发布 SMTC 快照前无条件调用 `poll_fallback(..., true)`；
> `tick_ignored` 也只调用 `poll_fallback(..., false)` 不再强清兜底。每次 `tick` 读通属性后把当前
> 正常 SMTC 会话映像名小写插入 `smtc_images`，减小全会话复核间隔内新出现会话被兜底误接管的竞态；
> `fallback_hold` 的 `begin_pause_hold` 同样用 `fallback_exclusions()` 过滤，避免把有 SMTC 会话的
> 应用记进兜底抑制集合。`poll_fallback` 中 `smtc_displayed = true` 时不发 `SessionCleared`，兜底结束
> 由同一轮 `tick` 重新发布暂停快照。B 方案同样适用于兜底：暂停时刻 `begin_pause_hold` 用
> `active_audio_probe()`（`AudioProbe`，取 `audible` 全部在出声应用）经 `fallback_candidates` 过滤后
> 记录全部应用映像名到 `fallback_hold`（集合，不是单个 Option——暂停瞬间被暂停播放器的尾音 + 另一个
> 仍在播的播放器可能同时在出声，`unique_active_app` 会返回 None），继续响不抢焦点；每次 1s 探测
> 按当前兜底候选映像名做 `retain`，停止出声的应用移除，之后再出声才算新事件；抑制集合在暂停期间
> 持续有效（显示别的兜底应用也不清），SMTC 恢复播放 / 切换会话 / 进入忽略态 / 清空显示时才清掉
> `fallback_hold`。
>
> **显示锁定与暂停粘性（2026-12-28 问题 2 修复；验收修复后更新）**：正常会话读通属性后把句柄钉进
> `display_session`（`tick` 的 `Ok(props)` 分支），`acquire_session` 之后始终读它，不再每轮
> 盲从 `GetCurrentSession()`。`PollState::known_playing` 保存上一次 1s 全会话复核时
> **正在播放的普通会话 AUMID**（基线）；`scan_decision(candidates, displayed, known_playing)`：
> 当前显示会话仍在（正常）时，只要存在不在旧基线里的新在播普通会话（且不是显示自己）就
> Switch（正在播放时也要让路——验收问题 2：网易云在播时开始播放汽水必须切过去），否则 Keep
> （暂停不是换台信号；暂停前就在播的已在基线里，继续响不抢焦点——B 方案；停过再播重新成为
> 新事件）。`rescan_sessions` 先用旧基线决策，再把 `known_playing` / `smtc_images` 刷新为本次
> 观测结果；`switch_display_session` / `enter_ignored` / `clear_display_snapshot` 清 `fallback_hold`，
> 只有 `clear_display_snapshot` 同时清 `known_playing` / `smtc_images`。主循环**所有状态**
> （包括正在播放的正常路径）都按 1s 闸（`session_scan_due(last_scan, now)`）调用
> `rescan_sessions`——Windows 的 `GetCurrentSession()` 不会因为别的播放器开始播放而可靠切换，
> 只有周期枚举全部会话才能发现新开始播放的播放器；旧的 `scan_gate(false,false)=false` 与
> `follow_new_playing*` 已删除。`ScanDecision::Release` / `apply_release` 也已删除；无正常会话时
> `clear_display_snapshot` 统一清空并记住歌词钟。
>
> **WebView2 归并（2026-12-28，v2.7.0）**：`msedgewebview2.exe` 是嵌入的 WebView2 运行时，
> 不是 Edge 浏览器也不是独立应用。检测列表里按运行时容器处理：音频会话侧经
> `host_identity_for` 归并到宿主进程，媒体会话侧直接跳过不单列；不再从同名进程里任选一个
> 取名，因此不会时而是「腾讯视频」、时而是「Microsoft Edge WebView2」，也不会被误认成 Edge。
>
> **检测列表：双源合并、一软件一行（2026-12-28 最终方案）**：`enumerate_apps` 同时取两路来源——
> ① 所有活动渲染设备上的音频会话（`wasapi::audio_session_apps`，`EnumAudioEndpoints(eRender,
> DEVICE_STATE_ACTIVE)` → 逐设备会话，覆盖 Voicemeeter 等虚拟声卡，与系统音量合成器同范围）；
> 只保留**正在出声（Active）或本次运行中发过声**的应用（`select_detected_audio_sessions`；
> 活跃过的映像名记入内存 `ever_active_audio` 集合，助手先归一到宿主），只有空闲会话的非播放器
> 软件不列入 → 真实进程行（`collect_audio_app_rows`，嵌入式运行时 / 助手进程经
> `appname::host_identity_for` 归并到宿主）；② 系统媒体会话（SMTC）→ 只有解析到真实进程、
> 且不是运行时容器的才成行（`collect_smtc_rows`）；兜底探测命中的活跃应用也记入同一集合。
> 两路按真实进程映像名合并去重并排序（`merge_detected_apps`）；同一进程行若媒体会话带出
> Windows 开始菜单名，以系统名称为准。解析不到真实进程的幽灵会话不单列（不再出现「进程名
> 未能验证」假条目）；`msedgewebview2.exe` 这类容器不单列、也不再任选同名进程取名；空 AUMID
> 仍合并为一条 `playable=false` 灰态行。解析成功的 `(AUMID, 进程)` 进入 `learned` → UI 落盘。
>
> **显示名与身份全部运行时解析（2026-12-28 最终方案，已删除 `player_map.rs`）**：
> 源码中**不存在任何按软件名 / AUMID 查静态表的逻辑**。数据只来自系统运行时：
> - **系统应用目录** `media/shellapps.rs`：枚举 `shell:AppsFolder` 取 `System.ItemNameDisplay`（本地化名）、
>   `System.AppUserModel.ID`（AppID），把完整 exe 路径或 `{已知文件夹 GUID}\相对路径`（`SHGetKnownFolderPath`）
>   解析成 exe 路径；扫描开始菜单「程序」目录下的 `.lnk`（`IShellItem2::GetString(PKEY_AppUserModel_ID)`
>   + `IShellLinkW::GetPath`）得到 AppID → 目标 exe。两层各缓存 5 分钟。AUMID 名称查询按
>   AppID 全等 → exe 文件名 → 完整路径 → 显示名全等（如汽水音乐 AUMID 就是显示名）匹配；
>   进程名查询按完整路径 → 映像名 → 快捷方式目标路径 / 同安装树 `X` 与 `XLauncher` 前缀关系。
> - **SMTC 身份** `resolve_smtc_identity`（`tick` / `tick_ignored` / `collect_candidates` /
>   `switch_display_session` / 枚举共用 `resolve_identity_with_cache`，先查已学到的 `app_names` 缓存）：
>   ① `appid::process_entry_for_aumid`（窗口属性 / 进程 AUMID 扫描，`HashMap` 多条目 30s 缓存）→
>   ② AUMID 本身以 `.exe` 结尾时按映像名找进程（容器不任选同名进程，pid 记 0）→
>   ③ 系统应用目录 AppID / 快捷方式目标 exe（要求该 exe 真在运行）→
>   ④ 当前唯一在出声的音频应用，或与 SMTC 系统应用名完全一致的音频会话应用（暂停时保持身份）→
>   ⑤ 仅剩 AUMID 时取末段作展示名；只有空 AUMID / 空映像名才回退「未知播放器」。
>   解析成功即写内存索引，枚举时进入 `learned` 由 UI 落盘。
> - **显示名** `media/appname.rs::display_name_for_process(pid, image)`：① 系统应用目录
>   本地化名（按进程完整路径 / 映像名 / 快捷方式目标）→ ② 通用运行时容器沿父进程链找宿主→宿主名，
>   找不到再用自身版本名 → ③ 自身 exe 版本资源 `ProductName` → `FileDescription`（过滤系统模板名）；
>   `Helper` / `Crashpad` 类产品名归宿主 → ④ 父进程链宿主 → ⑤ 映像名去掉 `.exe` 兜底；结果按
>   `(pid, image)` 缓存 300s。`msedgewebview2.exe` 按宿主归属且检测列表不单列，不再时对时错。
> - `MediaIndex::identity()` 三级回退为「缓存 → 运行时真实进程名 → AUMID 末段」；
>   `knows_process()` 只用 `app_names` 缓存、`appname` 运行时显示名缓存与当前运行进程判断；
>   设置页 `mediaNames` 由 `appname::display_names_for(配置中的进程名)` 动态生成。
> - 兜底应用名同样来自 `appname::display_name_for_process`；检测列表音频行也传真实 pid。
>
> **「当前播放器」音量（v2.2.0 恢复）**：匹配到会话后直接 `ctrl.cast::<ISimpleAudioVolume>()`，
> 不再经 `GetSessionIdentifier` 取 GUID 后 `GetSimpleAudioVolume`。旧链路在部分播放器上会
> 落到「幽灵会话」（读 1.0、写了没效果）；直接取接口读写的始终是同一个会话对象，
> 找不到可调会话就如实返回 `None`，由调用方保持「不动系统音量、不弹 HUD」。
>
> **未知播放器的自动桥（v2.2.0）**：运行时解析是识别唯一手段，没有任何静态表快路径。
> SMTC 不给进程名时，`media/appid.rs` 枚举顶层窗口比对 `PKEY_AppUserModel.ID`
> 反查 PID → 进程映像名（成功 / 失败按 AUMID 多条目缓存 30s，不同会话不再互相顶掉缓存），
> 再退到全进程 AUMID 扫描；
> 还会比对会话标识 / 会话进程的 AUMID。身份完全对不上时，若此刻正在播放且
> **只有一个进程在出声**（`GetPeakValue ≥ 0.003`），接管该会话；多个进程同时
> 出声则拒绝猜测。
>
> **显示名不再依赖静态表**：优先取 Windows 开始菜单应用目录的本地化名称（与开始菜单 /
> 音量合成器一致）；读不到再取 exe 版本资源 `ProductName` / `FileDescription`，再退到
> 父进程宿主与映像名。仅当完全没有进程信息且 AUMID 为空时才显示「未知播放器」。

### 9.6 WinHTTP / 注册表 / 热键 / 事件钩子

| 能力 | API | 签名要点 |
| --- | --- | --- |
| 会话 | `WinHttpOpen(agent: PCWSTR, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0) -> *mut c_void` | 返回裸指针，`null` 为失败 |
| 连接 | `WinHttpConnect(session, host: PCWSTR, INTERNET_DEFAULT_HTTPS_PORT(443), 0) -> *mut c_void` | — |
| 请求 | `WinHttpOpenRequest(conn, verb: PCWSTR, path: PCWSTR, None, None, ptr::null(), WINHTTP_FLAG_SECURE) -> *mut c_void` | — |
| 发送 | `WinHttpSendRequest(req, None, None, 0, 0, 0) -> Result<()>` | — |
| 接收 | `WinHttpReceiveResponse(req, ptr::null_mut()) -> Result<()>` | — |
| 读 | `WinHttpReadData(req, buf.as_mut_ptr() as *mut c_void, buf.len() as u32, &mut read) -> Result<()>` | 循环到 `read == 0` |
| 状态码 | `WinHttpQueryHeaders(req, WINHTTP_QUERY_STATUS_CODE \| WINHTTP_QUERY_FLAG_NUMBER, PCWSTR::null(), Some(&mut code as *mut _ as *mut c_void), &mut len, ptr::null_mut()) -> Result<()>` | — |
| 超时 | `WinHttpSetTimeouts(session, resolve, connect, send, receive)` | 建议 3000/3000/3000/5000 |
| 关句柄 | `WinHttpCloseHandle(h) -> BOOL` | 顺序：request → connect → session |
| 注册表开 | `RegOpenKeyExW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), 0, KEY_READ \| KEY_WRITE, &mut hkey) -> WIN32_ERROR` | 返回 `WIN32_ERROR`，需 `is_ok()` 判定 |
| 写值 | `RegSetValueExW(hkey, w!("Barline"), 0, REG_SZ, Some(bytes), bytes.len() as u32) -> WIN32_ERROR` | — |
| 读值 | `RegQueryValueExW(hkey, w!("Barline"), None, Some(&mut ty), Some(buf.as_mut_ptr()), &mut len)` | 用于校验真实状态（PRD P1-06 最后一条） |
| 删值 | `RegDeleteValueW(hkey, w!("Barline"))` | — |
| 热键注册 | `RegisterHotKey(Some(hwnd), id: i32, fsmodifiers: HOT_KEY_MODIFIERS, vk: u32) -> Result<()>` | `MOD_ALT=0x0001`、`MOD_CONTROL=0x0002`、`MOD_SHIFT=0x0004`、`MOD_WIN=0x0008`、`MOD_NOREPEAT=0x4000` |
| 热键注销 | `UnregisterHotKey(Some(hwnd), id) -> Result<()>` | — |
| 事件钩子 | `SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, Some(cb), explorer_pid, 0, WINEVENT_OUTOFCONTEXT) -> HWINEVENTHOOK` | 回调签名 `WINEVENTPROC = Option<unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32)>`；`EVENT_OBJECT_LOCATIONCHANGE = 32779` 在 `Win32_UI_WindowsAndMessaging`，`SetWinEventHook` 在 `Win32_UI_Accessibility`。**本项目未使用**（自动隐藏跟随走 500ms 轮询 + appbar 回调），v1.8.1 已摘掉 `Win32_UI_Accessibility` |
| 撤销钩子 | `UnhookWinEvent(hook)` | — |

### 9.7 封面字节读取链路（完整）

```rust
// src/media/cover.rs —— 签名全部已核对
unsafe fn read_thumbnail_bytes(
    props: &GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> windows::core::Result<Vec<u8>> {
    use windows::Storage::Streams::{DataReader, IRandomAccessStreamWithContentType};
    use windows::Storage::Streams::InputStreamOptions;

    let reference = props.Thumbnail()?;                       // IRandomAccessStreamReference
    let stream: IRandomAccessStreamWithContentType = reference.OpenReadAsync()?.join()?;
    let size = stream.GetSize()? as u32;
    if size == 0 || size > 8 * 1024 * 1024 {
        return Ok(Vec::new());
    }
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size)?.join()?;                          // DataReaderLoadOperation
    let mut buf = vec![0u8; size as usize];
    reader.ReadBytes(&mut buf)?;
    Ok(buf)
}

// 然后：SHCreateMemStream(Some(&bytes)) -> IStream
//       wic.CreateDecoderFromStream(&istream, ptr::null(), WICDecodeMetadataCacheOnLoad)
//       -> CreateBitmapScaler -> CreateFormatConverter(PBGRA) -> IWICBitmap
//       -> 逐行 CopyPixels 到 Vec<u8>（BGRA 预乘）
```

**注意**：`OpenReadAsync()` 返回 `IAsyncOperation`，必须在 **MTA 线程** `.join()`（T1），不能放 T0。

**封面更新规则（2027-01-02，修复网易云切歌「封面慢一拍」）**：

- 播放器换歌经常分两步：先改歌名 / 歌手（此时 `Thumbnail()` 仍是上一首的封面），稍后才写新封面并再次触发 `MediaPropertiesChanged`（网易云音乐实测；DeskGlaze #74 同因）。
- `smtc::CoverMemo` 不再按 `track_id` 记死「每首歌只解码一次」，而是**每次读属性都读一次缩略图原始字节并算 FNV-1a 64 指纹**（只读字节不解码）：指纹变了才 WIC 解码并记日志「封面已解码」；指纹没变直接复用原封面（同一 `Arc`，零重复解码）；换歌后读不到缩略图清成占位，同一首歌里某次读取失败保留当前封面。
- 封面身份（`CoverImage.fingerprint`）三处必须一致使用：`has_changed` 按 `Arc` 身份感知同曲换封面；`render/cover_cache` 的位图缓存键是 `(fingerprint, 槽位)`；`App::frame_hash` 把指纹算进像素指纹（否则去重会吞掉同曲换封面）。

---

## 10. 任务栏内嵌技术方案

### 10.1 窗口样式与创建（v1.15.0 起：任务栏子窗口）

小组件有**两种宿主模式**，由环境变量 `BARLINE_WIDGET_HOST` 选择（默认 `taskbar`）：

| 模式 | 窗口样式 | 父窗口 | 说明 |
| --- | --- | --- | --- |
| `taskbar`（默认） | `WS_CHILD` | `Shell_TrayWnd` | 真正「属于任务栏」：被父窗口裁剪，全屏 / 自动隐藏 / 点桌面都不会跳出来 |
| `popup`（回退） | `WS_POPUP` | 无 | v1.15.0 之前的 top-level 覆盖方案，一键回退 |

```rust
// src/taskbar/host.rs（taskbar 模式）
let ex_style = WS_EX_LAYERED      // 逐像素 alpha + UpdateLayeredWindow（Win8+ 支持 child）
             | WS_EX_TOOLWINDOW   // 不出现在 Alt+Tab / 任务视图
             | WS_EX_NOACTIVATE;  // 点击不抢焦点；child 没有 TOPMOST 概念，故不带
let style = WS_CHILD;

let parent = FindWindowW(w!("Shell_TrayWnd"), None)?;
let client = to_parent_client(target_screen_rect, client_origin(parent));
let hwnd = CreateWindowExW(
    ex_style,
    CLASS_NAME,
    w!("曲栏"),
    style,
    client.left, client.top, w, h,
    Some(parent),                 // 创建即建立父子关系
    None, Some(hinstance), None,
)?;
SetParent(hwnd, Some(parent));    // 显式再写一次意图（创建时已是 child）
```

**为什么 child 能消掉那三个 bug**：

1. **被父窗口裁剪** → 其他窗口全屏 / 任务栏收起时自动不可见，不需要靠 Z 序「躲」，也不会「有时仍露出来」；
2. **不参与顶层 Z 序竞争** → 点桌面、切窗口都不会把它抬到不该在的位置；
3. **点桌面冻结的真正根因**是桌面窗口（`Progman` / `WorkerW`）矩形等于整屏，被 `is_fullscreen_window` 误判为全屏 → `frozen=true` → 心跳与动画定时器停摆。v1.15.0 已由 `is_foreground_fullscreen` 排除 Shell 类窗口修复；child 化是第二道保险。

**child 的代价与对策**（全部有代码兜底）：

| 代价 | 对策 |
| --- | --- |
| 收不到 `TaskbarCreated` / `WM_SETTINGCHANGE` 等广播（只发给 top-level） | 托盘窗口（隐藏 top-level）代收后转发给 `App`：`tray::should_forward_broadcast` 只在 child 宿主时转发，popup 模式不重复处理 |
| Explorer 重启会销毁子窗口 | `TaskbarHost::is_alive()` + `App::ensure_widget_alive()`：`TaskbarCreated` 与 1s 心跳两条入口重建，并复位动画 / 歌词定时器记账 |
| `ABM_NEW` 只接受 top-level 窗口 | child 模式不注册 appbar，全屏判定由 1s 心跳的 `foreground_info()` 完成 |
| `SetWindowPos` 使用**父客户区**坐标 | `to_parent_client()` 做屏幕→客户区平移；`raise()` 每秒顺带纠回位置（Explorer 若重排过子窗口也能自愈） |
| `UpdateLayeredWindow` 的 `pptDst` 在 child 上坐标语义易混 | child 模式 `pptDst = NULL`（微软文档允许「位置不变」），位置只由 `SetWindowPos` 维护 |
| child 不能成为前台窗口，菜单点别处不消失 | 菜单 owner 用托盘那个隐藏 top-level；`SetCapture` 抓住鼠标，任何外部点击都落到菜单上并立即关闭（不依赖前台） |
| 单实例唤起 `FindWindowW` 搜不到子窗口 | 先从 `Shell_TrayWnd` 下 `FindWindowExW` 查找，再回退顶层查找 |

**`WS_EX_LAYERED` + child**：微软文档明确「Windows 8 起 `WS_EX_LAYERED` 支持 top-level 和 child 窗口」，
逐像素 alpha 与 `UpdateLayeredWindow` 在 child 上照常可用。

**"不是 deskband"**：Deskband 是 IE 时代的 `IBandSite` COM 组件，Win11 已完全移除支持，
且需要注册 COM、需要 Explorer 加载 DLL。本方案是纯 Win32 子窗口，零注册、零安装。

### 10.2 不抢焦点

| 手段 | 说明 |
| --- | --- |
| `WS_EX_NOACTIVATE` | 点击窗口不会激活它，焦点保持在用户当前应用 |
| `WM_MOUSEACTIVATE` → 返回 `MA_NOACTIVATE` | 双保险（某些输入法会绕过 `WS_EX_NOACTIVATE`） |
| 所有按钮用 `WM_LBUTTONDOWN/UP` 自绘，不用系统按钮控件 | 系统控件会尝试 `SetFocus` |
| 显示/移动时用 `SetWindowPos(.., SWP_NOACTIVATE)` | 避免移动操作激活窗口 |
| `ShowWindow(SW_SHOWNOACTIVATE)` 而非 `SW_SHOW` | — |
| 从不调用 `SetForegroundWindow(自己)` | — |

### 10.3 几何探测（纯函数）

```rust
// src/taskbar/geometry.rs
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TaskbarGeometry {
    pub edge: TaskbarEdge,
    /// 任务栏整条带的屏幕矩形（物理像素）
    pub bar_rect: RECT,
    /// 托盘图标区（TrayNotifyWnd）的屏幕矩形
    pub tray_rect: RECT,
    /// 目标显示器的屏幕矩形
    pub monitor_rect: RECT,
    pub dpi: u32,
    /// 任务栏是否设为自动隐藏
    pub auto_hide: bool,
    /// 当前是否已收起（自动隐藏且不可见）
    pub collapsed: bool,
    /// 小组件应放置的屏幕矩形（物理像素，未含宽度自适应）
    pub target: RECT,
    /// 几何代次
    pub epoch: u64,
}

pub fn probe() -> Option<TaskbarGeometry> { /* 见下方算法 */ }
```

**算法（幂等，任何输入变化都重算）**：

```
1. tray = FindWindowW("Shell_TrayWnd")
   若失败 → None（Explorer 重启中，等 TaskbarCreated）
2. notify = FindWindowExW(tray, None, "TrayNotifyWnd", None)
   若失败 → 退回用 tray 自身的右边缘（某些系统版本托盘类名不同）
3. GetWindowRect(notify) -> tray_rect
4. abd = APPBARDATA { cbSize: size_of, .. }; SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd)
   edge = match abd.uEdge { 0 => Left, 1 => Top, 2 => Right, 3 => Bottom, _ => Bottom }
   （ABE_LEFT=0, ABE_TOP=1, ABE_RIGHT=2, ABE_BOTTOM=3）
5. state = SHAppBarMessage(ABM_GETSTATE, &mut abd)
   auto_hide = (state & ABS_AUTOHIDE) != 0
6. collapsed 判定：
   若 auto_hide 为真：
     monitor = MonitorFromWindow(tray, MONITOR_DEFAULTTONEAREST); GetMonitorInfoW -> mi.rcMonitor
     按 edge 比较：Bottom → tray_rect.bottom <= mi.rcMonitor.top + 4 视为已收起
                    Top    → tray_rect.top    >= mi.rcMonitor.bottom - 4
                    Left   → tray_rect.right  <= mi.rcMonitor.left + 4
                    Right  → tray_rect.left   >= mi.rcMonitor.right - 4
   否则 collapsed = false
7. dpi = GetDpiForWindow(tray)（任务栏的 DPI 就是该显示器的 DPI）
8. 目标矩形（以 Bottom 为例，其余方位见 §10.4）：
     w = 固定件(边距+封面+间距+三键 ≈162*scale) + 信息区宽，
         信息区宽 = max(歌名+间隔+歌手自然宽, 歌词最小宽 160*scale)，上限 340*scale；
         整体下限 200*scale          ← v1.1.1
     h = bar_rect.height          ← v1.1：高度恒为条带厚度，歌词区双行压缩在条带内
     x = tray_rect.left - round(8 * scale) - w
     y = bar_rect.top
     若 x < bar_rect.left → 说明空间不足，把 w 收缩到 bar_rect.left..x 之间（最小 120*scale），
        仍然不足则 x = bar_rect.left，w = max(0, tray_left - bar_left - gap)
9. epoch += 1
```

**托盘图标区动态变化监听（双通道）**：

| 通道 | 实现 | 覆盖场景 |
| --- | --- | --- |
| 主：WinEvent 钩子 | `SetWinEventHook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, None, cb, explorer_pid, 0, WINEVENT_OUTOFCONTEXT)`；回调里判 `hwnd == notify_hwnd` 才触发重算 | 微信图标出现/消失导致 `TrayNotifyWnd` 变宽（左边缘左移）→ 立刻贴合 |
| 兜底：1s 心跳 | `SetTimer(widget_hwnd, TIMER_GEOM, 1000, None)` → 重新 `probe()`，与上次比较（含 `RECT` 与 `edge`），不同才应用；同时探测窗口是否还活着（v1.15.0：Explorer 重启会销毁 child，心跳负责重建） | 钩子失效、第三方任务栏工具（TranslucentTB/ExplorerPatcher）改动布局、WinEvent 漏报、`TaskbarCreated` 广播丢失 |

**去抖**：轮询发现变化后不立即 `SetWindowPos`，而是 `SetTimer(TIMER_APPLY, 16ms)` 合并连续变化
（托盘图标连续增删时避免窗口抖动）。

### 10.4 四方位坐标换算

任务栏条带是"沿某条边的一条带"，托盘区永远紧贴条的末端（时钟在最外侧）。

| 方位 | 任务栏条带 | 托盘区位置 | 小组件摆放 | 内容方向 |
| --- | --- | --- | --- | --- |
| `Bottom` | 屏底横条 | 条带右端 | 托盘区**左侧** 8px，高度 = 条高 | 水平（不旋转） |
| `Top` | 屏顶横条 | 条带右端 | 托盘区**左侧** 8px，高度 = 条高 | 水平（不旋转） |
| `Right` | 屏右竖条 | 条带**下端** | 托盘区**上侧** 8px，宽度 = 条宽 | **顺时针旋转 90°** |
| `Left` | 屏左竖条 | 条带**下端** | 托盘区**上侧** 8px，宽度 = 条宽 | **逆时针旋转 90°** |

实现方式：**布局永远在"逻辑水平空间"计算**（`WidgetLayout` 的 `width`/`height` 是水平语义：
`width` 是长边、`height` 是短边），然后在 `painter` 里对渲染目标施加变换：

```rust
// 逻辑坐标 -> 物理坐标
let (cw, ch) = match edge {
    TaskbarEdge::Bottom | TaskbarEdge::Top => (layout.width as f32, layout.height as f32),
    TaskbarEdge::Left | TaskbarEdge::Right => (layout.height as f32, layout.width as f32),
};
rt.SetTransform(&Matrix3x2::rotation(angle, cw * 0.5, ch * 0.5));
// angle: Right => +90.0, Left => -90.0, 其余 0.0
```

物理窗口尺寸与屏幕位置由 `geometry` 直接给出，**不经过旋转**——旋转只发生在绘制阶段。

> **工程提示（写进注释）**：Windows 11 已**移除**任务栏左右方位的用户设置（只能在注册表或
> 第三方工具下出现）。左右分支必须实现（PRD P0-15 要求）但优先级低于上下，M4 里最后做，
> 且允许"内容旋转但可读性降级"作为可接受结果。

### 10.5 Explorer 重启后的重新挂载

```text
1. 启动时：taskbar_created_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
   在 widget_wnd 的 WndProc 里（`_ =>` 分支）：
     if msg == taskbar_created_msg { (*app).on_taskbar_created(); }   // **直调方法，不经事件**

2. `App::on_taskbar_created()` 实际做的事（v1.8.1 按代码重写）：
   a. `widget` 为 `None` → 重新 probe() 拿新几何 + `TaskbarHost::attach` 重建窗口
   b. 托盘图标：Explorer 重启后图标消失 → `Tray::add(lang)` 重新 `NIM_ADD`
   c. `relayout_with(TaskbarGeometry)` → 按新几何重排
   d. `ensure_on_top()` + `reassert_z_order()`：新任务栏是新建的 topmost 窗口，
      会盖在我们上面，必须重新置顶
   e. `appbar_reregister()`：Explorer 重启期间 `SHAppBarMessage` 会失败，必须重注册
   f. `reconcile_fullscreen(Timer)`：用新几何对账一次全屏遮挡态

   > 早期文档里的「丢弃旧 tray 句柄 / 重新 SetTimer 轮询 / 重新 SetWinEventHook」
   > 三条都不存在：托盘是重新 `NIM_ADD`（不是丢弃重建）、定时器挂在消息窗上不受
   > Explorer 重启影响、本项目从未使用 WinEvent 钩子（见 §4.2 / §9.6）。

   > **v1.15.0 补充（child 宿主）**：`TaskbarCreated` 只广播给 top-level 窗口，child 收不到——
   > 由托盘窗口代收并转发（`tray::should_forward_broadcast`，仅 `TaskbarHost` 非 popup 时生效）。
   > `on_taskbar_created()` 与 1s 心跳都先 `TaskbarHost::is_alive()`（`IsWindow`）探测，
   > 句柄失效才 `TaskbarHost::attach` 重建，避免把存活窗口误重建。

3. 若 probe() 返回 None（Explorer 还没起来）：
   启动 500ms 重试定时器，最多 60 次（30s），期间窗口隐藏。
```

**z-order 维持（仅 popup 回退模式）**：任务栏与小组件同为 `WS_EX_TOPMOST`。同层窗口按"最近被激活/置顶"排序。
由于小组件从不激活，它会被后来置顶的窗口压住。对策：
- 在 `WM_WINDOWPOSCHANGING` 里不干预；
- 每次几何变化、每次 Explorer 广播、以及**每次点击任务栏空白区后**（轮询发现 `GetForegroundWindow` 变化）
  重新 `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE)`；
- 频率限制：最多每 500ms 一次，避免与系统争夺 z-order 造成闪烁。

**child 模式（默认）**：子窗口没有 TOPMOST 概念，也不参与顶层 Z 序竞争；
`raise()` / `reassert_z_order()` 改为 `SetWindowPos(HWND_TOP, ...)` 在父窗口内重摆，
`apply_geometry` 会记录 `last_client`，Z 序变化只重摆不重算几何。

### 10.6 自动隐藏跟随

- `auto_hide == true && collapsed == true` → `sync_visibility()` → `TaskbarHost::set_visible(false)`
  （v1.8.1 起不再是 `Effect::SetVisible`：该变体零构造，已删除）。
- `collapsed` 由 500ms 轮询 + WinEvent 双重检测。
- **v1.8.1 盘点结论：这条没实现。** 全仓没有 `SetWinEventHook` 调用，实际只有
  500ms 轮询 + appbar 的 `ABN_FULLSCREENAPP` / `ABN_POSCHANGED` 回调，`Win32_UI_Accessibility`
  feature 因此一并摘除。下面两句保留为**待办需求**，不是现状描述。
- PRD P1-09 要求"任务栏滑出时小组件同步出现（延迟 ≤ 100ms）"。500ms 轮询达不到，
  因此**自动隐藏时必须启用 WinEvent 钩子监听任务栏位置变化**（`EVENT_OBJECT_LOCATIONCHANGE`
  对 `Shell_TrayWnd` 也订阅），钩子回调延迟 < 30ms，满足 100ms。
- 动画过程中不重绘：任务栏滑出动画约 200ms，期间我们只跟随位置、不重算布局
  （尺寸不变，只变 y/x），避免残影。

### 10.7 命中测试与鼠标穿透

**关键机制**：`WS_EX_LAYERED` + `UpdateLayeredWindow` 的窗口，**鼠标命中和 alpha 值绑定**——
alpha == 0 的像素让鼠标消息穿透到下层窗口。这正好实现"透明背景不挡任务栏"。

但视觉元素（16×16 图标）比命中区（28×28）小，所以：

```text
在绘制命中区时，先填充一个 alpha = 1 的矩形（视觉上不可见，人眼阈值约 alpha=2），
再在上面绘制真正的图标（alpha 更高）。
→ 命中区 28×28 全部可点，而视觉上仍完全透明。
```

这是本项目的一个关键技巧，必须写进 `painter.rs` 注释。

**拖动进度条**：`WM_LBUTTONDOWN` 命中 `hit_progress` → `SetCapture(hwnd)`。
捕获期间所有鼠标消息都归我们，天然满足"拖动中屏蔽按钮事件"（PRD P0-10）。
`WM_LBUTTONUP` → `ReleaseCapture()` + 提交。

**滚轮（难点 H4）**：`WS_EX_NOACTIVATE` 窗口拿不到 `WM_MOUSEWHEEL`。
方案：**仅在指针位于小组件内时，安装 `WH_MOUSE_LL` 低级鼠标钩子**，而且钩子本体跑在**自己的专用线程**上。

```text
WM_MOUSEMOVE 首次进入（TrackMouseEvent 已注册 TME_LEAVE）
  → App::ensure_wheel_hook()
      → widget_wnd::install_wheel_hook(hwnd)
          → 起 "barline-wheel-hook" 线程（Mutex<Option<JoinHandle>> 持有）
              → SetWindowsHookExW(WH_MOUSE_LL, proc, None, 0)
              → PeekMessageW(PM_NOREMOVE) 建队列
              → 自己的 GetMessageW 循环
  → 钩子里判 wParam == WM_MOUSEWHEEL && 光标在我们窗口矩形内
      → PostMessageW(widget, WM_BARLINE_WHEEL, delta)
      → return LRESULT(1)   // 吞掉，不传给任务栏（PRD P1-01）
  → 其他消息 return CallNextHookEx
WM_MOUSELEAVE
  → widget_wnd::uninstall_wheel_hook()
      → PostThreadMessageW(tid, WM_QUIT) + join()
      → 线程退出前 UnhookWindowsHookEx（必须卸载，否则全局钩子常驻会被安全软件盯上）
```

低级钩子只在悬停期间存在，开销可忽略，且不需要管理员权限（`WH_MOUSE_LL` 是用户态钩子）。

**为什么必须专用线程（2026-12 / G4 修复）**：低级钩子的回调由**安装它的那条线程**取消息执行。
v1.21.0 曾只在菜单动画前 `uninstall_wheel_hook()`，但预览版仍能复现「小组件右键后鼠标卡住约 0.5s」——
只要钩子曾经挂在 UI 线程，排队中的回调就可能赶在 `menu::open` 的同步动画（180ms `sleep` + `DwmFlush`）里执行，
系统按 `LowLevelHooksTimeout` 等它返回，整机鼠标一起被拖住。搬到专用线程后，UI 线程再怎么同步等待，
钩子线程都能照常取消息并立刻返回；托盘右键本来就没有这个钩子，所以从来不卡——这正是定位依据。
**菜单期间仍然摘钩子**：菜单里用不到滚轮，少挂一段全局钩子更干净；`App::show_menu_at` 在 `menu::open`
之前卸载，`on_menu_done` 用 `widget_wnd::cursor_over()` 判断指针是否还在小组件上，是则立刻重挂；
`ensure_wheel_hook` 在 `menu_open` 时直接返回，防止菜单开着又被 `WM_MOUSEMOVE` 挂回去。

### 10.8 双击防抖（PRD §4.3）

```text
WM_LBUTTONDOWN → 记录 down_time/down_pos，启动 TIMER_CLICK(250ms)，不立即执行动作
WM_LBUTTONUP   → 记录 up_pos，若位移 < 3px 且仍在同一命中区，标记 pending_click
TIMER_CLICK 到点 → 若 pending_click 且未收到第二次 DOWN → 执行动作
期间收到第二次 WM_LBUTTONDOWN（< 250ms 且位移 < 3px）→ 取消 pending_click，什么都不做
```

这保证双击不会触发两次单击，且双击本身无动作（PRD 明确"双击不绑定任何动作"）。

**封面例外（v2.2.1 提速）**：封面单击不排 250ms 队，`on_up` 立即派发 `ClickCover`；`Interaction` 用 `last_cover_click: Option<Instant>` 吞掉 250ms 内的第二下（封面双击无定义动作），避免开两次。四个按钮仍走上面的 `TIMER_CLICK` 判定。

---

### 10.9 双击空白/信息区/歌词打开软件界面（v1.10.0；v2.6.0 两档）

- 背景：G8-③ 用户能力。双击小组件的「空白区 / 信息区（歌名+歌手）/ 歌词区」打开软件界面；封面、四按钮、进度条双击维持既有「零动作」。v2.6.0 起开关为 `general.widget_double_click`，两档 `none` / `open_app`（默认 `open_app`），设置页不显示小字说明。
- 命中区模型：`HitTarget::None` 现在统一表示「信息区 / 歌词区 / 空白 / 右上角留白」四类非交互区（与 `Button`/`Cover`/`Progress` 并列；v1.19.0 / G4b 删掉了 `Dismiss`）。`on_up` 在 `target == HitTarget::None` 时走空白双击分支。
- 无定时器双击判定：`Interaction` 持 `last_blank_click: Option<Instant>`；`note_blank_click(now)` 收到空白区 `on_up` 时，与上次间隔 ≤ `limits::DOUBLE_CLICK_MS`(250ms，含端点) 即产生 `WidgetInput::DoubleClickBlank`，否则只更新时间戳。无 `SetTimer`、无实时钟轮询（与 §10.8 的 `TIMER_CLICK` 单击延迟判定并存但互不干扰——空白区永不产生单击动作，故双击与单击不会冲突）。
- 真实时钟隔离：`on_up(&mut self, layout, now: Instant, x, y)` 注入 `now` 而非读 `Instant::now()`，使判定可在单测里用确定时间戳驱动（杜绝真实时钟带来的 flaky 用例）。
- 派发与执行：`WidgetInput::DoubleClickBlank` → `App::reduce_input` 的 `DoubleClickBlank` 分支调用纯函数 `double_click_effects(&Config)`：`none` → 空 `Vec`（零动作，且不放任何 Effect）；`open_app` → `Effect::OpenSettings(SettingsEntry::Widget)`（首次落主界面，进程内恢复上次分区）。
- 三层测试锁定（防「测试全绿但功能没做」）：① 手势层 interaction.rs 7 条（含 `double_click_produces_no_action`、`reset_forgets_a_half_finished_blank_double_click`、`seeking_blocks_blank_double_click`；v1.19.0 / G4b 删掉了 `double_click_on_dismiss_fires_twice`）；② 派发层 `reduce_input_wires_blank_double_click_through_the_toggle` 源码静态断言（读 `app.rs` 自身，断言 `DoubleClickBlank => double_click_effects` 映射存在且读 `general.widget_double_click`）；③ 执行层 QA 补 `open_settings_effect_is_executed_in_apply`（锁 `Effect::OpenSettings` 在 `apply()` 真打开窗口）。

### 10.10 托盘左键单击 / 双击（v2.6.0）

- `GeneralConfig` 新增 `tray_single_click` / `tray_double_click`，与 `widget_double_click` 共用 `ClickAction{none,open_app}`；默认依次为 `none` / `open_app` / `open_app`。
- 右键抬起仍弹共用 flyout；左键抬起读 `tray_single_click`，`WM_LBUTTONDBLCLK` 读 `tray_double_click`。
- 只有「单击 = `open_app` 且双击 = `none`」时，单击要等一个 `GetDoubleClickTime()` 时限（托盘窗口 `TIMER_SINGLE_CLICK`），双击到达就取消；其余组合直接执行，避免默认单击产生延迟。
- 双击后系统补发的左键抬起由 `tray_suppress_left_up` 吞掉，防止第二次触发单击；下一次左键按下清掉该标记。
- 「打开软件界面」统一走 `Effect::OpenSettings(SettingsEntry::Widget)`：首次落主界面，进程内由 `last_section` 恢复上次关闭窗口时的分区；`last_section` 只在内存，重启即回主界面。

---

## 11. 渲染管线、亮度自适应与悬停模糊

### 11.1 渲染管线

```text
                    ┌─────────────────────────────────────┐
AppState (只读)  →  │ 1. layout::compute(state, dpi)       │ → WidgetLayout
                    │ 2. 若尺寸变化 → d2d::resize_target() │
                    │ 3. rt.BeginDraw()                    │
                    │ 4. rt.Clear(全透明)                  │  ← 必须，防残影
                    │ 5. 若有 blur → 画背景层（alpha 按淡入进度）│
                    │ 6. 画命中区 alpha=1 占位（不可见但可点）│
                    │ 7. 画封面 / 标题 / 歌手               │
                    │ 8. 画按钮（含 disabled 态）           │
                    │ 9. 画进度条（悬停 4px / 静止 2px）     │
                    │ 10. 画歌词（当前行扫光 + 下一行）      │
                    │ 11. 画 HUD / Seeking 气泡（浮层）      │
                    │ 12. rt.EndDraw()                     │
                    │ 13. wic_bitmap 锁定 → 取 BGRA 指针     │
                    │ 14. UpdateLayeredWindow(hdcMem)      │
                    └─────────────────────────────────────┘
```

**双缓冲**：两张 `IWICBitmap`（A/B）轮换。这样第 13 步读取 A 的像素时，若第 14 步
`UpdateLayeredWindow` 阻塞，下一次绘制可以写 B，不会撕裂。

**脏矩形**：本项目窗口最大 510×135 物理像素，全量重绘成本 < 0.5 ms，**不做脏矩形**
（做脏矩形会引入状态机复杂度与 bug 风险，收益为负）。用**帧率上限**控制 CPU：
- `Playing` 且歌词可见 → 16 ms 定时器（约 60 fps），实际只在有变化时 present。
- `Playing` 但歌词关闭 → 33 ms。
- `Paused` → 只在事件驱动时重绘（无定时器）。
- `Hover` 淡入/淡出期间 → 16 ms；结束后回到事件驱动。
- `NoSession`（窗口隐藏）→ **无定时器，零 CPU**（PRD P0-14）。

**present 去重**：计算一个 `frame_hash`（`AppState` 的关键字段 + `position_now()/100`），
与上次相同则跳过整个绘制。这是"空闲 CPU ≈ 0"的关键。
封面按「有无 + `CoverImage.fingerprint`」入指纹（同一首歌里播放器晚一步换封面也要重画）。

### 11.2 亮度自适应（难点 H3 的解法）

**问题**：`GetDC(NULL)` + `BitBlt` 拿到的是**已合成**的桌面，包含我们自己的文字与封面。
直接取平均亮度会被自己的内容污染——而文字颜色恰恰是我们想决定的输出。

**解法：alpha 掩码剔除（自遮挡剔除）**

```text
前提：我们完全知道自己上一帧画了什么 —— 我们有 WIC 位图的 BGRA 数据。

采样流程（T3 线程）：
1. 拿到上一帧的 WIC 位图 BGRA（Arc<Vec<u8>> 快照，由 T0 在 present 后共享）
2. 对该 BGRA 按 4×4 块降采样，得到两样东西：
   a. coverage[blk] = 该块内 alpha > 8 的像素占比
   b. 屏幕采样：BitBlt 抓取窗口区域到 32bpp DIB，同样按 4×4 降采样得到 avg_bgra[blk]
3. 计算背景亮度，只统计 coverage < 0.10 的块（即"我们几乎没画东西"的区域）：
     luma_blk = 0.2126*R_lin + 0.7152*G_lin + 0.0722*B_lin   （先做 sRGB -> 线性）
     backdrop_luma = Σ(luma_blk * w_blk) / Σ(w_blk)
   权重 w_blk：文本区域（title/artist/lyric 矩形覆盖的块）权重 ×3，
               其余 ×1（PRD 要求"按文本区域加权"）
4. 若有效块占比 < 30%（极端情况：布局密集）→ 退回全块平均（此时误差可接受）
5. on_light = backdrop_luma > 0.5
   text     = if on_light { Rgb(0x0A,0x0A,0x0A) } else { Rgb(0xFA,0xFA,0xFA) }
   text_dim = 按 60% 不透明度混到 text 与背景之间
6. 对比度校验（WCAG AA，PRD P0-07 要求 ≥ 4.5:1）：
     contrast = (L1 + 0.05) / (L2 + 0.05)
     若 contrast < 4.5 → 把 text 向极端方向推（on_light 时更黑、否则更白）直到达标
     若推到纯黑/纯白仍不达标（背景正好是中灰）→ 给文字加 1px 描边（alpha 60% 的反色）
7. 发 AppEvent::BackdropReady { epoch, theme }
   // 只有 epoch + theme 两个字段：`epoch` 是几何代次，与当前不符则 App 侧直接丢弃
   // （尺寸/位置变了，这次采样已经过期）；`blur` 字段 v1.1.11 随模糊背景整链删除。
```

**为什么不用 `WDA_EXCLUDEFROMCAPTURE`**：`SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE)`
会让我们的窗口在截图中变成**纯黑**，反而污染采样。掩码剔除是唯一正确解。

**刷新触发时机（PRD P0-07 要求 300ms 内完成黑白切换）**：
| 触发 | 处理 |
| --- | --- |
| `WM_SETTINGCHANGE` 且 `wParam == SPI_SETDESKWALLPAPER` | 立即请求采样 |
| `WM_THEMECHANGED` / 系统强调色变化 | 立即请求采样 |
| `WM_DISPLAYCHANGE` / DPI 变化 | 重建目标 + 请求采样 |
| 窗口移动/尺寸变化 | 请求采样（epoch +1） |
| 前台窗口变化（`EVENT_SYSTEM_FOREGROUND`） | 请求采样（背后窗口变了） |
| 悬停进入 | 请求采样（要算模糊背景） |
| 兜底 | 500ms 心跳里若 `epoch` 未变但距上次采样 > 2000ms 且窗口可见 → 请求采样 |

**节流**：采样请求进入一个"最新覆盖"槽（不是队列），300ms 内多次请求只保留最后一次
（`SAMPLE_THROTTLE_MS`）。保证"300ms 内刷新"与"不会采样风暴"两个目标同时成立。

### 11.3 悬停模糊（难点 H2 的解法）

分层窗口**无法**使用 DWM acrylic（`SetWindowCompositionAttribute` + `ACCENT_ENABLE_ACRYLICBLURBEHIND`
要求窗口有 DWM 背景，`UpdateLayeredWindow` 窗口没有）。因此自己在 CPU 上做：

```text
1. 抓屏：BitBlt(GetDC(NULL), 窗口屏幕矩形) → 32bpp DIB（BGRA）
2. 掩码填充：对 coverage > 0.10 的块（我们自己的文字/封面位置），
   用同行最近的非覆盖块颜色填充（水平扫描一次 + 垂直扫描一次，两次即可覆盖绝大多数空洞）
   —— 避免"自己的文字被模糊成一团灰影"
3. 降采样 2×（面积平均）→ 约 255×68
4. box blur ×3，半径 r（可分离：先横后纵，整数累加 + 滑动窗口，O(n)）
   r 取 6（在 2× 降采样空间里 ≈ 12 物理像素的模糊半径，视觉接近 acrylic）
5. 放大回窗口尺寸（双线性），乘一层"色调层"：
   - mode == Blur：背景 = 模糊结果，叠加 accent 色调 alpha=0x1A，整体 alpha 由淡入进度控制
   - mode == Translucent：不用模糊，直接 Rgba(背景色取 theme 基色, alpha=0xB3)
6. 打包成 BlurBuffer { width, height, bgra, geometry_epoch }，发 AppEvent::BackdropReady
```

**性能**：255×68 = 17,340 px，box blur ×3 可分离 ≈ 6 次遍历 × 17k ≈ 10 万次整数运算，**< 0.3 ms**。
抓屏 `BitBlt` 340×90 区域 ≈ 0.1–0.3 ms。整体远低于 16 ms 帧预算。

**淡入淡出**（PRD：淡入 120ms / 淡出 200ms）：
不在 T3 做，由 T0 在 `painter` 里用 `hover_alpha` 插值（0→255），16 ms 定时器推进。
这样淡出时不需要重新抓屏（复用同一 `BlurBuffer`，只是 alpha 递减），200ms 后丢弃。

**刷新时机**：
- 悬停进入 → 请求一次（立即）
- 悬停持续 → 每 250 ms 重新抓屏（背景可能在变：视频播放、窗口动画）
- 悬停离开 → 不请求，走淡出
- `geometry_epoch` 不匹配的 `BlurBuffer` 直接丢弃（尺寸变了，模糊图对不上）

### 11.4 封面主色提取

```text
1. WIC 解码到 32×32 BGRA（比 64×64 快 4 倍，取色足够）
2. 转 HSV，过滤：
   - 明度 V < 0.15 或 > 0.95 的像素丢弃（黑边/白边）
   - 饱和度 S < 0.12 的像素丢弃（灰色）
3. 剩余像素按色相分 12 个桶，每桶累加权重 S * V
4. 取权重最大的桶，桶内像素的加权平均色 → accent
5. 若有效像素 < 总数 8%（纯白/纯灰封面，PRD P1-05）→ 回退系统强调色
6. 亮度归一化：若 accent 的相对亮度 < 0.25 或 > 0.85，把 V 拉到 0.35..0.80 区间，
   保证进度条在任何封面上都可见
```

系统强调色：`HKCU\Software\Microsoft\Windows\DWM\AccentColor`（DWORD，ABGR 顺序），
或 `DwmGetColorizationColor`。用注册表读（`RegQueryValueExW`），避免额外 COM。

---

## 12. 歌词引擎

### 12.1 LRC 解析规则（手写状态机，不用 regex）

**支持的标签**：

| 形式 | 含义 |
| --- | --- |
| `[mm:ss.xx]` | 行级时间，`xx` 为 1–2 位（百分秒） |
| `[mm:ss.xxx]` | 行级时间，3 位（毫秒） |
| `[mm:ss]` | 行级时间，无小数 |
| `[mm:ss:xx]` | 容错：把最后一个 `:` 当小数点（部分国内歌词站导出） |
| `[mm:ss.xx][mm:ss.yy]歌词` | **多个时间标签共用一行** → 展开为多条 `LyricLine` |
| `<mm:ss.xx>字` | 字级时间（增强 LRC），可连续多个 |
| `[ti:...]` `[ar:...]` `[al:...]` `[by:...]` `[offset:±ms]` | 元数据；`offset` 正值表示歌词提前 |
| `[00:00.00]` 空行 | 保留为 `text == ""` 的行（用于间奏显示空白） |

**解析算法**：

```rust
pub fn parse(src: &str, kind_hint: LyricKind) -> Lyrics {
    let mut meta = Meta::default();
    let mut raw: Vec<(Ms, String, Vec<(Ms, String)>)> = Vec::new(); // (start, text, words)

    for line in src.lines() {
        let line = line.trim_start_matches('\u{feff}').trim_end();
        if line.is_empty() { continue; }

        // 1) 连续吃掉行首的 [..] 标签
        let mut cursor = 0usize;
        let mut stamps: Vec<Ms> = Vec::new();
        loop {
            let rest = &line[cursor..];
            if !rest.starts_with('[') { break; }
            let Some(close) = rest.find(']') else { break };
            let inner = &rest[1..close];
            if let Some(ms) = parse_time_tag(inner) {
                stamps.push(ms);
                cursor += close + 1;
            } else if let Some((k, v)) = parse_meta(inner) {
                meta.apply(k, v);              // ti/ar/al/by/offset
                cursor += close + 1;
            } else {
                break;                          // 未知标签，停止（可能是歌词正文里的 [xx]）
            }
        }
        let body = &line[cursor..];
        if stamps.is_empty() { continue; }       // 纯元数据行

        // 2) 解析正文里的字级标签 <mm:ss.xx>
        let (plain, words) = split_word_tags(body);

        // 3) 多标签展开
        for st in stamps {
            raw.push((st, plain.clone(), words.clone()));
        }
    }

    // 4) 排序 + 去重（同一时间戳只留第一条）
    raw.sort_by_key(|r| r.0);
    raw.dedup_by_key(|r| r.0);

    // 5) 计算 end_ms
    let n = raw.len();
    let mut lines = Vec::with_capacity(n);
    for i in 0..n {
        let (start, ref text, ref words) = raw[i];
        let end = if i + 1 < n { raw[i + 1].0 } else { start + 5000 };
        let (words, kind) = if words.len() >= 2 {
            (fill_word_ends(words.clone(), end), LyricKind::Word)
        } else {
            (interp::split_units(text, start, end), LyricKind::Line)
        };
        lines.push(LyricLine { start_ms: start, end_ms: end, text: text.clone(), words });
    }

    // 6) 应用 offset
    let off = meta.offset_ms;
    if off != 0 {
        for l in &mut lines {
            l.start_ms -= off;      // offset 正值 = 歌词提前
            l.end_ms   -= off;
            for w in &mut l.words { w.start_ms -= off; w.end_ms -= off; }
        }
    }

    Lyrics { lines, kind: if meta.has_word_tags { LyricKind::Word } else { LyricKind::Line },
             offset_ms: off, title: meta.ti, artist: meta.ar, album: meta.al, by: meta.by }
}
```

**`parse_time_tag` 规则**：

```text
输入形如 "00:12.34" / "00:12.345" / "00:12" / "01:02:34"
1. 按 ':' 切分。若 3 段且第 3 段长度 <= 2 → 视为 [mm:ss:xx] 容错，合并为 mm:ss.xx
2. 前两段必须全为数字；mm 可为 0–999（有的歌词 mm 超过 59），ss 必须 0–59
3. 小数部分：长度 1 → *100，长度 2 → *10，长度 3 → *1（得到毫秒）
4. 返回 mm*60_000 + ss*1000 + frac
5. 任何一段非数字 → None（不是时间标签）
```

**容错**：解析失败的行**直接跳过**，不 panic、不中断。整首解析失败（`lines.is_empty()`）
→ 视为 `NotFound`。

### 12.2 逐字切分（`interp::split_units`）

```rust
/// 把一行文本切成"扫光单元"：CJK 逐字，拉丁按词，标点/空格并入前一个单元。
pub fn split_units(text: &str, start_ms: Ms, end_ms: Ms) -> Vec<LyricWord> {
    #[derive(PartialEq)]
    enum Cls { Cjk, Latin, Digit, Space, Punct }

    fn classify(c: char) -> Cls {
        let u = c as u32;
        // CJK 统一表意文字 + 扩展 A + 兼容 + 假名 + 谚文
        let is_cjk = matches!(u,
            0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF |
            0xF900..=0xFAFF | 0xAC00..=0xD7AF | 0x20000..=0x2FA1F);
        if is_cjk { Cls::Cjk }
        else if c.is_ascii_alphabetic() || c == '\'' || c == '\u{2019}' { Cls::Latin }
        else if c.is_ascii_digit() { Cls::Digit }
        else if c.is_whitespace() { Cls::Space }
        else { Cls::Punct }
    }

    let mut units: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_cls = Cls::Space;

    for c in text.chars() {
        let cls = classify(c);
        match (cls, &cur_cls) {
            // CJK / 标点 / 空格：总是结束当前单元
            (Cls::Cjk, _) | (Cls::Punct, _) | (Cls::Space, _) => {
                if !cur.is_empty() { units.push(std::mem::take(&mut cur)); }
                if cls == Cls::Punct {
                    // 标点并入前一个单元（中文标点通常跟在前字后面）
                    if let Some(last) = units.last_mut() { last.push(c); }
                    else { units.push(c.to_string()); }
                } else if cls == Cls::Space {
                    // 空格并入前一个单元，保持宽度感
                    if let Some(last) = units.last_mut() { last.push(c); }
                }
                cur_cls = cls;
            }
            // 拉丁 / 数字：同类的连续字符累积成一个词
            _ => {
                if cur_cls != cls && !cur.is_empty() { units.push(std::mem::take(&mut cur)); }
                cur.push(c);
                cur_cls = cls;
            }
        }
    }
    if !cur.is_empty() { units.push(cur); }

    // 等分时长（PRD 6.1 第 4 条："按每行字符数等分"）
    let n = units.len().max(1);
    let span = (end_ms - start_ms).max(n as Ms);
    let step = span / n as Ms;
    units.into_iter().enumerate().map(|(i, t)| LyricWord {
        text: t,
        start_ms: start_ms + step * i as Ms,
        end_ms:   if i + 1 == n { end_ms } else { start_ms + step * (i as Ms + 1) },
    }).collect()
}
```

**为什么不用 `unicode-segmentation`**：本项目只需要"CJK 单字 / 拉丁词 / 其余"三级，
上面的实现 60 行、零依赖、行为可预测。`unicode-segmentation` 会把中文按"词"切
（需要词典），不符合"中文按字"的要求。

### 12.3 当前行定位与扫光（已给在 §7.2 `Lyrics::line_at` / `lyric::sweep_offset`）

> **v1.8.1（G6）**：`Lyrics::word_progress()`（返回 `(总进度, 当前字下标)`）已删除。
> 实际画到屏幕上的一直是渲染侧的 `sweep_offset(line, t)`（UTF-16 码元连续值，
> 直接喂 `HitTestTextPosition`），`word_progress` 只是它的另一份算法且无人调用。
> 两处并存的「两份实现」与 D-6 的进度条问题同源，那份重构留给下一轮。

- **二分查找**：`partition_point(|l| l.start_ms <= t)`，O(log n)。
- **行切换**：`line_idx` 变化时触发一次"上移动画"（150ms 缓动，PRD §4.1）。
- **暂停**：`position_now()` 在 `Paused` 态直接返回采样值 → `t` 不变 → 扫光自然停住（PRD P0-09）。
- **拖动进度**：`Seeking` 态用 `seek_preview_ms` 代替 `position_now()`。

### 12.4 `LyricProvider` 抽象（R1 拍板）

```rust
// src/lyric/provider.rs
pub struct LyricQuery<'a> {
    pub track: &'a Track,
}

pub trait LyricProvider: Send + Sync {
    /// 提供者名字，用于日志与缓存分区
    fn name(&self) -> &'static str;
    /// 是否可用（在线源可检查"用户已关闭在线歌词"）
    fn is_enabled(&self) -> bool;
    /// 同步查询。实现内部自己用 WinHTTP，超时 5s。
    fn fetch(&self, q: &LyricQuery<'_>) -> Result<Lyrics, ProviderError>;
}

#[derive(Debug, Clone)]
pub enum ProviderError {
    NotFound,          // 404 / 无结果 → 负缓存 24h，不重试
    Network(String),   // 超时 / 连接失败 → 退避重试 1 次（3s）；8s 截止不算
    Parse(String),     // 返回了但解析不出歌词 → 视为 NotFound
    Disabled,          // 用户关闭
}

/// 源链：本地 → 在线。v1.4.0 起**在线源并发**（`query_parallel`，首个命中即返回，
/// 全局 8s 硬截止）；串行 `query` 保留给本地源与单测。
pub struct ProviderChain {
    providers: Vec<Arc<dyn LyricProvider>>,
}

impl ProviderChain {
    pub fn query(&self, q: &LyricQuery<'_>) -> (Option<Lyrics>, LyricMissReason) {
        for p in &self.providers {
            if !p.is_enabled() { continue; }
            match p.fetch(q) {
                Ok(l) if !l.lines.is_empty() => return (Some(l), LyricMissReason::NotFound),
                Ok(_) => continue,
                Err(ProviderError::NotFound) | Err(ProviderError::Parse(_)) => continue,
                Err(ProviderError::Network(e)) => {
                    log_warn!("provider {} network: {}", p.name(), e);
                    // 网络失败不短路：继续尝试下一个 provider（未来加备用源时有用）
                    continue;
                }
                Err(ProviderError::Disabled) => continue,
            }
        }
        (None, LyricMissReason::NotFound)
    }
}
```

**`LrclibProvider` 实现**：

```text
GET https://lrclib.net/api/get?track_name=<t>&artist_name=<a>&album_name=<al>&duration=<sec>
  - 所有参数 percent-encode（UTF-8 后逐字节 %XX，空格用 %20）
  - 请求头：User-Agent: Barline/0.0.1 (+https://github.com/barline)
  - 200 → JSON { syncedLyrics: Option<String>, plainLyrics: Option<String>, ... }
      优先 syncedLyrics（带时间戳）；为空则 plainLyrics 视为无歌词（无时间轴无法扫光）
  - 404 → ProviderError::NotFound
  - 5xx / 超时 → ProviderError::Network
  - duration 缺失（Track::duration_ms == 0）→ 不带 duration 参数
```

> **本地歌词的现实约束（重要，见 §17 假设 A1）**：SMTC **不暴露音频文件路径**。
> 因此"与音频同目录同名"无法直接实现。本设计的替代方案：
> 按 `config.lyrics.dirs` 的顺序（v2.0.0 起本地目录与唯一下载目录混排；
> 下载目录默认 `<数据目录>\lyrics`，不再读取 `<exe 同级>\lyrics`），
> 按 `<title>.lrc` 与 `<artist> - <title>.lrc`（大小写不敏感、全角/半角归一化、去除 `\/:*?"<>|`）
> 递归查找（深度上限 4 层、总条目上限 5000，避免卡顿）。
> 本轮起 `locate::IndexCache` 会把每个目录的「文件名 → 路径」快照缓存在内存；
> 命中不再递归，目录增删改名才重建（§13.21）。
> v1.19.0（需求 9）起**不再搜索 `%USERPROFILE%\Music`**（用户裁决）。
> 命中即用，不发网络请求（满足 PRD P0-08 的"抓包验证无请求"）。

### 12.5 缓存策略

| 层 | 位置 | 容量 / TTL | 结构 |
| --- | --- | --- | --- |
| 内存 LRU | `lyric/cache.rs` | 8 条 | `HashMap<String, Arc<Lyrics>>` + `VecDeque<String>` 顺序表 |
| 磁盘正缓存 | `<数据目录>\lyrics-cache\<fnv1a64(key)>.json`（默认 `<exe 同级>\data\lyrics-cache`） | 30 天 | `{ key, saved_at, source, kind, offset_ms, lines: [{s,e,t,w:[[s,e,t]]}] }` |
| 磁盘负缓存 | `<数据目录>\lyrics-cache\miss-<fnv1a64(key)>.json` | 24 小时（PRD 6.2） | `{ key, at, reason }` |

**负缓存是什么**：它不是歌词，而是「这首歌查不到」的短期备忘录。在线明确无结果（或网络失败在重试预算耗尽后降级为 `NotFound`）时写入，24 小时内同一缓存键直接返回 `Missing`，不再联网；本地三层在它之前，所以之后新增的 `.lrc` 仍会命中本地。8 秒硬截止的超时**不写**负缓存；清空缓存会同时删除正缓存与负缓存。实现见 `lyric/cache.rs::put_miss/get_miss`，查询位置见 `lyric/service.rs::query_fast_path`。

**索引缓存不是歌词缓存**：`lyric/locate.rs::IndexCache` 只保存「文件名 → 路径」和目录 mtime，不保存歌词正文；它解决递归扫描开销，不负责跨重启/离线兜底（§13.21）。

**文件名**：`fnv1a64(track.key())` 转 16 位小写十六进制，例如 `a3f19c2b7d4e5061.json`。
不用原始标题做文件名（避免非法字符、路径长度、编码问题）。

**原子写**：写 `<name>.json.tmp` → `MoveFileExW(tmp, dst, MOVEFILE_REPLACE_EXISTING)`。

**启动清理**：T2 线程启动时扫一次目录，删除超过 TTL 的文件；总大小超 5 MB 时按 `saved_at`
从旧到新删。

**为什么不用 SQLite**：+800 KB，且本项目只需要键值存取，JSON 文件足够。

### 12.6 歌词状态机与无抖动保证

```text
                      ┌────────────────────────────────────────┐
   TrackChanged ─────►│ LyricLoading（高度 = 设定值，文案"♪ 歌词加载中…"）│
                      └───────────────┬────────────────────────┘
                                      │
              ┌───────────────────────┼────────────────────────┐
              ▼                       ▼                        ▼
        LyricReady              LyricMissing            LyricMissing
        （淡入 120ms）      (reason=NotFound)        (reason=NetworkError)
              │                       │                        │
              │                 保持占位，不重试          保持占位 + 退避重试
              │                 "♪ 暂无歌词"           3s 后重试 1 次，超时不重试
              │                       │                        │
              │                       │                  用尽后 → NotFound
              ▼                       ▼                        ▼
           （稳定）                （稳定）                 （稳定）
```

**高度不变保证（PRD P0-16，v1.1 修订）**：
- 小组件高度恒为任务栏条带厚度，**与 `LyricStatus`、`LyricMode` 都无关**；
  歌词开/关只改变信息区最小宽（0 ↔ 160 * scale，200ms 宽度缓动 + 同步淡入淡出）。
- `LyricLoading` / `NotFound` / `NetworkError` 都渲染同一占位文案（歌词区宽度不变）。
- 切歌时：旧歌词淡出 120ms → 立即切到 `Loading` 占位 → 新歌词淡入（歌词区尺寸全程不变）。
- 唯一的几何变化路径是歌词开/关，走 200ms **宽度**缓动（v1.1 起取代旧的 200ms 高度缓动）。

### 12.7 歌词钟（v1.9.2 起，v1.9.3 定型）

歌词高亮用的是 `AppState::lyric_time()` → `NowPlaying::position_now()`：**`position_ms + (now - position_at)`**，暂停态直接返回 `position_ms`（冻结）。因此「歌词准不准」等价于「`(position_ms, position_at)` 这一对值是否可信、是否连续」。网易云通过 SMTC **恒报 `(0,0)`**，位置完全靠程序自维护，任何一次把这一对值配错或丢弃，歌词就会永久偏移。

**四条铁律**（违反任一条都会复现已修过的 Bug）：

| # | 规则 | 违反的后果 |
|---|---|---|
| 1 | `timeline_at` 只能是 `position_ms` 的**采样时刻**：写位置必同写时刻，不写位置不许刷时刻 | 「陈旧位置 @ 新鲜时刻」→ 同一 tick 里别的字段一变就广播出去，整段已播时间被吃掉且不可恢复 |
| 2 | 任何丢弃 `self.last` 的地方（发布换曲 / `session cleared` / `switch_display_session` / `clear_display_snapshot` / `enter_ignored`）必须先 `remember_leaving()` | 漏一处 = 这条路线上「这首歌的钟」仍会归零（跨应用返回、切歌再切回都是这条） |
| 3 | `Reset` 前先查 `LyricClockMemory`（键 `(aumid, track_id)`，TTL 30min、CAP 16、只在离开时写），查不到才是真新歌归零 | 每次身份变化都从第一句重唱（用户报的「越用越滞后」就是这么来的） |
| 4 | `Carry` 的锚点用 `PlaybackInfoChanged` 的**事件到达时刻**，不是检测轮 `now` | 锚点落在检测窗口上界、系统性偏晚；主循环停摆（休眠/卡死）后更会永久超前 |

**「可信位置」判定（G8-⑤，两层缺一不可）**：

| 层 | 判据 | 它单独守住的路径 | 只回退它 |
|---|---|---|---|
| 判定层 | `lyric_clock_action`：`Some((position, _)) => position == 0` ⇒ 无可用位置 ⇒ 走 `Reset`/`Carry` | 状态跃迁那一拍的 `(0, D)` | 钟被砸到 0（18 条测试变红） |
| 写入口 | `apply_timeline_read`：`position != 0 \|\| duration != 0` 才写位置 | **同曲 seek / 重播到 0**（无跃迁、无换曲 ⇒ `Keep`，判定层不参与） | 暂停态拖到 0 / 重播到 0 时卡在旧位置（2 条测试变红） |

**已知盲区（用户已验收，不再改判据）**：
- `(0,0)` 播放器上「暂停离开 → 列表里重新点播同一首」与「切走再切回」**信息论不可区分** ⇒ 取「宁可落后绝不超前」，`restorable()` 只放行「离开时 Paused」；
- 「在播时切走 → 切回」仍归零；
- 极窄的第三条路径：播放器持续「报时长不报位置」（`(0,D)` 且非换曲非跃迁 → `Keep`）会让钟每秒被钉回 0，表现为「歌词每秒回第一句」。当前真机 0 命中。

---

## 13. WebView2 设置页桥接

### 13.1 初始化流程（STA，T0）

```text
SettingsService::open(config)
  1. 预检（R2 拍板）：
     GetAvailableCoreWebView2BrowserVersionString(PCWSTR::null(), &mut ver)
       Err 或 ver 为空 → MessageBoxW(原生提示框,
            "未检测到 WebView2 运行时。\n曲栏的小组件可正常使用，但设置页需要它。\n是否打开下载页面？")
         → 是 → ShellExecuteW 打开 https://developer.microsoft.com/microsoft-edge/webview2/
         → 返回，不创建窗口（小组件继续工作）
     注意：API 在 webview2_com_sys::Microsoft::Web::WebView2::Win32::*（§2.2 第 3 条）
  2. 若已有打开的设置窗口 → SetForegroundWindow 并返回
  3. 创建宿主窗口（`WS_OVERLAPPEDWINDOW` + `WM_NCCALCSIZE` 去掉系统非客户区，
     页面自绘 40px 标题栏；默认 880×620，最小 720×520，见 §13.5）
  4. CreateCoreWebView2EnvironmentWithOptions(
        None,                                  // 用系统安装的运行时
        Some(user_data_folder),                // <数据目录>\WebView2（默认 <exe 同级>\data\WebView2）
        None,                                  // 默认 options（可加 additional args 关 GPU 省内存）
        handler)                               // 完成回调，不走 join()（§6.3 规则 2）
  5. 回调里：environment.CreateCoreWebView2Controller(hwnd, handler2)
  6. handler2 里：
        controller.SetBounds(客户区 RECT)
        controller.SetIsVisible(true)
        let webview = controller.CoreWebView2()?
        webview.add_WebMessageReceived(handler3)
        controller.add_AcceleratorKeyPressed(handler4)   // 快捷键录制用
        webview.NavigateToString(&HSTRING::from(assets::build_html(&config, lang)))
  7. 关闭：controller.Close() → 释放所有 COM 引用 → DestroyWindow（窗口尺寸使用固定默认值，不再写入配置）
```

**为什么用 `NavigateToString` 而不是自定义 scheme**：
- 自定义 scheme（`AddWebResourceRequestedFilter` + `add_WebResourceRequested`）需要处理
  MIME、CORS、缓存，约 200 行额外代码 + 更多出错面。
- 我们把 HTML/CSS/JS 在构建期拼成一个字符串（`settings/assets.rs` 里 `include_str!` + 拼接），
  一次性 `NavigateToString` 即可。体积约 60–80 KB（未压缩），远低于 8 MB 预算。
- 代价：`about:blank` 源导致 `localStorage` 不可用 —— 我们不需要（配置在 Rust 侧）。

**内存优化**：`AdditionalBrowserArguments` 加 `--disable-gpu --disable-features=msWebOOUI,msPdfOOUI`
可把 WebView2 进程内存从 ~140 MB 降到 ~90 MB。

### 13.2 消息协议（`{type, payload}`）

**JS → Rust**（`window.chrome.webview.postMessage(JSON.stringify({type, payload}))`）

| `type` | `payload` | 说明 |
| --- | --- | --- |
| `ready` | `null` | 页面加载完成，请求初始配置 |
| `set` | `{ "path": "appearance.hover_alpha", "value": 85 }` | 单字段更新（点路径） |
| `set_many` | `{ "patch": { ... } }` | 批量更新（如导入配置） |
| `reset` | `{ "section": "hotkeys" }` | 重置某分组为默认 |
| `hotkey_record` | `{ "action": "play_pause", "phase": "start" \| "stop" }` | 开始/结束录制 |
| `hotkey_apply` | `{ "action": "play_pause", "modifiers": 3, "vk": 80 }` | 应用新绑定 |
| `open_log_dir` | `null` | 打开日志目录（`ShellExecuteW` 打开文件夹） |
| `open_url` | `{ "url": "https://lrclib.net" }` | 打开外部链接（**白名单校验**） |
| `close` | `null` | 关闭设置窗口 |
| `restart_hint` | `null` | 用户点了"需要重启才能生效"的项（本项目全部即时生效，保留占位） |

> **v1.8.1 口径**：实际协议是**纯 JSON 字符串**——JS→Rust 走 `bridge::parse() → Incoming`
> （只有 `Set { path, value }` / `Action(String)` / `Record(bool)` 三种），Rust→JS 走
> `bridge::state_json()`（全量 `state`）+ `SettingsService::push(&str)`。
> 早期文档里的 `HostMsg` 枚举**从未落地**（那是 M1 的占位类型，v1.8.1 已从代码删除）。
> 下表保留为设计稿口径，字段名请以 `settings/bridge.rs` 与 `assets/ui/index.html` 为准。
>
> **v1.16.0 口径**：`Incoming` 仍是 `Set` / `Action` / `Record` 三类；`Action` 新增
> `resetSection`、`installUpdate`、`windowDragStart`、`windowMinimize`、`windowMaximizeToggle`、
> `windowClose`、`openRepo` / `openIssues` / `openReleases`。Rust→JS 的 `state_json` 增加
> `ui.theme` / `ui.accent`、各节 `atDefaults`、`installed`、`windowState` 与更新进度字段。

**Rust → JS**（`webview.PostWebMessageAsJson(&HSTRING::from(json))`）

| `type` | `payload` | 说明 |
| --- | --- | --- |
| `init` | `{ config, runtime: { version, webview2, monitors: [...], taskbar_edge }, i18n: {...} }` | 首次全量 |
| `patch` | `{ path, value }` | 单字段变更（外部改了配置，如热键被系统占用后回滚） |
| `hotkey_captured` | `{ action, modifiers, vk, label }` | 录制到组合键，回显 |
| `hotkey_conflict` | `{ action, conflicts_with: "prev" \| "system" }` | 冲突标红（R4：**不阻止保存**） |
| `toast` | `{ level: "info" \| "warn" \| "error", text }` | 轻提示 |
| `state` | `{ taskbar_edge, monitor_count, lyrics_status, webview2_ok }` | 运行时状态刷新 |

**安全**：
- `open_url` 只允许 `https://` 且 host 在白名单（`lrclib.net`、`developer.microsoft.com`、
  `github.com`），否则丢弃并记日志。
- `set` 的 `path` 用白名单枚举（`match path { "appearance.hover_alpha" => ..., _ => return }`），
  **不用反射/动态字段名**，避免越权写。
- `set` 的值做类型与范围校验（`hover_alpha`/`idle_alpha` 1..=100；`step` 只允许 0.01/0.02/0.05）。

### 13.3 快捷键录制（`add_AcceleratorKeyPressed`）

> **v1.8.1 口径**：本节是 v1.0/M3 的设计稿。当前实现里按键捕获在 **JS 侧**完成，
> Rust 只收到 `Record(start|stop)` 与 `hotkeys.<action> = {modifiers, vk}` 两条消息；
> 冲突通过 `state_json(cfg, version, conflicts)` 的 `conflicts` 数组回推。
> 原文里的 `HostMsg` 类型从未落地，v1.8.1 已从代码中删除。

```text
1. JS 点"录制" → hotkey_record{phase:"start"}
2. Rust：ui::hotkey::suspend_all()（注销全部 RegisterHotKey，PRD P1-02 要求）
3. 用户在 WebView 里按键 → AcceleratorKeyPressed 事件（在 WebView 处理前触发）：
     args.KeyKind() == CoreWebView2KeyEventKind::KeyDown
     vk = args.VirtualKey()
     若是修饰键本身（VK_CONTROL/SHIFT/MENU/LWIN/RWIN）→ 忽略，继续等
     否则：modifiers 从 GetKeyState 读（VK_CONTROL/VK_SHIFT/VK_MENU/VK_LWIN）
           args.SetHandled(true)     // 阻止 WebView 处理（避免输入框被写入）
           → 回推全量 state JSON（`bridge::state_json` → `SettingsService::push`）
4. JS 收到后显示组合键，用户点"应用" → hotkey_apply
5. Rust：先试 RegisterHotKey 检测冲突
     Ok  → 保存到 config，UnregisterHotKey 试注册（因为稍后要全量重绑）
     Err → 冲突进 `state_json` 的 `conflicts` 数组（标红，R4：**允许保留**，用户可再点"仍然使用"）
6. 关闭录制 / 窗口失焦 → hotkey_record{phase:"stop"} → resume_all()
```

**冲突检测的两类**：
- 与系统/其他程序冲突：`RegisterHotKey` 返回 `Err`（`ERROR_HOTKEY_ALREADY_REGISTERED`）。
- 与本程序其他动作重复：本地比较 `(modifiers, vk)` 是否与 `HotkeyConfig` 其他字段相同。

### 13.4 设置变更即时生效

> **v1.8.1（G6 清理）按代码现状重写**。原文写的是
> `JS set → AppEvent::ConfigChanged(new_config) → diff(old, new) → SaveConfig（300ms 去抖）`，
> 三处都与代码不符：`AppEvent::ConfigChanged` **不存在**（零发射点，已删除）、没有
> `diff(old, new)`、`SaveConfig` **也不做去抖**。真实路径在
> `App::reduce_settings_message()` 的 `Incoming::Set` 分支里（见下方伪代码）。

```text
JS set{path,value} → bridge::parse → bridge::apply_set（白名单 + 逐字段 clamp）
  → 返回 false（非白名单 / 值非法）→ 什么都不做，只记一条 WARN
  → 返回 true（配置已就地改好）→
      判两个前缀：
        hotkeys.*     → 追加 Effect::RebindHotkeys
        appearance.*  → theme.apply_bg_config 就地同步两态背景 + request_backdrop()，
                        并追加 Effect::Redraw（滑条松手后即时可见）
        lyrics.enabled → animate_lyric_width()（宽度 200ms 过渡）
      → Effect::Relayout + Effect::SaveConfig(config.clone())（**同步写盘**）
      → settings.push(全量 state JSON) 回推规范化后的值（如 hover_alpha 被 clamp）
```

**没有去抖**：每一次成功的 `set` 都立刻 `Effect::SaveConfig` → `Config::save()`
（tmp 文件 + `fs::rename` 原子替换），写盘与设置生效同步完成。设置页的控件都是
「一次操作发一次 `set`」：开关 / 分段 / 下拉在操作时发；两条滑条（`bg-hover-alpha` /
`bg-idle-alpha`）拖动过程只刷新百分比标签，松手触发 `change` 才发一次 `set`
（`assets/ui/index.html` 的 `bind()` 统一监听 `change`）。所以每次操作只写一次盘，
不存在拖动期间连续写盘。2027-01-02 用户裁决**维持同步写盘、不做去抖**：保留
「看到即已存盘」的语义，不引入定时器与退出补写的复杂度。

---

### 13.5 v1.16.0 设置窗口重做（G1–G6）

- **窗口壳**：保留 `WS_OVERLAPPEDWINDOW`，`WM_NCCALCSIZE` 去掉系统非客户区；页面自绘 40px 标题栏。拖动走页面 `mousedown` → `windowDragStart` → `begin_drag()`（`ReleaseCapture` + `WM_NCLBUTTONDOWN / HTCAPTION`），双击用两次 `mousedown` 500ms 间隔判定；`WM_GETMINMAXINFO` 最小 720×520（按 DPI 换算），默认 880×620。**v2.4.0 修边**：WebView2 子窗口覆盖整个客户区，父窗口的 `WM_NCHITTEST` 只对「WebView2 还没建好」的窗口有效，拖边必须先由页面给出八块 `data-edge` 热区 → `windowResizeStart:<edge>` → `begin_resize()`（`WM_NCLBUTTONDOWN / HTLEFT…` + 当前光标位置）；最大化时热区隐藏，Rust 侧再按 `IsZoomed` 兜一道。`WM_NCHITTEST` 仍保留，负责 WebView2 未就绪时的启动阶段。
- **两页结构**：功能页（歌词 / 音量 / 媒体筛选）+ 设置页（**通用 / 外观 / 快捷键 / 关于**，2026-12-07 起「通用」排第一），左侧 186px 导航；7 个 section id、全部设置项与中英双语保留。
- **窗口主题**：`config.ui.theme` = `follow / light / dark / custom`；`ui.accent` = `orange / pink / green / blue / purple`（仅 `custom` 生效）。页面由 `[data-theme]` 驱动，Rust 同步 DWM 明暗；只写 `cfg.ui`，不碰小组件 `cfg.appearance`。
- **搜索**：`Ctrl+F` 聚焦设置页搜索框，只过滤分区（不拆卡片）；匹配分区标题 / 副标题 / 组标题 / 行标签与说明。
- **恢复默认**：`resetSection` 按节恢复，并补齐自启注册表、DWM 明暗、热键重绑、托盘语言等系统副作用；`atDefaults` 随 state 下发控制置灰。v1.21.0 起判据**纯页面级**（本页所有用户项是否都等于默认；通用页含 `storage.data_dir`，重置时复用迁移弹窗写 pending，重启执行），与页内开关（如媒体筛选总开关）无关。
- **关于页与检查更新**：`openRepo` / `openIssues` / `openReleases` 三个固定外链；检查更新只在点击时请求 GitHub Releases API（10 秒超时、跳过 draft/prerelease）。
- **自动更新**（`src/update.rs` + `update/{download,sha256}.rs`）：安装版判定 = 当前 exe 父目录等于 `HKCU\Software\Barline\InstallDir`；Release 主资产名精确匹配 `Barline-v<版本>-x64-setup.exe`，页面与 Rust 都只认新名。校验优先使用 GitHub 资产元数据的 `digest`（`sha256:<hex>`），缺失时回退下载同名 `.sha256`。WinHTTP 下载（允许跨主机 302）→ SHA-256 校验 → `/S` 静默安装并退出当前进程；Rust 以 `CREATE_NO_WINDOW` 启动 setup，NSIS 安装/卸载里的 `taskkill` 用 `nsExec::Exec` 隐藏控制台，整条更新链不弹终端。版本号、URL、文件名与哈希格式四重校验，页面注入无法让程序下载任意文件。`v2.5.0` 发布时额外上传一份旧名 `Barline-v2.5.0-setup.exe`，仅供 v2.4.0 及更早安装版的更新器精确匹配；之后不再发布旧名文件。
- **打包**：`installer/barline.nsi` + `scripts/build.ps1 -Task package`；输出 `target\nsis\曲栏Barline-v<版本>-x64-setup.exe` 与 `曲栏Barline-v<版本>-x64-portable.zip`。便携 zip 根目录只放 `barline.exe` / `README.txt` / `LICENSE.txt`，不套文件夹；构建时解压回读校验条目。发布主资产为 `-x64-setup.exe`（安装版 + 自动更新）与 `-x64-portable.zip` 两份，**不再产出无后缀 exe、不再生成 `.sha256`**（校验用 GitHub 资产 digest；上传 GitHub 后中文前缀会被过滤为 `Barline-v<版本>-x64-setup.exe` / `Barline-v<版本>-x64-portable.zip`）。NSIS per-user 安装到 `%LOCALAPPDATA%\Programs\Barline`，开始菜单快捷方式 + 卸载项，安装最后一步可选「创建桌面快捷方式」（默认勾选，`曲栏Barline.lnk`），安装前 `taskkill` 旧进程。
- **预览退出联动**：`BARLINE_PREVIEW=1` 时 `main.rs` 在 `log::init()` 前 `AttachConsole(ATTACH_PARENT_PROCESS)`；关闭启动它的终端窗口，曲栏随 `CTRL_CLOSE_EVENT` 一起退出。

### 13.6 v1.18.0 设置界面细化

- **主题色变量统一**：`assets/ui/index.html` 用 `--raw-orange/pink/green/blue/purple` 五套原始色，派生强调色色块；`applyUiTheme` 把当前强调色写到 `data-accent-dot`，「自定义」磁贴预览圆点随强调色切换。
- **卡片分组**：16 张卡片统一包进 `.group`，配 `.group-head`（标题 + 右侧操作区）；重复说明收敛为一行，完整细节挂组标题 `title` 提示。
- **左栏图标**：隐藏 SVG sprite 内 10 个 `<symbol id="ico-*">`（16 设计盒、`currentColor`、1.5 描边），左栏用 `<use href="#ico-*">` 引用，杜绝字符图标回归。
- **Win11 控件规格**：`:focus-visible` 2px 强调色 + 2px 偏移；`prefers-reduced-motion` 降级；开关 40×23（滑块 15、行程 17）；滑条 120×20、与数值间距 6px、数值列 44px、控件块 170px（2026-12-16 三项目统一滑块标准；旧 168px / 40px 口径已废）、行右侧控件区最小 168px（滑块行 ≥170px）、下拉 28px、常规按钮 32px / 紧凑 24px；容器 12px、控件 6px、预览内嵌 4px。
- **少选项控件**：选项 ≤3 的下拉改为 `.seg` 分段控件（`role="radio"` + `aria-checked` + 方向键 + 单个 tabIndex）；单选项（调节范围）改为静态值文本。
- **契约测试**：`src/settings/assets.rs` 锁住图标 sprite、组标题数量、Win11 规格、分段控件与 `.bat` 字节级约束（CRLF / 无 BOM / 全 ASCII）。

### 13.7 v1.19.0 G1：窗口落地与命名

- **首次打开落主界面**：`Effect::OpenSettings` 带入口 `SettingsEntry`（`Widget` = 托盘 / 小组件「打开软件界面」，`Settings` = 托盘右键菜单「设置」/ 第二实例）。窗口未开过时按入口取默认分区：`Widget → group-lyrics`（主界面第一项），`Settings → group-general`（设置页第一项）；已开过且用户停在别的分区时仍以 `last_section` 优先（v1.12.0 契约不变）。HTML 首帧 `section.active` 同步改成 `group-lyrics`，避免闪一下设置页。
- **中英双名**：`app.name` 中文词条改为「曲栏 Barline」，英文保持「Barline」；标题栏与功能页品牌区共用同一条词条，两处天然同步。
- **导航顺序**：设置页左栏改为 通用 / 外观 / 快捷键 / 关于；「设置」入口与 `SETTINGS_FIRST_SECTION` 都指向 `group-general`。
- **文案**：「强调色」行标签改「主题色」（英文 Theme color），只改标签，`ui.accent` 字段与色值不变。
- **关于页产品后缀**：产品名右侧新增 `#about-product-kind`，由 `state.installed`（即 `update::is_installed()`）决定显示「（安装版）」或「（便携版）」。

### 13.8 v1.19.0 G2：版式与控件细节

- **自定义主题选中态**：五套 `--nav-sel` 由淡主题色 tint 改为 `#FFFFFF`，配合既有 `--shadow` 读作「白底卡片」；深色 / 浅色两档不变。
- **恢复默认常显**：`.section-reset` 从「透明底 + 仅 hover 出边框」改为常显描边小按钮（24px 高、`--ctl` 底、`--ctl-border` 描边，与 `.btn.compact` 同规格）；`atDefaults` 时 `opacity: .45` + `cursor: default`，按钮仍在原位、只是不可点。（v2.3.2 起改为复用 `.btn` 32px 常规按钮、无图标，见 §13.24）
- **左栏底部**：`.rail-foot` 的 padding 改为 `var(--s2) var(--s2) var(--s3)`——功能页「设置」按钮靠这 8px 水平内边距自然收成 154px 并**水平居中**（186 左栏 → 两侧各 16px），同时与窗口下边界留 12px。`.settings-entry` 本体保持 `width: 100%`，因为设置页顶部「返回」共用同一个类，不能为了收窄「设置」而把「返回」一起改窄。
- **不透明度数值**：从左侧标签下的 `.desc` 移到滑轨右侧（2026-12-16 起定宽 44px 右对齐、14/20 常规文字色、`tabular-nums`，不再用等宽字体与旧 `min-width: 40px`），拖动时 `"50%"` 实时刷新；滑轨位置不随数字宽度跳动。
- **快捷键卡**：删除底部「全部恢复默认」按钮与 `hotkeys.reset` 配置路径（白名单同步收紧，写入会被拒），整节恢复统一走右上角 `resetSection`；逐行 `hotkeys.reset.<action>` 保留。

### 13.9 v1.19.0 G3：快捷键禁用联动

- **联动规则**：`config.hotkeys.enabled == false` 时，`renderHotkeys` 计算 `off`：整行挂 `.dimmed`（opacity .45），行内「更改」与「↺」都写 `disabled`。
- **录制收尾**：禁用态下若仍在录制，`renderHotkeys` 直接把 `recording` 置空并 `post({type:"record",payload:"stop"})`（Rust 侧热键此时处于挂起状态，漏收会让全局快捷键一直不可用）；`startRecord()` 首行再挡一次 `!state.config.hotkeys.enabled`，键盘或脚本触发也进不了录制。
- **契约测试**：`hotkey_rows_follow_the_master_switch` 锁四处（`off` 来源、两个按钮 `disabled` + `dimmed`、录制收尾、`startRecord` 守卫）。

### 13.10 v1.19.0 G4：自启参数、小组件常显、双击三档

- **`--autostart` 参数**：Run 值从 `"<exe>"` 改为 `"<exe>" --autostart`（`autostart::run_command()`）。`is_enabled()` 不再用 `trim_matches('"')` 粗暴剥引号——那条会把 `"...exe" --autostart` 剥成 `\...exe" --autostart` 而误判「指向别处」；改为 `exe_from_run_value()` 取第一个引号段（裸路径则取首个空白前的一段），路径比对通过后再检查尾部是否带 `--autostart`，老版本写下的值就地重写自愈（幂等）。`started_by_autostart()` 只查命令行，不查注册表，手动启动永不命中。
- **启动门控**：`App::bootstrap()` 末尾（`relayout()` 之后、消息泵启动之前）判 `started_by_autostart() && !general.start_minimized` → `apply([Effect::OpenSettings(SettingsEntry::Widget)])`。所以「启动时最小化」= 开则自启静默（只留托盘 + 任务栏条带）、关则自启直接摊开主界面；手动启动两档都不弹窗（保持旧行为）。
- **小组件常显**：删 `general.widget_hidden`、托盘「显示 / 隐藏小组件」项（`CMD_TOGGLE` / `toggle_checked` / `TrayCommand::ToggleWidget`）、`Ctrl+Alt+H`（`HotkeyAction::ToggleWidget`，热键 6→5，id 6 变成未知 wParam 直接忽略）；随后（G4b）用户裁决「不存在隐藏小组件的需求」→ **小组件右上角 × 也一并删除**，`AppState.user_hidden/dismissed`、`WidgetInput::ClickDismiss`、`HitTarget::Dismiss`、`layout.dismiss/hit_dismiss`、`painter::draw_dismiss/fill_cross`、`limits::DISMISS_*` 全数删除；那 20 逻辑像素按用户要求**原地空着**（`limits::TRAILING_RESERVE = 20`，窗口宽度与三键位置一个像素没变），命中为 `None`（双击按 `general.double_click`）。`sync_visibility` / `compute_visible` 只剩「任务栏自动收起」一门。
- **双击三档**：`GeneralConfig.double_click: DoubleClickAction{none,open_main,open_settings}`，手写 `Serialize`（短字符串）与 `Deserialize`（Visitor 同时接受 `bool` 与字符串：`true→open_main`、`false→none`），字段名挂 `#[serde(alias = "double_click_open_settings")]` 接旧配置。`App::double_click_effects` 是唯一读点（`None → Vec::new()` 零动作，其余 → `Effect::OpenSettings(Widget|Settings)`）。设置页对应 `seg data-seg="double-click"` 三个 `data-value`，`setSegValue` / `bindSeg(..., "str")`。

---

### 13.11 v1.19.0 G5：数据目录与本地歌词下沉到 exe 同级

- **两个新入口**（`platform`）：`default_data_dir()` = `<exe 同级>\data`、`lyrics_dir()` = `<exe 同级>\lyrics`，各自 `OnceLock` 缓存一次。可写性判定 `dir_is_writable()` 在**父目录**写探针文件后删除——**故意不建目标目录**：`storage::move_item` 对已存在的目标按「两份都保留」跳过，探针若顺手把 `data` / `lyrics` 建出来，静默迁移会永远失效（首版就踩了这个坑，测试逼出来的）。exe 目录不可写 → 分别回退 `barline_dir()` 与 `<数据目录>\lyrics`。
- **`barline_dir()` 语义收敛为「配置根」**：`config.json` 仍永远在 `%LOCALAPPDATA%\Barline`（用户裁决；**v2.0.0 G2 改为 `<exe 同级>`**），`log::init()` 的初始句柄**v2.0.0 起直接落数据目录**（见 §13.16），不再先写配置根再搬。
- **`storage::init_from_config` 的三条路径**：① 用户在设置页选了迁移 → `migrate_dirs`（`lyrics-cache` / `WebView2`）+ `migrate_lyrics_dir` + 日志；② 选了删原文件 → `delete_old_contents`（`config.json` 豁免）；③ **静默迁移**（v1.19.0 新分支）：`data_dir` 空 + `active_data_dir == barline_dir()` + 无 `pending_*` → 只搬不删（老用户升级首启，卡片路径变了但缓存不能凭空留在旧处）。`MIGRATE_DIRS` 不再含 `lyrics`：歌词目录与数据目录解耦，由 `migrate_lyrics_dir(old_root, lyrics_root)` 单独净搬。目录 `create_dir_all` 放在迁移**之后**、`config.save()` **之后**。
- **本地歌词搜索**：`lyric::locate::search_dirs` = 用户目录 → `lyrics_dir()`（去重），删掉 `%USERPROFILE%\Music` 与旧 `data_dir()/lyrics`。`writeback` 语义不变（仍写 `local_dirs[0]` 的 `Barline/` 子目录）。
- **设置页**：`bridge` 的 `storage.data_dir` 归一化基准换成 `default_data_dir()`，`state` 新增 `lyricsDir`；「歌词磁盘缓存」卡整体删除，`#lyrics-cache-*` 四个锚点搬进通用页新分组「数据与缓存」（`general.group.storage`）的同一张卡——数据目录在上、缓存在下；`lyricsCacheStats` 的请求触发从 `group-lyrics` 改到 `group-general`；歌词页「本地歌词目录」卡新增只读「默认目录」行（`#lyrics-default-dir` → `openLyricsDefaultDir`）。
- **卸载**：`installer/barline.nsi` 的 `Section "Uninstall"` 先 `taskkill`，再对 `$INSTDIR\data` 弹一次「是否保留数据目录」，选「否」才 `RMDir /r`；`lyrics` 永不删，因此 `RMDir "$INSTDIR"` 在有残留时失败、整个安装目录保留（符合「保留数据」意图）。

---

### 13.12 v1.19.0 G6：标题栏更新提醒 + 后台检查节流

- **UI**：`titlebar-brand` 内、版本号之后新增 `#titlebar-update`（默认 `hidden`）：`#titlebar-update-pill`（胶囊文案 `update.pill` = 「新版本 v{version}」）+ `#titlebar-update-btn`（`update.go` = 「更新」）。显示条件唯一：`updateCheckState === "available" && latestRelease`，由 `renderTitlebarUpdate()` 在 `updateUi()` 开头刷新（语言切换也会跟着换）。
- **拖动区外**：标题栏的 `mousedown` 与 `dblclick` 两个处理器都加 `closest(".titlebar-update")` 早退，否则点胶囊会被当作拖窗口 / 双击最大化。胶囊可点（`role=button`，Enter/Space 同效）→ `openReleases`；按钮 → `checkForUpdates()`，与关于页同一条动作（`available` 分支：安装版 `installUpdate`，便携版开 release 页）。
- **共享拉取**：`checkForUpdates` 里的 `fetch` + 版本择优抽成 `fetchLatestRelease()`（只读 Releases API、`AbortSignal.timeout(10s)`、无定时器）；手动与后台共用，成功解析后统一 `markUpdateChecked()`。
- **节流**：`UPDATE_CHECK_INTERVAL_MS = 10 * 60 * 1000`，时间戳写 `localStorage["barline.update.last_check_at"]`（WebView2 数据目录持久化，关窗重开仍有效）。只有**成功检查**（HTTP OK 且解析完成）才写；失败不写，但 `UPDATE_CHECK_RETRY_MS = 60 * 1000` 的 `updateAutoCheckAttemptAt` 闸门挡住「每次 state 推送都重打 API」。
- **触发**：首次 / 每次 `state` 消息（窗口打开必推一次）、`window` `focus`、`visibilitychange` 恢复可见。`autoCheckForUpdates()` 内部：未拿到 `state.version`、忙（checking/downloading/verifying/installing）、已有 `available`、距上次成功检查 <10 分钟、60 秒重试闸门、in-flight 六道守卫；失败静默（不改 `updateCheckState`，关于页状态不被后台覆盖）。

### 13.13 v1.23.0（G2）：自启默认开启与启动期对齐

- **默认值**：`GeneralConfig::default()` 的 `autostart` 改为 `true`。只影响全新配置；老配置里的布尔值早已显式落盘，保持原值。**不加迁移标记**——布尔默认值无法区分「没动过」与「主动关掉」，强行迁移会把主动关闭者的开机自启重新打开。
- **启动期对齐**：`App::bootstrap()` 在 `Config::load()` 之后执行：`wants = config.general.autostart`；仅当 `wants` 为真才调用 `is_enabled()`（配置为关时完全不触碰注册表），判据 `autostart::needs_startup_write(wants, registry_enabled, preview)` → `set_enabled(true)`。失败只记 `WARN`，不翻转配置。
- **预览豁免**：`BARLINE_PREVIEW=1`（`1. 一键启动预览.ps1`）时跳过对齐——预览跑的是 `target\release\barline.exe`，写进 Run 会让下次开机启动构建产物。
- **为什么必须补这一步**：改默认常量只影响 `config.json` 的内容，不会自动写 `Run` 键；不补写会出现「设置页开关显示开、开机却不自启」的假象。顺带自愈 exe 被移动后 `Run` 指向旧路径的情况。
- **测试**：`startup_write_needs_config_on_and_registry_off`（四组合 + 预览豁免；只有「配置开 + 注册表关 + 非预览」才写）。

### 13.14 v1.23.0（G3）：关闭窗口时与 Esc

- **配置**：`GeneralConfig.close_action: CloseAction{HideToTray, Quit}`，serde 稳定短字符串 `"hide"` / `"quit"`，默认 `HideToTray`；老配置缺字段取默认，脏值由 `CloseAction::parse` 拒绝（`general.close_action` 走 `apply_set` 白名单分支）。
- **唯一分流点**：`App::on_settings_close_request`（`WM_CLOSE` ← 点 × / Esc 的 `windowClose` / Alt+F4）。`HideToTray` → `settings.close()`（销毁窗口、释放 WebView2，进程留托盘）；`Quit` → `settings.close()` + `Effect::Quit`。
- **设置页**：通用页 `seg data-seg="close-action"` 两档。`bindSeg` 会先 `setSegValue` 再提交，所以这里改用 `segNav` 自定义：点 `quit` 只 `openQuitConfirm()`，确认后才 `setSegValue` + `set("general.close_action","quit")`；取消连选中态都不动。`#quit-confirm` 复用 `.modal` 样式。
- **Esc**：录制态监听器改用 `stopImmediatePropagation()`（Esc 收尾录制后不得继续关窗）；否则依次检查 `#reset-confirm` / `#quit-confirm`，有打开的只关框；都没有才 `post windowClose`（隐藏 / 退出由 Rust 读设置）。
- **恢复默认**：`reset_section("group-general")` 整段替换 `cfg.general`，`close_action` 自动回 `HideToTray`。
- **测试**：`close_action_defaults_to_hide_and_uses_stable_keys`、`apply_set_close_action`、`close_action_segmented_control_and_esc_are_wired`、`close_request_respects_close_action`；`reset_section_only_touches_its_own_section` 增加回默认断言。

### 13.15 v1.23.0（G4）：右键菜单卡鼠标 0.5s

- **现象与定位**：预览版小组件右键、菜单滑入过程中，鼠标每次被卡约 0.5s；托盘右键正常。托盘没有滚轮钩子，小组件悬停时有——差异锁定在 `WH_MOUSE_LL`。旧实现把钩子装在 UI 线程，而菜单入场 / 收起是 UI 线程上的同步 `sleep`（180 / 110ms）+ `DwmFlush`；排队中的低级钩子回调无法返回，系统按 `LowLevelHooksTimeout` 等待，整机鼠标输入被一起拖住。菜单前调用 `uninstall_wheel_hook()` 仍可能赶不上已排队的回调，所以只摘钩子不够。
- **修复**：`widget_wnd::install_wheel_hook(hwnd)` 改为起专用线程 `barline-wheel-hook`，线程内 `SetWindowsHookExW` + 自己的 `GetMessageW` 循环；`uninstall_wheel_hook()` 用 `PostThreadMessageW(WM_QUIT)` + `join()`，线程退出前 `UnhookWindowsHookEx`。`App::ensure_wheel_hook` 只转调安装函数，且在 `self.menu_open` 时直接返回；`show_menu_at` / `on_menu_done` 的「菜单期间摘钩子、结束后按指针位置重挂」保持不变。
- **防死锁细节**：线程必须先 `PeekMessageW(PM_NOREMOVE)` 建消息队列、再登记 `HOOK_THREAD_ID`；否则卸载时 `PostThreadMessageW` 可能因目标线程没有队列而丢失，UI 线程会卡在 `join()`。`HOOK_QUIT` 原子量覆盖「线程还没进循环就被要求退出」的竞态。
- **测试**：`wheel_hook_runs_on_its_own_thread`（安装走 `thread::Builder`、卸载 `PostThreadMessageW` + `join`、线程内有 `SetWindowsHookExW` / `GetMessageW` / `UnhookWindowsHookEx`、`PeekMessageW` 早于线程 id 登记、UI 线程不直接安装）；`context_menu_pauses_wheel_hook_while_animating` 增加「`ensure_wheel_hook` 在 `menu_open` 时不得重挂」断言。

### 13.16 v2.0.0（G1）：日志从第一条起直接写数据目录

- **现象**：`%LOCALAPPDATA%\Barline\barline.log` 每次启动都长十几行、永不消失（实测 15 次启动累计 10 KB）。原因不是「历史残留」，是 `log::init()` 永远先在**配置根**开文件，再由 `log::relocate` 搬进数据目录；而 `relocate` 走 `storage::move_item`，后者见到目标 `barline.log` 已存在就按「两份都保留」跳过——于是每次启动追加完就放弃搬迁。
- **修复**：新增 `log::initial_path()` = `default_data_dir().join("barline.log")`。默认数据目录（`<exe 同级>\data`）**不依赖配置**就能算出来，所以第一条日志直接落在数据目录，C 盘零写入；只有用户自定义了数据目录时，`storage::init_from_config` 才搬一次。
- **搬迁语义改为合并**：`log::move_logs(old_dir, new_dir)` 抽出（可单测，不依赖全局 `OnceLock`）：目标不存在 → 净搬；**目标已存在 → 追加合并后删源**；源为空 → 只删源。合并方向安全：源里的行都是本次启动刚写的，接在目标末尾正好保持时间顺序。
- **测试**：`initial_log_path_lives_in_data_dir`（锁「日志根 == 数据根」）、`move_logs_appends_when_target_exists`（锁合并与顺序）、`move_logs_moves_when_target_absent`、`move_logs_drops_empty_source`、`move_logs_same_dir_is_noop`（`relocate` 每次启动都调，必须幂等）、`move_logs_skips_missing_source`。
- **代价**：配置根仍会有 `config.json`（v2.0.0 G2 处理）；exe 目录不可写时数据目录回退 `%LOCALAPPDATA%\Barline`，日志跟着回退——这是既定的兜底语义，不为此加分支。

### 13.17 v2.0.0（G2）：配置根搬到 exe 同级（绿色化）

- **动机**：用户要求「尽量别往 C 盘写数据」。v1.x 把 `config.json` 固定在 `%LOCALAPPDATA%\Barline`；放 exe 同级同样满足「不跟着数据目录走」，还能自举（读到配置之前就能找到配置）。
- **`platform::config_root()`**：`<exe 同级>`（`OnceLock` 缓存）。`init_config_root()` 在 `main` 里紧随 `log::init()` 调用，**必须早于任何 `Config::load`**。exe 目录可写性用新增的 `dir_writable_in()` 探测（在**目录自身**写探针后删除；与 `dir_is_writable()` 探父目录的语义不同，两者不能混用）。
- **四条分支**（`pick_config_root`，纯函数可测）：① 取不到 exe / exe 不可写 → 回退 `%LOCALAPPDATA%\Barline`（绿色模式未生效，记 WARN）；② exe 下已有 `config.json` → 直接用；③ 只有老位置有 → 复制成功后把老文件改名 `.migrated-<ts>.bak`；④ 两处都没有 → 全新用户，直接用 exe。
- **预览构建不迁移**（`BARLINE_PREVIEW=1` → `PreviewSkip`）：预览跑的是 `target\release`，若也迁移会把**正式版**配置搬进构建产物、旧文件改名 `.bak`，正式版下次启动就读不到配置、设置全丢。预览版用 exe 同级的新配置（默认值），一个字节都不碰正式配置。
- **不丢配置的三道保险**：先 `fs::read` 再写 tmp、tmp `rename` 到位、最后才改名老文件；任一步失败都退回旧位置（宁可写 C 盘，也不能让设置消失）。
- **`storage::init_from_config` 的 `default_root` 保持 `barline_dir()`**：它是「v1.18 及更早的默认数据目录」这一历史事实，不能换成 `config_root()`，否则老用户升级后的静默迁移找不到源。
- **卸载**：`installer/barline.nsi` 的询问从「保留 data？」改成「保留配置与数据？」，探测 `$INSTDIR\config.json` 存在即两样一起问；选「否」删 `data\`、`config.json`、`.tmp`、`config.bad.*.json`、`.migrated-*.bak`；两条分支汇到同一个 `keep_all` 出口。
- **测试**：`config_root_falls_back_without_exe` / `_when_exe_missing` / `config_root_fresh_user_uses_exe_dir` / `config_root_prefers_existing_new_config` / `config_root_migrates_legacy_config_and_keeps_backup`（内容一字不差 + 留 `.bak` + 无 `.tmp` 残留）/ `config_root_migration_is_idempotent` / `config_root_preview_skips_migration` / `config_path_follows_config_root`；`installer_script_contract` 增加 4 条卸载断言（含 BOM）。

### 13.18 v2.0.0（G3）：更新包改放 exe 同级 temp 并自动清理

- **动机**：v1.x 把安装包下到 `%TEMP%`（C 盘），且**从不清理**——实测累积 9 个版本、约 5 MB。
- **新位置**：`update::temp_root()` = `<exe 同级>\temp`（`dir_is_writable` 探测，不可写回退 `%TEMP%`）；单版本目录 `update_dir(version)` = `<temp_root>\barline-update-<版本>`。目录名带版本，使「同版本重试」能整目录删重建，不同版本互不干扰。
- **清理**：`update::cleanup_stale()` 在 `main` 启动期调用（`init_config_root` 之后、banner 之前），删 `<temp_root>` 下所有 `barline-update-*` **目录**。三条纪律：只删目录且必须匹配前缀（同名普通文件不碰）；删不掉只记 DEBUG 下次再试；根目录不存在就直接返回、不建目录。
- **为什么不能装完立刻删**：安装包正在运行，Windows 不允许删除正在执行的 exe。实际效果是「装完，下次启动就没了」；NSIS 侧另加 `RMDir /r "$INSTDIR\temp"` 尽力清一次，失败无害。
- **测试**：`update_temp_root_is_exe_temp_or_system_temp`、`update_dir_is_named_by_version`（含不同版本互不覆盖）、`cleanup_removes_only_our_dirs`（两个前缀目录删除 + 非前缀目录保留 + 同前缀**文件**保留）、`cleanup_ignores_missing_root`（不建目录）；`installer_script_contract` 增加 `RMDir /r "$INSTDIR\temp"` 断言。

### 13.19 v2.0.0（G4）：歌词目录分「本地只读 / 下载唯一」

- **动机**：v1.x 把下载的歌词写进 `local_dirs[0]\Barline\`——等于往**用户自己的目录**里写文件，与「用户目录」这个身份冲突。v2.0.0 拆成两类：`local` 只读、`download` 唯一落盘。
- **数据结构**：`LyricsConfig.dirs: Vec<LyricDir{path, kind}>`，`kind = local | download`。`path` 留空且 `kind = download` 表示「跟随数据目录」（解析为 `<数据目录>\lyrics`），**不把盘符写死进配置**。旧字段 `local_dirs` 用 `#[serde(rename="local_dirs", skip_serializing)]` 只读不写，迁移后彻底消失。
- **归一化**（`normalize_dirs`，幂等）：丢空路径（下载目录的空路径合法）、按路径去重、**保证有且只有一个 download**——多余的降级为 `local`（不丢路径），一个都没有就补默认项。
- **迁移**（`migrate_dirs`）：老 `local_dirs` 按原顺序变成本地目录，**插在下载目录之前**（用户目录优先）。注意 `dirs` 有容器级 `#[serde(default)]`，旧 JSON 缺字段时已被填成「一条下载目录」，所以不能简单 push 到末尾。
- **搜索**：`locate::search_dirs(&[LyricDir])` 按列表顺序取存在且是目录的项，去重；不再隐式追加 `<exe>\lyrics`（已废弃，用户 2026-12-11 裁决）。
- **落盘**：`writeback::save(track, Option<&Path>, lyrics)`——目标就是**下载目录本身**，不再套 `Barline\` 子目录。`service::maybe_write_back` 从 `req.dirs` 里挑 `kind = download` 那一项。
- **历史污染搬迁**：`storage::migrate_legacy_writeback` 在启动期把 `<local 目录>\Barline\*.lrc` 搬到下载目录、删空目录，靠 `legacy_writeback_migrated` 保证**只做一次**（否则用户后来自己建的同名目录也会被搬走）。
- **设置页**：单行「默认目录」删除，改成一个混排列表（`state.lyricsDirs` 下发解析后的路径 + 类型 + `custom`）。下载项不可删、可「恢复默认」（`lyrics.download_reset` 清空路径）；本地项可增删改。顺序调整见 §13.20。
- **测试**：`legacy_local_dirs_migrate_to_local_then_download`、`normalize_dirs_keeps_exactly_one_download`、`normalize_adds_missing_download_dir`、`serialization_drops_legacy_local_dirs_field`、`default_download_dir_path_is_empty`、`search_dirs_follows_config_order_and_skips_missing`、`default_download_dir_resolves_under_data_dir`、`w6_resolve_target_dir_rules`（改为「目标是下载目录本身」）、`w13_no_download_dir_writes_nothing`、`legacy_writeback_moves_lrc_to_download_dir` / `_runs_only_once` / `_marks_done_when_nothing_to_move`、`dirs_remove_only_touches_local_entries`、`download_dir_cannot_be_removed`、`download_dir_reset_clears_custom_path`、`lyrics_dirs_list_is_wired_to_state`。

### 13.20 v2.0.0（G5）：歌词目录拖拽排序

- **交互**：设置页按住行首的**六点握把**拖动（20×22 命中区，CSS 画的 2×3 圆点，不依赖字体字形）。用 Pointer Events（`setPointerCapture`）而**不是** HTML5 drag（在 WebView2 里不可靠）；4px 死区区分「点一下」与「拖动」；拖动中按行中点算插入位，用强调色横线（`.drop-line`）标落点，松手提交；`pointercancel` / `lostpointercapture` 一律回滚不改配置。
- **落盘键**：`lyrics.dirs_reorder`，value = 按新顺序排列的**解析后绝对路径**数组（前端不拼路径，直接用 `state.lyricsDirs` 给的 `path`）。
- **重排规则**（`LyricsConfig::reorder_dirs`）：按 order 逐个取走当前存在的目录；未点名的目录保持原相对顺序追加到末尾（不丢目录）；未知路径 / 空串 / 重复项忽略；最后照例 `normalize_dirs()`，下载目录仍唯一、多余下载降级为本地。顺序即 `locate::search_dirs` 的搜索优先级。
- **生效时机**：与 `lyrics.local_first` 一致——**切歌生效**，不强制重查当前曲目（避免为一次拖动打断正在唱的歌词）。
- **胶囊文字居中**：`.badge` / `.dir-tag` / `.update-pill` 统一固定高度 + flex 双向居中 + UI 字体 + `line-height:1`。v2.3.0 改用 12px `Small` 后，中文墨迹中心比 14px 正文低约 0.5px；旧版按 10.5/11.5px 字体写的“上 0.5 / 上 1”会把文字继续往下推，已改为下内边距上移：`.badge` / `.dir-tag` `0 7px 1px`、`.update-pill` `0 7.5px 1px 8.5px`。实测三者墨迹中心与 14px 行标签齐平。
- **测试**：`reorder_dirs_follows_given_order`、`reorder_dirs_ignores_unknown_and_missing`、`reorder_dirs_keeps_single_download`、`dirs_reorder_is_accepted_and_preserves_order`、`lyrics_dirs_drag_is_wired`。

### 13.21 本轮：歌词目录索引缓存

- **问题**：`local_first = true` 时每次切歌都会对每个歌词目录递归扫描；目录很大时（单个目录上限 5000 项）造成额外延迟。
- **实现**（`lyric/locate.rs::IndexCache`）：按目录根缓存 `IndexSnapshot{ files: 文件名→路径, dirs: 各层目录 mtime }`。只缓存**路径**，不缓存歌词正文。
- **命中**：先查缓存索引；每个候选路径都做 `is_file()` 校验，存在即返回，不再递归。
- **失效**：
  - 候选键存在但文件被删/变成目录 → 立即重建；
  - 候选键完全不存在 → 比较建索引时各层目录的 mtime；任何一层变了（新增/删除/改名/新建子目录）才重建，否则直接判 miss；
  - 只改文件内容不改目录结构 → 索引继续命中，`read_text` 每次读最新内容，手改 `.lrc` 立即生效。
- **上限**：沿用 `MAX_DEPTH = 4`、`MAX_ENTRIES = 5000`；索引快照只存在进程内存，不落盘、不写配置。
- **不是歌词缓存的替代**：索引只解决「路径查找」；内存/磁盘缓存仍负责避免重复解析、跨重启/离线兜底。缓存策略见 §12.5。
- **测试**：`index_cache_reuses_hit_without_rebuild`、`index_cache_keeps_true_miss_without_rebuild`、`index_cache_sees_new_file_after_directory_change`、`index_cache_rebuilds_when_cached_path_disappears`、`index_cache_still_reads_edited_file_content`、`index_cache_sees_new_file_in_nested_directory`。

### 13.22 Fluent 字体与界面设计优化（v2.3.0–v2.3.1）

- **设计系统**：Windows 桌面按 Fluent 2 / WinUI 3 观感自绘，不引组件库；跨项目选型见 `docs/DESIGN-SYSTEMS.md`，本项目差异见 `PROJECT-DESIGN.md`，具体官方值不复制。
- **设置页几何（v2.3.1）**：七个分区统一 `.page-head` 两列（标题左、恢复按钮右，下边距 24px）；组间距 12px，主题磁贴间距 8px；卡片只保留 1px 边框、无阴影；容器 / 控件 / 内嵌预览圆角 12 / 6 / 4px；按钮 32px（紧凑 24px）；主题色块 44×26；模态标题 18/24、说明 14/20。
- **单一 UI 字体**：同一个 `Segoe UI Variable` 可变字体，按字号使用 `Small` / `Text` / `Display` 三档完整族名——≤12px `Small`、13–19px `Text`、≥20px `Display`；这是 WebView2/Chromium 和 DirectWrite 的必要写法，不是第二套字体；历史 `Segoe UI` 只作 Win10 回退，不参与设计。
- **字号梯度**：正文 14/20、说明 12/16、页标题 20/28/600、组标题 14/20/600；字重只保留 Regular 400 / Semibold 600。小组件 48px 高度不变：歌名 / 歌手 / 歌词 / HUD 统一 12px，歌名 600、歌手与歌词 400；歌词靠全亮色与扫光区分；托盘菜单文字 14px、图标 15px。
- **小组件垂直对齐（v2.3.0）**：两行各 16px（合计 32px = 封面高度），歌名行上沿贴封面顶、歌词行下沿贴封面底；封面、文字块、三键中心线均为条带高度一半。歌词不再上移，`LYRIC_LIFT` 已删除；进度条是独立状态指示，仍贴条带底部。
- **歌词未唱可读性**：未唱部分固定 `0x99`（60%），已唱保持 100%，两者拉开清晰进度差。55% 在浅色壁纸发虚、65% 仍与已唱偏近，60% 是当前选定的视觉折中；若未来要求 WCAG AA，再切回 `theme.dim_alpha`（≥78%）。
- **等宽**：`Cascadia Mono` → `Consolas`，只用于路径、进程名、快捷键键帽；名单行中文回到 UI 字体，不再整行继承 Consolas。
- **图标**：`Segoe Fluent Icons` → `Segoe MDL2 Assets` 两级，删除 `Segoe UI Symbol` 第三级。
- **实现**：设置页 CSS 变量 `--font-small` / `--font` / `--font-display` / `--font-mono`；DirectWrite `TextFormats` 按 Small / Text 创建，缺失时只回退一次 `Segoe UI`；构建期图标预览页同步字体栈。
- **排版回归检查（G4 复测）**：在 720×520（最小窗）与 1000×720 两种尺寸、100% / 125% / 150% / 200% 四档缩放下逐页量 DOM。七个页头标题与右侧恢复按钮的垂直中心差均为 0；行标签与右侧控件中心差 ≤1px；组间距 12px；100% 下标题栏 40px、左栏 186px、导航不滚动；未见水平溢出、控件重叠或固定高度裁切。长应用名只触发预期的单行省略，胶囊标签、目录标签与标题栏更新提示在 720px 下均保留自己的槽位。唯一字体相关的历史发现是胶囊标签沿用旧字体的上内边距，已按 12px `Small` 实测改为下内边距（见 §13.20）。（v2.3.2 起恢复按钮改为 32px 常规按钮，中心差变为 2px，见 §13.24）
- **测试**：`fluent_font_tokens_and_type_ramp_are_locked`、`widget_type_ramp_matches_fluent`、`menu_type_and_icon_chain_are_fluent`、`page_headers_and_group_rhythm_are_locked`、`g3_control_geometry_is_locked`；G4 追加 `rects_do_not_overlap_and_hits_meet_minimum`（四档 DPI）、`menu_metrics_scale_linearly_to_200_percent`、`g4_dynamic_chips_and_update_pill_keep_their_slot`。

### 13.23 v2.3.2：设置页光标语义

- **规则**：内容区可点控件（按钮、分段、磁贴、色块、开关、滑块、下拉、可点路径）统一 `cursor: pointer`；禁用态 `cursor: default`；可编辑文本 `cursor: text`；拖动柄 `grab` / `grabbing`。标题栏最小化 / 最大化 / 关闭是唯一例外，保持 Win11 原生箭头。
- **根因**：开关的 `.track` / `.knob` 是画在透明 `<input>` 之上的装饰 span，悬停命中的是它们；input 上早已写了 `cursor: pointer`，但永远轮不到，所以开关一直是箭头。修法是给两层装饰设 `pointer-events: none`，让 input 成为唯一命中目标（与 Fluent UI React 的 Switch 同款）。
- **同类漏洞**：`.seg button` 的 `cursor: pointer` 会覆盖浏览器给 `disabled` 按钮的默认箭头，补 `.seg button:disabled { cursor: default; }`；`select` 补手型与禁用回落。
- **测试**：`cursor_semantics_are_locked` 逐条锁住上述选择器与声明，防止后续改控件时又漏一处。

### 13.24 v2.3.2：恢复默认按钮对齐 BarWright

- **改动**：六个页头「恢复默认设置」从 `.section-reset`（24px 紧凑、12px 字、↺ 图标、`margin-top: 2px`）改为复用 `.btn`（32px、14px 字、12px 内边距、1px 描边、无图标）；`data-reset` 仍是行为锚点，`syncResetButtons` 与点击绑定改用 `[data-reset]`。
- **对齐**：页头 `align-items: flex-start`，按钮顶端与 20/28 的标题行顶端齐平；32px 按钮比 28px 标题行高 4px，底部正好落在副标题上方（副标题上边距 4px），按钮文字比标题文字低 2px。这是 BarWright 原样，不做 `margin-top: -2px` 补偿；G4 量到的「中心差 0」是 24px 旧按钮的结果，已被本条取代。
- **禁用态**：走 `.btn:disabled`（`opacity: .5` + `cursor: default`），不再有独立的 `.section-reset:disabled`。
- **测试**：`section_reset_buttons_and_confirm_are_wired` 锁六个按钮的 `.btn` + `data-reset` + 无 `<svg>`；`page_headers_and_group_rhythm_are_locked` 锁 32px 按钮 / 28px 标题 / 顶端对齐；`layout_details_are_locked` 锁 `.btn` 的常显描边与禁用态；`cursor_semantics_are_locked` 删掉 `.section-reset` 项（由 `.btn` 覆盖）。

### 13.25 v2.4.0：窗口缩放、设置页精简与三键悬停

- **设置窗口拖边缩放**：页面八块 `data-edge` 热区（四边 6px / 四角 12px，`z-index: 300`）在左键按下时发 `windowResizeStart:<edge>`；`begin_resize()` 白名单映射 `HT*`，`ReleaseCapture` 后用**当前光标位置**发 `WM_NCLBUTTONDOWN`（`lParam` 按 i16 打包，兼容负坐标多显示器），原生缩放 / Aero Snap 交给系统循环。最大化时热区随 `window-maximized` 隐藏，Rust 侧再按 `IsZoomed` 兜底；`WM_NCHITTEST` 只覆盖 WebView2 未就绪的启动阶段。
- **按钮不换行**：`.btn` / `.seg button` 加 `flex: 0 0 auto; white-space: nowrap`，修掉媒体筛选页头「恢复默认设置」在窄窗口被拆成两行。
- **缓存占用**：原「歌词磁盘缓存」「缓存位置」两行合并为一行；路径仍可点开，动态占用 `#lyrics-cache-usage` 不带 `data-i18n`，静态说明给「存了什么 / 30 天过期 / 5 MB 清理最旧」；右侧只留「清空」，确认改用 `.modal-backdrop` 居中弹窗（不再 `window.confirm`）。
- **删长歌词滚动**：`lyrics.scroll` 字段与页面开关一起删除，`marquee_frame` 不再收 `enabled`；旧配置里的 `scroll` 由 serde 忽略、新配置不再写出，行为固定开启。
- **步进默认**：`volume.step` 默认 `0.02` → `0.05`，仅新装 / 恢复默认；已有配置保留原值（不做迁移）。
- **三键悬停放大**：`Interaction::button_hover: [f32; 3]` 由 16ms 帧推进（进 120ms / 出 160ms，线性），`ButtonVisual::hover_t` 只放大绘制（1.0 → 1.08），28×28 命中区不变；按下优先（94%），帧指纹按 1/64 量化，动画结束即停表。

### 13.26 v2.6.0：设置页打开链路与白闪消除

- **显示时机**：窗口创建后立刻 `ShowWindow(SW_SHOW)`，不等待 WebView2 / 页面导航完成——实测延迟到导航完成会让窗口出现从约 100ms 推到约 860ms。
- **首帧底色**：窗口类处理 `WM_ERASEBKGND`，用 `CreateSolidBrush` + `FillRect` 涂页面底色（浅 `#F3F3F3` / 深 `#202020`，常量在 `webview::page_background`）；主题用静态 `ATOMIC DARK` 记录，`set_dark_mode()` 同时刷新 DWM 与已存活的 WebView2（`ICoreWebView2Controller2::SetDefaultBackgroundColor`）。这样首帧到来前不会闪系统白，深色主题下也不会白一下再变黑。
- **WebView2 启动参数**：`BROWSER_ARGS` 关闭 `msWebOOUI` / `msPdfOOUI` / `msSmartScreenProtection`、后台联网、组件更新、域可靠性与首次运行流程，经 `CoreWebView2EnvironmentOptions::set_additional_browser_arguments` 传入；设置页只渲染本地静态 HTML，这些能力用不到。实测打开时整棵树私有内存 282MB → 257MB。
- **时序日志**：`create()` 记录环境就绪 / controller 就绪 / 总计耗时；`NavigationCompleted` 只写日志（`ok` 与导航 id），不作为 Ready 事件来源，`SettingsWebViewReady` 仍由 controller 就绪触发，与 2.5.1 时序一致。
- **不做隐藏复用**：`TrySuspend` + 隐藏窗口实测仍常驻约 244MB 私有内存，只换来二次打开 <300ms，维持「关窗即销毁 controller + 窗口」。

---

## 14. 横切关注点

### 14.1 配置持久化

| 项 | 方案 |
| --- | --- |
| 路径 | **v2.0.0 起 `<exe 同级>\config.json`**（`platform::config_root()`）；exe 目录不可写时回退 `%LOCALAPPDATA%\Barline\config.json`（用 `SHGetKnownFolderPath(FOLDERID_LocalAppData)`，不用环境变量，避免被篡改）。**不随数据目录迁移**——改错数据目录不能把设置一起弄丢 |
| 迁移 | v1.x 的 `%LOCALAPPDATA%\Barline\config.json` 在启动早期（`platform::init_config_root`，早于 `Config::load`）复制到 exe 同级，成功后把旧文件改名 `config.json.migrated-<ts>.bak`；复制失败一律退回旧位置 |
| 格式 | 单行压缩 JSON（`serde_json::to_vec`），约 2 KB |
| 读 | 不存在 → 默认值并写盘；解析失败 → 备份为 `config.bad.<ts>.json`，用默认值并写盘，记 `ERROR` |
| 写 | 写 `config.json.tmp` → `MoveFileExW(tmp, dst, MOVEFILE_REPLACE_EXISTING)`（原子，断电不损坏） |
| 版本迁移 | `Config.version`；`load()` 后若 `< CURRENT` 走迁移函数链 |
| 去抖 | 300ms |

### 14.2 单实例（PRD P0-13）

```text
1. CreateMutexW(None, FALSE, w!("Local\\Barline.SingleInstance.v1"))
   → 用 "Local\" 前缀：只在当前登录会话内生效，跨用户/跨 RDP 会话互不干扰（PRD 要求）
2. GetLastError() == ERROR_ALREADY_EXISTS
   → 已有实例：
       FindWindowW(w!("BarlineWidgetWnd"), None)   // 找小组件窗口
       或 FindWindowW(w!("BarlineSettingsWnd"), None)
       → PostMessageW(hwnd, WM_BARLINE_SHOW_SETTINGS, 0, 0)
       → 立即 ExitProcess(0)（1 秒内退出，满足 PRD）
   → 否则：本进程是主实例，继续
3. 注意：互斥体句柄必须在进程生命周期内保持打开（不要 drop），
   否则第二个进程会误判为"没有实例"。
```

### 14.3 托盘（PRD P0-12）

```text
Shell_NotifyIconW(NIM_ADD, &NOTIFYICONDATAW {
    cbSize, hWnd: 消息窗, uID: 1,
    uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
    uCallbackMessage: WM_APP_TRAY,          // WM_APP + 2
    hIcon: LoadIconW(hInstance, MAKEINTRESOURCE(1)),
    szTip: "曲栏 Barline",
})
```

| 事件 | 处理 |
| --- | --- |
| `WM_APP_TRAY` + `lParam == WM_RBUTTONUP` | v1.20.0（G5）起**不再用 `TrackPopupMenuEx`**：取光标位置后调 `App::show_menu_at((x, y), MenuOrigin::Tray)`，与小组件共用同一份自绘 flyout；结果从 `WM_BARLINE_MENU_DONE` 回来 |
| `WM_APP_TRAY` + `lParam == WM_LBUTTONDBLCLK` | 打开设置页 |
| 菜单项 | 主界面 / 设置 / 版本 vX.X.X（只读禁用） / 退出（v1.20.0 起无「拉黑/恢复当前应用」） |
| 语言切换 | `NIM_MODIFY` 更新 `szTip` + 下次打开菜单用新语言 |
| 退出 | `NIM_DELETE` 后 `PostQuitMessage` |
| Explorer 重启 | 收到 `TaskbarCreated` 后重新 `NIM_ADD`（**必做**，否则图标消失） |

### 14.4 快捷键（PRD P1-02）

```text
默认绑定：
  play_pause    = Ctrl+Alt+P    (MOD_CONTROL|MOD_ALT, 0x50)
  prev          = Ctrl+Alt+Left (MOD_CONTROL|MOD_ALT, VK_LEFT  = 0x25)
  next          = Ctrl+Alt+Right(MOD_CONTROL|MOD_ALT, VK_RIGHT = 0x27)
  toggle_lyrics = Ctrl+Alt+L    (MOD_CONTROL|MOD_ALT, 0x4C)
  mute          = Ctrl+Alt+M    (MOD_CONTROL|MOD_ALT, 0x4D)

注册：RegisterHotKey(Some(msg_hwnd), id, modifiers | MOD_NOREPEAT, vk)
  id = 1..=5（固定映射；v1.19.0 删掉 id 6 的 toggle_widget，wParam=6 直接忽略）
处理：WndProc 收到 WM_HOTKEY，wParam = id → evt.send(AppEvent::Hotkey(action))
重绑：先 UnregisterHotKey 全部，再逐个注册；失败的记入 Vec<(action, 原因)> 回推设置页
```

> **历史口径（v1.19.0 已收敛）**：v1.18.0 及以前是 6 组（多一个 `Ctrl+Alt+H` 显示/隐藏小组件）。
> G4 需求 13 删掉「显示小组件」设置与托盘项后，该热键一同删除，热键回到 **5 组**，A2 假设作废。

### 14.5 点击封面激活播放器（R3 拍板，PRD P0-11）

```text
1. 取 session.aumid 与 session.process_name（运行时身份解析得到的真实进程名）
2. 运行时身份解析（无任何静态对照表）：
     AUMID → appid::process_entry_for_aumid（窗口属性 / 进程 AUMID 反查）
           → AUMID 本身以 .exe 结尾时按映像名找进程
           → appname::display_name_for_process（exe ProductName / 父进程宿主 / 映像名）
           → 仅剩 AUMID 时取末段作展示名；空身份才是「未知播放器」
3. 激活策略（按序尝试；v2.2.1）：
   a. resolve_pids：session.process_id → 音频会话枚举 → Toolhelp 快照，去重保序；
      会话 PID 是 Electron 且已有主窗口时直接返回，跳过音频会话与快照
   b. EnumWindows 找每个 pid 的「最像主窗口」的顶层窗口（隐藏窗口也参与打分；
      工具窗口 / DWM cloaked / 自家窗口排除）
   c. 可见窗口：IsIconic → ShowWindow(hwnd, SW_RESTORE)
      → 前台轮换（SetForegroundWindow / ALT 解锁 / AttachThreadInput /
        SwitchToThisWindow，每步验证 GetForegroundWindow，最多 6 步）
   d. 托盘隐藏窗口（IsWindowVisible == false）：
      Electron → EnumWindows 找 class == Electron_NotifyIconHostWindow 的宿主窗，
        Shell_NotifyIconGetRect 现场探测图标 id（从 kBaseIconId=2 起，
        用户机器上实际是 3，不能写死），
        PostMessage(WM_APP + 1, wParam = uID, lParam = WM_LBUTTONDOWN)
        —— WndProc 只把按下当左键点击；等价于点托盘图标，毫秒级、零鼠标；
        直接轮询已找到的主窗口 hwnd，不再全量 EnumWindows；最多等 600ms
      非 Electron → ShowWindow + 前台轮换（它本来的正确路径）
      不再模拟点击托盘图标：图标在折叠区时会误开托盘面板
      Electron 绝不外部 ShowWindow：Chromium 输入管线会留在隐藏态，
        窗口能显示但整窗点不动（LX Music 实测）
   e. 仍找不到窗口 → IApplicationActivationManager::ActivateApplication(aumid)
   f. 全失败只记日志；v1.1.16 起没有网页回退
4. 成功路径通常 <100ms（托盘宿主消息）；失败最多每个候选等 600ms。
   SetForegroundWindow 可能因前台锁失败，前台轮换最多 6 步。
```

**托盘隐藏态为什么不能直接 `ShowWindow`**：Chromium 应用 `hide()` 后
`WebContents` 处于 hidden 状态，输入管线挂起；外部 `ShowWindow` 只改 HWND
可见性，应用自己的 `show()` 才会触发 `WasShown()`。所以只能走应用自身通道
（Electron 托盘宿主消息）。

**为什么 `SetForegroundWindow` 会失败**：Windows 限制"非前台进程不能抢前台"。
我们是被用户点击触发的，通常有前台权限；但若失败，用
`AttachThreadInput(GetCurrentThreadId(), target_tid, true)` → `SetForegroundWindow` →
`AttachThreadInput(..., false)` 可绕过。这是标准做法，写进 `launch.rs`。

### 14.6 i18n

```rust
// src/i18n.rs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Lang { #[default] Zh, En }

pub fn detect_system_lang() -> Lang {
    // GetUserDefaultUILanguage() -> LANGID
    // PRIMARYLANGID == LANG_CHINESE (0x04) → Zh，否则 En
}

/// 词条表：编译期数组，二分查找（key 已排序）或 match。
/// 托盘菜单、右键菜单、原生提示框、HUD 文案走这里。
/// 设置页的文案在 HTML 里自带 i18n 字典（避免 200+ 词条跨语言重复维护）。
pub fn t(lang: Lang, key: &str) -> &'static str { /* match */ }
```

### 14.7 日志

```text
路径：<数据目录>\barline.log（默认 <exe 同级>\data\barline.log）
      v2.0.0 起**第一条日志就写这里**（§13.16），配置根不再产生日志
搬迁：用户自定义数据目录时由 log::relocate 搬一次；目标已存在 → 追加合并后删源
格式：2025-11-01 19:45:12.345 [INFO ] [media] session changed: aumid=CloudMusic.exe
轮转：单文件 > 10 MB → 重命名为 barline.1.log（最多保留 3 个）
写入：全局 OnceLock<Mutex<BufWriter<File>>>，flush 由 500ms 心跳触发（不每条 flush）
panic hook：std::panic::set_hook → 写 ERROR + backtrace（若 RUST_BACKTRACE）→ 保留现场
级别：release 默认 INFO，debug 默认 DEBUG；可用 BARLINE_LOG=debug 覆盖
```

---

## 15. 构建链路与 Git Bash 坑

### 15.1 问题

在 Git Bash / MSYS2 下执行 `cargo build` 时，`PATH` 中的
`C:\Program Files\Git\usr\bin\link.exe`（GNU coreutils 的 `link`）会**先于** MSVC 的
`link.exe` 被解析到，导致链接阶段报：

```text
link: extra operand '...'
Try 'link --help' for more information.
```

或 `LNK1181: 无法打开输入文件"kernel32.lib"`（当 `LIB` 未设置时）。

### 15.2 解法：`scripts/build.ps1`

已交付并**实测通过**（从零 `cargo build --release` 成功产出 exe）。设计要点：

1. **不依赖 `vswhere`**（本机实测 `vswhere -products *` 返回空，见 §2.2 第 8 条），
   主路径是**目录探测**：
   - `%ProgramFiles%` 与 `%ProgramFiles(x86)%` 下的
     `Microsoft Visual Studio\{2022,2019}\{BuildTools,Community,Professional,Enterprise}`
   - `VC\Tools\MSVC\<ver>\bin\Hostx64\x64\link.exe` 存在即视为有效（按版本号降序取最新）
   - `vswhere` 作为兜底补充
2. **Windows SDK 版本目录陷阱**（已踩过）：SDK 布局是
   `<root>\Lib\<version>\um\x64` 与 `<root>\Include\<version>\um`，
   **不是** `<root>\<version>\Lib\um\x64`。脚本按 `Lib` 子目录下的 `10.*` 版本号降序取最新。
3. **环境注入顺序敏感**：
   ```powershell
   $env:PATH    = "$msvcBin;$sdkLibUm;$sdkLibUcrt;" + $oldPath   # MSVC bin 必须最前
   $env:LIB     = "$sdkLibUm;$sdkLibUcrt;$msvcLib"              # um 在 ucrt 之前
   $env:INCLUDE = "$msvcInc;$sdkIncUm;$sdkIncUcrt;$sdkIncShared;$sdkIncWinrt"
   ```
4. **自检**：脚本结束前用 `Get-Command link.exe` 确认解析到的是 MSVC 的，否则 `WARN`。
5. **文件编码**：`.ps1` 必须存为 **UTF-8 with BOM**，否则 Windows PowerShell 5.1
   按 ANSI(GBK) 解码，中文字符串会破坏语法（**这个坑我实际踩了，脚本已修为带 BOM**）。
6. 支持 `BARLINE_MSVC_ROOT` / `BARLINE_SDK_ROOT` 环境变量覆盖（CI 用）。
7. `-Task release` 后自动打印 `target/release/barline.exe` 体积并与 8 MB 比较（绿/红）。

### 15.3 使用方式

```bash
# Git Bash / PowerShell 均可
powershell -ExecutionPolicy Bypass -File scripts/build.ps1
powershell -ExecutionPolicy Bypass -File scripts/build.ps1 -Task run -Profile debug
powershell -ExecutionPolicy Bypass -File scripts/build.ps1 -Task check
```

### 15.4 已知环境限制（写进文档，避免工程师浪费时间）

| 限制 | 影响 | 对策 |
| --- | --- | --- |
| `reg.exe` 在本机沙箱被禁 | 不能用 `reg add/query` 调试自启 | 用 Win32 Registry API（本来就是设计要求）；调试时用 PowerShell `Get-ItemProperty HKCU:\...\Run` |
| `vswhere` 查不到实例 | 不能靠 vswhere 定位工具链 | 目录探测（§15.2） |
| `cmd.exe` 在部分沙箱不可用 | 不能用 `cmd /c "vcvars64.bat && set"` 导入环境 | 用 PowerShell 原生注入（`build.ps1` 已如此实现） |

---

## 16. 风险清单

| # | 风险 | 触发条件 | 影响 | 缓解方案 |
| --- | --- | --- | --- | --- |
| **R1** | 小组件被任务栏盖住（z-order 丢失） | 用户点击任务栏空白区、打开开始菜单、任务栏刷新 | 小组件不可见，核心体验失效 | 500ms 轮询 `GetForegroundWindow` 变化后 `SetWindowPos(HWND_TOPMOST, SWP_NOACTIVATE)`；Explorer 广播时强制重新置顶；**不**用 `WS_EX_TRANSPARENT`（会导致鼠标穿透过度） |
| **R2** | 托盘图标增减导致小组件与系统图标重叠 | 微信/QQ 图标出现或消失，`TrayNotifyWnd` 左边缘移动 | 遮挡系统图标（PRD P0-05 直接失败） | 双通道监听（WinEvent 钩子 + 500ms 轮询）+ 16ms 去抖合并；几何计算做成纯函数便于单测；宽度自适应收缩（§10.3 第 8 步） |
| **R3** | 透明度失效，出现"灰底方块" | `UpdateLayeredWindow` 参数错误、`Clear` 未置全透明、双缓冲读到旧帧 | 壁纸美化党（重要用户群）直接弃用 | 每次 `BeginDraw` 后强制 `Clear(a=0)`；`D2D1_ALPHA_MODE_PREMULTIPLIED` + `GUID_WICPixelFormat32bppPBGRA` 必须一致；M2 加"截屏逐像素比对"自动化检查（PRD P0-07 验收方法） |
| **R4** | 亮度自适应算错，文字看不清 | 掩码剔除失效（有效块 < 30%）、壁纸为纯中灰 | 对比度 < 4.5:1，PRD P0-07 失败 | 三重兜底：① 有效块不足退回全平均 ② 对比度校验 + 极端化 ③ 仍不达标加 1px 反色描边；M2 用纯白/纯黑/纯灰三张壁纸做回归 |
| **R5** | 抓屏采到自己的内容（H3） | 直接对窗口区域 `BitBlt` 求平均 | 文字颜色趋同于背景，形成"自我强化"错误 | alpha 掩码剔除（§11.2）；这是本设计的核心技巧，必须有单测（构造已知 alpha 图 + 已知屏幕图，验证只统计非覆盖区） |
| **R6** | `join()` 死锁或长时间阻塞 | 在 STA 上调用；或 SMTC 服务无响应 | UI 卡死（表现为小组件不动、设置页无响应） | ① 硬性规定 `join()` 只在 MTA 调用（§6.3）② 计时日志 > 2s WARN / > 5s ERROR ③ M4 加"SMTC 服务被杀后重启"的恢复测试 |
| **R7** | 滚轮事件收不到或被任务栏吞掉 | `WS_EX_NOACTIVATE` 窗口无焦点（H4） | PRD P1-01 滚轮调音量完全不可用 | 悬停期间在**专用钩子线程**安装 `WH_MOUSE_LL` 低级钩子并在钩子里 `return 1` 吞掉（§10.7）；离开立即卸载，避免常驻被安全软件告警 |
| **R8** | Explorer 重启后小组件消失或错位 | 用户重启 Explorer、系统更新、安装软件触发 | 小组件永久消失，用户以为崩溃 | 监听 `RegisterWindowMessageW("TaskbarCreated")` 广播 + 重新置顶 + 重新挂载钩子 + `NIM_ADD` 重建托盘图标（§10.5、§14.3） |
| **R9** | SMTC 元数据质量差导致进度/歌词错位 | 部分播放器只上报标题、不上报时长或位置 | 进度条乱跳、歌词不同步（PRD 风险提示 3） | ① `duration_ms == 0` 时隐藏进度条而非画 0% ② `position_at` 外推仅在 `Playing` 且 `duration > 0` 时启用 ③ 歌词侧：`duration == 0` 时用行级时间戳自身推进（不依赖总时长）④ 在"关于"页标注各播放器支持等级 |
| **R10** | 体积超 8 MB | 意外引入大依赖、内联资源过大 | 交付指标失败（硬上限 10 MB） | 实测基线 140 KB（§2.2 第 5 条）；`build.ps1` 每次 release 打印体积并红/绿提示；CI 加 `size` gate；降级手段：`opt-level="z"`、移除 HTML 中未用的图标字体 |
| **R11** | 内存超 40 MB | 封面/歌词缓存无上限、WebView2 实例未销毁、渲染目标泄漏 | 常驻指标失败 | 所有缓存容量写死常量（§7.6）；设置窗口关闭必须 `controller.Close()` + 释放引用；M5 用任务管理器 + `Get-Process` 采样 10 分钟 |
| **R12** | 设置页 WebView2 缺失导致崩溃 | Win11 精简版 / Server / 用户卸载了 Edge | 打开设置页直接闪退 | 预检 `GetAvailableCoreWebView2BrowserVersionString` → 原生 `MessageBoxW` 提示（R2 拍板）；小组件功能完全不受影响 |
| **R13** | 左右方位任务栏布局错乱 | 用户用 ExplorerPatcher 把任务栏放侧面 | 内容旋转后不可读 | 逻辑水平布局 + 渲染期旋转变换（§10.4）；Win11 已移除该设置，实际概率极低；M4 最后实现，允许降级为"封面+播放键"紧凑态 |
| **R14** | 多显示器不同 DPI 时错位 | 用户在 150% 与 100% 屏间移动任务栏 | 尺寸不对、模糊 | `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` + 按 `GetDpiForWindow(taskbar)` 取 DPI + `WM_DPICHANGED` 时重建渲染目标；**不用** `GetDeviceCaps(LOGPIXELSX)`（在 DPI 感知进程里不可靠） |

---

## 17. 待确认与假设

### 17.1 本设计所做的假设（若与主理人预期不符请纠正）

| # | 假设 | 影响面 | 若不成立怎么办 |
| --- | --- | --- | --- |
| **A1** | **SMTC 不暴露音频文件路径**，因此"本地 .lrc 同目录同名"改为"歌词搜索目录 + 文件名匹配"（§12.4） | 歌词链路第一步（P0-08） | 若主理人能提供具体播放器的本地文件路径获取方案（如读 Foobar2000 的窗口标题），作为额外 `LyricProvider` 插入链首 |
| **A2** | ~~PRD §7.4 的"5 行"是笔误，实际是 6 组热键~~ → **v1.19.0 已作废**：热键回到 **5 组**（G4 需求 13 删除 `toggle_widget`），与 PRD §7.4 的"5 行"一致 | 设置页布局、`HotkeyConfig` 字段数 | — |
| **A3** | Win11 任务栏实际上只有**上/下**两个方位（左右已被系统移除） | P0-15 的四方位实现优先级 | 左右分支按 §10.4 实现但排到最后（M4 末尾），允许降级 |
| **A4** | 悬停背景的"模糊"用**自研 CPU box blur**，不是 DWM acrylic（分层窗口用不了） | P0-07 悬停视觉 | 若必须用真 acrylic，需要改用 `WS_EX_NOREDIRECTIONBITMAP` + DirectComposition 方案，工作量 +2 周且体积 +300 KB，**不建议** |
| **A5** | 歌词区尺寸只由「歌词是否启用」决定，与加载状态无关（保证 P0-16 零抖动）；**v1.1.1 起信息区分两行（上行歌名+歌手、下行单行歌词），v1.1.2 起歌名/歌手紧凑排列、歌词行上移 1.5px、长歌词跑马灯（纯函数状态机 + 0.5px 量化指纹）** | P0-16 | 无替代方案，这是唯一能同时满足"无抖动"与"有占位文案"的做法 |
| **A6** | 设置页 HTML 在构建期内联为单文件，用 `NavigateToString` | 设置页体积与实现复杂度 | 若将来需要多页面/资源，改自定义 scheme（约 +200 行） |
| **A7** | WASAPI 兜底用 **1 秒轮询**而不是 `IAudioSessionNotification` 事件 | 与 SMTC 全会话复核同节奏（第 5 组统一） | 若轮询 CPU 不可接受，再实现 COM 通知接口 |
| **A8** | 小组件与托盘两处右键菜单是**同一份**自绘 Win11 jump list 风格 flyout（`ui/flyout.rs`，D2D + 分层窗口），动画在**自己那次消息处理里同步逐帧跑完**（入场 180ms / 收起 110ms，8ms 一帧，带 3 倍时长硬上限）；小组件侧弹出发生在右键之后的 `WM_BARLINE_MENU` 里，结果用 `WM_BARLINE_MENU_DONE` 回投；托盘侧直接在自己的回调里弹（`MenuOrigin::Tray`），结果走同一条回投 | 原生 `TrackPopupMenuEx` 做不出任务栏菜单的图标行/圆角卡片/滑入（方块、无图标、瞬间出现）；但在 `WM_RBUTTONUP` 里跑自建模态循环又会与任务栏的同步等待互锁（前两版真机卡死）——所以「右键那次处理立刻返回、动画放到后续投递消息里跑」两条都成立。**帧不能等别人来喊**：`SetTimer`/`WM_TIMER` 实测迟到 0.6–1.2 秒（180ms 动画只剩首尾两帧）；改成消息泵空闲推帧实测仍只有 2 帧 / 670ms，因为线程上随时有 600ms 级的活。托盘侧保留 v1.19.0 已验证的 `force_foreground`（托盘回调是投递消息，Explorer 不在等我们）。**绝不 `SetCapture`**（G5 第三版真机结论）：捕获会把整机鼠标消息都交给菜单窗口——开着菜单时任务栏的悬停与点击全部失灵；抢走 Explorer 原生菜单的捕获还会被当场抢回，我们在 `SetCapture` 那行同步收到 `WM_CAPTURECHANGED` → 关窗释放状态 → `open()` 手里的裸指针继续 `begin()`，直接 use-after-free、进程无声退出。关闭改由 `WM_ACTIVATE`（失焦）+ 阴影环 `WM_NCHITTEST → HTTRANSPARENT`（点击穿到任务栏）；「开着时再右键」也变成 App 自己处理：`show_menu_at` 先 `close_now` 旧菜单再开新的，关闭消息带窗口句柄、对不上就丢（v1.20.0 / G5） | 分层窗口拿不到 DWM 亚克力（H2），用近不透明菜单色 + 贴边轻阴影近似；不做真模糊；动画期间（≤180ms）UI 线程不派发其它消息，系统任务栏不受影响 |

### 17.2 需要在 M1 结束时向主理人确认的事项

1. **A1 的本地歌词查找策略**是否可接受？（这是 P0-08 的实现基础）
2. ~~**A2 的 6 组热键**是否确认？~~（v1.19.0 起为 5 组，已作废）
3. **exe 文件名**：PRD P1-10 要求 `曲栏Barline_v0.0.1`，但 Cargo 的 `[[bin]] name` 只能是
   ASCII（`barline`）。**本设计采取**：`Cargo.toml` 里 `name = "barline"`，构建后由
   `scripts/build.ps1` 重命名为 `曲栏Barline_v0.0.1.exe`，同时 VERSIONINFO 的
   `FileDescription` 写 `曲栏 Barline`。是否接受这种"构建期改名"？
4. **"关于"页的开源许可**：本项目依赖 MIT/Apache-2.0（`windows`、`webview2-com`、`serde`），
   是否需要生成 `THIRD_PARTY_NOTICES`？

### 17.3 明确不在本设计范围内（P2，本期不做）

> **v1.16.0 更新**：安装版打包与自动更新**已实现**（见 §13.5），下列剩余项仍属 P2。

- ~~安装版打包（MSI/EXE）~~ ✅ v1.16.0 完成（NSIS per-user）
- 多显示器同时显示小组件
- 歌词手动偏移校准（±0.5s）
- 双击手势自定义
- 备用歌词源 / 自建代理
- ~~自动更新~~ ✅ v1.16.0 完成（安装版）

---

## 附录 A：模块依赖关系

```mermaid
graph TD
    main --> app
    main --> platform
    app --> event
    app --> config
    app --> render
    app --> lyric
    app --> media
    app --> taskbar
    app --> ui
    app --> settings

    event --> config
    event --> media
    event --> lyric
    event --> render
    event --> taskbar

    media --> platform
    media --> event
    lyric --> event
    lyric --> config
    taskbar --> platform
    taskbar --> event
    render --> platform
    render --> event
    ui --> event
    ui --> render
    ui --> platform
    settings --> config
    settings --> event
    settings --> i18n

    platform --> log
    config --> log
    render --> log
    media --> log
    lyric --> log
    taskbar --> log
    ui --> log
    settings --> log

    style main fill:#e8f4fd
    style app fill:#fff3cd
    style event fill:#f8d7da
    style platform fill:#d1ecf1
```

**规则**：
- `event` 只能依赖数据定义（`config` / `media` / `lyric` / `render` / `taskbar` 的**类型**），
  不能依赖它们的**实现**。
- `render` / `ui` / `settings` 不得依赖 `media` / `lyric` 的内部实现（只读 `AppState`）。
- `platform` 是最底层，只能被依赖，不依赖任何业务模块。
- `log` 与 `i18n` 是无依赖叶子。

---

## 附录 B：M1 验收所需的"最小可观察链路"

```text
1. scripts/build.ps1 从零构建成功，无 warning（deny warnings）
2. 双击 target/release/barline.exe：
   - 任务栏托盘区左侧出现一个 200×48（100% DPI）的圆角胶囊
   - 胶囊内有一行占位文字 "曲栏 Barline"
   - 任务栏其他图标位置不变、可正常点击
3. 打开任意播放器播放音乐（如网易云 / Edge 网页播放）：
   - 日志出现 [media] session changed: aumid=... title=... artist=... duration=...
   - 胶囊内文字变为歌曲标题
4. 关闭播放器：
   - 日志出现 [media] session cleared
   - 胶囊保持显示但显示"无播放"（M1 阶段允许不隐藏，M2 实现门控）
5. 点击胶囊空白区：任务栏行为正常（鼠标穿透生效）
6. 任务管理器查看：进程内存 < 25 MB，CPU 0.0%
```

---

*文档结束。任务分解见 `docs/TASKS.md`。*
