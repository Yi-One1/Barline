# 曲栏 Barline

<p align="center">
  <img src="assets/screenshots/widget.png" alt="曲栏 Barline 任务栏小组件" width="820">
</p>

<p align="center">
  <a href="https://github.com/Yi-One1/Barline/releases/latest"><img src="https://img.shields.io/github/v/release/Yi-One1/Barline?label=release" alt="Release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/github/license/Yi-One1/Barline" alt="License"></a>
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows" alt="Windows 10/11">
  <img src="https://img.shields.io/badge/Rust-2021-000000?logo=rust" alt="Rust 2021">
</p>

**把媒体播控和歌词放进 Windows 任务栏。** 曲栏 Barline 是一条贴着托盘区左侧的任务栏条带，用 Rust + Direct2D 自绘，不注入 Explorer、不弹独立悬浮窗。

## 下载

最新版本：[v2.8.0](https://github.com/Yi-One1/Barline/releases/tag/v2.8.0) · [全部版本](https://github.com/Yi-One1/Barline/releases)

- **安装版（推荐）**：`Barline-v2.8.0-x64-setup.exe`。按用户安装，无需管理员；带开始菜单、卸载项和可选桌面快捷方式，支持在「设置 → 关于」里检查更新并一键升级。
- **便携版**：`Barline-v2.8.0-x64-portable.zip`。解压后双击 `barline.exe` 即用，不写安装/卸载注册表项；压缩包根目录含 `barline.exe`、`README.txt`、`LICENSE.txt`。开机自启默认开启，会在 `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` 写入一项，可在设置中关闭。发现新版本只打开发布页，不自动替换。
- v2.5.0 起发布包改用带架构的新资产名，自动更新只认 `Barline-v<版本>-x64-setup.exe`。v2.5.0 发布时曾额外提供一次旧名 `Barline-v2.5.0-setup.exe` 过渡，之后不再发布旧名文件。

## 界面

<p align="center">
  <img src="assets/screenshots/settings.png" alt="曲栏 Barline 设置页" width="760">
</p>

<p align="center"><sub>截图为 v1.19.0；当前版本已移除「长歌词滚动」设置，新增「缓存占用」合并行、窗口拖边缩放、托盘单击 / 双击设置与运行时应用识别，页头、字体与按钮几何也已更新。</sub></p>

界面字体统一为 Windows 11 Fluent 方案：同一个 `Segoe UI Variable` 可变字体，按字号使用 Small / Text / Display 三档完整族名（WebView2/Chromium 必须这样写，裸名会回退）；Win10 自动回退 `Segoe UI`。路径、进程名这类等宽文本使用 `Cascadia Mono` → `Consolas`。图标使用 `Segoe Fluent Icons` → `Segoe MDL2 Assets` 两级回退。

设置页按 Fluent 2 / Windows 11 统一：页头两列、组间距 12px、卡片 12px 圆角与 1px 描边、控件 32px 高与 6px 圆角；默认 880×620、最小 720×520，四边 / 四角可拖拽缩放，在 100%–200% 缩放下无横向溢出。本项目的选型与例外见 [`PROJECT-DESIGN.md`](PROJECT-DESIGN.md)。

交互细节也与 Win11 对齐：内容区按钮、开关、分段、下拉、滑块与可点路径使用手型光标，禁用态和标题栏最小化 / 最大化 / 关闭保持系统箭头；页头「恢复默认设置」是 32px 常规描边按钮，无图标。

任务栏小组件内歌名 12px/600，歌手与歌词 12px/400；两行各 16px，合计与 32px 封面同高，歌名行上沿贴封面顶、歌词行下沿贴封面底。

## 功能

### 任务栏小组件

- 内嵌任务栏，贴托盘区左侧 8px；四方位任务栏、多显示器、DPI 缩放、自动隐藏、Explorer 重启均可自适应。
- 没有媒体会话时收成 34px 图标；有播放时显示封面、歌名、歌手和播放状态。播放器切歌时歌名先变、封面晚一步才换的情况（如网易云音乐）会自动追上，不会把上一首封面留到下一首。
- 上一首 / 播放暂停 / 下一首；进度条可拖动跳转，Seeking 态有时间气泡。
- 滚轮调音量（系统音量 / 当前播放器二选一，默认当前播放器），右上角显示独立音量胶囊（1.5 秒后消失）；可在设置里关闭音量滚轮。
- **不走 SMTC 的应用也有兜底**：像腾讯视频客户端、Steam 内置视频这类不向系统媒体会话上报播放状态的应用，只要它在出声，就按音频会话显示极简条「正在播放 + 来源应用名」；没有封面、歌名、歌词和进度，播放控制键置灰，滚轮调该应用音量、点封面唤出应用窗口仍然可用。兜底同样受「媒体筛选」的黑名单 / 白名单管理。**兜底条与完整 SMTC 播放器之间没有优先关系，所有播放器一套规则（正在播放优先）**：谁在播放就显示谁，暂停的让位给正在播放的；多个都在播放时，**最近开始播放 / 出声**的那个显示（新点播放的会立即切过去；已经在播的旧会话不会抢走当前正在播放的显示）；没人在播放时保持最后显示的那个（暂停粘性）。例如正在播网易云时新点播放汽水会切到汽水；网易云暂停了而汽水还在播，会显示汽水；正在播放的兜底条（腾讯视频）遇到新开始播放的网易云会切回完整快照，暂停的兜底条遇到任何正在播放的网易云也会切回去；**停止出声但音频会话还在、又没有别人在播放时停在兜底条上显示「已暂停 + 应用名」（暂停粘性，重新出声自动恢复「正在播放」）**；只有进程退出 / 音频会话消失才清除（有其它在出声的兜底就切到它，否则回到之前暂停的 SMTC 会话，没有就回图标态）。探测间隔同为 1 秒；**有正常 SMTC 会话的应用（如正在播放的汽水音乐）走完整快照，绝不会被兜底条接管**（否则会丢失歌名 / 封面 / 进度和播控）。
- 当前播放器音量不依赖内置名单：表外播放器按「窗口/会话身份 → 唯一出声」自动识别；找不到可接管会话时滚轮不动作。
- 悬停背景、壁纸自适应黑白文字、Win11 风格右键菜单；播控三键悬停轻微放大（108% / 120ms）；托盘菜单与小组件菜单同源。
- 左键单击 / 双击托盘图标、双击小组件可分别设为「无操作」或「打开软件界面」；默认托盘单击无操作，托盘双击与小组件双击打开软件界面，首次落主界面，进程内恢复上次界面。封面、按钮、进度条的双击语义不变。
- 点封面可唤醒托盘里的播放器：Electron 应用直接走它自己的托盘宿主消息（等于点托盘图标，毫秒级、不动鼠标）；不再模拟点击托盘图标，避免图标在折叠区时误开托盘面板。
- 全局快捷键、开机自启（默认开）、启动时最小化、关闭窗口时隐藏到托盘或退出。

### 歌词

- **卡拉OK式歌词**：支持 LRC / 增强 LRC；CJK 逐字、拉丁按词扫光；长行随演唱进度滚动；切歌淡出 + 上移转场。
- **两种读取顺序**：缓存歌词优先（默认：内存 → 磁盘缓存 → 歌词目录）或本地歌词优先（歌词目录 → 内存 → 磁盘缓存）。目录之间的先后由设置页列表顺序决定。
- **在线歌词**：[lrclib.net](https://lrclib.net) 与网易云音乐并发查询，谁先返回可用结果用谁；8 秒硬截止，换歌立即抢占。
- **自动下载歌词**：在线命中且本地没有时，自动保存到「下载目录」；只新建、不覆盖。用户添加的本地歌词目录只读，程序不会写入。
- **目录索引缓存**：每个歌词目录只完整扫描一次，之后按文件名直接定位；新增 / 删除 / 改名会触发重建，只改文件内容仍每次读最新。
- **负缓存**：在线明确查不到时记 24 小时「暂无歌词」，避免反复联网；超时不记，新增本地 `.lrc` 仍优先命中。
- 设置页「缓存占用」显示磁盘缓存路径、当前占用与文件数、缓存内容与清理规则（30 天过期、超 5 MB 清最旧），右侧可一键清空。

### 媒体筛选

- 黑名单 / 白名单二选一：黑名单内的应用不接管；白名单只接管名单内应用。
- 名单为空时：黑名单放行全部，白名单一个都不接管。
- 从「检测到的应用」一键加入；已在名单内的应用会显示「已在名单内」。应用识别**没有静态对照表**，全部运行时解析：应用名取 Windows 开始菜单应用目录里的本地化名称（与开始菜单 / 音量合成器一致），读不到再看 exe 版本信息、父进程宿主或映像名；「检测到的应用」只收**正在出声 / 本次运行发过声 / 有系统媒体会话**的应用——合并所有活动播放设备上的音频会话（含虚拟声卡）与系统媒体会话，按真实进程去重为一软件一行，嵌入式运行时进程（如 WebView2、Steam 的 webhelper）归并到宿主不单列；只有空闲音频会话、从未播放过媒体或声音的桌面软件（聊天工具、助手等）不列为播放器。新软件不需要单独登记，加入名单后身份就是真实进程名。
- 不报系统媒体会话的播放器（如腾讯视频、Steam 内置视频）靠 WASAPI 兜底（每 1 秒探测）：即使系统当前媒体会话被白名单 / 黑名单挡下、停在暂停的 SMTC 会话上，或正在显示完整 SMTC 快照，也会继续探测名单内在出声的应用。所有播放器按同一套优先级：**正在播放 > 暂停**——当前显示的是暂停的 SMTC 会话时，任何正在出声的兜底应用都接管显示「正在播放 + 应用名」；当前显示的是正在播放的 SMTC 会话时，只有新开始出声的兜底应用才接管。兜底条显示期间也一样：兜底条已暂停时任何正在播放的 SMTC 会话都接管；兜底条正在播放时只有新开始播放的 SMTC 会话才切回完整快照。两边完全对称、没有谁优先，多个同时在播放时最近开始播放 / 出声的优先。**当前显示的播放器停止但音频会话 / 媒体会话仍在、又没有别人在播放时停在「已暂停 + 应用名」暂停态（重新出声 / 播放自动恢复）**；只有进程退出 / 会话消失才清除——有其他可显示的兜底在出声就切到它，否则回到之前暂停的 SMTC 会话（没有就回图标态）。有正常 SMTC 会话的应用不走兜底（继续走完整快照）。
- 名单条目可单击原地改名（只影响显示，不参与筛选）。
- **多播放器切换优先级**：正在播放的优先于暂停的；多个都在播放时，最近开始播放 / 出声的显示（新点播放的会立即接管；已经在播的其它播放器不抢当前正在播放的显示；同一秒扫描内或启动时早已同时在播、分不出先后的，按 Windows 会话列表顺序取第一个在播的）；没人在播放时保持最后显示的那个（暂停粘性）——暂停后即使 Windows 的「当前会话」漂到别的未播放会话也不换台，可以直接按播放恢复；当前显示的播放器退出或会话消失才回退。为了及时发现新开始播放的播放器、以及暂停时后台正在播的播放器（Windows 的当前会话不会因此可靠切过去），每 1 秒做一次全会话复核与兜底探测（正在播放时也做）。
- **仅剩的能力 / 界面差异（系统接口决定，不是按软件特判，也不是切换优先级）**：腾讯视频 / Steam 这类不报 SMTC 的应用没有歌名 / 封面 / 进度 / 播控，只显示「正在播放 / 已暂停 + 应用名」极简兜底条、播控置灰；有 SMTC 会话的应用走完整快照。除此之外的 1 秒探测、正在播放优先、跨类型切换（SMTC ↔ 兜底）、暂停粘性、筛选规则对所有播放器一视同仁，**不存在「同时在响时 SMTC 优先」的规则**。

### 设置与交互

- WebView2 设置页：歌词 / 音量 / 媒体筛选 + 通用 / 外观 / 快捷键 / 关于。
- 跟随系统 / 浅色 / 深色 / 自定义主题；Ctrl+F 搜索分区；每页可恢复默认设置。
- 中英双语；配置写入即时生效；窗口四边 / 四角可拖拽缩放，默认 880×620、最小 720×520。

## 系统要求

- Windows 10 1903+ / Windows 11（x64）。
- **Microsoft Edge WebView2 Runtime**：仅设置页需要；Win11 一般自带，缺失时可从[微软官网](https://developer.microsoft.com/microsoft-edge/webview2/)安装。小组件本体不依赖 WebView2。

## 安装与升级

- 安装版为 per-user 安装，不需要管理员权限；安装最后一步可创建桌面快捷方式。
- 便携版不写注册表；配置、数据、日志、歌词下载和更新包默认都在 exe 同级，C 盘不产生日志与更新包堆积。
- v2.0.0 起配置格式为 v3，v2.7.x / v2.6.x / v2.5.x / v2.4.x / v2.3.x / v2.2.x / v2.1.0 可直接覆盖升级，无需迁移。
- 从 v1.x 升级会自动迁移配置和歌词目录；**不建议降级到 v1.23.0 或更早**，旧版本读不懂 v3 的歌词目录格式。
- 自动更新仅对安装版生效；更新包经 GitHub Release digest 校验后才执行。

## 使用

### 默认快捷键

| 功能 | 默认键 |
| --- | --- |
| 播放 / 暂停 | `Ctrl+Alt+P` |
| 上一首 | `Ctrl+Alt+←` |
| 下一首 | `Ctrl+Alt+→` |
| 歌词开关 | `Ctrl+Alt+L` |
| 静音 | `Ctrl+Alt+M` |

均可在设置页录制改绑；被其它程序占用时启动不受影响，仅气泡提示一次。

### 配置与数据

- 配置：`<exe 同级>\config.json`；exe 目录不可写时回退 `%LOCALAPPDATA%\Barline\`。
- 数据：`<exe 同级>\data\`，包括 `barline.log`、`WebView2\`、`lyrics-cache\`、`lyrics\`；数据目录可在设置里修改。
- 歌词下载目录默认 `<数据目录>\lyrics`；用户添加的本地歌词目录只读。
- 更新包：`<exe 同级>\temp\barline-update-<版本>\`；启动时自动清理旧包。
- 兼容性排查：设置环境变量 `BARLINE_WIDGET_HOST=popup` 可回退为独立的顶层窗口。

## 构建

```powershell
pwsh -NoProfile -File scripts\build.ps1                  # release 构建
pwsh -NoProfile -File scripts\build.ps1 -Task test       # 全量测试
pwsh -NoProfile -File scripts\build.ps1 -Task clippy     # lint（-D warnings）
pwsh -NoProfile -File scripts\build.ps1 -Task package    # release + NSIS 安装包
```

**必须经 `scripts/build.ps1`，不要裸跑 `cargo build`**：脚本会注入 MSVC 的 `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`，避免 Git Bash / MSYS2 的 GNU `link.exe` 抢占。

依赖：Rust 1.82+（MSVC 工具链）+ Visual Studio BuildTools（「使用 C++ 的桌面开发」工作负载）+ Windows SDK；`-Task package` 另需 NSIS 3（`makensis`）。

产物：

- `target\release\barline.exe`：单文件便携程序。
- `target\nsis\曲栏Barline-v<版本>-x64-setup.exe`：安装包。
- `target\nsis\曲栏Barline-v<版本>-x64-portable.zip`：便携版 zip，根目录为 `barline.exe` / `README.txt` / `LICENSE.txt`。
- 面向用户的发布包在 `dist\`（已忽略）：`曲栏Barline-v<版本>-x64-setup.exe` / `曲栏Barline-v<版本>-x64-portable.zip`；上传 GitHub 后中文前缀会被过滤为 `Barline-v<版本>-x64-setup.exe` / `Barline-v<版本>-x64-portable.zip`。

## 目录结构

```text
Barline/
├─ assets/              图标、资源脚本、设置页 HTML、截图
├─ docs/                PRD、架构、数据存储、设计系统与验收记录
├─ installer/           NSIS 安装脚本
├─ scripts/             构建脚本（MSVC 环境注入 + 打包）
├─ src/                 Rust 源码：任务栏宿主、播控、歌词、设置桥
├─ build.rs             构建期生成图标与资源
├─ Cargo.toml           Rust 包与版本号
├─ PROJECT-DESIGN.md    本项目设计差异记录
├─ progress.md          开发交接与发布记录
└─ 1. 一键启动预览.ps1  本地验收用预览启动器
```

`target\` 与 `dist\` 是构建产物，已在 `.gitignore` 中忽略。

## 常见问题

**小组件不显示 / 任务栏重启后消失？**

先重启曲栏；若仍异常，退出后设置 `BARLINE_WIDGET_HOST=popup` 再启动，确认是否为任务栏宿主兼容问题。

**设置页空白？**

安装 Microsoft Edge WebView2 Runtime。小组件本体不依赖它，只有设置页需要。

**歌词不显示？**

确认「在线歌词」已开启；本地歌词目录是只读的，程序只从里面读取，不会写入。自动下载的歌词在 `<数据目录>\lyrics`。

**自动更新没反应？**

只有安装版支持自动更新；便携版请到 Releases 手动下载。更新器只认带 `x64` 的安装包 `Barline-v<版本>-x64-setup.exe`。v2.8.0 修复了网易云音乐切歌时封面仍显示上一首的问题（封面按缩略图实际内容指纹更新，晚一步换图也会追上），并把显示优先级改为**正在播放优先**（暂停的让位给正在播放的；多个都在播时最近开始播放 / 出声的显示；没人在播时保持最后显示的那个），同时修正了设置写盘说明；v2.7.1 删除了「SMTC 优先」、统一了 SMTC 与 WASAPI 兜底条规则；v2.7.0 新增不报系统媒体会话播放器的 WASAPI 兜底显示，应用识别改为运行时读取 Windows 开始菜单应用目录并合并系统媒体会话 / 全设备音频会话。

## 反馈与贡献

- 遇到问题或有功能建议：请开 [Issue](https://github.com/Yi-One1/Barline/issues)，附上 Windows 版本、曲栏版本和复现步骤。
- 提交代码前请先跑 `-Task test` 与 `-Task clippy`；界面改动请附截图或录屏说明。
- 项目使用 MIT 协议，欢迎 fork 和 PR。

## 文档

- [更新日志](CHANGELOG.md)
- [产品需求](docs/PRD.md)
- [架构说明](docs/ARCHITECTURE.md)
- [数据与存储](docs/DATA-STORAGE.md)
- [设计系统选型指南](docs/DESIGN-SYSTEMS.md)
- [项目设计记录](PROJECT-DESIGN.md)
- [界面设计验收单](docs/UI-ACCEPTANCE.md)
- [开发交接](progress.md)

## 致谢

- [lrclib](https://lrclib.net) — 开放歌词数据库
- [网易云音乐](https://music.163.com) — 在线歌词兜底源
- Windows API · Direct2D · DirectWrite · SMTC · WebView2

## 许可证

[MIT License](LICENSE)
