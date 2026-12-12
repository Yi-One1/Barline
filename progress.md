# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-12 ｜ 当前分支：`main` ｜ 当前版本：**v2.2.1**
> 新对话先读本文件，再执行 `git status` / `git log --oneline -8` 核对现场；文档内容与源码冲突时，以源码、测试和 `git` 记录为准。

## 0. 项目速览

- **产品**：Windows 10/11 任务栏媒体播控小组件「曲栏 Barline」；Rust + Direct2D 自绘任务栏条带，设置页 WebView2 + HTML/CSS。
- **仓库**：`git@github.com:Yi-One1/Barline.git`（SSH 优先）；发布页 `https://github.com/Yi-One1/Barline/releases`。
- **构建入口**：只走 `pwsh -NoProfile -File scripts\build.ps1`，禁止裸跑 `cargo build`。
  - `-Task test`：全量测试
  - `-Task clippy`：lint（`-D warnings`）
  - `-Task package`：release 构建 + NSIS 安装包
  - `-Task build`：普通 release 构建
- **产物**：编译产物在 `target\release\`；安装包在 `target\nsis\`；面向用户的发布包放 `dist\`（`.gitignore` 内）。
- **许可**：MIT。

## 1. 当前状态

### 1.1 本轮：Fluent 字体统一（v2.3.0，待验收）

按用户选定的 **B 方案** 统一全软件字体：不只换字体族，字号梯度、字重与回退链一起对齐 Windows 11 Fluent；不改小组件 48px 高度。

| 组 | 内容 | 关键改动 |
| --- | --- | --- |
| F1 | 设置页字体令牌与字号 | `assets/ui/index.html` 新增 `--font-small` / `--font` / `--font-display` / `--font-mono`；正文 14/20、说明 12/16、标题 20/28/600、组标题 14/20/600；删除 650/500 字重；名单行中文回到 UI 字体，进程名单独等宽。`src/settings/assets.rs` 新增 `fluent_font_tokens_and_type_ramp_are_locked`。 |
| F2 | 小组件与托盘菜单 | 小组件歌名 / 歌手 / 歌词 / HUD 统一 `12px`（歌名 600，歌手/歌词 400），全部用 Small 光学尺寸；两行各 16px，文字块与 32px 封面同高（v2.3.0）。菜单文字 14px、图标 15px，图标只留 Fluent → MDL2。新增 `widget_type_ramp_matches_fluent`、`menu_type_and_icon_chain_are_fluent`。 |
| F3 | 构建预览页、文档与全量验证 | `build.rs` 图标预览页字体栈同步；README / PRD / ARCHITECTURE / 本文件更新；跑全量 test + clippy。 |
| F4 | 字体改后排版回归 | 720×520 / 1000×720、中英文逐行量 DOM：无溢出、重叠、裁切，行标签与右侧控件中心差 ≤1px。只发现胶囊标签沿用旧字体的上内边距，导致 12px 文字偏低 0.5～1px；改为下内边距（`0 7px 1px` / `0 7.5px 1px 8.5px`），实测与 14px 标签墨迹中心齐平。 |
| F5 | 小组件两行文字与封面同高 | `TITLE_PX 14→12`、`LYRIC_LINE_H 22→16`、删除 `LYRIC_LIFT`；标题格式改用 `Segoe UI Variable Small`。歌名行上沿贴封面顶、歌词行下沿贴封面底，封面/文字块/三键中心线一致；新增 `cover_text_block_and_buttons_share_the_centerline`，覆盖 1.0/1.25/1.5/2.0 缩放。 |
| F6 | 歌词未唱部分可读性 | 未唱透明度定为 **65%**（`0xA6`）：55% 在浅色壁纸发虚，78%（`theme.dim_alpha` 下限）与已唱太接近；65% 保留清晰进度差，属视觉优先的登记例外。已唱保持 100%。PRD / ARCHITECTURE 同步。 |

**关键决策**

- UI 只有一个家族：`Segoe UI Variable`，按字号取 `Small`（≤12）/ `Text`（13–18）/ `Display`（≥20）光学尺寸。
- `Segoe UI` 仅作 Win10 回退；`Microsoft YaHei UI` 仅作中文回退；`Cascadia Mono` → `Consolas` 仅用于等宽文本。这些是平台兼容，不是第二套设计字体。
- 字重只保留 400 / 600；不再使用 500、650。
- 图标只保留 `Segoe Fluent Icons` → `Segoe MDL2 Assets` 两级，删除 `Segoe UI Symbol`。

### 1.2 v2.2.1：筛选文案与托盘态封面唤醒（2026-12-12）

本轮 3 组均已完成并通过用户真人验收：

| 组 | 内容 | 关键改动 |
| --- | --- | --- |
| G1 | 删除「媒体筛选 → 筛选方式」下两段模式说明小字 | 删除 `#filter-mode-desc` DOM、`renderFilterMode()` 赋值、中英 `filter.mode.desc.*` 词条；保留「使用名单」标签、分段控件、顶部说明与空名单提示。`src/settings/assets.rs` 新增锁定测试。 |
| G2 | 托盘隐藏态通用唤醒 | 不再维护应用白名单；Electron 隐藏窗口不再外部 `ShowWindow`（Chromium 输入管线会留在隐藏态，窗口可见但整窗点不动），改走应用自身通道。 |
| G3 | 托盘态唤醒提速与精简 | 最终只保留 Electron 托盘宿主消息：`WM_APP+1` / `WM_LBUTTONDOWN`，`wParam` 用 `Shell_NotifyIconGetRect` **现场探测**的图标 id（用户机器上是 3，不是 2）；删除 `second-instance` 重启自身、`SendInput` 点托盘图标、2..64 固定遍历与全量窗口轮询。封面单击不再排 250ms 队，立即派发；250ms 内第二下吞掉。 |

**关键语义（排障先看这里）**

- 托盘隐藏的 Electron 播放器（LX Music、汽水音乐）：只有一条通道——向 `Electron_NotifyIconHostWindow` 发 `WM_APP+1` / `WM_LBUTTONDOWN`，等价于点托盘图标，不动鼠标；正常约 20ms，最多等 600ms。
- **不要写死托盘图标 id**：Electron `kBaseIconId=2` 只是起点，应用可能先注册别的图标；用户机器实测为 3。写死 2 会 600ms 超时，再落到托盘点击会误开折叠面板。
- **不要模拟点击托盘图标**：图标在折叠区时 `Shell_NotifyIconGetRect` 可能返回折叠区矩形，点击会打开隐藏托盘面板；该通道已删除。
- 非 Electron 隐藏窗口：直接 `ShowWindow` + 前台轮换，这是它本来的正确路径。
- 封面单击立即生效；四按钮仍保留 250ms 单击判定；封面双击无定义动作。
- G1 只删视觉说明小字，不改黑/白名单判定语义。

### 1.3 v2.2.0 基线（已发布）

- tag `v2.2.0`；主要变更：当前播放器会话音量恢复、音量 HUD 独立胶囊、未知播放器自动识别、名单条目别名、音量默认范围。
- v2.0.0 真实迁移已完成：旧配置复制到安装目录，旧文件保留为 `config.json.migrated-<时间戳>.bak`；旧歌词搬到下载目录。
- 不建议降级到 v1.23.0 或更早：旧版本读不懂 `version=3` 的 `dirs`，会表现为歌词目录丢失。

### 1.4 历史版本（只记结论）

v1.0 → v2.1.0 的逐版细节见 `docs/` 历史报告和 GitHub Releases。v1.14.0–v1.14.2 是图标功能中间构建物，不是有效发布包；v1.0.0、v1.1.0–v1.1.9 已不在磁盘。

### 1.5 v2.2.1 发布资产

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.2.1-setup.exe`（主安装包） | 622,458 | `32D9677AED069A1BB770E3E2E41B5D990C9B849A17C865B299AB5C5848BE4BD7` |
| `Barline-v2.2.1-portable.exe`（便携版） | 1,405,440 | `40CE603BB7E71B1CBD0D0B75A19FBAC8CF05F1BE604A9D2C35AC0CE15D9D2F55` |
| `Barline_v2.2.1_setup.exe`（旧版兼容别名，与主安装包同字节） | 622,458 | 同上 |

- 本地 `dist\` 文件名：`曲栏Barline-v2.2.1-setup.exe` / `曲栏Barline-v2.2.1-portable.exe` / `曲栏Barline_v2.2.1_setup.exe`；GitHub 会过滤中文前缀。
- 新客户端只认连字符主资产；v2.0.0 及更早安装版靠下划线别名自动更新。
- 发布 URL：`https://github.com/Yi-One1/Barline/releases/tag/v2.2.1`；tag `v2.2.1` 指向发布提交 `2ab7a82`，GitHub 资产名与 digest 已核对（中文前缀被过滤，字节与 SHA-256 与上表一致）。

## 2. 关键决策

### 2.1 铁律（不可违反）

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；脚本负责注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版必须 bump 全部版本位置并出包；`dist\` 默认只增不删，只有用户明确授权并给出清单后才清理。
3. **本机安全**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不擅自截图。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE / DATA-STORAGE。
5. **验收纪律**：用户真人验收为准；测试通过不等于行为正确。
6. **提交纪律**：禁用 `git add -A` / `git add --renormalize`，只显式 add 目标文件。
7. **发版顺序**：先 tag，再 `git push` tag，最后 `gh release create`；不要在网页上新建 tag（会指到分支 HEAD）。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 8+16+16+8，两行文字与 32px 封面同高）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；`limits::TRAILING_RESERVE = 20.0`。
2. **存储**：
   - `platform::data_dir()` 是唯一数据路径入口。
   - 配置根 = `<exe 同级>`（`platform::config_root()`，不可写回退 `%LOCALAPPDATA%\Barline`）。`config.json` / `.tmp` / `.bad.*` / `.migrated-*.bak` 都在这里。
   - 日志第一条就写数据目录；只有用户自定义数据目录时才由 `log::relocate` 搬一次，目标已存在则追加合并。
   - 写盘一律 tmp + 原子 rename。
   - 更新包在 `<exe 同级>\temp\barline-update-<版本>\`，启动期 `update::cleanup_stale()` 清理。
3. **歌词链**：内存 LRU → 磁盘缓存 → 歌词目录 → 负缓存 → 在线并发；单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；网络失败最多重试 1 次（3s），超时不重试。
4. **SMTC 轮询**：禁止改回全量轮询；快 500ms / 中 1000ms / 慢 2000ms；主通道是事件，回调只置脏位，60ms 下限 forced 全量读。
5. **位置锚点 `position_at`**：三规则（`smtc.rs::anchor_of`）——本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不退回陈旧 `timeline_at`。
6. **歌词钟连续性**：`timeline_at` 只表示「`parts.position_ms` 是什么时候采到的」；写位置必同写时刻、不写位置不许刷时刻；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）。
7. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；目录顺序 = `lyrics.dirs` 数组顺序；`locate::search_dirs` 严格按序，不隐式追加；落盘只认 `kind = download`。
8. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」；枚举只许「进入分区」+「手点刷新」；`media.mode = Blacklist | Whitelist`，黑名单空表放行全部、白名单空表一个都不接管。
9. **快捷键**：`HOTKEYS_VERSION=2`，默认 `Ctrl+Alt+P / ← / → / L / M`（5 组）。
10. **单实例**：互斥体 `Local\Barline.SingleInstance.v1`。
11. **窗口宿主**：默认挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口；Explorer 重启靠 1s 心跳自愈。
12. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先 digest，缺失才回退 `.sha256`；校验失败删半成品并拒绝执行。
13. **关闭窗口**：唯一分流点 `App::on_settings_close_request`；`hide` 只销毁设置窗，`quit` 关窗后退出；二次确认只在切换设置时弹一次。
14. **预览隔离**：`BARLINE_PREVIEW=1` 时跳过配置迁移与自启对齐，避免预览版动正式配置。
15. **音量 HUD**：固定 1.5s；独立胶囊（图标 + 百分比）；**进度条永远只表示歌曲进度**，音量状态不改其高度 / 填充 / 拖动圆点。
16. **当前播放器识别**：四级回退（名单/进程名 → 窗口 AUMID → 全进程 AUMID / 会话标识 → 唯一出声）；第四级必须「SMTC 播放中 + 唯一进程出声」，多进程同时出声拒绝猜测。
17. **显示名**：品牌名只来自 `player_map` 静态表；表外应用显示「未知播放器」，不得用窗口标题 / 版本信息瞎猜。
18. **名单别名**：`media.aliases` 键 = 归一化进程名（小写含 `.exe`），值 ≤ 40 字；只影响设置页显示，不参与筛选；恢复默认清空，`app_names` 不清。
19. **音量默认范围**：新装 / 恢复默认 = `current_player`；已有配置保留原值。
20. **封面单击**：立即派发 `ClickCover`，不排 250ms；`last_cover_click` 吞掉 250ms 内第二下；四按钮仍走 250ms 判定。
21. **托盘态 Electron 唤醒**：只走 `Electron_NotifyIconHostWindow` 的 `WM_APP+1` / `WM_LBUTTONDOWN`；图标 id 用 `Shell_NotifyIconGetRect` 现场探测；不写死 id、不点托盘图标、不重启自身、不外部 `ShowWindow`。
22. **字体**：全 UI 只用 `Segoe UI Variable` 一个家族，按字号取 Small / Text / Display；`Segoe UI` 仅 Win10 回退；等宽只用 `Cascadia Mono` → `Consolas`；图标只用 `Segoe Fluent Icons` → `Segoe MDL2 Assets`。

### 2.3 已废弃 / 别重犯

- 不把在线歌词查询放回主循环同步执行。
- 不叠第三个抗抖器；不右缘渐隐、不阴影描边兜底、不自动降级快捷键；`ui_scale` 已删除。
- 不写回已删除的 `config.window`、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`（v2.0.0 改为只读兼容字段 `legacy_local_dirs`）、`volume.hud_ms`（v2.2.0 删除）。
- 不把 `<exe 同级>\lyrics` 当默认歌词目录：v2.0.0 起彻底废弃，不读不写不主动删。
- 菜单不用系统原生 `TrackPopupMenuEx`，不自建 `PeekMessage` 模态循环；动画在自己的消息处理里同步逐帧跑完；滚轮低级钩子必须独立线程。
- 打包不再生成 `.sha256`；发布主资产是 `-setup.exe` 与 `-portable.exe`。
- 不把音量 HUD 改回「复用整条进度条」。
- 不把「唯一出声」做成无条件接管：没有播放中 / 多进程出声时一律不猜。
- 不为未知播放器做品牌名自动猜测（Windows 无接口；猜错比「未知播放器」更糟）。
- 不写死 Electron 托盘图标 id（用户机器是 3，不是 `kBaseIconId=2`）；不模拟点击托盘图标；不恢复 `second-instance` 重启自身。
- 不恢复「媒体筛选 → 筛选方式」下两段模式说明小字；筛选语义只保留在 README / PRD。
- 不新增第三套图标字体（`Segoe UI Symbol` 已删）；不把名单行整行设成 Consolas；不使用 500 / 650 等中间字重。

### 2.4 版本与发布

严格按 [SemVer 2.0.0](https://semver.org/lang/zh-CN/)，一次发布只取最高位：

- **PATCH**：向下兼容的问题修正，以及文案、死码、日志、内部重构、测试。
- **MINOR**：向下兼容的功能性新增（新增能力 / 开关项 / 配置字段，默认行为不变）。
- **MAJOR**：不兼容变更（配置格式不兼容、数据目录布局变更、已验收交互契约改变、最低系统要求提升）。
- 预发布与构建元数据本项目不使用，发布即正式版。

**v2.2.1 判定**：只修托盘态封面唤醒、删除筛选页说明小字，无新配置字段、无破坏性变更 → **PATCH**。

**发布资产命名（v2.1.0 起，v2.2.1 沿用）**：

- 本地 `dist\` 主资产：`曲栏Barline-v<版本>-setup.exe` / `曲栏Barline-v<版本>-portable.exe`。
- GitHub Release 主资产：`Barline-v<版本>-setup.exe` / `Barline-v<版本>-portable.exe`（中文前缀被过滤）。
- 兼容别名：`Barline_v<版本>_setup.exe`，仅供 v2.0.0 及更早安装版自动更新；新代码只认连字符主资产。
- 便携版不参与自动替换，旧便携版只需打开发布页。

## 3. 未完成待办

### 3.1 本轮字体统一（v2.3.0）

- [x] F1 设置页字体令牌与字号：已提交 `a64326f`。
- [x] F2 小组件与托盘菜单：已提交 `98414f5`。
- [x] F3 构建预览页 + README / PRD / ARCHITECTURE / progress：随本提交一并更新。
- [x] 全量 `-Task test` + `-Task clippy`：**871 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 验收修正：歌词从 14px 降到 12px，与歌手同字号；字重降到 400，靠全亮色与扫光区分；同宽多显示约 15% 字符；48px 高度不变。技能、PRD、ARCHITECTURE 与 `widget_type_ramp_matches_fluent` 同步。
- [x] 字体改后排版回归：最小窗 / 默认窗、中英文全量 DOM 量测；修正胶囊标签的旧字体光学内边距，`drag_handle_and_pill_labels_are_centered` 同步。
- [x] 设计系统选型指南：`docs/DESIGN-SYSTEMS.md`，只回答“该用哪套设计系统”，具体字号、颜色、组件与可访问性以对应官方文档为准。
- [ ] 用户真人验收：重点看设置页中英文混排、名单行、小组件歌名 / 歌手 / 歌词、托盘菜单。验收通过后才进入版本号与发布流程。

### 3.2 上次收尾（v2.2.1）

- [x] 全量 `-Task test` + `-Task clippy`：**868 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 升版本 v2.2.1（Cargo / `barline.rc` / `barline.nsi` / README / 现行文档）。
- [x] 打包：`target\nsis\曲栏Barline-v2.2.1-setup.exe`；便携版与旧版兼容别名已放 `dist\`，字节与 SHA-256 见 §1.5。
- [x] 文档整理提交 `2ab7a82`、仓库体检、推送 `main`。
- [x] 建 tag `v2.2.1`、推 tag、发 GitHub Release，并核对资产名 / digest / notes。

### 3.3 后续候选（按需立项，均不阻塞）

1. **签名更新清单**：`latest.json` + Ed25519/minisign 签名，客户端内置公钥验签；比 GitHub digest 多一层独立信任根。
2. **G7 遗留 P3 · D2**：完全没有 AUMID 的会话仍在枚举阶段被丢弃；是否显示灰态行属产品口径，待定。
3. **卡顿续查**：`tick.probe` 每秒 `SHAppBarMessage` 偶发 24ms，缺真机证据不盲改。
4. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中。
5. **配置导出 / 导入**：`config.json` 是唯一需要备份的文件，可做 MINOR 新功能。
6. **表外播放器显示进程名**：目前显示「未知播放器」；可改成显示 `xxx.exe`（更易辨认，但不是品牌名），待用户决定。

### 3.4 已裁决不再议

- 不修网易云 seek：它恒报 `(0,0)`，改判据会重新打开已验收的歌词钟修复。
- G8-① 三条已知限制、G8-⑤ 判据不再改。
- 不做自动隐藏任务栏 ≤100ms 同步、竖排任务栏旋转、多显示器同时显示、歌词手动偏移校准、备用歌词源（P2）。
- 副任务栏首期只接管主任务栏，其余用 popup 模式兜底。
- 不做未知播放器的品牌名自动猜测（Windows 无接口）。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据（AUMID 字符串、唯一出声选择）、封面单击立即派发、Electron 托盘消息常量。
- 渲染像素、真实热键、卡顿体感必须用户真机看；截图需先征得同意。
- 每组交付前自己跑 `-Task test` / `-Task clippy` 并读汇总，不信自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时正常跳过。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。
- `cargo fmt --check` 在仓库基线上有大量既存格式差异，不能直接全局 `cargo fmt`；当前质量门禁是 test + clippy。

## 5. 诊断与踩坑

- **日志是追加写**：验收时别用「第 2 行」当判据，用最后一条 `构建：`。
- **日志位置**：默认 `<exe 同级>\data\barline.log`；用户改过数据目录就跟着走；先读日志里的 `构建：… 配置根=… 日志=…`。
- **配置根**：默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。
- **旧配置**：迁移后旧文件改名 `config.json.migrated-<时间戳>.bak`，保留作回滚，不自动删。
- **构建**：PowerShell 7 跑 `build.ps1`；若报 `NativeCommandError`，手工注入 MSVC 环境。
- **构建中断**：关机 / 强杀可能留下损坏 PDB（`LNK1285`）；删掉报错指向的 `target\release\build\barline\...\out\*.pdb` 再编译即可。
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.bat` 必须 CRLF 无 BOM；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。
- **未知播放器识别**：失败时日志 `会话音量：没有匹配的音频会话（…候选=[进程名(pid,peak=…,aumid=…)]）`。LX Music 案例：AUMID `cn.toside.music.desktop`、进程 `lx-music-desktop.exe`、窗口无 AUMID、进程 AUMID 接口返回无身份，最终靠「唯一出声」接管；品牌名另靠静态表。
- **托盘唤醒**：日志看 `点击封面 → 激活结果=… 耗时=…ms`。成功应为 `tray-message`、`uID=3`、约 20ms；若 `tray-message` 超时，先核对 `uID` 是否现场探测到、主窗口是否真的从隐藏变可见；**不要**改回写死 2 或点托盘图标。

## 6. 文档地图

- **现行文档（与当前实现同步）**：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、本文件。
- **历史归档（只作追溯，不与现行实现同步）**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid`。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -8` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：全量测试 → 文档 → 仓库体检/推送 → 版本升级/打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\`、不擅自清理；提交、出包、发布由主理人执行。
