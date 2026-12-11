# 曲栏 Barline — 交接文档（progress.md）

> **用途**：新开对话 / 接手者的唯一入口。只读这一份即可恢复上下文；细节再查 `docs/`（PRD / ARCHITECTURE / DATA-STORAGE / 历史报告）。
> **最后更新**：2026-12-11 · **本轮歌词页 6 项（G1–G4）已完成，待用户验收** · 测试 **851 个（850 passed + 1 ignored）** · `clippy -D warnings` 0 警告。
> **当前状态**：本轮 4 个提交已完成；除未跟踪的旧截图 `assets/screenshots/` 外无工作区改动；代码领先 `v2.0.0` tag，**未升版本、未打包、未发布**。v2.0.0 真实迁移已于 2026-12-11 17:47 验证；此前 TEMP 残留、旧截图与 C 盘旧日志已按授权清理（当前 `assets/screenshots/` 又出现两份未跟踪旧图，本轮未动）；`target\` 与 `dist\` 旧包未动。

---

## 0. 项目速览

Windows 任务栏「媒体小组件」：**Rust + Direct2D 逐像素透明窗口**，内嵌任务栏条带（贴托盘区左侧 8px），通过 **SMTC** 读取/控制媒体会话，含封面 / 播控三键 / 进度条 / 音量 HUD / 卡拉OK式歌词 / 壁纸自适应对比度 / 共用一套自绘右键菜单（小组件 + 托盘）/ 全局快捷键 / WebView2 设置页。

| 项 | 值 |
|---|---|
| 栈 | Rust stable (MSVC，当前 1.100.1) + `windows` 0.62.2 + Direct2D / DWM / SMTC + WebView2 |
| 仓库 | 远端 `git@github.com:Yi-One1/Barline.git` · 分支 **main** |
| 当前版本 | **v2.0.0**（已发布；本轮代码领先 tag 4 个提交，尚未升版本） |
| 版本位置 | `Cargo.toml`（1 处）+ `Cargo.lock`（1 处）+ `assets/barline.rc`（4 处：`FILEVERSION` / `PRODUCTVERSION` + 两个字符串）+ `installer/barline.nsi`（3 处）+ `README.md`（版本与包名） |
| 质量 | 测试 **851 个**（850 passed + 1 ignored 联网用例）· `clippy -D warnings` 0 警告 |
| 包体 | 便携版 `barline.exe` ≈ 1.32 MB；安装包 615,089 B；便携版 1,384,448 B |
| 构建 | `pwsh -NoProfile -File scripts\build.ps1 -Task check\|clippy\|test\|build\|package`（**禁止裸 cargo**） |
| 自测 | 根目录 `1. 一键启动预览.bat`（增量构建 + release 预览 + 实时日志；关闭 cmd 即退出） |
| 打包 | `-Task package` → `target\nsis\曲栏Barline_v<版本>_setup.exe`（**不生成 `.sha256`**）；便携版由 `target\release\barline.exe` 复制；发布包放 `dist\` |
| 版本策略 | **严格 SemVer 2.0.0**：不兼容 → MAJOR；向下兼容的新能力 / 新开关 / 新配置字段 → MINOR；问题修正 → PATCH |
| 节奏 | 一次一组 → 全绿测试 → 单提交 → **用户真人验收** → 更新文档 → 下一组；收尾统一升版本、出包、发 Release |

---

## 1. 已完成事项

### 1.0 本轮（2026-12-11）：歌词页 6 项（待验收）

> 用户提出 6 项歌词相关修改/分析，拆成 4 组顺序推进；每组独立测试、独立提交。全部完成后统一验收，验收通过后才收尾（升版本/打包/Release 由用户另行安排）。

| 组 | 内容 | 提交 | 状态 |
| --- | --- | --- | --- |
| **G1** | 「逐字扫光」改名「卡拉OK式歌词」；在线歌词小字改为双源并发；「歌词保存到本地」改名「自动下载歌词」，小字动态显示真实下载路径 | `3678df4` | ✅ 已完成 |
| **G2** | 「本地歌词文件优先」开关改为「歌词读取顺序」两档：缓存歌词优先 / 本地歌词优先；内部保留 `local_first` | `9d3e20c` | ✅ 已完成 |
| **G3** | 歌词目录索引缓存：文件名→路径 + 各层目录 mtime；命中不递归，增删改名重建，改内容仍读最新 | `5890d5e` | ✅ 已完成 |
| **G4** | 负缓存说明、README/PRD/ARCHITECTURE/DATA-STORAGE 同步、全量测试与 clippy | 本轮第 4 个提交 | ✅ 已完成，待验收 |

**本轮关键决策**

- **不删歌词缓存**：目录索引只缓存路径，不保存歌词正文；内存/磁盘缓存仍负责避免重复解析、跨重启/离线兜底。删了会让「自动下载」关闭、下载失败、离线重启时的体验明显变差。负缓存也保留。
- **第 4 项不引入新配置字段**：UI 两档映射现有 `lyrics.local_first`（`cache=false`、`local=true`），新配置默认缓存优先；老配置原值保留。`local=true` 的语义是「所有歌词目录按列表顺序排在缓存之前」，目录之间谁先谁后仍由用户拖拽决定。
- **第 3 项路径单一来源**：小字用 Rust 下发的 `state.downloadDir`，与「歌词目录」下载行完全同源，不在 JS 里拼路径。
- **索引缓存失效**：命中校验 `path.is_file()`；真 miss 比较各层目录 mtime；只改文件内容不动目录结构时索引继续命中，`read_text` 每次读最新，手改 `.lrc` 立即生效。索引只在内存，不落盘。

**本轮未完成 / 待办**

- 等用户按验收步骤实测并回复「没问题」。
- 验收通过后再按用户安排升版本、打包、发 Release；本轮**未**动版本号、未打包、未推送。
- 歌词磁盘缓存、负缓存均按建议保留；`target\`、`dist\` 旧包仍未清理。

### 1.1 v2.0.0：绿色化 + 歌词目录重构（已发布）

> 用户 2026-12-11 提出 4 项诉求，拆成 5 组顺序推进。配置格式与存储布局都不兼容，全部完成后统一升 **v2.0.0**。

| 组 | 内容 | 提交 | 状态 |
| --- | --- | --- | --- |
| **G1** | 日志从第一条起直接写 `<数据目录>\barline.log`；修掉「目标已存在就跳过搬迁」的老 bug | `5404d98` | ✅ 已验收 |
| **G2** | 配置根改到 `<exe 同级>\config.json`（不可写回退 C 盘），老配置静默迁移，卸载时问保留 | `ae8f1c0` + `d8238a4`（预览跳过迁移补丁） | ✅ 已验收 |
| **G3** | 更新包改到 `<exe 同级>\temp\`，启动期清理旧目录 + 安装器尽力删 | `78ab677` | ✅ 已验收 |
| **G4** | 歌词目录分 `local`（只读）/ `download`（唯一落盘），配置 2→3 + 老数据迁移 + 列表 UI | `fc42fc1` | ✅ 已验收 |
| **G5** | 列表拖拽排序（Pointer Events + 落点指示），顺序 = 搜索优先级；手柄与胶囊居中返工 | `81431ff` + `24af6a5` + `7b47e80` | ✅ 已验收 |

**G1 关键实现**
- `log::initial_path()` = `default_data_dir()/barline.log`。默认数据目录不依赖配置、启动早期即可算出，所以**第一条日志就落数据目录**，C 盘零写入。
- `log::relocate` 内部的搬迁改为 `move_logs`：**目标已存在 → 追加合并后删源**（v1.x 是「两份都保留」跳过，导致每次启动往 `%LOCALAPPDATA%` 追加十几行、永不搬迁）。
- 启动第 2 行日志改为 `配置根=… 日志=…`（原来打的是配置根，容易看错）。
- 新增 6 条测试（日志根契约 1 + 搬迁合并/净搬/空源/同目录幂等/缺源 5）。

**G2 关键实现**
- `platform::config_root()` = `<exe 同级>`；`dir_writable_in()` 写探针文件探测；不可写 → 回退 `%LOCALAPPDATA%\Barline`。
- `platform::init_config_root()` 紧随 `log::init()`，**早于任何 `Config::load`**。
- `pick_config_root(exe, legacy, allow_migrate)` 纯函数五分支：`Fallback` / `UseNew` / `Migrated` / `Fresh` / `PreviewSkip`。
- 迁移三步保险：读进内存 → 写 `.tmp` → 原子改名；旧文件改名 `config.json.migrated-<时间戳>.bak`，**不删**。
- `storage::init_from_config` 里的 `default_root` **仍然用 `barline_dir()`**（它是「v1.18 及更早默认数据目录」的历史事实），换成 `config_root()` 会让老用户静默迁移失效。
- `BARLINE_PREVIEW=1` 时走 `PreviewSkip`：预览版用 exe 同级配置，**一个字节都不碰正式配置**（否则会把 C 盘那份改名 `.bak`，正式版丢设置）。
- NSIS 卸载：`$INSTDIR\config.json` 存在时与 `data` 一起问「是否保留配置与数据」，选否连 `.bak` 一起清。
- 新增 8 条测试（7 分支/迁移/幂等/预览跳过 + 1 配置路径契约），`installer_script_contract` 补 4 条卸载断言。

**G3 关键实现**
- `update::temp_root()` = `<exe 同级>\temp`（`dir_is_writable` 探测，不可写回退 `%TEMP%`）。
- `update::update_dir(version)` = `<temp_root>\barline-update-<版本>`，`prepare` 改用它。
- `update::cleanup_stale()` 在 `main` 启动期调用：**只删带 `barline-update-` 前缀的目录**，非前缀目录与同前缀普通文件都不碰；删不掉只记 DEBUG。
- 「装完立刻删」做不到（安装包正在运行，Windows 不许删自己）→ 实际效果是「装完，下次启动就没了」。
- NSIS 安装时 `RMDir /r "$INSTDIR\temp"` 尽力清一次；`platform::dir_is_writable` 提为 `pub` 供复用。
- 新增 4 条测试 + 安装器契约补 `RMDir temp` 断言。

**G4 关键实现**（本轮最大改动，动到歌词链）
- 数据结构 `LyricDir { path: String, kind: LyricDirKind }`，`kind ∈ { Local, Download }`；**顺序 = 搜索优先级**。
- **下载目录 `path` 留空 = 跟随数据目录**（解析为 `platform::download_dir()` = `<数据目录>\lyrics`），不把盘符写死进配置。
- `normalize_dirs()`：丢空路径的 local / 大小写不敏感去重 / **保证有且只有一个 download**（多余的降级为 local）/ 一个都没有就补默认。手改 json 塞两个也不会乱。
- `migrate_dirs()`：旧 `local_dirs` 按原顺序变 local，**插在下载目录之前**（用户手放的 `.lrc` 优先于程序下载的，与 v1.x 语义一致）。
- 旧字段 `local_dirs` 用 `#[serde(rename = "local_dirs", default, skip_serializing)]` 收进 `legacy_local_dirs`：**只读不写**，迁移后从配置里彻底消失。
- 配置 `CURRENT_VERSION` 2 → 3。降级警告：v1.23 及更早读 version=3 会读不到 `local_dirs`，表现为「歌词目录全丢」但不崩，`.bak` 可回溯。
- 搜索：`locate::search_dirs(&[LyricDir])` 严格按列表顺序，**不再隐式追加 `<exe>\lyrics`**（该目录彻底废弃：不读、不写、不主动删）。
- 落盘：`writeback::save(track, Option<&Path>, lyrics)`，目标是**下载目录本身**，不再套 `Barline\` 子目录；用户目录一个字节都不写。`Skip::NoDir` = 没有下载目录（理论上 normalize 后不会发生）。
- 历史污染清理：`storage::migrate_legacy_writeback` 把 `<本地目录>\Barline\*.lrc` 一次性搬到下载目录、删空目录；靠 `legacy_writeback_migrated` 标记**只做一次**（避免以后误搬用户自建的 `Barline` 目录）。
- bridge：`lyrics.dirs_remove` **只删 local**；新增 `lyrics.download_reset`（清空自定义路径 → 重新跟随数据目录）；state 下发 `lyricsDirs`（含 `index` / `path`（已解析）/ `kind` / `custom`）与 `downloadDir`。
- 设置页：单行「默认目录」删除，改成混排列表——每行拖拽手柄 + 路径 + 类型标签（本地灰 / 下载强调色）+ 更改；local 有 `×`，download 不可删、自定义路径时显示「恢复默认」。
- 新增 12 条测试；**改写若干既有用例**（`w6` 目录解析、`w13` 空目标、`w24` 旧式文件名、`service` 里断言 `Barline` 子目录的几条），因为旧断言锁定的正是被推翻的「写到 `<dir>\Barline`」语义。

**G5 关键实现**
- `LyricsConfig::reorder_dirs(order)`：按**解析后的绝对路径**逐个取走目录；未点名项保持原相对顺序补末尾（不丢目录）；未知 / 空 / 重复项忽略；最后 `normalize_dirs()` 兜底（下载目录仍唯一，多余下载降级为本地）。
- bridge 新增 `lyrics.dirs_reorder`：只认数组，非字符串元素丢弃；非数组 / 空数组 / 全无效 → `false`（不落盘、不回推）。
- 设置页 `renderDirs()` 已接线：行首六点握把 `pointerdown` → `setPointerCapture`；4px 死区；按行中点算插入位，`.drop-line` 强调色横线标落点；`pointercancel` / `lostpointercapture` 回滚；顺序没变不发消息。
- 顺序 = 搜索优先级；生效时机与 `lyrics.local_first` 一致——**切歌生效**，不强制重查当前曲目。
- **验收返工（2026-12-11）**：① 手柄从 11px `⋮⋮` 改成 20×22 命中区 + CSS 六点握把（2×3 圆点，不依赖字体字形）；② `badge` / `dir-tag` / `update-pill` 三个胶囊统一「固定 18/20px 高 + flex 双向居中 + UI 字体 + `line-height:1`」；③ 字体墨迹重心测量后做亚像素光学补偿：`.badge` `padding: 0.5px 7px 0`、`.dir-tag` `padding: 1px 7.5px 0 6.5px`、`.update-pill` `padding: 0 7.5px 0 8.5px`，实测收敛到 ±0.25px（`update-pill` ±0.45px）。
- 新增 5 条测试（config 3 + bridge 1 + HTML 契约 1）；返工再 +1（手柄尺寸/握把/三胶囊居中契约）。

### 1.2 上一版 v1.23.0（v2.0.0 的基线）

| 组 | 内容 | 提交 |
| --- | --- | --- |
| G1 | 文档同步：修正旧测试数、Rust 工具链说明；清理设置页两处已删功能的旧文案 | `f1faf3e` |
| G2 | 开机自启动默认改为开启（只对新配置生效）；启动期把 Run 项与配置对齐，预览构建跳过 | `af8927f` |
| G3 | 设置「通用 → 关闭窗口时」两档（隐藏到托盘 / 退出程序）；× / Esc / Alt+F4 统一分流 | `e40447b` |
| G4 | 小组件右键卡鼠标约 0.5s：`WH_MOUSE_LL` 从 UI 线程搬到专用钩子线程 | `15494f4` |

### 1.3 历史版本（精简）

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
| v1.20.0 | 小组件 / 托盘右键统一为自绘 Win11 jump list flyout |
| v1.21.0 / v1.21.1 | 设置页改造：品牌名、总开关、三卡合一、页面级恢复默认；仓库改名元数据补丁 |
| v1.22.0 | 媒体筛选交互修正：白名单空名单 = 不接管；删手动输入；总开关关闭整页压暗 |
| v1.23.0 | 自启默认开启、关闭窗口设置、右键菜单卡鼠标修复 |

> 历史阶段报告（`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/spike-taskbar-child-2026-11-22.md`）是存档，只作追溯；`docs/TASKS.md` 文首已标注「历史规划文档（存档）」。

---

## 2. 关键决策

### 2.1 铁律（不可违反）

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；脚本注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版 bump 全部版本位置 + 出包；`dist\` 默认只增不删，**用户明确要求清理时按批准清单执行**。打包文件名必须带中英文名，只出两份：`曲栏Barline_v<版本>_setup.exe` 与 `曲栏Barline_v<版本>_portable.exe`——不产出无后缀 exe、不生成 `.sha256`。GitHub 上传后中文前缀会被过滤。
3. **本机安全约束**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表读取用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不截图代替验收（截图须先征得同意）。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE / DATA-STORAGE。
5. **验收纪律**：用户真人验收为准，工程师自测只是第一层；不要用「测试通过」代替「行为正确」。
6. **交付即冻结**：发交付报告 = 那一刻的源码快照，报告后不许再改 `src/`；反向验证一律在副本里做。
7. **提交纪律**：**禁用 `git add -A` / `git add --renormalize`**，只显式 add 目标文件。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 2+22+22+2）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；删 × 后原位置留空（`limits::TRAILING_RESERVE = 20.0`）。
2. **存储（v2.0.0 已改，旧文档说法作废）**：
   - `platform::data_dir()` 是唯一数据路径入口。
   - **配置根 = `<exe 同级>`**（`platform::config_root()`，不可写回退 `%LOCALAPPDATA%\Barline`）。`config.json` / `.tmp` / `.bad.*` / `.migrated-*.bak` 都在这儿，**不随数据目录迁移**，删净时豁免。
   - **日志第一条就写数据目录**（`log::initial_path()` = `default_data_dir()/barline.log`），配置根不产生日志；只有用户自定义了数据目录才由 `log::relocate` 搬一次，目标已存在则**追加合并**。
   - 写盘一律 tmp + 原子 rename。
   - **更新包在 `<exe 同级>\temp\barline-update-<版本>\`**，启动期 `update::cleanup_stale()` 清理。
3. **背景体系**：模糊已永久删除；`idle_mode` / `background_mode` 各自 `Translucent | Transparent` + alpha 1..=100；`Theme::apply_bg_config` 是唯一写入口；透明态必须携带 on_light 基色；淡入 120ms / 淡出 200ms。
4. **亮度判定（无 EMA）**：死区 + 连续 2 次确认 + 大幅跳变快速通道 + 反向冷却 2 帧；1px 描边已删除。
5. **歌词链**：内存 LRU → 磁盘缓存 → 本地目录 → 负缓存 → **在线并发**（lrclib 与网易云各起线程，首个命中即返回）。单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；**换歌即抢占**；网络失败最多重试 1 次（3s），超时不重试。缓存键摘平台后缀与首尾装饰，**版本标记（Live / 伴奏 / 翻唱 / 圆括号）一律不摘**；`MIN_PICK_SCORE=60`、时长差 >10s 淘汰；只认带时间轴歌词。
6. **SMTC 轮询**：**禁止改回全量轮询**。快 500ms（状态）/ 中 1000ms（时间线）/ 慢 2000ms（元数据 + controls）/ 网易云 `(0,0)`×3 退避 5000ms。主通道是事件：会话级三种 `*Changed` → 回调只置 `AtomicBool` 脏位 → 60ms 下限 forced 全量读。
7. **位置锚点 `position_at`**：三规则（`smtc.rs::anchor_of`）——本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不许退回陈旧 `timeline_at`。
8. **歌词钟连续性**：`timeline_at` 的唯一语义是「`parts.position_ms` 是什么时候采到的」，**写位置必同写时刻、不写位置不许刷时刻**；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）；`Reset` 前先查记忆；`restorable()` 只放行「离开时 Paused」。
9. **歌词层序与落盘（v2.0.0 已改）**：
   - `lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`。它管的是「本地文件层 vs 内存/磁盘缓存层」，**和目录之间谁先谁后是两件事**，不要混。
   - **目录顺序 = `lyrics.dirs` 数组顺序**（两类混排，G5 起可拖动），`locate::search_dirs` 严格按序、不隐式追加任何目录。
   - 落盘唯一收口 `maybe_write_back`，**目标只认 `kind = download` 那一项**；用户 local 目录只读，绝不写入。
   - 落盘名 `歌名 - 歌手.lrc`（保留原始大小写，只新建不覆盖）。
10. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」纯内存；枚举只许「进入分区」+「手点刷新」；`execute()` 入口拦播控且不发假成功；`apply_blacklist` 是唯一写入入口；`media.mode = Blacklist | Whitelist`，**黑名单空表放行全部、白名单空表一个都不接管**。
11. **快捷键**：`HOTKEYS_VERSION=2`，默认 `Ctrl+Alt+P / ← / → / L / M`（共 5 组）。
12. **单实例**：互斥体 `Local\Barline.SingleInstance.v1`。
13. **性能口径**：`perf::Span` 埋点保留；`smtc.*` 8ms、`paint.frame / cover.decode / msg.mouse` 50ms、`tick.capture / probe / ontop / backdrop` + `sampler.capture` 16ms；同段 60s 限流 ≤10 条；统计日志 60s 一条。
14. **亮度采样降载**：静止态心跳 3s，前台同屏全屏跳过；悬停 / 换壁纸 / 几何变化立即采样。
15. **窗口宿主**：默认挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口。child 收不到广播，由托盘窗口代收转发；Explorer 重启靠 1s 心跳 `IsWindow` + 重建自愈。
16. **设置窗口**：40px 自绘标题栏 + 两页；`ui.theme` / `ui.accent` 只影响设置窗口，不影响小组件。
17. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先 digest，缺失才回退 `.sha256`；校验失败删半成品并拒绝执行。
18. **前台进程名缓存**：`ProcessNameCache` 同 PID 60s 复用，PID 变化立刻重查，`pid == 0` 不查。
19. **自启对齐**：`general.autostart=true` 且 Run 项不可用（缺失 / 指向别处 / 缺 `--autostart`）时启动期补写一次；`false` 时绝不主动删除；`BARLINE_PREVIEW=1` 一律跳过。
20. **关闭窗口**：唯一分流点 `App::on_settings_close_request`。`hide` → 只销毁设置窗、释放 WebView2，进程留托盘；`quit` → 关窗后 `Effect::Quit`。二次确认只在切换设置时弹一次。
21. **低级钩子的宿主线程**：`WH_MOUSE_LL` 回调由安装它的线程取消息执行，必须有自己的消息循环，不能寄生 UI 线程；卸载用 `PostThreadMessageW(WM_QUIT)` + `join`，**先 `PeekMessageW` 建队列、再登记线程 id**。
22. **预览构建的隔离（v2.0.0）**：`BARLINE_PREVIEW=1` 时，配置迁移跳过、自启对齐跳过。预览版与正式版**共用同一份源码、不同配置根**，任何会改动用户真实数据的迁移都必须在预览下短路。

### 2.3 已废弃 / 明确禁止（别重犯）

1. 不许把在线歌词查询放回主循环同步执行（v1.4.0 教训）。
2. 不许叠第三个抗抖器；不许右缘渐隐、阴影描边兜底、自动降级快捷键；`ui_scale` 已删除。
3. 任何「状态不满足就整帧跳过」的绘制守卫，扩展新状态时必须重审。
4. 改外观必须即时生效（`apply_bg_config` 就地同步 + Redraw）。
5. 调 SMTC 的节奏永远优先事件、其次降频轮询；跨进程调用次数当预算管。
6. 已删除、别写回：`config.window` 整棵、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`（v2.0.0 改为只读兼容字段 `legacy_local_dirs`）。
7. `src/main.rs` 有全局 `#![allow(dead_code)]`，死码编译器不报，清理只能人工逐符号盘点。
8. 大段批量改测试后必须跑一次 `--list` 核对总数（曾有大段替换吞掉 `#[test]`）。
9. 菜单不许用系统原生 `TrackPopupMenuEx`，也不许自建 `PeekMessage` 模态循环——理由见 §2.6。
10. 页内开关不许接管「恢复默认设置」：每页按钮只看 `state.atDefaults`，总开关只是页内一项。
11. 菜单动画是 UI 线程上的同步 `sleep`（180 / 110ms）；`WH_MOUSE_LL` 钩子本体**必须**跑在专用线程，菜单期间仍按 §2.6 摘钩子。
12. **打包永远不再生成 `.sha256`**；发布资产只出 `_setup.exe` 与 `_portable.exe`。
13. **别再把 `<exe 同级>\lyrics` 当成默认歌词目录**：v2.0.0 起该目录彻底废弃（不读、不写、不主动删），默认下载目录是 `<数据目录>\lyrics`。旧测试里断言 `dir.join("Barline")` 的写法已全部改写，别按旧代码回滚。
14. **自动更新资产名必须保持 `_setup` 下划线**：`src/update.rs::asset_name` 精确匹配 `Barline_v{version}_setup.exe`；改成 `-setup` 会让 v1.23.0 及更早版本找不到新包。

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
- **v2.0.0 判定**：配置根位置、更新包位置、配置格式 2→3、歌词目录语义均不兼容 → MAJOR；G1–G5 统一随 v2.0.0 发布。

### 2.6 右键菜单铁律（G4 五轮、G5 三轮实证）

1. **动画四禁**：① 禁自建 `PeekMessage/GetMessage` 模态循环（与 Explorer 互锁，整条任务栏卡住）；② 禁 `TrackPopupMenuEx`；③ 禁 `SetTimer`/`WM_TIMER`（首帧迟到 0.6–1.2s）；④ 禁靠消息泵空闲推帧。
2. **唯一稳的做法**：入场 / 收起各在**自己的消息处理里同步逐帧跑完**（`run_open_animation` / `run_close_animation`，`FRAME_MS=8`，3 倍时长硬上限）。入场约 22 帧 / 180ms，收起约 13 帧 / 110ms。
3. **首帧必须不透明**：`alpha=0` 的分层窗口会被 DWM 当空窗口延后合成；创建即最终尺寸 + 入场起点位置，首帧 `alpha=255` 后 `DwmFlush()`。
4. **绝不 `SetCapture`**：抢捕获会让菜单开着时任务栏悬停/点击全失灵，还会与原生菜单抢捕获导致 use-after-free。
5. **关闭路径**：`WM_ACTIVATE(WA_INACTIVE)` + Esc + 菜单上右键 + `close_now`。阴影环 `WM_NCHITTEST → HTTRANSPARENT` 让卡片外点击穿透回任务栏。
6. **状态门与迟到消息**：`PopupState::ready` 在入场跑完前忽略关闭消息；`WM_BARLINE_MENU_DONE` 的 `lparam` 带窗口句柄，句柄不等就整条丢弃。
7. **换位置重开**：`show_menu_at` 直接 `close_now(旧句柄)` 再按新锚点开新的。
8. **滚轮钩子**：菜单动画在 UI 线程同步跑，`WH_MOUSE_LL` 必须独立线程；菜单期间仍摘钩子，`menu_open` 时 `ensure_wheel_hook` 直接返回，`on_menu_done` 按指针位置重挂。

### 2.7 v2.0.0 专项决策（改动前必看）

| 决策 | 结论 | 理由 / 代价 |
|---|---|---|
| 配置根放哪 | `<exe 同级>\config.json` | 用户要「绿色化、少写 C 盘」。代价：便携版换文件夹=新配置；多人共用同一 exe 目录会串配置（对当前用户无影响） |
| 配置根不可写怎么办 | 回退 `%LOCALAPPDATA%\Barline`，记 WARN | 装到 `Program Files`、只读 U 盘时唯一可行路径。**宁可写 C 盘，也不能丢设置** |
| 老配置怎么处理 | 复制成功 → 旧文件改名 `.migrated-<时间戳>.bak`，不删 | 任何一步失败都退回旧位置，随时可回溯 |
| 预览构建 | 跳过迁移与自启对齐 | 否则预览版会把正式版配置搬走/改名，用户丢设置（G2 验收前实测发现） |
| 更新包清理时机 | 安装器尽力删 + 每次启动清旧目录 | 安装包运行中删不掉自己，做不到「装完立刻删」；实际效果「下次启动就没了」 |
| 清理边界 | 只删 `<exe>\temp` 下带 `barline-update-` 前缀的**目录** | 不碰系统 `%TEMP%` 存量，不碰别的目录，不碰同前缀普通文件 |
| 下载目录数量 | 全局唯一，`path` 空 = 跟随数据目录 | 落盘目标必须确定，多个下载目录会让「歌词存哪」变随机；空路径避免把盘符写死 |
| 下载目录能否删 | 不能删，只能改路径或「恢复默认」 | 删了就没有落盘目标 |
| 本地目录是否可写 | **绝不写入**，只读 | 用户明确要求「不要对其进行任何操作」 |
| 列表默认顺序 | 本地目录在前（保持 v1.x 顺序），下载目录追加末尾 | 用户手放的 `.lrc` 应优先于程序下载的 |
| 历史污染（`<本地>\Barline\*.lrc`） | 一次性搬到下载目录，删空目录，靠 `legacy_writeback_migrated` 锁死 | 不搬则用户那 10 个文件变成「本地目录里的垃圾」；不锁死则以后会误搬用户自建的 `Barline` 目录 |
| `<exe>\lyrics` 旧目录 | 彻底废弃，不读不写不主动删 | 目录里若有用户 `.lrc`，让他自己在设置里添加为本地目录 |
| `lyrics.local_first` | 保留，语义不变 | 它管「本地文件层 vs 缓存层」，和目录顺序是两件事，混一起会破坏已验收的歌词钟行为 |

---

## 3. 未完成的待办

### 3.1 发版后真机迁移复验 ✅ 已完成（2026-12-11 17:47）

安装版 v2.0.0 已真实启动并完成迁移（`D:\10_Apps\Installed\曲栏Barline\Barline`）：

1. 旧 `%LOCALAPPDATA%\Barline\config.json` 已复制到安装目录，旧文件改名为 `config.json.migrated-20261211-174756.bak`；`.bak` 保留，不删。
2. 旧 `E:\30_Media\Music\LX Music\Barline\*.lrc` 已搬到 `<安装目录>\data\lyrics`（现 11 个 `.lrc`），旧 `Barline\` 子目录已删除。
3. 安装目录 `config.json`：`version=3`、`legacy_writeback_migrated=true`、`lyrics.dirs = [download(空路径), local(E:\30_Media\Music\LX Music)]`。
4. 安装目录 `data\barline.log` 已在写；C 盘旧 `barline.log` 已于 2026-12-11 按授权删除。
5. 待你确认：设置页拖拽顺序、关于页检查更新。迁移只做一次，若要重演需重建旧配置与旧歌词靶子。

> 安装目录 `lyrics\` 是 v1.19–v1.23 的旧默认目录，v2.0.0 起废弃但保留；当前下载目录是 `data\lyrics`。

### 3.2 清理状态（2026-12-11 已执行部分）

已按用户授权删除：

- `%TEMP%` 下 86 项 `barline*` 残留（0 失败）。
- `assets/screenshots/settings.png`、`widget.png`（tracked，已随 commit 删除）。
- `%LOCALAPPDATA%\Barline\barline.log`。
- `%LOCALAPPDATA%\Barline\config.json` 已不存在（迁移后只剩 `.bak`；`.bak` 保留）。

未动，等待后续决定：

- `target\` 3.69 GB / 5,050 files。
- `dist\` 旧二进制 69 个（约 69.17 MB；保留 v1.23.0 两个包）。
- `dist\RELEASE-NOTES-v1.21.0~v1.23.0.md`（保留）。
- `dist\CLEANUP-MANIFEST-2026-12-11.txt`（临时清单，可随后删）。

### 3.3 会话音量（暂禁用）

- 失败在音频会话枚举 / 匹配环节且无日志；未排嫌疑 4 项：`IMMDevice::Activate` 枚举为空 / `process_image_name` 空串 / 设备归属非默认 endpoint / COM apartment。
- 入口：`src/media/wasapi.rs::session_simple_volume`；禁用点 = `Config::load` 归一化 + bridge 强制 `volume.scope=System` + 设置页 select 置灰。
- 用户裁决：「暂时禁用，以后有需要再改」。

### 3.4 汽水音乐托盘态封面激活（搁置）

- CEF 隐藏后任何外部 `ShowWindow` / 前台技巧都会让输入管线挂起；有效但抢鼠标的方案被否。
- 入口 `src/media/launch.rs::tray_click_activate`（`#[allow(dead_code)]` 留档）；续修方向：PostMessage 逆向 NotifyIconHost / deep-link / 光标静止模拟点击。

### 3.5 下一轮候选（按需立项，均不阻塞）

1. **G7 遗留 P3 · D2**：前端灰态行已实现；「完全没有 AUMID 的会话」仍在枚举阶段被丢弃（`smtc.rs::enumerate_apps` 的 `if !aumid.is_empty()`），是否显示成灰态行属产品口径，待定。
2. **卡顿续查（剩一件）**：`tick.probe`（每秒 `SHAppBarMessage`）偶发 24ms，缺真机证据不盲改。
3. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中，等真机撞上再加。
4. **配置导出 / 导入开关**：`config.json` 是唯一需要备份的文件，可做成 MINOR 新功能，单独立项。
5. **`%TEMP%` 单测残留**：30 个 `barline-update-test-*` 空目录，待用户点头一并清。

### 3.6 已裁决不再议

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

- **数据目录可能已被用户改到自定义路径**，日志跟在那里。v2.0.0 起**第一条日志就写数据目录**，默认 `<exe 同级>\data\barline.log`。排查前先确认日志在哪：读 `barline.log` 里那行 `构建：… 配置根=… 日志=…`。
- **配置根**（v2.0.0 起）默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。老配置迁移后旧文件改名 `config.json.migrated-<时间戳>.bak`，**不删**。
- **`%LOCALAPPDATA%\Barline\barline.log` 已于 2026-12-11 按授权删除**；同目录只保留 `config.json.migrated-20261211-174756.bak`（回滚用）。
- **日志是追加写、不是每次新建**：验收时别用「第 2 行」当判据，要用「最后一条 `构建：`」：
  ```powershell
  Select-String -Path "<日志路径>" -Pattern "构建：" | Select-Object -Last 1 | ForEach-Object { $_.Line }
  ```
- 构建用 PowerShell 7 跑 `build.ps1`；Bash 里调 powershell 会被安全策略拦。
- 若 `build.ps1` 报 `NativeCommandError`，手工注入 MSVC 环境（`PATH` / `LIB` / `INCLUDE` + 显式 `CC` / `CXX` 绝对路径）。
- `git worktree` 检出 `.ps1` 会触发 working-tree-encoding 转码失败；重建历史包用「detached checkout → build → 拷 exe → 回 main」。
- push 遇代理 502 时走 SSH：`git@github.com:Yi-One1/Barline.git`。
- 用户日常用**网易云 / 汽水音乐 / Edge（B 站）**测试；网易云 SMTC 恒报 `(duration=0, position=0)`，进度条/时长对它不可用。
- `.bat` 必须 **CRLF 无 BOM**；`.nsi` 必须 **UTF-8 BOM**（NSIS 3 读中文要求）。两者都有字节级测试锁住。
- 本机安装目录被用户改到 `D:\10_Apps\Installed\曲栏Barline\Barline`；本地歌词目录是 `E:\30_Media\Music\LX Music`（含 10 个程序落盘的 `.lrc` 在 `Barline\` 子目录，v2.0.0 首启会搬走）。

### 4.2 诊断日志关键字（排查时直接 grep）

| 关键字 | 含义 |
|---|---|
| `配置根：…` / `配置已迁移到 …` / `exe 目录不可写，配置根留在 …` | G2 配置根决策（`Fresh` / `Migrated` / `Fallback`） |
| `预览构建：配置根 …，跳过从 … 迁移` | `BARLINE_PREVIEW=1` 生效，正式配置未被动 |
| `日志已搬迁至 …` / `日志搬迁失败` | 仅用户自定义数据目录时出现 |
| `已清理 N 个旧更新包目录` | G3 启动期清理（N=0 时不打印） |
| `歌词目录已升级为双类型：本地 N 个 + 下载目录 …，配置版本 → 3` | G4 迁移触发 |
| `歌词落盘迁移：… → …（N 个 .lrc）` | G4 历史污染搬迁，只出现一次 |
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
| `WH_MOUSE_LL 钩子已安装（专用线程）/ 已卸载（专用线程退出）` | 滚轮钩子生命周期；菜单动画期间出现「已安装」= 线程归属被改回去了 |
| `托盘回调：右键抬起` / `菜单未取得前台` | 托盘菜单入口与前台抢占失败（后者会让 Esc 失效） |
| `文字色翻转` / `截图态` | 黑白切换路径 / 截图遮罩冻结生效范围 |
| `panic:` | `main.rs` panic hook 落盘，用于定位无声退出 |

### 4.3 发布包现状

- **最新 Release**：`https://github.com/Yi-One1/Barline/releases/tag/v2.0.0`（tag `v2.0.0`；资产 `Barline_v2.0.0_setup.exe` 615,089 B / `Barline_v2.0.0_portable.exe` 1,384,448 B）。
- **上一版**：`v1.23.0`（tag → `f98bf43`；资产 602,943 B / 1,351,168 B）。
- **`dist\`（唯一发布目录）**：v2.0.0 为 `曲栏Barline_v2.0.0_setup.exe` 与 `曲栏Barline_v2.0.0_portable.exe`，另有 v1.1.10 起的历史包与 `RELEASE-NOTES-*.md`。发布校验统一用 GitHub Release 资产自带 digest，**不生成/上传 `.sha256`**；无后缀 exe 自 v1.21.0 起不再产出。
- `v1.14.0`–`v1.14.2` 是图标功能的中间构建物，**不是有效发布包**。
- ⚠️ `v1.0.0`、`v1.1.0`–`v1.1.9` 已不在磁盘（早前清理误删，目录在 `.gitignore` 内无法恢复）。
- exe 哈希不可复现，不作身份凭证；交付身份写「源码全文件 + 字节数 + 资源版本」。

### 4.4 测试与验收口径

- 单测覆盖**纯逻辑**（布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移）。
- 渲染像素、真实热键、卡顿体感必须**用户真机看**；截图需先征得用户同意。
- 每组交付前主理人自己跑 `check` / `clippy` / `test` 并读测试汇总，不信工程师自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时属正常跳过。
- 当前 **851 个测试**（850 passed + 1 ignored）。增量：v1.22.0 发布时 803 → v1.23.0 +8 → v2.0.0 G1 +6、G2 +8、G3 +4、G4 +12、G5 +6（含返工 1）→ 本轮 G1 +1、G2 +1、G3 +6。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。

### 4.5 预览验收环境现状（新对话必读，别照旧步骤验收）

**G5 已于 2026-12-11 验收通过；真机迁移已完成（§3.1）**；本节保留为预览环境说明与迁移靶子重置方法。

预览目录 `G:\50_Dev\Projects\Active\Barline\target\release\` 现在**不是干净状态**：

| 项 | 现状 | 含义 |
|---|---|---|
| `config.json` | 存在，**version=3**，`dirs` = [`test-lyrics`(local), 空路径(download)]，`legacy_writeback_migrated=true` | G4 的迁移**已经真跑过一次**（用户提交后启动过预览版） |
| `test-lyrics\` | 只剩 `keep.txt`；`Barline\` 子目录**已消失** | 靶子被正常消耗：`.lrc` 已搬走、空目录已删 |
| `data\lyrics\` | `测试歌 - 测试手.lrc`、`坏女孩 - 徐良.lrc`、`꽃(FLOWER) - JISOO.lrc` | 靶子搬到位 + 真实播放落盘 |
| `temp\` | `user-folder\`（应保留）与 `barline-update-9.9.9`（普通文件，应保留）仍在；两个 `barline-update-1.2x.0\` 目录已被清 | G3 验收已通过，靶子按预期处理 |
| `data\barline.log` | G2 验收时已按用户同意删除过一次；现为 G3/G4 之后的新文件 | 用「最后一条 `构建：`」定位本次启动 |
| C 盘旧配置根 | 已迁移：安装目录 `config.json`（version=3）；`%LOCALAPPDATA%\Barline` 只剩 `config.json.migrated-20261211-174756.bak` | v2.0.0 真实迁移已完成，旧文件保留作回滚 |

**若要让 G4 重新可验收**，需要重置靶子（程序只在 `legacy_writeback_migrated=false` 时搬一次）：
1. 在 `target\release\test-lyrics\` 下重建 `Barline\` 子目录，放一个 `.lrc`；
2. 把 `target\release\config.json` 里 `legacy_writeback_migrated` 改回 `false`、`version` 改回 `2`（或直接删掉 `config.json` 让程序重建，但会丢白名单，需从 `%LOCALAPPDATA%\Barline\config.json.migrated-*.bak` 拷）。

### 4.6 v1.21.0 自动更新在仓库改名后失效（已诊断，不补兼容代码）

- **现象**：仓库由 `QuLan-Barline` 改名 `Barline` 后，v1.21.0 安装版「检查更新」失败，用户手动升级到 v1.21.1 才恢复。
- **根因**：v1.21.0 把仓库地址写死为旧名（`REPO` / `RELEASES_PAGE` / `ASSET_PREFIX` 三处）。旧 API 地址会 301 重定向，返回的资产 URL 已是新仓库，而 `validate_request` 用旧的 `ASSET_PREFIX` 做白名单前缀校验，地址对不上 → 判为不受信任。**GitHub 的 301 救不了这条前缀校验。**
- **裁决（2026-12-09）**：只记录、不加兼容代码；未来若再改名，必须同步三处常量（及测试里的 URL 字面量）并立即发 PATCH。

### 4.7 文档维护记录

- **2026-12-11（v2.0.0 收尾）**：`progress.md` 重写为 v2.0.0 交接版，删除 G5 验收步骤与过程细节，保留已完成 / 关键决策 / 未完成待办 / 踩坑；`README.md` 升 v2.0.0、补「v2.0.0 升级须知」与拖拽排序说明；`docs/ARCHITECTURE.md` 版本头同步 v2.0.0；`docs/PRD.md`、`docs/DATA-STORAGE.md` 版本基线同步；`scripts/build.ps1` 注释去掉过期的 `.sha256`。
- **跳过（历史存档，不与现行实现同步）**：`docs/TASKS.md`、`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid` / `sequence-diagram.mermaid`。
- **清理进度（2026-12-11）**：TEMP 86 项、两张旧截图、C 盘旧日志已删；`dist\` 旧包与 `target\` 未动，清单见 `dist\CLEANUP-MANIFEST-2026-12-11.txt`。

### 4.8 仓库体检记录（2026-12-11）

- tracked 文件 116 个，无 >500KB 大文件；`dist\`、`target\`、`.workbuddy/memory/` 均在 `.gitignore` 内，不会入库。
- 未发现密钥、token、本机个人路径；`src/storage.rs` 里的 `C:\Users\me\...` 是测试用假路径。
- `assets/screenshots/settings.png`、`widget.png`（v1.19.0 旧截图，README 未引用）已于 2026-12-11 删除。
- 远端 `origin` 为 SSH；`gh` 已登录 `Yi-One1`，token scopes 含 `repo`、`workflow`。

---

## 5. 接手须知（新对话从这里开始）

1. 先读本文件；`git status` / `git log --oneline -8` 确认干净与进度。当前应停在 v2.0.0 发布提交或其后的清理提交（`git log -1` 看主题）。
2. 检查 `gh auth status` 与 `git remote -v`；推送优先 SSH。
3. **发版后第一件事**：按 §3.1 做真实迁移复验；预览版验不到正式迁移。
4. 按用户新任务分组推进；每组「实现 → 补测试 → 跑 `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 停下给验收步骤」，用户说「没问题」再做下一组。
5. 工程师不启动 exe、不动 `dist\`、不 commit；提交、出包、发布归主理人。
6. 用户报「没反应 / 卡顿」类问题：**先读日志**（§4.2）+ 设计对照实验，别先改代码；菜单相关问题先读 §2.6。
7. 验收判据写之前先想清楚「这个文件是追加写还是每次新建」——§4.1 有踩过的坑。
8. 收尾：全量 `test` + `clippy`，同步文档，bump 版本、出包、发 Release（顺序见 §2.4），发版后手工验真实迁移（§3.1）。
