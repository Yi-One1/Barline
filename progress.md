# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2027-01-02 ｜ 当前分支：`main` ｜ 当前版本：**v2.7.1**
> 新对话先读本文件，再执行 `git status` / `git log --oneline -10` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场；文档与源码冲突时，以源码、测试和 `git` 记录为准。

## 0. 项目速览

- **产品**：Windows 10/11 任务栏媒体播控小组件「曲栏 Barline」；Rust + Direct2D 自绘任务栏条带，设置页 WebView2 + HTML/CSS。
- **仓库**：`https://github.com/Yi-One1/Barline`（SSH：`git@github.com:Yi-One1/Barline.git`；发布页 `https://github.com/Yi-One1/Barline/releases`）。
- **构建入口**：只走 `pwsh -NoProfile -File scripts\build.ps1`，禁止裸跑 `cargo`。
  - `-Task test`：全量测试
  - `-Task clippy`：lint（`-D warnings`）
  - `-Task build`：release 构建
  - `-Task package`：release 构建 + NSIS 安装包 + 便携 zip
- **产物**：编译产物在 `target\release\`；安装包 / 便携 zip 在 `target\nsis\`；面向用户的发布包在 `dist\`（已忽略）。
- **许可**：MIT。

## 1. 当前状态

### 1.1 v2.7.1 本轮（已验收；收尾完成）

> 2026-12-28 完成，PATCH 升级 `2.7.0 → 2.7.1`（多播放器切换逻辑统一与缺陷修复；无配置 / 存储布局变化）。

**已完成事项（按组）**

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| 第 1 组：暂停不换台 | `fc9a484` | 显示锁定 `display_session`；暂停不因系统当前会话漂移换台；只有其他普通会话新开始播放才切换；暂停前已在播的普通会话继续响不抢焦点 |
| 第 2 组：正在播放优先 | `f67fdea` | 暂停 SMTC 时也探测 WASAPI 兜底，在出声的兜底条压过暂停的 SMTC 快照 |
| 第 3 组：验收修复 | `d324c09` | 有正常 SMTC 会话的应用不进兜底（防汽水变极简条）；暂停抑制记录全部在出声应用；所有状态每 1 秒全会话复核；`known_playing` 基线 |
| 第 4 组：一致性修复 | `6c24c2c` | 兜底不再要求唯一在出声，支持多兜底同时响；`fallback_candidates` 统一去重 / 筛选 / 排除；`known_audible` 基线；暂停抑制跨接管保持 |
| 第 5 组：1 秒探测与暂停粘性 | `9d62e45` | `MEDIA_FALLBACK_POLL_MS=1_000`；`wasapi::audio_probe()` 返回 `AudioProbe { audible, present }`；新增 `PlaybackState::FallbackPaused`；兜底暂停态 / 恢复 / 会话消失清除 |
| 第 6 组：删除 SMTC 优先 | `c450653` | 删除「同时出声时完整 SMTC 优先」；`ScanDecision::KeepFallback` + `refresh_underlying_smtc`；所有状态每 1s 跑 `poll_fallback`；SMTC ↔ 兜底完全对称切换；`fallback_exclusions()` 统一排除集合 |
| 收尾：v2.7.1 | 见 §1.2 / 本次收尾提交 | SemVer PATCH 升到 `2.7.1`（`Cargo.toml` / `Cargo.lock` / `assets/barline.rc` / `installer/barline.nsi`）；更新 README / CHANGELOG / PRD / ARCHITECTURE / DATA-STORAGE / UI-ACCEPTANCE / progress；全量测试、clippy、打包与 GitHub Release |

**关键决策及理由**

- **所有播放器逻辑完全一致，不存在「SMTC 优先」**：用户明确要求腾讯视频 / Steam 与网易云 / 汽水等一视同仁；第 5 点验收失败（腾讯视频暂停态 → 播网易云 → 再播腾讯视频切不回）正是旧的 SMTC 优先与兜底强清导致，第 6 组已删除该差异。
- **显示锁定 + 只在新开始事件切换**：锁定当前显示的播放器，暂停不换台；另一播放器已经在播 / 已经在出声不抢焦点，停过再播 / 再出声才算新事件（`known_playing` / `known_audible` 基线）。这样暂停后可按播放直接恢复，不会被后台已在响的应用抢走。
- **暂停抑制集合（B 方案）**：暂停那一刻**所有**已经在出声的兜底应用记入 `fallback_hold`，暂停期间持续有效（中间显示别的兜底也不解除），停止出声后再出声才算新事件；避免暂停瞬间尾音 + 另一应用同时出声导致抑制失效。
- **1 秒统一节奏**：SMTC 每 1s 全会话复核（所有状态，含正在播放），WASAPI 兜底每 1s 探测（所有状态）。Windows 的 `GetCurrentSession()` 不会因为别的播放器开始播放而可靠切换，必须主动枚举才能发现「正在播放时新开始播放」。
- **有正常 SMTC 会话的应用绝不走兜底**：`smtc_images` + 当前 SMTC 显示应用（`fallback_exclusions()`）排除，避免汽水 / 网易云等被显示成没有歌名 / 封面 / 进度 / 播控的极简条；同一应用有 SMTC 会话时走完整快照。
- **兜底条暂停粘性**：腾讯视频 / Steam 停止出声但音频会话仍在时广播 `FallbackPaused`（「已暂停 + 应用名」），重新出声恢复 `Fallback`，进程退出 / 音频会话消失才清除。界面仍保持极简条、无元数据与播控（系统接口限制；用户确认不做 UI 自动化 / 模拟媒体键）。
- **应用识别无静态对照表（v2.7.0 延续）**：应用名取 Windows 开始菜单应用目录本地化名 → exe 版本信息 → 宿主 → 映像名；SMTC 身份经已学映射 / 系统应用目录 / AUMID 反查 / 同名或唯一在出声应用解析到真实进程。

**验证与验收**

- `-Task test`：936 passed / 0 failed / 1 ignored（1 个 lrclib 联网用例跳过；937 个）。
- `-Task clippy`：0 警告。
- `-Task package`：NSIS 编译通过；`barline.exe` 与安装包 FileVersion / ProductVersion 为 `2.7.1`；便携 zip 根目录三文件 `barline.exe` / `LICENSE.txt` / `README.txt`。
- 真机验收（2026-12-28）：暂停不换台、网易云与汽水互切、腾讯视频 / Steam 与网易云双向切换、兜底暂停粘性 / 多兜底同时响 / 新开始播放切换均验证；用户回复「没问题」。

### 1.2 发布资产（v2.7.1）

- 本地发布包（`dist\`，文件名带中文前缀；上传 GitHub 后中文前缀会被过滤，属正常）：
  - `曲栏Barline-v2.7.1-x64-setup.exe`：659,062 字节；SHA-256 `BC7265A48FD5EF070B90B7E4777D0C8CE8590351CD7CC2A7C9240A3B338226BC` → GitHub 资产名 `Barline-v2.7.1-x64-setup.exe`
  - `曲栏Barline-v2.7.1-x64-portable.zip`：621,531 字节；SHA-256 `B1AAEB0B2FDBDF8ACBA597D98886C29BFE6EFBEA63F95919F78FC7393DE2B60D` → GitHub 资产名 `Barline-v2.7.1-x64-portable.zip`（zip 根目录三文件：`barline.exe` 1,487,360 字节、`LICENSE.txt`、`README.txt`）
- `target\release\barline.exe`：1,487,360 字节；SHA-256 `08634EC98F6BEBA45E3A1D2C88250C4FF42BB9B6E8B9EFC32E1BDE45B17941A4`；FileVersion / ProductVersion `2.7.1`。
- v2.7.0 两个包已移入 `dist\历史版本\`，历史包全部保留；`dist\` 根目录只留 v2.7.1 两个包；未生成 `.sha256` 文件，发布校验用 GitHub Release 资产 digest。
- GitHub Release：2026-12-28 发布 `https://github.com/Yi-One1/Barline/releases/tag/v2.7.1`（Latest；title「曲栏 Barline v2.7.1」；annotated tag `v2.7.1` 指向 `81133dc`，已 push）。
- GitHub 最终资产名（中文前缀被 GitHub 过滤，属正常；size 与 digest 已用 `gh release view` 核对，与本地 SHA-256 一致）：
  - `Barline-v2.7.1-x64-setup.exe`：659,062 字节；digest `sha256:bc7265a48fd5ef070b90b7e4777d0c8ce8590351cd7cc2a7c9240a3b338226bc`
  - `Barline-v2.7.1-x64-portable.zip`：621,531 字节；digest `sha256:b1aaeb0b2fdbdf8acba597d98886c29bfe6efbea63f95919f78fc7393de2b60d`
- Release notes 直接写在 Release 页面（未生成文件）。
- 清理：2026-12-28 用户确认后已删除 `%TEMP%\barline_service_*` 共 31 个测试临时目录（合计 3,986 字节 ≈ 0.0038 MB），复核剩余 0 个；`target\` 构建缓存（约 5.73 GB）、`dist\` 当前版与 `dist\历史版本\` 全部保留。

### 1.3 历史版本（详见 CHANGELOG.md 与 GitHub Releases）

| 版本 | 日期 | 要点 |
| --- | --- | --- |
| v2.7.0 | 2026-12-28 | WASAPI 兜底（腾讯视频 / Steam）、运行时应用识别、检测列表双源合并去重；`4fe51be` / tag `v2.7.0`。 |
| v2.6.1 | 2026-12-16 | 无 AUMID 会话灰态行；设置页滑块统一标准。 |
| v2.6.0 | 2026-12-15 | 托盘单击 / 双击与双击小组件三档设置；作者统一「毅One」；设置页回退 WebView2 并消除白闪；精简启动参数。 |
| v2.5.1 | 2026-12-15 | 静默更新 NSIS `taskkill` 改 `nsExec::Exec`，不弹控制台。 |
| v2.5.0 | 2026-12-15 | 发布文件名带 `x64`、便携版改 zip、更新器只认新资产名。 |
| v2.4.0 及更早 | — | 详见 CHANGELOG.md 与 GitHub Releases；本地历史包保留在 `dist\历史版本\`。 |

仍在生效的历史决策：不迁移 Tauri 2；不做「隐藏设置窗口 + `TrySuspend`」复用；设置页不恢复 D2D 原生窗；静默更新必须用 `nsExec::Exec`；设置页首帧用 `WM_ERASEBKGND` 涂底色而不是延迟显示。

### 1.4 进行中改动（未发布，2027-01-02）

> 本轮用户提出 2 项，拆成 2 组按顺序做；每组测试通过后本地 commit；等用户验收「没问题」并安排收尾后，才做版本号/文档收尾/发版。

#### 第 1 组：网易云切歌「封面慢一拍」修复（已实现，待真机验收）

- **现象**：网易云音乐用小组件切歌，歌名已经换成下一首，封面有时候还是上一首，一直错到下一首（2027-01-02 反馈；已获用户授权读日志：多次不同曲目解码出的封面主色与上一首相同）。
- **根因**：网易云切歌分两步触发 `MediaPropertiesChanged`——先改歌名 / 歌手（此时 `Thumbnail` 仍是上一首），稍后才写新封面并再触发一次。旧 `CoverMemo` 按 `track_id` 记死「每首歌只解码一次」，第一次读到「新歌名 + 旧缩略图」就缓存整首；另外 `has_changed` 不看封面、`render/cover_cache` 按 `track_id` 做键、`frame_hash` 只记 `cover.is_some()`，三处都会把同曲换封面吞掉。同类参考：MIT 项目 DeskGlaze PR #74（同因同修，只借思路未拷代码）。
- **改动**：`media/cover.rs` 拆出「读缩略图原始字节」与「按字节解码」；`smtc::CoverMemo` 改为**按缩略图字节 FNV-1a 64 指纹**决定是否重新解码（每次读属性都读字节核指纹，指纹不变不重复解码；换歌读不到缩略图清成占位；同曲某次读取失败保留现图）；`CoverImage` 新增 `fingerprint`；`has_changed` 按 Arc 身份感知同曲换封面；`render/cover_cache` 缓存键改 `(fingerprint, 槽位)`；`App::frame_hash` 计入封面指纹。
- **验证**：`-Task test` 946 passed / 0 failed / 1 ignored（新增 10 条：CoverMemo 6 条、`has_changed` 封面 3 条、接线锁 1 条）；`-Task clippy` 0 警告。
- **状态**：本地 commit `51708c5`；未推送、未升版本；待第 2 组完成后一起交用户验收。

#### 第 2 组：显示优先级改为方案 2（正在播放优先；已实现，待真机验收）

- **用户裁决（2027-01-02）**：按方案 2 修改显示优先级；**推翻** 2026-12-28 v2.7.1 的「已在播不抢暂停焦点 / 暂停抑制集合（B 方案）」，用户已确认。参考主流开源实现：MIT 项目 `Salyts/Taskbar-Fluent-Media-Player`（当前会话暂停 / 停止时切到正在播放的会话，没有就留在当前；只借思路未拷代码）。
- **新规则**：所有播放器（SMTC 与 WASAPI 兜底完全对称、仍**无 SMTC 优先**）按 ① **正在播放 > 暂停**；② **多个都在播放时最近开始播放 / 出声的优先**——当前正在播放的显示会话只被「新开始播放 / 新开始出声」（不在旧 `known_playing` / `known_audible` 基线里）的另一个播放器抢走，已在播的其它会话不抢；分不出先后（同一秒扫描内 / 启动时早已同时在播）时按 Windows `GetSessions()` 顺序取第一个 Playing（1 秒粒度限制，不引入额外时间戳状态）；③ **暂停粘性**——没有任何播放器在播放时保持最后显示的那个（SMTC 暂停态或兜底 `FallbackPaused`）；④ 当前显示的播放器退出 / 会话消失才回退。
- **改动**：`scan_decision` 增加「当前显示暂停 → 任一 Playing 接管」；`decide_scan` 对「兜底停在暂停态」同样让任一 Playing 的 SMTC 接管；`poll_fallback` 重写（兜底暂停 → 任一在出声的其他兜底接管、新出声优先；兜底在播只被新出声抢走；SMTC 暂停 → 任一在出声兜底接管；SMTC 在播只被新出声抢走；首次探测 SMTC 在播仍只建基线）；删除 `fallback_hold` / `begin_pause_hold` 与 `tick` 里的暂停捕捉；`known_playing` / `known_audible` 保留为「新开始」基线。
- **验证**：`-Task test` 947 passed / 0 failed / 1 ignored；`-Task clippy` 0 警告。改写 6 条 B 方案旧用例为新规则用例，替换 / 新增用例覆盖：暂停被已在播会话接管、暂停显示会话被系统顺序第一个在播接管、兜底暂停被已在出声兜底接管、兜底暂停被已在播 SMTC 接管、接线锁断言旧 B 方案字段不得复活。
- **文档**：`README.md` / `docs/PRD.md` / `docs/ARCHITECTURE.md` / 本文件同步 2027-01-02 方案 2 描述；历史记录（CHANGELOG v2.7.1 条目、§1.1 历史）不改写。
- **状态**：本地 commit；未推送、未升版本；两组已全部完成，待用户真机验收。

## 2. 铁律与不变量

### 2.1 铁律

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；脚本负责注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版必须 bump 全部版本位置并出包；`dist\` 默认只增不删，只有用户明确授权并给出清单后才清理。
3. **本机安全**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不擅自截图。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE / DATA-STORAGE。
5. **验收纪律**：用户真人验收为准；测试通过不等于行为正确。
6. **提交纪律**：禁用 `git add -A` / `git add --renormalize`，只显式 add 目标文件。
7. **发版顺序**：先 tag，再 `git push` tag，最后发布 Release；不要在网页上新建 tag（会指到分支 HEAD）。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 8+16+16+8，两行文字与 32px 封面同高）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；`limits::TRAILING_RESERVE = 20.0`。
2. **存储**：`platform::data_dir()` 是唯一数据路径入口；配置根 = `<exe 同级>`（不可写回退 `%LOCALAPPDATA%\Barline`）；写盘一律 tmp + 原子 rename；更新包在 `<exe 同级>\temp\barline-update-<版本>\`，启动期清理。
3. **歌词链**：内存 LRU → 磁盘缓存 → 歌词目录 → 负缓存 → 在线并发；单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；网络失败最多重试 1 次（3s），超时不重试。
4. **SMTC 轮询**：属性快 500ms / 中 1000ms / 慢 2000ms；主通道是事件，回调只置脏位，60ms 下限 forced 全量读。禁止把属性读取改回全量轮询；**另行保留**每 1s 一次全会话枚举（只看 `GetSessions` 候选与播放状态，用于发现新开始播放的播放器，不读属性 / 封面 / 时间线）。
5. **位置锚点 `position_at`**：本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不退回陈旧 `timeline_at`。
6. **歌词钟连续性**：`timeline_at` 只表示「`parts.position_ms` 是什么时候采到的」；写位置必同写时刻、不写位置不许刷时刻；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）。
7. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；目录顺序 = `lyrics.dirs` 数组顺序；`locate::search_dirs` 严格按序，不隐式追加；落盘只认 `kind = download`。
8. **媒体筛选与多播放器**：判定三级回退「缓存 → 运行时真实进程名 → AUMID 末段」（**无静态对照表**，2026-12-28 已删除 `player_map.rs`）；枚举只许「进入分区」+「手点刷新」；`media.mode = Blacklist | Whitelist`，黑名单空表放行全部、白名单空表一个都不接管；空 AUMID 会话在枚举列表显示为一行合并的灰态行（`playable=false`）；检测列表 = 所有活动播放设备音频会话（只收正在出声 / 本次运行发过声的应用）∪ 系统媒体会话，按真实进程去重为一软件一行（嵌入式运行时 / 助手进程归并宿主不单列，幽灵会话不单列），应用名取 Windows 开始菜单应用目录本地化名 → exe 版本信息 → 宿主 → 映像名。**多播放器优先级（2027-01-02 方案 2，取代 v2.7.1 的「新开始切换 + B 方案」）**：所有播放器（SMTC ↔ 兜底完全对称、**无 SMTC 优先**）按「**正在播放 > 暂停；多个都在播放时最近开始播放 / 出声的优先；没人在播时暂停粘性**」显示；显示锁定 `display_session` / 兜底条；所有状态每 1s 做全会话复核与 WASAPI 兜底探测；当前正在播放的显示会话只有被「新开始播放 / 新开始出声」（不在旧 `known_playing` / `known_audible` 基线里）的另一播放器抢走，已在播 / 已在出声的不抢；当前显示的会话**暂停**时，任何正在播放 / 出声的会话都接管（含早已在播、在基线里的）；分不出先后时按 Windows `GetSessions()` 顺序取第一个 Playing；当前显示的会话消失时优先系统顺序第一个在播 / 在出声的候选；兜底停止出声但音频会话仍在且没有别人在播 → 停在 `FallbackPaused`「已暂停 + 应用名」，重新出声恢复，只有进程退出 / 音频会话消失才清除；有正常 SMTC 会话的应用被 `fallback_exclusions()` 排除、绝不降级为兜底条；旧 `fallback_hold` / `begin_pause_hold`（暂停抑制集合）已按方案 2 整体删除。仅剩兜底条无元数据 / 播控的系统接口能力差异。
9. **当前播放器识别**：四级回退（名单/进程名 → 窗口 AUMID → 全进程 AUMID / 会话标识 → 唯一出声）；第四级必须「SMTC 播放中 + 唯一进程出声」，多进程同时出声拒绝猜测。AUMID → 真实进程的通用关联见 `media/shellapps.rs`（系统应用目录 / 快捷方式目标 exe）与 `media/appname.rs`（运行时显示名）；无任何静态对照表。
10. **窗口宿主**：默认挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口；Explorer 重启靠 1s 心跳自愈；单实例互斥体 `Local\Barline.SingleInstance.v1`。
11. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先 digest，缺失才回退 `.sha256`；校验失败删半成品并拒绝执行。
12. **音量 HUD**：固定 1.5s；独立胶囊（图标 + 百分比）；**进度条永远只表示歌曲进度**，音量状态不改其高度 / 填充 / 拖动圆点。
13. **字体**：UI 设计上只用同一个 `Segoe UI Variable` 可变字体，按字号使用 Small / Text / Display 三档完整族名（裸名在 WebView2 中会回退，不是第二套字体）；`Segoe UI` 仅 Win10 回退；等宽只用 `Cascadia Mono` → `Consolas`；图标只用 `Segoe Fluent Icons` → `Segoe MDL2 Assets`。
14. **设置页几何**：页头两列、组间距 12、卡片 1px 无阴影、容器 / 控件 / 内嵌圆角 12 / 6 / 4；滑块统一标准：滑轨 120×20、与数值间距 6px、数值列 44px 右对齐（14/20 常规文字色、tabular-nums）、控件块 170px；不要在项目里重新引入组件库或多套视觉语言。
15. **窗口缩放**：只走「页面 8 块热区 → `begin_resize` → `WM_NCLBUTTONDOWN`」；热区四边 6px / 四角 12px、`z-index: 300`；最大化必须隐藏热区；最小 720×520。
16. **缓存占用**：一行承载路径 / 占用 / 规则 / 清空，右侧只许一个「清空」；确认框必须居中，不用 `window.confirm`。
17. **播控悬停**：`BUTTON_HOVER_SCALE=1.08`、进 120ms / 出 160ms；只放大绘制，28×28 命中区不变；按下 0.94 优先；动画结束停表。
18. **静默更新**：Rust 用 `CREATE_NO_WINDOW` 启动 setup；NSIS 安装 / 卸载里的 `taskkill` 必须走 `nsExec::Exec`，禁止 `ExecWait`，否则静默安装会闪控制台窗口。
19. **托盘与小组件点击**：三档独立设置 `ClickAction{none, open_app}`；默认托盘单击无操作、托盘双击与小组件双击打开软件界面；「打开软件界面」首次落主界面，之后进程内恢复上次分区，重启回主界面。
20. **设置页首帧**：窗口创建后立刻 `ShowWindow`，客户区由 `WM_ERASEBKGND` 涂页面底色（浅 `#F3F3F3` / 深 `#202020`），WebView2 默认背景同色；不要把显示时机推迟到页面导航完成之后。

### 2.3 已废弃 / 别重犯

- 不把在线歌词查询放回主循环同步执行。
- 不叠第三个抗抖器；不右缘渐隐、不阴影描边兜底、不自动降级快捷键；`ui_scale` 已删除。
- 不写回已删除的 `config.window`、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`、`volume.hud_ms`、`lyrics.scroll`。
- 不把 `<exe 同级>\lyrics` 当默认歌词目录：v2.0.0 起彻底废弃，不读不写不主动删。
- 菜单不用系统原生 `TrackPopupMenuEx`，不自建 `PeekMessage` 模态循环；滚轮低级钩子必须独立线程。
- 打包不再生成 `.sha256`；安装资产是 `-x64-setup.exe`，便携资产是 `-x64-portable.zip`；旧名只在 v2.5.0 一次性发布，之后不再生成 `_setup` 或旧名别名。
- 不把音量 HUD 改回「复用整条进度条」；不为未知播放器做品牌名自动猜测。
- 不写死 Electron 托盘图标 id；不模拟点击托盘图标；不恢复 `second-instance` 重启自身。
- 不恢复「媒体筛选 → 筛选方式」下两段模式说明小字。
- 不新增第三套图标字体；不把名单行整行设成 Consolas；不使用 500 / 650 等中间字重。
- 不把小组件歌词未唱透明度改回 55% 或 `theme.dim_alpha`；60% 是已验收的视觉折中。
- 不把 `.page-head` 改回绝对定位，不给卡片加阴影，不把全局字体改回裸名 `"Segoe UI Variable"`。
- 不恢复 `1. 一键启动预览.bat` / `scripts/preview-log.ps1`；预览启动器只维护 `.ps1`。
- 不把页头「恢复默认设置」改回 24px 紧凑按钮或加回 ↺ 图标；它复用 `.btn`，行为锚点是 `data-reset`。
- 不把开关的 `.track` / `.knob` 改回可接收指针事件，否则 input 上的 `cursor: pointer` 又会失效。
- 不把窗口缩放改回「只靠父窗口 `WM_NCHITTEST`」，也不给 WebView2 子窗口 `SetWindowSubclass` 返回 `HTTRANSPARENT`；运行期父窗口收不到边缘命中。
- 不把「缓存占用」拆回两行，不在「清空」旁边加回「打开文件夹」，不用系统 `window.confirm`。
- 不恢复 `lyrics.scroll` 字段 / 开关；长歌词滚动固定开启。
- 不把「每次步进」默认值改回 2%。
- 不把三键 hover 的命中区跟着放大，也不让按下态比 hover 更大。
- 不把 NSIS 里的 `taskkill` 改回 `ExecWait`；静默更新必须用 `nsExec::Exec` 隐藏控制台。
- 不把设置页改回纯手绘 D2D 原生窗：G1–G9 的尝试已按用户裁决整体回退（`28e2ef3`），界面一致性没有页面级自动化测试能守住。
- 不做「隐藏设置窗口 + `TrySuspend`」的复用：实测常驻约 244MB 私有内存，换 0.4s 打开速度不划算。
- 不把设置窗口延迟到页面加载完成再显示：实测窗口出现从约 100ms 推到约 860ms，点击后长时间无反应。
- 不迁移 Tauri 2（或其它 WebView 应用框架）：核心能力在 Win32 / D2D / SMTC，框架只能替换设置页壳，代价是依赖与体积翻几倍、更新器规则重做。
- 不恢复 `scripts/` 下的 Python 验收脚本；抓屏 / 验收改走 PowerShell 或人工。
- 不在枚举阶段静默丢弃空 AUMID 的媒体会话：显示为 `playable=false` 的灰态行（多个合并一行）；不为它猜身份，也不恢复手动输入进程名。
- 不把应用名改回「未知播放器」或恢复静态对照表：显示名一律运行时解析（开始菜单应用目录本地化名 → exe 版本信息 → 宿主 → 映像名），`media/player_map.rs` 已删除、不得复活（2026-12-28 裁决）。
- 不用静态名单区分「播放器 / 非播放器」：检测列表按行为收口——正在出声（Active 且 peak ≥ 0.003）、本次运行发过声、或有系统媒体会话；只有空闲音频会话的桌面 / 助手软件不列出。
- 不在忽略态停掉 WASAPI 兜底：被筛选挡下的 SMTC 会话不得阻断名单内只在出声的应用；兜底显示期间也不得被其它被过滤会话的 `SessionCleared` 擦掉。
- 不为非 SMTC 应用做进度条 / 上一首 / 暂停 / 下一首：系统没有通用接口，不做 UI 自动化、屏幕抓取或系统媒体键模拟（2026-12-28 用户确认保持现状）。
- 不把表外播放器的显示名改成「未知播放器」：运行时解析为开始菜单应用目录本地化名 / exe 产品名 / 父进程宿主 / 映像名（2026-12-28 新裁决，取代 2026-12-16 的保持「未知播放器」）。
- 不把滑块改回旧自定值（168px 滑轨、8px 间距、40px 数值列、次文字色、`.mono` 类）：统一标准是 120×20、间距 6px、数值列 44px 右对齐（14/20 常规字色、tabular-nums）、控件块 170px。
- 不恢复「SMTC 优先」：兜底显示期间不得无条件清兜底，SMTC 正常发布点不得覆盖兜底；所有播放器按同一套优先级（2027-01-02 方案 2：正在播放优先 / 最近开始播放优先 / 暂停粘性）。
- 不恢复旧「暂停抑制集合（B 方案）」：`fallback_hold` / `begin_pause_hold` 已删除，不得以「暂停前已在播的不抢焦点」为由改回 —— 方案 2 下暂停会立刻让位给正在播放的播放器（用户 2027-01-02 裁决）。

## 3. 未完成待办

### 3.1 本版收尾（v2.7.1，已完成）

- [x] 用户验收：2026-12-28 回复「没问题」（多播放器切换一致性）。
- [x] 升 PATCH `2.7.1`：`Cargo.toml` / `Cargo.lock` / `assets/barline.rc`（FILEVERSION / PRODUCTVERSION 与字符串）/ `installer/barline.nsi` 四处同步，版本一致性测试通过。
- [x] 全量 `-Task test` + `-Task clippy`：**936 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 文档同步：`progress.md` / `README.md` / `CHANGELOG.md` / `docs/PRD.md` / `docs/ARCHITECTURE.md` / `docs/DATA-STORAGE.md` / `docs/UI-ACCEPTANCE.md`；历史归档文档不改写。
- [x] 仓库体检：敏感扫描无本机绝对路径 / 个人账号 / Token（仅 `src/storage.rs` 单测中的通用示例路径 `C:\Users\me\AppData\Local\Barline`，非真实用户；`assets/screenshots/` 沿用 2026-12-15 检查结论，仅程序界面与示例歌曲信息）；全部 Markdown 本地相对链接 0 失效；`.workbuddy/` / `AGENTS.md` / `dist/` / `target/` 均未入库。
- [x] 推送 `main` 与 annotated tag `v2.7.1` → 发布 GitHub Release「曲栏 Barline v2.7.1」并上传两个资产（digest / size 已核对，与本地一致）。
- [x] `-Task package` 出包、校验 `barline.exe` / 安装包 `2.7.1`、便携 zip 根目录三文件；v2.7.0 两个包移入 `dist\历史版本\`，v2.7.1 两个包留在 `dist\`。
- [x] 清理文件：用户 2026-12-28 回复「确认删除」后，删除 `%TEMP%\barline_service_*` 共 31 个本项目测试临时目录（合计 3,986 字节 ≈ 0.0038 MB），复核剩余 0 个；`target\` 构建缓存、`dist\` 当前版与 `dist\历史版本\` 全部保留。
- [x] 清理确认完成后回填本清单并本地 commit / push（提交 `docs: 记录 v2.7.1 清理确认与收尾完成`）。

### 3.2 后续候选（按需立项，均不阻塞）

1. **签名更新清单**：`latest.json` + Ed25519/minisign 签名，客户端内置公钥验签；比 GitHub digest 多一层独立信任根。
2. **卡顿续查**：`tick.probe` 每秒 `SHAppBarMessage` 偶发 24ms，缺真机证据不盲改。
3. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中。
4. **配置导出 / 导入**：`config.json` 是唯一需要备份的文件，可做 MINOR 新功能。

### 3.3 已裁决不再议

- 不修网易云 seek：它恒报 `(0,0)`，改判据会重新打开已验收的歌词钟修复。
- G8-① 三条已知限制、G8-⑤ 判据不再改。
- 不做自动隐藏任务栏 ≤100ms 同步、竖排任务栏旋转、多显示器同时显示、歌词手动偏移校准、备用歌词源（P2）。
- 副任务栏首期只接管主任务栏，其余用 popup 模式兜底。
- 不做未知播放器的品牌名自动猜测（Windows 无接口）：改为运行时读取 Windows 开始菜单应用目录本地化名（v2.7.0），仍不维护静态对照表。
- 不为非 SMTC 应用做进度条 / 上一首 / 播放暂停 / 下一首：系统无通用接口，2026-12-28 用户确认兜底态保持现状。
- 长歌词滚动不再提供开关，固定开启。
- 无 AUMID 的媒体会话不猜身份、不恢复手动输入，只在检测列表显示一行灰态行。
- 保留「SMTC 与 WASAPI 兜底完全对称、无 SMTC 优先」规则，不再恢复旧优先级（2026-12-28 用户最终裁决）。
- 不把设置写盘改成去抖：设置页每次操作只发一次 `set`（滑条松手才发），每次 `set` 同步写盘（tmp + 原子 rename）；保留「看到即已存盘」，不引入定时器与退出补写（2027-01-02 用户裁决维持现状）。
- 显示优先级按 2027-01-02 方案 2 定稿：正在播放 > 暂停；多个都在播放时最近开始播放 / 出声的优先；没人在播时暂停粘性。旧 B 方案（暂停前已在播不抢焦点 / 暂停抑制集合）不再恢复。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据、封面单击立即派发、Electron 托盘消息常量、字体令牌/字号梯度/胶囊光学居中/小组件对齐、页头与控件几何、四档 DPI 排版。
- v2.4.0 追加：拖边热区到 `HT*` 映射、`windowResizeStart` 源码锁、按钮 `nowrap` 契约、缓存占用行只有「清空」、长歌词滚动设置消失且旧字段被忽略、步进默认 5%、三键 hover 缩放的进入/退出/切换/停表真值表。
- v2.5.0 追加：打包名与便携 zip 三文件契约（NSIS `${ARCH}`、`build.ps1` 的 `/DARCH=x64`、setup/zip 名、解压回读条目）、更新器新资产名、旧资产名 URL 必须拒绝。
- v2.5.1 追加：`installer_script_contract` 锁定安装 / 卸载的 `taskkill` 必须走 `nsExec::Exec`，并拒绝 `ExecWait` 写法。
- v2.6.0 追加：托盘 / 小组件三档点击的默认值与旧配置迁移、设置页底色常量、版本元数据四处同步（`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi`）。
- v2.6.1 追加：空 AUMID 会话合并一行、`playable=false`；滑块统一 Win11 标准。
- v2.7.0 追加：`shellapps` 系统应用目录纯逻辑；`appname` 显示名优先级；`detected_apps_tests` 双源合并 / 空闲非播放器过滤；`smtc_identity_tests` 无表解析与忽略态兜底接线锁。
- v2.7.1 追加：显示锁定 / 暂停不换台、`known_playing` 基线新播放切换、`scan_decision` 真值表；暂停 SMTC 探测兜底与返回；1 秒兜底探测 / `audio_probe` / `FallbackPaused` 暂停粘性；多兜底锁定与暂停抑制跨接管保持；`smtc_playing_accepts_only_newly_audible_fallback`、`paused_fallback_yields_to_new_smtc_playback_and_resumes_when_it_plays_again`、`fallback_displayed_ignores_already_playing_smtc_and_switches_on_new_playback`（跨类型对称切换）；`KeepFallback` / `refresh_underlying_smtc` / `fallback_exclusions` 接线锁。
- 2027-01-02 追加（未发布）：封面按缩略图字节指纹更新（`cover_memo_*` 6 条、`has_changed` 封面 3 条、接线锁 1 条）；显示优先级方案 2（暂停被已在播会话接管、系统顺序第一个 Playing 接管、兜底暂停被已在出声兜底 / 已在播 SMTC 接管、`fallback_hold` 不得复活接线锁）。
- 当前基线 **947 passed / 0 failed / 1 ignored**，clippy 0 警告（2026-12-28 v2.7.1 收尾时为 936）。
- 渲染像素、真实热键、卡顿体感必须用户真机看；截图需先征得同意。
- 每组交付前自己跑 `-Task test` / `-Task clippy` 并读汇总，不信自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时正常跳过。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。
- `cargo fmt --check` 在仓库基线上有大量既存格式差异，不能直接全局 `cargo fmt`；当前质量门禁是 test + clippy。
- 验收记录见 `docs/UI-ACCEPTANCE.md` 第九节（v2.7.1 于 2026-12-28 多轮验收后由用户确认「没问题」）。

## 5. 诊断与踩坑

- **日志是追加写**：验收时别用「第 2 行」当判据，用最后一条 `构建：`。
- **日志位置**：默认 `<exe 同级>\data\barline.log`；用户改过数据目录就跟着走；先读日志里的 `构建：… 配置根=… 日志=…`。
- **配置根**：默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。
- **旧配置**：迁移后旧文件改名 `config.json.migrated-<时间戳>.bak`，保留作回滚，不自动删。
- **构建**：PowerShell 7 跑 `build.ps1`；若报 `NativeCommandError`，手工注入 MSVC 环境。
- **构建中断 / 占用**：关机 / 强杀可能留下损坏 PDB（`LNK1285`）；删掉报错指向的 `target\release\build\barline\...\out\*.pdb` 再编译。预览 `barline.exe` 运行时重建会 `LNK1104`，先 `Stop-Process -Name barline -Force` 再构建。
- **打包模块签名失败**：本机便携 PowerShell 7 的 `Microsoft.PowerShell.Archive` 模块可能因签名校验无法加载导致 `Compress-Archive` / `Expand-Archive` 报错；`build.ps1` 已自动退回 .NET `ZipFile`（输出与根目录三文件校验不变）。
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.ps1` 预览启动器用 UTF-8 BOM + CRLF；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览启动器**：先 `Stop-Process -Name barline -Force` 等互斥体释放，再 `-Task build`；日志按 `<exe 同级>\data\barline.log` 找，先给尾部 20 行，之后每 250ms 增量读。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。
- **拖边无反应**：先确认页面根元素是否带 `window-maximized`（最大化时热区被隐藏）；再确认 `.win-resize` 是否被其它 fixed 元素盖住；正常路径是页面发 `windowResizeStart:left` 等，Rust `begin_resize()` 发 `WM_NCLBUTTONDOWN`。
- **未知播放器识别**：失败时日志 `会话音量：没有匹配的音频会话（…候选=[进程名(pid,peak=…,aumid=…)]）`。LX Music 案例：AUMID `cn.toside.music.desktop`、进程 `lx-music-desktop.exe`、窗口无 AUMID、进程 AUMID 接口返回无身份；身份优先经开始菜单快捷方式 AppID → 目标 exe 关联，兜底为「唯一出声」；显示名来自 `media/shellapps.rs` 开始菜单本地化名（LX Music）与 `media/appname.rs` 运行时解析，无静态表。汽水音乐 AUMID 为显示名「汽水音乐」，通过系统应用名与音频会话应用显示名匹配 / 唯一出声关联到 `sodamusic.exe`。
- **托盘唤醒**：日志看 `点击封面 → 激活结果=… 耗时=…ms`。成功应为 `tray-message`、`uID=3`、约 20ms；若 `tray-message` 超时，先核对 `uID` 是否现场探测到、主窗口是否真的从隐藏变可见；**不要**改回写死 2 或点托盘图标。
- **多播放器排查**：日志搜 `会话切换：改显示其它正常会话` / `WASAPI 兜底：正在播放` / `WASAPI 兜底：暂停` / `WASAPI 兜底退出：SMTC 新开始播放` / `WASAPI 兜底结束`。兜底探测周期 `limits::MEDIA_FALLBACK_POLL_MS = 1_000`。

## 6. 文档地图

- **现行文档（与当前实现同步）**：`README.md`、`CHANGELOG.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、`docs/UI-ACCEPTANCE.md`、本文件、`PROJECT-DESIGN.md`。
- **设计选型**：`docs/DESIGN-SYSTEMS.md` 只回答“该用哪套设计系统”，具体值以对应官方文档为准；本项目已登记的选型与例外见 `PROJECT-DESIGN.md`。
- **2026-12-28 文档检查（v2.7.1）**：`README.md` 已按 GitHub 主流结构（徽章 / 截图 / 下载 / 功能 / 系统要求 / 安装升级 / 使用 / 构建 / 目录 / FAQ / 贡献 / 文档 / 致谢 / 许可）核对并更新版本号与资产名；`CHANGELOG.md` 新增 v2.7.1 条目（v2.7.0 历史记录保留）；`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、`docs/UI-ACCEPTANCE.md` 已同步版本与多播放器统一规则；`docs/DESIGN-SYSTEMS.md`、`PROJECT-DESIGN.md` 未受本版影响，已检查、无需修改；`assets/screenshots/` 两张 README 截图未变，沿用 2026-12-15 检查结论（只含程序界面与示例歌曲信息）；`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid` 按历史归档保留、不改写。现行文档已扫描本地绝对路径 / 用户名 / Token，无命中（`src/storage.rs` 单测的 `C:\Users\me\AppData\Local\Barline` 为通用示例路径）。
- **验收记录**：`docs/UI-ACCEPTANCE.md`，v2.6.0 / v2.6.1 由用户口头确认；v2.7.0 与 v2.7.1 于 2026-12-28 多轮真机验收后由用户确认「没问题」。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -10` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：版本 → 全量测试 → 文档 → 仓库体检/推送 → 打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\` 历史包、不擅自清理；提交、出包、发布由主理人执行。