# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-28 ｜ 当前分支：`main` ｜ 当前版本：**v2.7.0**
> 新对话先读本文件，再执行 `git status` / `git log --oneline -8` 核对现场；文档与源码冲突时，以源码、测试和 `git` 记录为准。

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

### 1.1 v2.7.0 本轮（已验收；收尾中）

> 2026-12-28 完成，MINOR 升级 `2.6.1 → 2.7.0`（新增不报 SMTC 播放器的 WASAPI 兜底、运行时应用识别与检测列表合并去重；无配置 / 存储布局变化）。

**已完成事项（按组）**

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| 腾讯视频识别（第一轮） | `7d23ebf` | 登记腾讯视频映射（后续已删除静态表）；`msedgewebview2` 不再被误认成 Edge |
| WASAPI 兜底数据层 | `e4a9595` | `wasapi::unique_active_app` + 媒体线程 2s 轮询；无 SMTC 会话时发出 `PlaybackState::Fallback` |
| 兜底界面与交互 | `3525815` | 兜底条「正在播放 + 应用名」、无歌词 / 进度 / 播控，点封面唤窗、滚轮调音量 |
| 检测列表补入音频应用（过渡） | `4247fc7` | 设置页检测列表补列只有音频会话的应用（v2.7.0 最终版已改为双源合并） |
| 运行时显示名（过渡） | `55ab48e` / `dde8fdd` / `72c49e1` | 动态显示名与 SMTC 运行时解析（后被无表方案取代） |
| 彻底删除静态对照表 | `481fa42` | 删除 `player_map.rs`；身份 / 显示名全部运行时解析 |
| 系统应用目录 | `53919d9` | 新增 `media/shellapps.rs`：开始菜单本地化名、AppID / exe 路径、快捷方式目标；`appname` 优先取系统名；`host_identity_for` 归并助手 / 容器 |
| AUMID 缓存与双源合并 | `2e6ca28` / `97a3de9` | 反查缓存改多条目；检测列表 = 全活动播放设备音频会话 ∪ SMTC，按真实进程去重、幽灵会话不列、容器不单列 |
| 忽略态兜底 + 空闲会话过滤 | `51e0d43` | 忽略态继续 2s 探 WASAPI；兜底只认 Active 且峰值 ≥ 0.003 的唯一应用并归一到宿主；检测列表只收正在出声 / 本次运行发过声 / 有媒体会话的应用 |
| 文档对齐与收尾 | 见 §1.3 发布记录 | 版本 `2.7.0` 四处同步、文档更新、打包、推送与 Release |

**关键决策及理由**

- **不维护静态对照表**：用户明确反对逐软件登记；应用名取 Windows 开始菜单应用目录本地化名（系统自己在开始菜单 / 音量合成器用的名字），读不到再退 exe 版本信息 → 宿主 → 映像名。
- **身份统一为真实进程名**：检测列表显示、加入名单、播放过滤都用同一身份；SMTC AUMID 通过「已学映射 → 系统应用目录 AppID / 名称 / exe 路径 / 快捷方式目标 → 窗口 / 进程 AUMID → 唯一在出声应用 / 同名音频会话应用」解析，解析不到真实进程的幽灵会话不单列。
- **检测列表口径**：只列「正在出声 / 本次运行发过声 / 有系统媒体会话」的应用，避免把只有空闲音频会话的非播放器（WorkBuddy 等）误当播放器；Steam / 腾讯视频空闲未播放时暂不列，播放后出现并在本次运行内保留。
- **兜底范围**：腾讯视频、Steam 这类不报 SMTC 的应用按系统接口只能提供「正在播放 + 应用名」；进度 / 上一首 / 暂停 / 下一首无通用接口，保持置灰（2026-12-28 用户确认保持现状，不做 UI 自动化 / 系统媒体键等不可靠方案）。
- **忽略态继续兜底**：被白名单 / 黑名单挡下的 SMTC 会话不再阻断 WASAPI 兜底；兜底显示期间不被其它被过滤会话的空态擦掉；只认真实在出声（Active + peak ≥ 0.003），助手归一到宿主（`steamwebhelper.exe → steam.exe`）。
- **容器 / 助手归并**：`msedgewebview2.exe` 等运行时归并到宿主，不单列、不随机挑同名进程取名。

**验证与验收**

- `-Task test`：**923 passed / 0 failed / 1 ignored**；`-Task clippy`：0 警告。
- 多轮真机验收（2026-12-28）：腾讯视频 / Steam 兜底条、网易云中文名、汽水 / LX Music 去重并白名单生效、`msedgewebview2` 不单列、WorkBuddy 等空闲非播放器不列入；最后一项进度 / 播控限制由用户确认保持现状；用户回复「没问题」。

### 1.1.1 本轮未发布改动（2026-12-28 开始，待验收）

**问题 2：暂停不换台（第 1 组，已完成，`fc9a484`）**

- 显示模型从「每轮盲从 `GetCurrentSession()`」改为**显示锁定**：正常会话读通属性后钉住 `display_session`，暂停后系统当前会话漂移（或变空）不再换台 / 清空；播控命令与热键继续打向锁定的会话。
- 只有另一个普通 SMTC 会话**新开始播放**才切过去；暂停那一刻已经在播放的其它普通会话记入 `suppressed_playing`，继续响也不抢焦点（B 方案，用户 2026-12-28 确认），停过再播才算新事件。
- 当前显示会话退出 / 被过滤 / 消失时才回退到其它正常会话或清空；黑名单 / 白名单过滤语义不变。
- 正常播放路径仍**不枚举** `GetSessions()`；暂停态按 1s 闸复核（`scan_gate(filtered, displayed_paused)`），并即时检查系统当前会话是否有新开始播放的会话；`ScanDecision::Release` / `apply_release` 已删除，无正常会话时由 `clear_display_snapshot` 统一清空并记住歌词钟。

**问题 1：正在播放优先（第 2 组，已完成）**

- 显示着暂停 / 停止的正常 SMTC 会话时，`tick` 同样按 2s 闸探测 WASAPI 兜底：唯一在出声且名单放行的应用显示兜底条「正在播放 + 应用名」，暂停的 SMTC 快照不再覆盖它（发布点提前 return）。
- SMTC 恢复播放后立即切回完整信息（兜底让位）；兜底应用停止出声后回到之前暂停的 SMTC 会话（`return_to_smtc=true`，不发 `SessionCleared`，由同一轮重新发布暂停快照），没有暂停会话才回图标态；兜底接管前先记住暂停会话的歌词钟。
- 两个同时在响时完整的 SMTC 播放器优先于兜底条（**已被第 6 组按用户要求删除**）；B 方案同样适用于兜底：暂停时刻已在出声的兜底应用记入 `fallback_hold`，继续响不抢焦点，停止出声后再出声才算新事件；SMTC 恢复 / 切换会话 / 进入忽略态 / 清空显示时清掉 `fallback_hold`。（本组其余描述为当时历史记录，2 秒闸等已被后续组更新。）
- 测试：`-Task test` **926 passed / 0 failed / 1 ignored**；`-Task clippy` 0 警告（新增显示锁定真值表、抑制集合生命周期、暂停 SMTC 让位兜底与返回、兜底抑制生命周期、接线锁等测试）。
- 文档：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、本文件已同步。

**验收修复：兜底误接管与新播放不切换（第 3 组，已完成，待重新验收）**

用户真机验收反馈：① 同时播放汽水音乐 / 网易云并暂停网易云，几秒后切到汽水且没有歌名 / 歌词 / 封面 / 进度、播控不可点；同时播放腾讯视频 / 网易云并暂停网易云，也会几秒后切到腾讯视频。② 网易云在播时直接开始播放汽水，小组件停留在网易云。

根因与修复：

- **暂停时 WASAPI 兜底把有 SMTC 会话的应用（汽水）当成兜底条**：暂停的正常 SMTC 会话也会探兜底，汽水正在出声 → `poll_fallback` 误接管显示成没有元数据 / 播控的极简条。现在 `PollState::smtc_images` 由 1s 全会话复核刷新（非 ignored 候选的进程映像名，小写），`poll_fallback` 排除这些应用——有完整 SMTC 快照的应用绝不走兜底。
- **暂停抑制集合在多个应用同时出声时失效**：原 `begin_pause_hold` 用 `unique_active_app()` 只取「唯一在出声」应用；暂停瞬间网易云尾音 + 腾讯视频同时在响 → 唯一应用为 None → `fallback_hold=None` → 2s 后腾讯视频被当成新出声抢焦点。现在 `wasapi::audible_apps()` + `summarize_audible()` 返回全部在出声应用映像名，`fallback_hold` 改为集合；每次 2s 探测按当前全部在出声映像名 `retain`，停止出声的应用移除、之后再出声才算新事件。
- **正在播放时无法感知另一个播放器新开始播放**：旧实现只在暂停 / 过滤时枚举 `GetSessions()`，正在播放时只看 `GetCurrentSession()`；Windows 不会因汽水开始播放而可靠切当前会话 → 一直停在网易云。现在主循环**所有状态**都按 1s 闸（`session_scan_due(last_scan, now)`）调用 `rescan_sessions`；`known_playing` 保存上一次复核时正在播放的普通会话 AUMID 作为基线，`scan_decision` 只要发现不在旧基线里的新在播普通会话（且不是显示自己）就切过去——正在播放时也切换；暂停前已在播的已在基线里，继续响不抢焦点（B 方案），停过再播重新算新事件。删除 `scan_gate` 与 `follow_new_playing*`（不再依赖 `GetCurrentSession()` 猜新播放），`suppressed_at_pause` / `prune_suppressed` 由 `playing_normal_aumids` 基线取代。
- 测试：`-Task test` **928 passed / 0 failed / 1 ignored**（929 个，1 个 lrclib 联网 ignored）；`-Task clippy` 0 警告（新增 / 改写：基线新播放真值表、兜底排除有 SMTC 会话应用、`fallback_hold` 全量在出声集合与移除、`summarize_audible`、1s 全面复核接线锁等）。
- 文档：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、本文件已同步。

**所有播放器逻辑一致（第 4 组，已完成，待重新验收）**

用户提问：腾讯视频 / Steam 的逻辑是否与网易云 / 汽水不一致，所有播放器应一视同仁，非必要的不一致全部改为一致。

排查结论与修复：

- **不一致 1（已修复）：兜底应用要求「唯一在出声」，SMTC 支持多个同时播放**。原来 `poll_fallback` 用 `unique_active_app()`：腾讯视频和 Steam 同时在响 → 返回 None → 兜底整体消失；当前兜底播放中另一个兜底应用开始出声 → 也因变成「多个」而清空；两个兜底应用已经在响时锁定逻辑完全缺失。现在 `wasapi::audible_apps()` 返回全部在出声应用，`fallback_candidates` 统一小写去重 + 名单过滤 + 排除有 SMTC 会话的应用；`PollState::known_audible` 作为「已在出声」基线，决策规则与 SMTC 一致：当前兜底仍在出声时只切到新开始出声的（已在出声的不抢焦点），当前兜底停止出声时切到其余在出声的第一个，否则结束兜底（回到暂停 SMTC / 图标态）。删除只服务旧逻辑的 `wasapi::summarize_audible`。
- **不一致 2（已修复）：暂停抑制集合会被别的兜底接管清掉**。原来 `poll_fallback` 显示新兜底应用时 `fallback_hold.clear()`，导致暂停 SMTC 时已在出声的兜底应用在另一个兜底应用停止后又能抢焦点（违反 B 方案）。现在 hold 在暂停期间持续有效（显示别的兜底应用也不清），只有 SMTC 恢复 / 切换会话 / 进入忽略态 / 清空显示才清；2s 探测只按「仍出声」`retain`，旧应用停止后再出声才算新事件。
- **保留的差异（第 4 组当时结论；其中 1、2 已在第 5 组改为一致，第 3 点「两个同时在响时完整 SMTC 播放器优先」已在第 6 组删除）**：腾讯视频 / Steam 不向系统上报 SMTC，只能通过 WASAPI 每 2 秒探测（SMTC 1 秒），没有歌名 / 封面 / 进度 / 播控，也读不到「暂停」状态（停止出声后不能停在暂停画面，只能切到其它在出声兜底或回暂停 SMTC / 图标态）；两个同时在响时完整 SMTC 播放器优先于兜底条（用户此前已确认，兜底条无元数据与播控）；名单过滤按可用身份（SMTC 用进程名 + AUMID，兜底用进程映像名）但语义一致。
- 测试：`-Task test` **930 passed / 0 failed / 1 ignored**（931 个，1 个 lrclib 联网 ignored）；`-Task clippy` 0 警告（新增多兜底锁定 / 新出声切换 / 消失切换、暂停抑制跨接管保持、候选去重过滤、接线锁等测试）。
- 文档：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、本文件已同步。

**兜底探测 1 秒与暂停粘性（第 5 组，已完成，待重新验收）**

用户裁决（第 5 组当时结论；其中「只保留完整 SMTC 优先」已被第 6 组撤销）：第 4 组列出的保留差异中，只保留「两个同时在响时完整 SMTC 播放器优先于兜底条」；① 2 秒探测 → 改为一致（1 秒）；② 兜底停止出声后停在刚停止的兜底条（与 SMTC 暂停粘性一致）。问答确认：界面仍保持兜底条（不加 UI 自动化 / 模拟媒体键），停止后显示暂停态（无歌名 / 封面 / 进度），重新出声恢复，进程退出 / 音频会话消失才清除；期间已在播的不抢、新开始播放的才切换。

实现：

- **1 秒探测**：`limits::MEDIA_FALLBACK_POLL_MS` 2_000 → 1_000，与 SMTC 全会话复核同节奏。
- **会话仍在判断**：`wasapi::audio_probe()` 一次枚举返回 `AudioProbe { audible, present }`（`present` = 非 Expired 的音频会话应用，包含 Active 低峰值与 Inactive），替代 `audible_apps()`。
- **新增 `PlaybackState::FallbackPaused`**：停止出声但 `present` 仍包含 → 广播「已暂停 + 应用名」兜底条（无元数据 / 进度 / 播控，按钮仍置灰，点封面仍可唤窗），重新出声恢复 `Fallback`；进程退出 / 会话消失才清除：有其它可显示的在出声兜底就切到它（同 SMTC 显示会话消失），否则结束兜底回暂停 SMTC（不发 `SessionCleared`）或图标态。暂停粘性同样遵守 B 方案：暂停期间已在出声的其它兜底不抢，只有停过再出声才算新事件。`FallbackShown` 增加 `playing` 标记；新增 `pause_fallback` / `resume_fallback`；UI `widget_labels` / `painter` / `app` / `i18n` 增加 `state.paused`（已暂停 / Paused）与紧凑态 / 拦截 / 无歌词换歌语义。
- 文档：`README.md`、`docs/PRD.md`（状态机 / 状态表 / P1-08 同步）、`docs/ARCHITECTURE.md`（WASAPI 实现、A7、枚举）、本文件已同步。
- 测试：`-Task test` **933 passed / 0 failed / 1 ignored**（934 个，1 个 lrclib 联网 ignored）；`-Task clippy` 0 警告（新增兜底暂停 / 恢复 / 会话消失清除、暂停态抗已出声抢占、暂停态让位、UI 暂停标签与紧凑态 / 拦截接线等测试）。

**第 6 组验收修复：删除 SMTC 优先，跨类型完全对称（已完成，待重新验收）**

用户验收反馈：第 5 点失败——腾讯视频暂停态（兜底暂停）下开始播网易云能切到网易云；再点播放腾讯视频却不能回到腾讯视频。用户判断是最后保留的差异「两个同时在响时完整 SMTC 播放器优先于兜底条」导致，决定删除该差异，要求所有播放器逻辑完全一致。

根因：

- 旧逻辑只在 SMTC 处于暂停时才调用 `poll_fallback`；网易云开始播放后 SMTC 是 `Playing`，兜底探测根本不跑，腾讯重新出声发现不了。
- SMTC 正常发布点会无条件 `self.fallback.take()` 清掉兜底（SMTC 优先）；`tick_ignored` 在 SMTC 恢复正常时也强清兜底。
- `rescan_sessions` / `decide_scan` 只把 `display_session` 当显示对象，不感知当前实际显示的是兜底条，导致兜底显示期间仍把已在播 / 已暂停的 SMTC 会话当显示对象，无法按「新开始播放才切换」对称处理。

修复：

- **`ScanDecision::KeepFallback`**：`decide_scan` 在 `self.fallback.is_some()` 时，只对满足 `!ignored && playing && aumid 非空 && !known_playing.contains(aumid)` 的新开始播放普通 SMTC 候选返回 `Switch(i)`，否则 `KeepFallback`；`rescan_sessions` 走 `KeepFallback` 时调用 `refresh_underlying_smtc` 静默刷新句柄 / 属性，显示会话消失则清空底层 SMTC 状态但不发 `SessionCleared`。
- **删除 SMTC 优先**：`switch_display_session` 仅在新开始播放的 SMTC 切换时 `self.fallback.take()` 清兜底并记日志；`tick` 正常发布点删除无条件清兜底块，`tick_ignored` 不再清兜底；`poll_fallback` 由「无 SMTC / 忽略态 / SMTC 暂停」改为**所有状态每 1 秒调用**（props 失败分支 `smtc_displayed=false`，正常路径在发布快照前 `smtc_displayed=true`），兜底显示期间发布点守卫 `if self.fallback.is_some() { return; }`，SMTC 快照不得覆盖兜底。
- **SMTC 显示时只接受新出声兜底**：`smtc_displayed=true` 且无兜底时，仅接受不在旧 `known_audible` 基线且不在 `fallback_hold` 的候选；首次探测（`last_fallback_probe=None`）且 SMTC 正在播放时只建基线不抢；`smtc_displayed=false`（忽略态 / 无会话）取第一个可显示候选。
- **排除集合统一**：新增 `PollState::fallback_exclusions()`（`smtc_images` + 当前正常 SMTC 显示应用映像名），`poll_fallback` 与 `begin_pause_hold` 共用；`tick` 读通属性后即时把当前 SMTC 映像名小写插入 `smtc_images`，降低 1 秒复核间隔内的误接管竞态。
- **测试**：`-Task test` **936 passed / 0 failed / 1 ignored**（937 个，1 个 lrclib 联网 ignored）。新增：`paused_fallback_yields_to_new_smtc_playback_and_resumes_when_it_plays_again`（锁定第 5 点：兜底暂停时新播 SMTC 切换、清兜底后重新出声的兜底可被 `poll_fallback(true)` 接管、两者同在响时锁定不切）、`smtc_playing_accepts_only_newly_audible_fallback`（SMTC 播放中首探基线 / 已在出声不抢 / 新出声接管）、`fallback_displayed_ignores_already_playing_smtc_and_switches_on_new_playback`（兜底显示时已在播 / 已暂停 SMTC 不抢、新播放才切）；同步更新接线锁（`refresh_underlying_smtc` 调用、`fallback_exclusions`、发布点守卫等）。
- **检查**：`-Task clippy` 0 警告；`-Task build` 通过。
- **文档**：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、本文件已删除「唯一保留差异 / 同步在响 SMTC 优先」表述，改为所有播放器逻辑完全一致，仅剩兜底条的界面 / 系统接口能力差异（无元数据与播控）。

**待用户验收**：六组均已本地提交；验收通过（回复「没问题」）后再按用户安排做收尾（版本号、CHANGELOG、全量回归、打包 / tag / Release 等）。

### 1.2 历史版本（详见 CHANGELOG.md 与 GitHub Releases）

| 版本 | 日期 | 要点 |
| --- | --- | --- |
| v2.6.1 | 2026-12-16 | 无 AUMID 会话灰态行；设置页滑块统一标准（`6d98814` / `534b1ef`）。 |
| v2.6.0 | 2026-12-15 | 托盘单击 / 双击与小组件双击三档点击设置；作者统一为「毅One」；设置页从 D2D 原生尝试整体回退到 WebView2 并消除白闪、精简启动参数。提交 `d9ad33a` / `a93dd5b` / `e47ce4f` / `28e2ef3` / `ac5c2b9`。 |
| v2.5.1 | 2026-12-15 | 静默更新 NSIS `taskkill` 改 `nsExec::Exec`，不再弹控制台（`d4fa865`）。 |
| v2.5.0 | 2026-12-15 | 发布文件名带 `x64`、便携版改 zip 三文件、更新器只认新资产名（`77cbca3` / `d114b49`）。 |
| v2.4.0 及更早 | — | 窗口拖边缩放、缓存占用合并、长歌词滚动固定开启、步进默认 5%、播控三键悬停等；详见 CHANGELOG 与 GitHub Releases。本地历史包全部保留在 `dist\历史版本\`。 |

仍在生效的历史决策：不迁移 Tauri 2；不做「隐藏设置窗口 + `TrySuspend`」复用；设置页不恢复 D2D 原生窗；静默更新必须用 `nsExec::Exec`；设置页首帧用 `WM_ERASEBKGND` 涂底色而不是延迟显示。理由见 §2.3 与 CHANGELOG。

### 1.3 发布资产（v2.7.0）

- 本地发布包（`dist\`，文件名带中文前缀；上传 GitHub 后中文前缀被过滤属正常）：
  - 本地 `曲栏Barline-v2.7.0-x64-setup.exe`：654,406 字节；SHA-256 `88F55878679E6543F74C3AF89505AF3E899B3F026FCAD39BEF76B40353751BE4` → GitHub 资产名 `Barline-v2.7.0-x64-setup.exe`
  - 本地 `曲栏Barline-v2.7.0-x64-portable.zip`：614,877 字节；SHA-256 `79E3821B1E1D43C1A6303649C3D6FD3C0C53DD14BEF47AD7E56F50EDB77E2132` → GitHub 资产名 `Barline-v2.7.0-x64-portable.zip`（zip 根目录三文件 `barline.exe` 1,474,560 字节、`LICENSE.txt`、`README.txt`）
- 已验证 `barline.exe` 与安装包 `FileVersion` / `ProductVersion` = `2.7.0`；`dist\` 根目录只留 v2.7.0 两个包，v2.6.1 两个包已移入 `dist\历史版本\`，历史包全部保留。
- 发布：2026-12-28，`https://github.com/Yi-One1/Barline/releases/tag/v2.7.0`（Latest；title「曲栏 Barline v2.7.0」；tag `v2.7.0` 指向 `4fe51be`，annotated，已 push）。
- GitHub 最终资产名（中文前缀被 GitHub 过滤，属正常；size 与 digest 已用 `gh release view` 核对，与本地 SHA-256 一致）：
  - `Barline-v2.7.0-x64-setup.exe`：654,406 字节；digest `sha256:88f55878679e6543f74c3af89505af3e899b3f026fcad39bef76b40353751be4`（本地 `曲栏Barline-v2.7.0-x64-setup.exe`）
  - `Barline-v2.7.0-x64-portable.zip`：614,877 字节；digest `sha256:79e3821b1e1d43c1a6303649c3d6fd3c0c53dd14bef47ad7e56f50edb77e2132`（本地 `曲栏Barline-v2.7.0-x64-portable.zip`）
- Release notes 直接写在 Release 页面（未生成文件）。
- 清理：2026-12-28 清理清单已给用户，等待确认（当前 0 删除；`target\` 约 5.71 GB 构建缓存、`dist\` 0.09 GB 当前版与 `dist\历史版本\` 全部保留）。

### 1.4 历史发布资产

v2.6.1 及更早的资产与 SHA-256 记录见 GitHub Releases 对应页面与 CHANGELOG；本地历史包全部保留在 `dist\历史版本\`。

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
4. **SMTC 轮询**：快 500ms / 中 1000ms / 慢 2000ms；主通道是事件，回调只置脏位，60ms 下限 forced 全量读。禁止改回全量轮询。
5. **位置锚点 `position_at`**：本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不退回陈旧 `timeline_at`。
6. **歌词钟连续性**：`timeline_at` 只表示「`parts.position_ms` 是什么时候采到的」；写位置必同写时刻、不写位置不许刷时刻；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）。
7. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；目录顺序 = `lyrics.dirs` 数组顺序；`locate::search_dirs` 严格按序，不隐式追加；落盘只认 `kind = download`。
8. **媒体筛选**：判定三级回退「缓存 → 运行时真实进程名 → AUMID 末段」（**无静态对照表**，2026-12-28 已删除 `player_map.rs`）；枚举只许「进入分区」+「手点刷新」；`media.mode = Blacklist | Whitelist`，黑名单空表放行全部、白名单空表一个都不接管；空 AUMID 会话在枚举列表显示为一行合并的灰态行（`playable=false`）；检测列表 = 所有活动播放设备音频会话（只收正在出声 / 本次运行发过声的应用）∪ 系统媒体会话，按真实进程去重为一软件一行（嵌入式运行时 / 助手进程归并宿主不单列，幽灵会话不单列），应用名取 Windows 开始菜单应用目录本地化名 → exe 版本信息 → 宿主 → 映像名；忽略态（当前 SMTC 会话被筛选挡下）也必须每 1s 继续探 WASAPI 兜底，兜底显示期间不得被被过滤会话的空态擦掉；**显示锁定**（2026-12-28 问题 2）：正常会话读通属性后钉住 `display_session`，暂停不因 `GetCurrentSession()` 漂移换台，只有普通会话**新开始播放**（上一次 1s 全会话复核时在播的普通会话记入 `known_playing` 基线，暂停前已在播的继续响不算；停过再播重新算新事件）或当前会话消失 / 被过滤才切换；每 1 秒做一次全会话复核（`GetSessions()`，正在播放 / 暂停 / 过滤态都跑，旧「正在播放不枚举」红线取消）以及时发现新开始播放的播放器。WASAPI 兜底排除有正常 SMTC 会话的应用（`smtc_images`），暂停抑制集合记录暂停那一刻**全部**在出声的兜底应用（`fallback_hold` 集合，暂停期间持续有效，不因别的兜底接管清除），停止出声后移除、之后再出声才算新事件；兜底与 SMTC 完全对称：所有状态每 1 秒探测，`known_audible` / `known_playing` 基线只让**新开始出声 / 新开始播放**的播放器切换（已在响 / 已暂停的不抢；兜底显示期间只有新开始播放的普通 SMTC 会话才 `Switch`，否则 `KeepFallback` 并静默刷新底层会话），SMTC 快照不得覆盖兜底；兜底当前应用停止出声但音频会话仍在时停在 `FallbackPaused`「已暂停 + 应用名」暂停态，重新出声恢复；只有进程退出 / 音频会话消失才切到其它在出声兜底，否则回暂停 SMTC / 图标态。探测 1s 与 SMTC 同节奏，不再要求「唯一在出声」；无「同时在响时 SMTC 优先」规则（第 6 组已删除），仅剩兜底条无元数据 / 播控的系统接口能力差异。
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

## 3. 未完成待办

### 3.1 本版收尾（v2.7.0，已完成）

- [x] 用户验收：2026-12-28 回复「没问题」（运行时识别、检测列表、腾讯视频 / Steam 兜底；进度 / 播控按设计置灰已确认）。
- [x] 升 MINOR `2.7.0`：`Cargo.toml` / `Cargo.lock` / `assets/barline.rc`（FILEVERSION / PRODUCTVERSION 与字符串）/ `installer/barline.nsi` 四处同步，版本一致性测试通过。
- [x] 全量 `-Task test` + `-Task clippy`：**923 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 文档同步：`progress.md` / `README.md` / `CHANGELOG.md` / `docs/PRD.md` / `docs/ARCHITECTURE.md` / `docs/DATA-STORAGE.md` / `docs/UI-ACCEPTANCE.md`；`docs/DESIGN-SYSTEMS.md` / `PROJECT-DESIGN.md` 已检查、无需修改。
- [x] 仓库体检与推送 `main`：敏感扫描（本地路径 / 用户名 / Token / 凭据字样）无命中；全部 Markdown 本地相对链接 0 失效；`.workbuddy/` / `AGENTS.md` / `dist/` / `target/` 均未入库；release commit `4fe51be` 已推送。
- [x] `-Task package` 出包（`Compress-Archive` 模块签名校验失败时 build.ps1 自动退回 .NET `ZipFile` 成功）、v2.6.1 两个包移入 `dist\历史版本\`、v2.7.0 两个包留在 `dist\`。
- [x] annotated tag `v2.7.0`（指向 `4fe51be`）→ push tag → 发布 GitHub Release「曲栏 Barline v2.7.0」并上传两个资产，digest / size 与本地一致。
- [x] 清理文件：2026-12-28 用户确认「确认删除」后，删除 `%TEMP%\barline_service_*` 共 31 个本项目测试临时目录（约 0.0038 MB），复核剩余 0 个；项目根目录无散落临时文件；`target\` 构建缓存、`dist\` 当前版与 `dist\历史版本\` 全部保留。
- [x] 发布信息与清理结果已回填 1.3 与本清单。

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

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据、封面单击立即派发、Electron 托盘消息常量、字体令牌/字号梯度/胶囊光学居中/小组件对齐、页头与控件几何、四档 DPI 排版。
- v2.4.0 追加：拖边热区到 `HT*` 映射、`windowResizeStart` 源码锁、按钮 `nowrap` 契约、缓存占用行只有「清空」、长歌词滚动设置消失且旧字段被忽略、步进默认 5%、三键 hover 缩放的进入/退出/切换/停表真值表。
- v2.5.0 追加：打包名与便携 zip 三文件契约（NSIS `${ARCH}`、`build.ps1` 的 `/DARCH=x64`、setup/zip 名、解压回读条目）、更新器新资产名、旧资产名 URL 必须拒绝。
- v2.5.1 追加：`installer_script_contract` 锁定安装 / 卸载的 `taskkill` 必须走 `nsExec::Exec`，并拒绝 `ExecWait` 写法。
- v2.6.0 追加：托盘 / 小组件三档点击的默认值与旧配置迁移（`click_actions_are_persisted_and_legacy_values_are_accepted`、`general_defaults_are_tray_single_off_and_double_open_app`）、设置页底色常量（浅 `#F3F3F3` / 深 `#202020`）、版本元数据四处同步（`release_version_metadata_is_in_sync`：`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi`）。
- v2.6.1 追加：`unknown_aumid_sessions_collapse_into_one_unplayable_row`（空 AUMID 会话合并一行、顺序保留、`playable=false` / `process=""` / `display_name="未知播放器"`，正常会话仍可加入）；`sliders_follow_unified_win11_standard`（滑轨 120×20、间距 6px、数值列 44px 右对齐 14/20 常规文字色 tabular-nums、控件块 170px、两条透明度滑条同规格、拖动不发命令）。
- v2.7.0 追加：`shellapps` 系统应用目录纯逻辑（AUMID / exe 名 / 路径 / 显示名匹配、快捷方式目标、已知文件夹 AppID、GUID 解析）；`appname` 显示名优先级（系统名 → 版本信息 → 宿主 → 映像名）、容器宿主优先级；`detected_apps_tests`（音频行归并助手、SMTC 行跳过幽灵与容器、双源按进程合并、空闲非播放器不列出）；`smtc_identity_tests`（无表解析、唯一出声 / 显示名桥接、快捷方式目标解析、忽略态兜底接线锁）；真机一次性验证确认白名单 `tmpthumb.exe` 时忽略态发出 Fallback `NowPlaying`（process=`tmpthumb.exe`），检测列表 6 行无重复。
- 当前基线 **923 passed / 0 failed / 1 ignored**，clippy 0 警告。
- 渲染像素、真实热键、卡顿体感必须用户真机看；截图需先征得同意。
- 每组交付前自己跑 `-Task test` / `-Task clippy` 并读汇总，不信自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时正常跳过。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。
- `cargo fmt --check` 在仓库基线上有大量既存格式差异，不能直接全局 `cargo fmt`；当前质量门禁是 test + clippy。
- 验收记录见 `docs/UI-ACCEPTANCE.md` 第九节（v2.6.1 由用户 2026-12-16 口头确认「没问题」；v2.7.0 于 2026-12-28 多轮验收后确认「没问题」）。

## 5. 诊断与踩坑

- **日志是追加写**：验收时别用「第 2 行」当判据，用最后一条 `构建：`。
- **日志位置**：默认 `<exe 同级>\data\barline.log`；用户改过数据目录就跟着走；先读日志里的 `构建：… 配置根=… 日志=…`。
- **配置根**：默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。
- **旧配置**：迁移后旧文件改名 `config.json.migrated-<时间戳>.bak`，保留作回滚，不自动删。
- **构建**：PowerShell 7 跑 `build.ps1`；若报 `NativeCommandError`，手工注入 MSVC 环境。
- **构建中断**：关机 / 强杀可能留下损坏 PDB（`LNK1285`）；删掉报错指向的 `target\release\build\barline\...\out\*.pdb` 再编译。
- **打包模块签名失败**：本机便携 PowerShell 7 的 `Microsoft.PowerShell.Archive` 模块可能因签名校验无法加载导致 `Compress-Archive` / `Expand-Archive` 报错；`build.ps1` 已自动退回 .NET `ZipFile`（输出与根目录三文件校验不变）。
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.ps1` 预览启动器用 UTF-8 BOM + CRLF；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览启动器**：先 `Stop-Process -Name barline -Force` 等互斥体释放，再 `-Task build`；日志按 `<exe 同级>\data\barline.log` 找，先给尾部 20 行，之后每 250ms 增量读。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。
- **拖边无反应**：先确认页面根元素是否带 `window-maximized`（最大化时热区被隐藏）；再确认 `.win-resize` 是否被其它 fixed 元素盖住；正常路径是页面发 `windowResizeStart:left` 等，Rust `begin_resize()` 发 `WM_NCLBUTTONDOWN`。
- **未知播放器识别**：失败时日志 `会话音量：没有匹配的音频会话（…候选=[进程名(pid,peak=…,aumid=…)]）`。LX Music 案例：AUMID `cn.toside.music.desktop`、进程 `lx-music-desktop.exe`、窗口无 AUMID、进程 AUMID 接口返回无身份；身份优先经开始菜单快捷方式 AppID → 目标 exe 关联，兜底为「唯一出声」；显示名来自 `media/shellapps.rs` 开始菜单本地化名（LX Music）与 `media/appname.rs` 运行时解析，无静态表。汽水音乐 AUMID 为显示名「汽水音乐」，通过系统应用名与音频会话应用显示名匹配 / 唯一出声关联到 `sodamusic.exe`。
- **托盘唤醒**：日志看 `点击封面 → 激活结果=… 耗时=…ms`。成功应为 `tray-message`、`uID=3`、约 20ms；若 `tray-message` 超时，先核对 `uID` 是否现场探测到、主窗口是否真的从隐藏变可见；**不要**改回写死 2 或点托盘图标。

## 6. 文档地图

- **现行文档（与当前实现同步）**：`README.md`、`CHANGELOG.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、本文件、`PROJECT-DESIGN.md`。
- **设计选型**：`docs/DESIGN-SYSTEMS.md` 只回答“该用哪套设计系统”，具体值以对应官方文档为准；本项目已登记的选型与例外见 `PROJECT-DESIGN.md`。
- **2026-12-28 文档检查（v2.7.0）**：`README.md` 已按 GitHub 主流结构（徽章 / 截图 / 下载 / 功能 / 系统要求 / 安装升级 / 使用 / 构建 / 目录 / FAQ / 贡献 / 文档 / 致谢 / 许可）核对并更新版本号与资产名；`CHANGELOG.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、`docs/UI-ACCEPTANCE.md` 已同步 v2.7.0 能力与验收；`docs/DESIGN-SYSTEMS.md`、`PROJECT-DESIGN.md` 未受本版影响，已检查、无需修改；`assets/screenshots/` 两张 README 截图未变，沿用 2026-12-15 检查结论（只含程序界面与示例歌曲信息）；`docs/M1–M4-REPORT.md` 与 `QA-M*-REPORT.md` 按历史归档保留、不改写。现行文档已扫描本地绝对路径 / 用户名 / Token，无命中。
- **验收记录**：`docs/UI-ACCEPTANCE.md`，v2.4.0 六项于 2026-12-15 验收通过；v2.6.0 与 v2.6.1 由用户口头确认「没问题」（2026-12-15 / 2026-12-16）；v2.7.0 于 2026-12-28 多轮验收后由用户确认「没问题」，未另立验收单。
- **历史归档（只作追溯，不与现行实现同步）**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid`。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -8` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：版本 → 全量测试 → 文档 → 仓库体检/推送 → 打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\`、不擅自清理；提交、出包、发布由主理人执行。