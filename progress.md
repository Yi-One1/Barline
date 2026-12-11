# 曲栏 Barline — 交接文档（progress.md）

> **用途**：新开对话 / 接手者的唯一入口。只读这一份即可恢复上下文；细节再查 `docs/`（PRD / ARCHITECTURE / 历史报告）。
> **最后更新**：2026-12-11 · 当前 **v1.23.0**（v2.0.0 进行中：G1–G4 已完成）· 测试 **837 个（836 passed + 1 ignored）** · `clippy -D warnings` 0 警告。

---

## 0. 项目速览

Windows 任务栏「媒体小组件」：**Rust + Direct2D 逐像素透明窗口**，内嵌任务栏条带（贴托盘区左侧 8px），通过 **SMTC** 读取/控制媒体会话，含封面 / 播控三键 / 进度条 / 音量 HUD / 逐字卡拉OK歌词 / 壁纸自适应对比度 / 共用一套自绘右键菜单（小组件 + 托盘）/ 全局快捷键 / WebView2 设置页。

| 项 | 值 |
|---|---|
| 栈 | Rust stable (MSVC，当前 1.100.1) + `windows` 0.62.2 + Direct2D / DWM / SMTC + WebView2 |
| 仓库 | 远端 `git@github.com:Yi-One1/Barline.git` · 分支 **main** |
| 当前版本 | **v1.23.0**（`Cargo.toml` + `Cargo.lock` + `assets/barline.rc`（6 处版本字段）+ `installer/barline.nsi`（3 处），必须同步） |
| 质量 | 测试 **837 个**（836 passed + 1 ignored 联网用例）· `clippy -D warnings` 0 警告 · release exe ≈ 1.29 MB |
| 构建 | `pwsh -NoProfile -File scripts\build.ps1 -Task check\|clippy\|test\|build\|package`（**禁止裸 cargo**） |
| 自测 | 根目录 `1. 一键启动预览.bat`（增量构建 + release 预览 + 实时日志；关闭 cmd 即退出） |
| 打包 | `-Task package` → 仅 `target\nsis\曲栏Barline_v<版本>_setup.exe`（**不再生成 `.sha256`**）；便携版由 `target\release\barline.exe` 改名复制；发布包放 `dist\` |
| 版本策略 | **严格 SemVer 2.0.0**：不兼容 → MAJOR；向下兼容的新能力 / 新开关 / 新配置字段 → MINOR；问题修正 → PATCH |
| 节奏 | 一次一组 → 全绿测试 → 单提交 → **用户真人验收** → 更新文档 → 下一组；收尾统一升版本、出包、发 Release |

---

## 1. 已完成事项

### 1.0 v2.0.0 进行中（绿色化 + 歌词目录重构）

> 用户 2026-12-11 提出 4 项，拆成 5 组顺序推进；**版本号在全部收尾时统一升 v2.0.0**（配置格式与存储布局不兼容），中间各组只做单提交、不单独发版。

| 组 | 内容 | 状态 |
| --- | --- | --- |
| G1 | 日志从第一条起直接写 `<数据目录>\barline.log`，配置根不再产生日志残片；`log::relocate` 改为「目标已存在则追加合并」（修掉 v1.x 每次启动往 C 盘追加十几行、永不搬迁的老 bug） | ✅ 已完成待验收 |
| G2 | 配置根改到 `<exe 同级>\config.json`（不可写回退 `%LOCALAPPDATA%\Barline`），老配置静默迁移 + 卸载时与 data 一起问保留 | ✅ 已完成待验收 |
| G3 | 更新包改到 `<exe 同级>\temp\barline-update-<版本>\`，启动期清理旧目录 + 安装器尽力删 | ✅ 已完成待验收 |
| G4 | 歌词目录分两类（`local` 只读 / `download` 唯一落盘），配置结构升级 + 老数据迁移 + 列表 UI | ✅ 已完成待验收 |
| G5 | 列表拖拽排序（Pointer Events + `setPointerCapture`，参考 PointHub），顺序 = 搜索优先级 | ⏳ 待办 |

### 1.1 当前版本 v1.23.0（G1–G4，全部验收）

| 组 | 内容 | 提交 |
| --- | --- | --- |
| G1 | 文档同步：修正旧测试数、Rust 工具链说明；清理设置页两处已删功能的旧文案（「小组件显示」与「手动输入进程名」） | `f1faf3e` |
| G2 | 开机自启动默认改为开启（只对新配置生效，老配置原值保留）；启动期把 Run 项与配置对齐，预览构建跳过（2 条自启契约测试） | `af8927f` |
| G3 | 设置「通用 → 关闭窗口时」两档（隐藏到托盘 / 退出程序）；从隐藏切到退出先弹应用内二次确认；× / Esc / Alt+F4 统一分流；Esc 先关确认框、录制快捷键时只退录制（4 条契约测试） | `e40447b` |
| G4 | 小组件右键卡鼠标约 0.5s：`WH_MOUSE_LL` 从 UI 线程搬到专用钩子线程，带自己的消息循环；卸载用 `WM_QUIT` + `join`，先建队列再登记线程 id；菜单期间仍摘钩子、`menu_open` 时禁止重挂（1 条线程归属契约测试 + 原菜单测试补断言） | `15494f4` |

- **版本判定**：G3 新增「关闭窗口时」开关与配置字段，属于向下兼容的新能力 → **MINOR → v1.23.0**；G4 的 bug 修复随同一版本发布，不再单独切 PATCH。
- **收尾**：811 条测试全绿、`clippy` 0 警告、release 构建成功；`v1.23.0` 安装包 / 便携版已生成并放入 `dist\`，GitHub Release 已发布（§4.3）。
- **验收记录**：G1–G3 均经用户「没问题」确认；G4 的验收步骤覆盖「菜单滑入中移动鼠标、连续右键、托盘对照、滚轮重挂、Esc / ↑↓ / Enter」，用户确认通过。

### 1.2 历史版本（精简）

| 版本 | 主题 |
|---|---|
| v1.0.0 | M1–M5：骨架 → 小组件 → 歌词引擎 → 托盘/快捷键/在线歌词 → 设置页 → 打包 |
| v1.1.x–v1.3.1 | 菜单设置 / 自启 / 两态背景 / 亮度四道闸 / 快捷键回 `Ctrl+Alt` / lrclib 空 artist 修复 |
| v1.4.x | 在线歌词并发 + 8s 硬截止 + 换歌抢占；SMTC 分层降频 + 事件订阅 + 锚点三规则 |
| v1.5.0–v1.9.0 | 删右上角 × / 全屏遮挡 / 歌词落盘 / 顺序切换 / 媒体黑名单 |
| v1.9.1–v1.13.1 | 黑名单多会话 / 网易云歌词钟归零与连续性 / 双击打开设置 / 白名单 + 切换控件 / 暂停不漂移 |
| v1.14.x–v1.15.0 | 双音符图标同源重做 / 小组件改为任务栏子窗口（`WS_CHILD` + `SetParent`） |
| v1.16.0–v1.17.1 | 设置窗口重做 + 安装版 + 自动更新 / digest 校验 + 桌面快捷方式 / 进程名缓存 |
| v1.18.0 | 设置界面重做：主题色、组标题、SVG 图标、Win11 控件规格、分段控件 |
| v1.19.0 | 16 条问题/需求：命名、版式、快捷键联动、双击三档、数据目录下沉、更新胶囊 |
| v1.20.0 | 小组件 / 托盘右键统一为自绘 Win11 jump list flyout（非模态、同步逐帧动画、不抢捕获） |
| v1.21.0 / v1.21.1 | 设置页改造：品牌名、总开关、三卡合一、页面级恢复默认；仓库改名 `Barline` 元数据补丁 |
| v1.22.0 | 媒体筛选交互修正：白名单空名单 = 不接管；删手动输入；「已在名单内」胶囊；总开关关闭整页压暗 |

> 历史阶段报告（`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/spike-taskbar-child-2026-11-22.md`）是存档，只作追溯，不代表当前实现；`docs/TASKS.md` 文首已标注「历史规划文档（存档）」。

---

## 2. 关键决策

### 2.1 铁律（不可违反）

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；脚本注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版 bump 全部版本位置 + 出包；`dist\` 默认只增不删，**用户明确要求清理时按批准清单执行**。打包文件名必须带中英文名，只出两份：`曲栏Barline_v<版本>_setup.exe`（安装版 / 自动更新资产）与 `曲栏Barline_v<版本>_portable.exe`（便携版）——不再产出无后缀 exe、不再生成 `.sha256`。GitHub 上传后中文前缀会被过滤。
3. **本机安全约束**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表读取用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不截图代替验收（截图须先征得同意）。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE。
5. **验收纪律**：用户真人验收为准，工程师自测只是第一层；不要用「测试通过」代替「行为正确」。
6. **交付即冻结**：发交付报告 = 那一刻的源码快照，报告后不许再改 `src/`；反向验证一律在副本里做。
7. **提交纪律**：**禁用 `git add -A` / `git add --renormalize`**，只显式 add 目标文件。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 2+22+22+2）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；删 × 后原位置留空（`limits::TRAILING_RESERVE = 20.0`），总宽与三键位置不变。
2. **存储**：`platform::data_dir()` 是唯一数据路径入口；**配置根 = `<exe 同级>`**（`platform::config_root()`，不可写回退 `%LOCALAPPDATA%\Barline`），`config.json` / `.tmp` 不随数据目录迁移，删净时豁免；写盘用 tmp + 原子 rename。**日志从第一条起就写数据目录**（`log::initial_path()` = `default_data_dir()/barline.log`），配置根不产生日志；只有自定义数据目录时才由 `log::relocate` 搬一次，目标已存在则**追加合并**（v2.0.0）。
3. **背景体系**：模糊已永久删除；`idle_mode` / `background_mode` 各自 `Translucent | Transparent` + alpha 1..=100；`Theme::apply_bg_config` 是唯一写入口；透明态必须携带 on_light 基色；淡入 120ms / 淡出 200ms。
4. **亮度判定（无 EMA）**：死区 + 连续 2 次确认 + 大幅跳变快速通道 + 反向冷却 2 帧；1px 描边已删除。
5. **歌词链**：内存 LRU → 磁盘缓存 → 本地目录 → 负缓存 → **在线并发**（lrclib 与网易云各起线程，首个命中即返回）。单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；**换歌即抢占**；网络失败最多重试 1 次（3s），超时不重试。缓存键摘平台后缀与首尾装饰，**版本标记（Live / 伴奏 / 翻唱 / 圆括号）一律不摘**；`MIN_PICK_SCORE=60`、时长差 >10s 淘汰；只认带时间轴歌词。
6. **SMTC 轮询**：**禁止改回全量轮询**。分层常量：快 500ms（状态）/ 中 1000ms（时间线）/ 慢 2000ms（元数据 + controls）/ 网易云 `(0,0)`×3 退避 5000ms。主通道是事件：会话级三种 `*Changed` → 回调只置 `AtomicBool` 脏位 → 60ms 下限 forced 全量读。
7. **位置锚点 `position_at`**：三规则（`smtc.rs::anchor_of`）——本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不许退回陈旧 `timeline_at`。
8. **歌词钟连续性**：`timeline_at` 的唯一语义是「`parts.position_ms` 是什么时候采到的」，**写位置必同写时刻、不写位置不许刷时刻**；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）；`Reset` 前先查记忆；`restorable()` 只放行「离开时 Paused」。
9. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；**目录顺序 = `lyrics.dirs` 数组顺序**（v2.0.0，两类混排，G5 可拖动）；落盘唯一收口 `maybe_write_back`，**目标只认 `kind = download` 那一项**（用户目录只读，绝不写入）；落盘名 `歌名 - 歌手.lrc`（保留原始大小写，只新建不覆盖）。
10. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」纯内存；枚举只许「进入分区」+「手点刷新」；`execute()` 入口拦播控且不发假成功；`apply_blacklist` 是唯一写入入口；`media.mode = Blacklist | Whitelist`，**黑名单空表放行全部、白名单空表一个都不接管**（v1.22.0 起）。
11. **快捷键**：`HOTKEYS_VERSION=2`，默认 `Ctrl+Alt+P / ← / → / L / M`（共 5 组，`ToggleWidget` 已删）。
12. **单实例**：互斥体 `Local\Barline.SingleInstance.v1`。
13. **性能口径**：`perf::Span` 埋点保留；`smtc.*` 8ms、`paint.frame / cover.decode / msg.mouse` 50ms、`tick.capture / probe / ontop / backdrop` + `sampler.capture` 16ms；同段 60s 限流 ≤10 条；统计日志 60s 一条。
14. **亮度采样降载**：静止态心跳 3s，前台同屏全屏跳过；悬停 / 换壁纸 / 几何变化立即采样。
15. **窗口宿主**：默认挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口。child 收不到广播，由托盘窗口代收转发；Explorer 重启靠 1s 心跳 `IsWindow` + 重建自愈。
16. **设置窗口**：40px 自绘标题栏 + 两页；`ui.theme` / `ui.accent` 只影响设置窗口，不影响小组件。
17. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先 digest，缺失才回退 `.sha256`；校验失败删半成品并拒绝执行。
18. **前台进程名缓存**：`ProcessNameCache` 同 PID 60s 复用，PID 变化立刻重查，`pid == 0` 不查。
19. **自启对齐**：`general.autostart=true` 且 Run 项不可用（缺失 / 指向别处 / 缺 `--autostart`）时，启动期补写一次；`false` 时绝不主动删除（任务管理器可能只禁用、不删值）；`BARLINE_PREVIEW=1` 预览构建一律跳过（不得把 Run 指向 `target\release`）。
20. **关闭窗口**：唯一分流点 `App::on_settings_close_request`（点 × / Esc / Alt+F4 全走 `WM_CLOSE`）。`general.close_action=hide` → 只销毁设置窗、释放 WebView2，进程留托盘；`quit` → 关窗后 `Effect::Quit` 退出整个程序。改成 `quit` 的二次确认只在前端切换设置时弹一次，之后关窗不再逐次确认。
21. **低级钩子的宿主线程**：`WH_MOUSE_LL` 的回调由安装它的线程取消息执行，所以钩子必须有自己的消息循环，不能寄生在 UI 线程；卸载用 `PostThreadMessageW(WM_QUIT)` + `join`，且**先 `PeekMessageW` 建队列、再登记线程 id**，否则 `WM_QUIT` 会丢、`join` 会卡死。`LowLevelHooksTimeout` 是系统级惩罚，一旦回调不返回，整机鼠标都会被拖住。

### 2.3 已废弃 / 明确禁止（别重犯）

1. 不许把在线歌词查询放回主循环同步执行（v1.4.0 教训）。
2. 不许叠第三个抗抖器；不许右缘渐隐、阴影描边兜底、自动降级快捷键；`ui_scale` 已删除。
3. 任何「状态不满足就整帧跳过」的绘制守卫，扩展新状态时必须重审。
4. 改外观必须即时生效（`apply_bg_config` 就地同步 + Redraw）。
5. 调 SMTC 的节奏永远优先事件、其次降频轮询；跨进程调用次数当预算管。
6. `config.window` 整棵、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden` 已删除，别再写回。
7. `src/main.rs` 有全局 `#![allow(dead_code)]`，死码编译器不报，清理只能人工逐符号盘点。
8. 大段批量改测试后必须跑一次 `--list` 核对总数（曾有大段替换吞掉 `#[test]`）。
9. 菜单不许用系统原生 `TrackPopupMenuEx`（外观不符），也不许自建 `PeekMessage` 模态循环（与 Explorer 互锁）——理由见 §2.6。
10. 页内开关不许接管「恢复默认设置」：每页按钮只看 `state.atDefaults`（整页是否等于默认），总开关只是页内一项（v1.21.0 / G4–G6 实证，曾被强制禁用又回退）。
11. 菜单入场 / 收起动画是 UI 线程上的同步 `sleep`（180 / 110ms）。`WH_MOUSE_LL` 钩子本体**必须**跑在专用线程（`widget_wnd::run_hook_thread`，自带消息循环），绝不能装回 UI 线程；菜单期间仍按 §2.6 摘钩子。两条同时成立才算合格（2026-12 G4 实证）。
12. **打包永远不再生成 `.sha256`**：校验统一用 GitHub Release 资产自带 digest（`sha256:<hex>`），本地不产生任何校验副本；历史上的 `.sha256` 只作存量，不再新增。**发布资产只出 `_setup.exe` 与 `_portable.exe` 两份**。

### 2.4 发 Release 的正确顺序

**必须先有 tag，再建 Release**（网页新建 tag 会落在分支当前 HEAD，曾导致 tag 指错）：

```text
git tag v<版本> <确认过的 commit>
git push origin refs/tags/v<版本>
gh release create v<版本> --title "..." --notes-file <文件> <资产...>
```

tag 指错时只能 `git tag -f` + `git push --force origin refs/tags/<tag>` 修正（Release 页面按 tag 名实时解析，附件不用重传）。
**推送通道**：HTTPS 走代理常年 `CONNECT 502`，SSH 一次就成；校验远端状态优先用 GitHub API。

### 2.5 版本规则（用户 2026-11-14 拍板，永久生效）

严格按 [SemVer 2.0.0](https://semver.org/lang/zh-CN/)，一次发布只取最高位：

- **PATCH**：向下兼容的问题修正，以及文案、死码、日志、内部重构、测试。**修 bug 一律 PATCH**。
- **MINOR**：向下兼容的功能性新增（新增能力 / 开关项 / 配置字段，默认行为不变）。
- **MAJOR**：不兼容变更（配置格式不兼容、数据目录布局变更、已验收交互契约改变、最低系统要求提升）。
- 预发布与构建元数据本项目不使用，发布即正式版。

### 2.6 右键菜单铁律（G4 五轮、G5 三轮实证）

1. **动画四禁**：① 禁自建 `PeekMessage/GetMessage` 模态循环（UI 线程被占时与 Explorer 互锁，整条任务栏卡住）；② 禁 `TrackPopupMenuEx`（做不出 jump list 外观）；③ 禁 `SetTimer`/`WM_TIMER`（首帧实测迟到 0.6–1.2s）；④ 禁靠消息泵空闲推帧（UI 线程上任何 100–250ms 的活都会把帧挤掉）。
2. **唯一稳的做法**：入场 / 收起各在**自己的消息处理里同步逐帧跑完**（`run_open_animation` / `run_close_animation`，`FRAME_MS=8`，3 倍时长硬上限）。入场约 22 帧 / 180ms，收起约 13 帧 / 110ms。
3. **首帧必须不透明**：`alpha=0` 的分层窗口会被 DWM 当空窗口延后合成；创建即最终尺寸 + 入场起点位置，首帧 `alpha=255` 后 `DwmFlush()`。
4. **绝不 `SetCapture`**：抢捕获会让菜单开着时任务栏悬停/点击全失灵；还会与原生菜单抢捕获，导致 `WM_CAPTURECHANGED` 重建时 use-after-free。
5. **关闭路径**：`WM_ACTIVATE(WA_INACTIVE)` + Esc + 菜单上右键 + `close_now`。阴影环 `WM_NCHITTEST → HTTRANSPARENT` 让卡片外点击穿透回任务栏。
6. **状态门与迟到消息**：`PopupState::ready` 在入场跑完前忽略关闭消息；`WM_BARLINE_MENU_DONE` 的 `lparam` 带窗口句柄，句柄不等就整条丢弃。
7. **换位置重开**：不抢捕获后第二次右键本来就落在小组件/托盘上，`show_menu_at` 直接 `close_now(旧句柄)` 再按新锚点开新的。
8. **滚轮钩子**：菜单动画在 UI 线程同步跑，`WH_MOUSE_LL` 必须独立线程（G4）；菜单期间仍摘钩子，`menu_open` 时 `ensure_wheel_hook` 直接返回，`on_menu_done` 按指针位置重挂。

---

## 3. 未完成的待办

### 3.1 会话音量（暂禁用）

- 失败在音频会话枚举 / 匹配环节且无日志；未排嫌疑 4 项：`IMMDevice::Activate` 枚举为空 / `process_image_name` 空串 / 设备归属非默认 endpoint / COM apartment。
- 入口：`src/media/wasapi.rs::session_simple_volume`；禁用点 = `Config::load` 归一化 + bridge 强制 `volume.scope=System` + 设置页 select 置灰。
- 用户裁决：「暂时禁用，以后有需要再改」。

### 3.2 汽水音乐托盘态封面激活（搁置）

- CEF 隐藏后任何外部 `ShowWindow` / 前台技巧都会让输入管线挂起；有效但抢鼠标的方案被否。
- 入口 `src/media/launch.rs::tray_click_activate`（`#[allow(dead_code)]` 留档）；续修方向：PostMessage 逆向 NotifyIconHost / deep-link / 光标静止模拟点击。

### 3.3 下一轮候选（按需立项，均不阻塞）

1. **G7 遗留 P3 · D2**：前端灰态行已实现；「完全没有 AUMID 的会话」仍在枚举阶段被丢弃（`smtc.rs::enumerate_apps` 的 `if !aumid.is_empty()`），是否显示成灰态行属产品口径，待定。
2. **卡顿续查（剩一件）**：`tick.probe`（每秒 `SHAppBarMessage`）偶发 24ms，缺真机证据不盲改。
3. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中，等真机撞上再加。

### 3.4 已裁决不再议

- **G3 `note_state_jump()` seam 抽取**：2026-12-07 用户拍板暂不做（只提升测试手段、不改行为，而歌词钟最怕回归）。
- **不修 seek**：网易云 SMTC 恒报 `(0,0)`，手动拖进度后歌词不跟随；改判据会重新打开 G8-②/④ 两个已验收修复。
- **G8-① 三条已知限制**：隐藏态 ≤1 次/秒低频枚举、UI 同帧隐藏 ≤50ms、`plan.props=false` 过渡轮次 ≤2s 混合快照——均按用户拍板不修。
- **G8-⑤ 判据不再改**：判据层 `position == 0` 管跃迁 + 写入口 `position != 0 || duration != 0` 管 seek。
- **不做**：自动隐藏任务栏滑出 ≤100ms 同步（需 `SetWinEventHook`）、竖排任务栏内容旋转 90°、M2 时代 8 项真机补验。
- **副任务栏**：首期只接管主任务栏，副任务栏由 popup 模式兜底。
- **多显示器同时显示小组件**、歌词手动偏移校准、双击手势自定义、备用歌词源：仍属 P2。

---

## 4. 其他需记录

### 4.1 本机环境（踩过的坑）

- **数据目录可能已被用户改到自定义路径**，日志跟在那里（v2.0.0 起**第一条日志就写数据目录**，默认 `<exe 同级>\data\barline.log`）。排查前先确认日志在哪：读 `barline.log` 里那行「构建：… 配置根=… 日志=…」即可。
- **配置根**（v2.0.0 起）默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。老配置迁移后，旧文件改名为 `config.json.migrated-<时间戳>.bak`，**不会删**。`%LOCALAPPDATA%\Barline` 里剩下的 `.bak` 与 v2.0.0 之前的日志残片都可手动删。
- 构建用 PowerShell 7 跑 `build.ps1`；Bash 里调 powershell 会被安全策略拦。
- 若 `build.ps1` 报 `NativeCommandError`，手工注入 MSVC 环境（`PATH` / `LIB` / `INCLUDE` + 显式 `CC` / `CXX` 绝对路径）。
- `git worktree` 检出 `.ps1` 会触发 working-tree-encoding 转码失败；重建历史包用「detached checkout → build → 拷 exe → 回 main」。
- push 遇代理 502 时走 SSH：`git@github.com:Yi-One1/Barline.git`。
- 用户日常用**网易云 / 汽水音乐 / Edge（B 站）**测试；网易云 SMTC 恒报 `(duration=0, position=0)`，进度条/时长对它不可用。
- `.bat` 必须 **CRLF 无 BOM**；`.nsi` 必须 **UTF-8 BOM**（NSIS 3 读中文要求）。两者都有字节级测试锁住。

### 4.2 诊断日志关键字（排查时直接 grep）

| 关键字 | 含义 |
|---|---|
| `[perf] <段> 耗时=NNNms` | 分段慢记录（tick.* / sampler.capture ≥16ms；paint.frame / cover.decode / msg.mouse ≥50ms；smtc.* ≥8ms） |
| `Xs 内已记满 10 条，后续丢弃` | 该段 60s 限流触发 |
| `[perf] smtc 轮询统计 60s：…` | 每分钟调用量（playback≈120/min 正常；暴增=事件风暴） |
| `前台全屏 WxH → 暂停静止态心跳采样` | 同屏全屏命中，心跳跳过 |
| `歌词查询：… 耗时=Xms 超时=?` | 在线歌词结果与耗时；`丢弃过期在线结果` = 代次守卫生效 |
| `歌词内存/磁盘命中：… 耗时=Xms` | 缓存命中耗时（应毫秒级） |
| `时间线连续 3 次为 (0,0)…退避` | 网易云式退避生效 |
| `热键已注册/失败/触发` | 热键链路（1409=被占用） |
| `widget rect 变化 / 位置漂移 / 几何变化` | 窗口位移归因 |
| `菜单弹出 / 菜单首帧已呈现 / 菜单入场动画结束：N 帧 / Xms / 菜单收起动画结束` | 菜单动画链路（帧数应 ≈22 / 13，耗时 ≈180 / 110ms） |
| `WH_MOUSE_LL 钩子已安装（专用线程）/ 已卸载（专用线程退出）` | 悬停滚轮钩子生命周期；若菜单动画期间仍出现「已安装」，说明专用线程归属被改回去了 |
| `托盘回调：右键抬起` / `菜单未取得前台` | 托盘菜单入口与前台抢占失败（后者会让 Esc 失效） |
| `文字色翻转` / `截图态` | 黑白切换路径 / 截图遮罩冻结生效范围 |
| `panic:` | `main.rs` panic hook 落盘，用于定位无声退出 |

### 4.3 发布包现状

- **GitHub Release**：`https://github.com/Yi-One1/Barline/releases/tag/v1.23.0`（tag `v1.23.0` → `f98bf43`；资产 `Barline_v1.23.0_setup.exe` 602,943 B / `Barline_v1.23.0_portable.exe` 1,351,168 B，已上传成功）。
- **`dist\`（唯一发布目录）**：当前 `v1.23.0` 为 `曲栏Barline_v1.23.0_setup.exe`（安装版 + 自动更新资产）与 `曲栏Barline_v1.23.0_portable.exe`（便携版），以及 v1.1.10 起的历史包与 `RELEASE-NOTES-*.md`。发布校验统一用 GitHub Release 资产自带 digest，**不再生成/上传 `.sha256`**；无后缀 `曲栏Barline_v<版本>.exe` 自 v1.21.0 起不再产出。
- `v1.14.0`–`v1.14.2` 是图标功能的中间构建物，**不是有效发布包**。
- ⚠️ `v1.0.0`、`v1.1.0`–`v1.1.9` 已不在磁盘（早前清理误删，目录在 `.gitignore` 内无法恢复）。
- exe 哈希不可复现，不作身份凭证；交付身份写「源码全文件 + 字节数 + 资源版本」。

### 4.4 测试与验收口径

- 单测覆盖**纯逻辑**（布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约）。
- 渲染像素、真实热键、卡顿体感必须**用户真机看**；截图需先征得用户同意。
- 每组交付前主理人自己跑 `check` / `clippy` / `test` 并读测试汇总，不信工程师自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时属正常跳过。
- 当前 **837 个测试**（836 passed + 1 ignored；v1.22.0 发布时 803，v1.23.0 新增 8 条，v2.0.0 G1 +6、G2 +8、G3 +4、G4 +12：歌词目录迁移/归一化/序列化 5 条、搜索顺序与默认下载目录 2 条、落盘目标 1 条、legacy 落盘搬迁 3 条、bridge 删除/重置 2 条，另改写若干既有用例）。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。

### 4.5 v1.21.0 自动更新在仓库改名后失效（已诊断，不补兼容代码）

- **现象**：仓库由 `QuLan-Barline` 改名 `Barline` 后，v1.21.0 安装版「检查更新」失败，用户手动升级到 v1.21.1 才恢复。
- **根因**：v1.21.0 把仓库地址写死为旧名（`REPO` / `RELEASES_PAGE` / `ASSET_PREFIX` 三处）。旧 API 地址会 301 重定向（`api.github.com/repositories/<id>/...`），返回的资产 URL 已是新仓库 `github.com/Yi-One1/Barline/releases/download/...`；而 `validate_request` 用旧的 `ASSET_PREFIX` 做白名单前缀校验，地址对不上 → 直接判为不受信任，更新中止。**GitHub 的 301 救不了这条前缀校验**，所以旧版只能手动升级一次。
- **现状**：v1.21.1 已把三处常量同步到 `Yi-One1/Barline`，从这版起自动更新正常。
- **裁决（2026-12-09）**：只记录、不加兼容代码；未来若再改名，必须同步 `REPO` / `RELEASES_PAGE` / `ASSET_PREFIX`（及测试里的 URL 字面量）并立即发一个 PATCH 版本。

### 4.6 文档维护记录（2026-12-10）

- **已更新**：`progress.md`（按「已完成 / 关键决策 / 未完成待办」重组，压缩历史版本明细，修正白名单空表语义与版本号）、`README.md`（v1.23.0 版本与包体、G2/G3/G4 用户口径）、`docs/PRD.md`（版本基线）、`docs/ARCHITECTURE.md`（版本头、线程清单、G2/G3/G4 小节、本机路径脱敏）。
- **跳过**：`docs/TASKS.md`（文首已标注历史存档）、`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid` / `sequence-diagram.mermaid`（历史设计资料，不与现行实现同步）。
- **待清理**：根目录 `assets/screenshots/` 两张 v1.19.0 旧截图（未被 README / 文档引用）；`dist\` 中 v1.21.0 以前的无后缀 exe 与中间构建物（详见收尾清理清单，需用户批准后删除）。

---

## 5. 接手须知（新对话从这里开始）

1. 先读本文件；`git status` / `git log --oneline -8` 确认干净与进度。
2. 检查 `gh auth status` 与 `git remote -v`；推送优先 SSH。
3. 按用户新任务分组推进；每组「实现 → 补测试 → 跑 `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 停下给验收步骤」，用户说「没问题」再做下一组。
4. 工程师不启动 exe、不动 `dist\`、不 commit；提交、出包、发布归主理人。
5. 用户报「没反应 / 卡顿」类问题：**先读日志**（§4.2）+ 设计对照实验，别先改代码；菜单相关问题先读 §2.6。
6. 收尾：全量 `test` + `clippy`，同步文档，按需提交推送、升版本、出包、发 Release（顺序见 §2.4）。
</content>
