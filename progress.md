# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-16 ｜ 当前分支：`main` ｜ 当前版本：**v2.6.0**（已发布）；`main` 顶部含未发布的 D2 与滑块标准对齐（待验收）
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

### 1.1 v2.6.0 本轮（已验收、已发布）

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| G1 | `d9ad33a` | 「通用 → 启动与显示」新增托盘单击 / 双击与小组件双击三项，均为「无操作 / 打开软件界面」两档；默认单击无操作、两个双击打开软件界面；打开时首次落主界面，进程内恢复上次分区。旧 `double_click` 三档与布尔字段兼容迁移。 |
| G2 | `a93dd5b` | 关于页、Cargo 元数据、当前架构文档、Windows 资源与安装器作者统一为「毅One」；GitHub 账号 `Yi-One1` 与仓库 URL 保持不变。 |
| 修正 | `e47ce4f` | 托盘双击 / 单击定时器日志按实际配置输出，不再在「无操作」时误报打开界面。 |
| R1 | `28e2ef3` | 设置页从纯手绘 D2D 原生窗整体回退到 WebView2 原版，界面与 2.5.1 完全一致。 |
| P1 | `ac5c2b9` | 打开设置页消除白闪、精简 WebView2 启动参数、补耗时日志（见 1.2）。 |

- **测试**：890 passed / 0 failed / 1 ignored；clippy 0 警告。
- **版本**：MINOR `2.5.1 → 2.6.0`（新增用户可见的设置项与行为变更，无破坏性配置变化）。
- **验收**：2026-12-15 用户回复「没问题」。
- **发布**：v2.6.0，资产见 1.5。

### 1.1a 待验收 · D2 无 AUMID 会话灰态行（未发布）

用户 2026-12-16 拍板：候选 1 按方案 A 处理，候选 2（表外播放器显示进程名）保持「未知播放器」不改。

- **问题**：`enumerate_apps` 收集阶段把 `SourceAppUserModelId()` 为空的会话直接丢弃；手动输入进程名已在 v1.22.0 删除，这类会话在设置页既看不到、也没有任何加入名单的入口。
- **处理（方案 A）**：不再静默丢弃——空 AUMID 的会话保留并合并成一条条目，finish 阶段由 `identity()` 得到 `process=""` → `playable=false` 的灰态行；前端沿用现成渲染：整行压暗、主文本「未知播放器」、副文本「无法解析进程名」、「加入」按钮置灰、悬停「无法识别进程名，不能加入名单」。多个无身份会话合并为一行。
- **边界**：这类会话没有任何可用于匹配的身份，仍然不能被加入黑名单/白名单（黑名单模式下照常显示，白名单非空时按名单外不显示）；灰态行只用于告知。不改判定、缓存、主循环与前端代码。
- **改动**：`src/media/smtc.rs`（`collapse_unknown_aumids()` + `media_app_entry()` 纯函数 + 枚举收集处不再跳过空 AUMID，空 AUMID 记一条 debug 日志）。
- **测试**：新增 `unknown_aumid_sessions_collapse_into_one_unplayable_row`（合并一行、顺序不变、空行 `playable=false` / `process=""` / `display_name="未知播放器"`，正常会话不受影响）。
- **验证**：`-Task test` **891 passed / 0 failed / 1 ignored**；`-Task clippy` 0 警告。
- **文档**：`docs/PRD.md` §7.4、`CHANGELOG.md` [未发布]、本文件同步。
- **真机验收步骤**：① 有正在播放的应用时打开 设置 → 媒体筛选 →「检测到的应用」点「刷新」→ 正常应用照常列出、可加入名单；② 若本机存在报不出 AUMID 的媒体会话（日志出现 `枚举：会话 #N 没有 AUMID，显示为灰态行`），列表里出现一行灰掉的「未知播放器 / 无法解析进程名」，按钮不可点；③ 切换黑名单 / 白名单、开关总开关，原有行为不变。

### 1.1b 待验收 · 滑块对齐统一标准（未发布）

用户 2026-12-16 要求按 win11-desktop-ui-standards 刚更新的滑块标准改造本软件滑块。

- **新标准（三项目统一，2026-12-16）**：原生 `<input type="range">` + `accent-color`；滑轨固定 120×20px（不随数值伸缩）；滑轨与右侧数值间距 6px（4 网格唯一登记例外）；数值列定宽 44px、右对齐、`tabular-nums`、Text 14/20、常规文字色，带单位，不用等宽字体；控件块定宽 170px（120+6+44），行右侧控件区最小宽 ≥170px；颜色行透明度滑块同规格；滑块悬停手型、禁用箭头。
- **旧实现差异**：滑条 168px、未定高度、行右侧 gap 8px / min-width 168px、数值 `min-width: 40px` 且挂 `.mono` 类、次文字色。
- **改动**：`assets/ui/index.html` 仅改外观页两条不透明度滑条（`bg-idle-alpha` / `bg-hover-alpha`）：`input.slider` 改为 `width: 120px; height: 20px; margin: 0` 并补 `:disabled { cursor: default }`；行右侧加 `.slider-ctl`（`gap: 6px; min-width: 170px`）；数值改用 `.slider-val`（44px 定宽右对齐、14/20 常规文字色、tabular-nums、Text 族名，不再挂 `.mono`）。拖动逻辑不变：`input` 只刷新百分比文字，`change`（`bind`）才发 `set`。
- **测试**：`src/settings/assets.rs` 更新 `windows_11_control_specs_are_locked`，新增 `sliders_follow_unified_win11_standard`（CSS 数值、两个滑条 DOM 结构、数值字体/颜色、拖动不发命令）。
- **实测（headless Edge，真样式表，2026-12-16）**：`slider 120×20`、数值列 `44×20`、间距 `6px`、控件块 `170px`、`line-height 20px`、`font-size 14px`、常规文字色、右对齐、`tabular-nums`、Text 族名、无横向溢出。
- **验证**：`-Task test` **892 passed / 0 failed / 1 ignored**；`-Task clippy` 0 警告。
- **文档**：`PROJECT-DESIGN.md`（核对日期 + 滑块条目）、`docs/ARCHITECTURE.md` §13.6/§13.8、`CHANGELOG.md` [未发布]、本文件同步。
- **真机验收步骤**：① 打开 设置 → 外观 →「小组件背景」，确认两条滑条比原来短一些（约 120px），右侧百分比固定 44px 列、右对齐不跳动；② 拖动「常规不透明度」「悬停不透明度」滑条，百分比实时变化，松手才落盘且小组件背景即时生效；③ 悬停滑条与数值为手型光标；④ 与其它行（分段、下拉、开关）垂直居中对齐，无文字换行或横向溢出。

### 1.2 设置页：原生尝试已回退 + 打开性能优化

**背景**：用户曾要求「减少语言种类、提升设置页性能」，拍板把设置页重写为纯手绘 D2D 原生 Rust（G1–G9）。验收时被判定「与原来不一致、半成品」，经二选一确认后**整体回退到 WebView2 页面**，改为在不改界面与交互的前提下优化性能与内存。

- **回退**：`assets/ui/index.html`（177,789 字节 / 3,396 行）是唯一界面基准；`src/settings/native/`、`src/release_contract.rs` 已删除。
- **保留的清理**：G9 删除的 11 个 Python 开发脚本不再恢复。

打开设置页的优化（不改界面 / 交互）：

1. **消除白闪**：窗口客户区在 WebView2 首帧前由 `WM_ERASEBKGND` 涂成页面底色（浅 `#F3F3F3` / 深 `#202020`），WebView2 自身 `SetDefaultBackgroundColor` 同色，切主题时同步。
2. **精简 WebView2 启动参数**：`--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection`，另关后台联网 / 组件更新 / 域可靠性 / 首次运行流程。
3. **耗时落日志**：环境就绪、controller 就绪、页面导航完成（含 `ok` / 导航 id）三段耗时，便于以后定位。

实测（release，本机 Win11 / 2560×1440）：

| 指标 | 2.5.1 基线 | v2.6.0 |
| --- | --- | --- |
| 窗口出现 | ~80–150ms（先白后内容） | ~100–130ms，首帧即页面底色 |
| WebView2 就绪 | 649–711ms | 648–727ms（同量级） |
| 页面导航完成 | 未记录 | 就绪后约 0.27s |
| 打开时 WebView2 整棵树私有内存 | 282MB | 257MB |
| 关窗后宿主进程 | 45.2MB | 43.4MB，多次开关不增长 |
| 小组件常驻 | 9–11MB | 9.1–9.3MB |

- **不做隐藏复用**：实测「隐藏窗口 + `TrySuspend`」后仍常驻约 244MB 私有内存，只为把二次打开从约 0.7s 压到 0.3s 以内，对常驻托盘的小组件不划算；维持「关窗即销毁」。
- **仍存在的上限**：WebView2 冷启动（浏览器进程 + 渲染进程）约 0.65–0.73s 是运行时的固有开销，不常驻进程就消不掉；要更快只能换渲染方案（已被否决）。
- **Tauri 2 评估（2026-12-15）**：不迁移。Tauri 只能接管设置页壳（`settings/webview.rs` 359 行）与托盘 / 单实例 / 更新器约 800 行管道代码，核心 4.9 万行 Win32 宿主、D2D 自绘、SMTC 与歌词逻辑原封不动；代价是依赖 50 → 300+ 包、exe 1.4MB → 4MB 量级、资产命名与静默更新规则要重做、890 条测试大量重写，且 WebView2 内存与冷启动一分不省。唯一值得借的是开发期热重载（本地 HTTP 加载页面，打包仍内嵌），列为候选。

### 1.3 v2.5.1 上一版（已发布）

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| G1 | `d4fa865` | 自动更新静默安装不再弹终端：NSIS 安装 / 卸载里的 `taskkill` 改用 `nsExec::Exec`；补契约测试。 |

- **根因**：NSIS 的 `.onInit` 和卸载段用 `ExecWait` 调 `taskkill.exe`。`taskkill` 是控制台程序，即使 `/S` 静默安装也会闪一个黑框；Rust 启动 setup 的 `CREATE_NO_WINDOW` 只盖住 setup 本身，盖不住它再拉起的 `taskkill`。
- **修复**：两处 `ExecWait` 改为 `nsExec::Exec`（插件隐藏控制台），并 `Pop $0` 取返回码；Rust 侧 `run_installer` 继续用 `CREATE_NO_WINDOW`。
- **测试**：`installer_script_contract` 锁定 nsi 必须含 `nsExec::Exec '"$SYSDIR\taskkill.exe"...`，且不得再出现对应的 `ExecWait`。
- **版本**：PATCH `2.5.0 → 2.5.1`（bug fix，无配置与存储变化）。
- **验证**：`-Task test` **884 passed / 0 failed / 1 ignored**；`-Task clippy` 0 警告；`-Task package` 编译通过。

### 1.4 v2.5.0 上一版（已发布）

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| G1 | `77cbca3` | 版本升 2.5.0；安装包 / 便携 zip 文件名带 `x64`；便携版改为 zip，根目录三文件并在构建时解压回读校验。 |
| G2 | `d114b49` | 更新器只认 `Barline-v<版本>-x64-setup.exe`；删除未使用的旧别名函数；页面与桥接样例同步，新增旧名拒绝测试。 |

### 1.4 关键决策及理由

- **静默更新用 nsExec**：`nsExec::Exec` 会创建隐藏控制台并等待返回码，正好覆盖 `taskkill`；`ExecWait` 会继承可见控制台，是本次弹窗的根因。Rust 的 `CREATE_NO_WINDOW` 保留，作为第一层保护。
- **PATCH 版本**：只修静默安装行为，无新功能、无配置格式变化 → `2.5.0 → 2.5.1`。
- **v2.5.0 的打包决策**：架构标识用 `x64`；便携版按主流做法放 `barline.exe` / `README.txt` / `LICENSE.txt` 三文件；更新器只认新资产名，旧名只在 v2.5.0 一次性兼容。

### 1.5 关键决策及理由

- **MINOR 版本**：新增用户可见的设置项（托盘单击 / 双击、双击小组件两档）与行为变更，无破坏性配置变化 → `2.5.1 → 2.6.0`。
- **设置页回退而不是继续补**：原生版只做到功能覆盖，度量与交互细节（左栏宽度、搜索、toast、更新胶囊、拖拽排序、内联改名）仍与旧页有差距，继续补的返工量与回归风险都高于回退；回退后页面逐字节等于 2.5.1 基线，一致性不靠测试猜。
- **白闪用底色擦除而不是延迟显示**：延迟到页面加载完再 `ShowWindow` 会把窗口出现从约 100ms 推到约 860ms，点击后一段时间毫无反应，体验更差；改为创建即显示 + `WM_ERASEBKGND` 涂页面底色。
- **不做「隐藏设置窗口 + `TrySuspend`」复用**：常驻约 244MB 私有内存，只换 0.4s 打开速度，对常驻托盘的小组件不划算。
- **不迁移 Tauri 2**：见 1.2 末尾评估；本项目的核心是 Win32 宿主 + D2D 自绘 + SMTC，Tauri 只能替换外壳，收益与代价倒挂。
- **删除 Python 开发脚本**：M1–M4 的抓屏 / 验收脚本已完成使命，留在仓库里只会扩大语言面与维护负担；历史报告仍可追溯，但脚本不再随仓库提供。
- **v2.5.1 的静默更新修复用 `nsExec`**：`nsExec::Exec` 会创建隐藏控制台并等待返回码，正好覆盖 `taskkill`；`ExecWait` 会继承可见控制台，是弹窗根因。Rust 的 `CREATE_NO_WINDOW` 保留，作为第一层保护。
- **v2.5.0 的打包决策**：架构标识用 `x64`；便携版按主流做法放 `barline.exe` / `README.txt` / `LICENSE.txt` 三文件；更新器只认新资产名，旧名只在 v2.5.0 一次性兼容。

### 1.6 发布资产（v2.6.0）

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.6.0-x64-setup.exe`（主安装包） | 633,859 | `A159A13268E75AD8907D81D12B07D673FBA7807BDB2DC8671F27D3933476E080` |
| `Barline-v2.6.0-x64-portable.zip`（便携版） | 588,439 | `50F980CFFF58DFC05FCAEAF530A4EA555B4EDDE3B36E17403EDED35DD83F2644` |

- 本地 `dist\` 文件名：`曲栏Barline-v2.6.0-x64-setup.exe` / `曲栏Barline-v2.6.0-x64-portable.zip`；上传 GitHub 后中文前缀被过滤为上面的资产名。
- setup 的 FileVersion / ProductVersion 均为 `2.6.0`，CompanyName 为「毅One」；zip 根目录三文件，`README.txt` 首行为 `曲栏 Barline v2.6.0（x64 便携版）`。
- 本版不需要旧名兼容包：v2.5.0 起更新器只认 `Barline-v<版本>-x64-setup.exe`，2.5.x 用户可直接升级。
- 清理材料：`dist\CLEANUP-MANIFEST-v2.6.0.txt` / `dist\CLEANUP-REPORT-v2.6.0.txt`（38 项，13.38 MB）。
- **已发布**：<https://github.com/Yi-One1/Barline/releases/tag/v2.6.0>（2026-12-15，非 Draft、非 Pre-release；两个资产已上传）。

### 1.7 发布资产（v2.5.1，历史）

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.5.1-x64-setup.exe`（主安装包） | 630,135 | `F3962138FA963CF8DBD2165F4DE75B948D9C7A280EFCBAF2546B28D4A6A45A72` |
| `Barline-v2.5.1-x64-portable.zip`（便携版） | 583,832 | `1A4C465C19512A1F6C61489DF57F6A6EDD57671B95F39A46A09AE5E2122BAAAF` |

- 中文前缀同样被 GitHub 过滤；setup 的 FileVersion / ProductVersion 为 `2.5.1`。
- 发布材料：`dist\RELEASE-NOTES-v2.5.1.md`；清理材料：`dist\CLEANUP-MANIFEST-v2.5.1.txt` / `dist\CLEANUP-REPORT-v2.5.1.txt`。
- **已发布**：<https://github.com/Yi-One1/Barline/releases/tag/v2.5.1>（2026-12-15）。

### 1.8 历史版本

- `v2.5.0`（2026-12-15）：发布文件名带 x64、便携版改 zip、更新器只认新资产名；tag `v2.5.0`，Release <https://github.com/Yi-One1/Barline/releases/tag/v2.5.0>。
- `v2.4.0`（2026-12-15）：窗口拖边缩放、缓存占用合并、删除长歌词滚动开关、步进默认 5%、播控三键悬停；提交 `05e7d7a`，Release 已发布。
- `v2.3.2`（2026-12-14）：预览启动器换 PowerShell、开关光标语义、恢复默认按钮对齐 BarWright。发布页 <https://github.com/Yi-One1/Barline/releases/tag/v2.3.2>。
- `v2.3.1`（2026-12-12）：设置页 Fluent 布局精修，新增设计系统文档与验收单。
- `v2.3.0`（2026-12-12）：Fluent 字体统一、小组件两行文字与 32px 封面同高。
- `v2.2.1` 及更早：详见 [CHANGELOG](CHANGELOG.md) 与 [GitHub Releases](https://github.com/Yi-One1/Barline/releases)；本地历史安装包在 `dist\历史版本\`。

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
8. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」；枚举只许「进入分区」+「手点刷新」；`media.mode = Blacklist | Whitelist`，黑名单空表放行全部、白名单空表一个都不接管。
9. **当前播放器识别**：四级回退（名单/进程名 → 窗口 AUMID → 全进程 AUMID / 会话标识 → 唯一出声）；第四级必须「SMTC 播放中 + 唯一进程出声」，多进程同时出声拒绝猜测。
10. **窗口宿主**：默认挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口；Explorer 重启靠 1s 心跳自愈；单实例互斥体 `Local\Barline.SingleInstance.v1`。
11. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先 digest，缺失才回退 `.sha256`；校验失败删半成品并拒绝执行。
12. **音量 HUD**：固定 1.5s；独立胶囊（图标 + 百分比）；**进度条永远只表示歌曲进度**，音量状态不改其高度 / 填充 / 拖动圆点。
13. **字体**：UI 设计上只用同一个 `Segoe UI Variable` 可变字体，按字号使用 Small / Text / Display 三档完整族名（裸名在 WebView2 中会回退，不是第二套字体）；`Segoe UI` 仅 Win10 回退；等宽只用 `Cascadia Mono` → `Consolas`；图标只用 `Segoe Fluent Icons` → `Segoe MDL2 Assets`。
14. **设置页几何**：页头两列、组间距 12、卡片 1px 无阴影、容器 / 控件 / 内嵌圆角 12 / 6 / 4；不要在项目里重新引入组件库或多套视觉语言。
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
- 不把表外播放器的显示名改成进程名：保持「未知播放器」（2026-12-16 裁决），静态表未命中时仍显示「未知播放器」。

## 3. 未完成待办

### 3.1 本版收尾（v2.6.0，已完成）

- [x] G1 托盘 / 小组件点击设置：提交 `d9ad33a`；全量测试与 clippy 通过。
- [x] G2 作者统一为「毅One」：关于页、Cargo、现行架构文档、资源与安装器；历史归档署名按裁决保留。
- [x] 设置页回退 + 打开性能优化：提交 `28e2ef3` / `ac5c2b9`，见 1.2。
- [x] 用户验收：2026-12-15 回复「没问题」。
- [x] 升 MINOR `2.6.0`：`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi` / README / 现行文档同步，版本一致性测试通过。
- [x] 全量 `-Task test` + `-Task clippy`：**890 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] `-Task package` 实测：setup `633,859` 字节、便携 zip `588,439` 字节；FileVersion / ProductVersion 均为 `2.6.0`。
- [x] 文档：`README.md` / `CHANGELOG.md` / 本文件 / `docs/ARCHITECTURE.md` / `docs/DATA-STORAGE.md` / `docs/PRD.md` 同步 v2.6.0 口径。
- [x] 仓库体检：112 个跟踪文件，无本机绝对路径、账号、Token 或私人信息；`.gitignore` 清理了已删除 Python 脚本的旧规则。
- [x] 推送 `main`（`4ab846b..5621c6f`）、tag `v2.6.0`（指向 `5621c6f`）、Release 上传两个资产；digest 与本地 SHA-256 一致。
- [x] 清理文件：按确认清单删除 38 项，共 14,026,517 字节（13.38 MB）；报告 `dist\CLEANUP-REPORT-v2.6.0.txt`；构建缓存、当前包与 `dist\历史版本\` 全部保留。

### 3.2 上一版收尾（v2.5.1，已完成）

- [x] 修复 NSIS `taskkill` 控制台窗口：`ExecWait` → `nsExec::Exec`，安装与卸载两处；提交 `d4fa865`。
- [x] `installer_script_contract` 锁住 `nsExec` 且拒绝对应 `ExecWait`。
- [x] 全量 `-Task test` + `-Task clippy`：**884 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] `-Task package` 实测：setup `630,135` 字节、便携 zip `583,832` 字节；FileVersion / ProductVersion 2.5.1。
- [x] 用户验收：2026-12-15 回复「没问题」（代码契约、包版本、静默安装行为均通过）。
- [x] 仓库体检：123 个跟踪文件，未发现本机绝对路径、账号或密钥；截图与文档无个人敏感信息。
- [x] 验收后收尾：复制到 `dist\`、推送 `main`（`037a203..cc59471`）、tag `v2.5.1`（指向 `cc59471`）、Release 上传两个资产并核对 digest。
- [x] 清理文件：按确认清单删除 34 项，共 2,623,702 字节；报告 `dist\CLEANUP-REPORT-v2.5.1.txt`，`target\release\`、当前包与 `dist\` 全部保留。

### 3.3 上一版收尾（v2.5.0，已完成）

- [x] 升版本 `v2.5.0`（`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi` / README / 现行文档）。
- [x] G1 打包命名与便携 zip：提交 `77cbca3`。
- [x] G2 更新器只认新资产名：提交 `d114b49`。
- [x] 全量 `-Task test` + `-Task clippy`：**884 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] `-Task package` 实测：setup `623,495` 字节、便携 zip `583,824` 字节；zip 根目录三文件校验通过。
- [x] 用户验收：2026-12-15 回复「没问题」（本地包名、zip 三文件、更新器命名均通过）。
- [x] 仓库体检：123 个跟踪文件，未发现本机绝对路径、账号或密钥；两张 README 截图只含界面与示例歌曲信息。
- [x] 验收后收尾：复制到 `dist\`、生成一次性旧名兼容包、推送 `main`（`bad1c91..ee7a842`）、tag `v2.5.0`（指向 `ee7a842`）、Release 上传三个资产并核对 digest。
- [x] 清理文件：按建议删除 37 项，共 3,510,604 字节；报告 `dist\CLEANUP-REPORT-v2.5.0.txt`，`target\release\` 与 `dist\` 全部保留。

### 3.4 后续候选（按需立项，均不阻塞）

1. **签名更新清单**：`latest.json` + Ed25519/minisign 签名，客户端内置公钥验签；比 GitHub digest 多一层独立信任根。
2. **G7 遗留 P3 · D2**（已处理，待验收，见 1.1a）：完全没有 AUMID 的会话不再在枚举阶段被丢弃，改为显示一行灰态行（不可加入名单）。
3. **卡顿续查**：`tick.probe` 每秒 `SHAppBarMessage` 偶发 24ms，缺真机证据不盲改。
4. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中。
5. **配置导出 / 导入**：`config.json` 是唯一需要备份的文件，可做 MINOR 新功能。
6. **表外播放器显示进程名**：已裁决（2026-12-16）**保持「未知播放器」，不改**。

### 3.5 已裁决不再议

- 不修网易云 seek：它恒报 `(0,0)`，改判据会重新打开已验收的歌词钟修复。
- G8-① 三条已知限制、G8-⑤ 判据不再改。
- 不做自动隐藏任务栏 ≤100ms 同步、竖排任务栏旋转、多显示器同时显示、歌词手动偏移校准、备用歌词源（P2）。
- 副任务栏首期只接管主任务栏，其余用 popup 模式兜底。
- 不做未知播放器的品牌名自动猜测（Windows 无接口）。
- 长歌词滚动不再提供开关，固定开启。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据、封面单击立即派发、Electron 托盘消息常量、字体令牌/字号梯度/胶囊光学居中/小组件对齐、页头与控件几何、四档 DPI 排版。
- v2.4.0 追加：拖边热区到 `HT*` 映射、`windowResizeStart` 源码锁、按钮 `nowrap` 契约、缓存占用行只有「清空」、长歌词滚动设置消失且旧字段被忽略、步进默认 5%、三键 hover 缩放的进入/退出/切换/停表真值表。
- v2.5.0 追加：打包名与便携 zip 三文件契约（NSIS `${ARCH}`、`build.ps1` 的 `/DARCH=x64`、setup/zip 名、解压回读条目）、更新器新资产名、旧资产名 URL 必须拒绝。
- v2.5.1 追加：`installer_script_contract` 锁定安装 / 卸载的 `taskkill` 必须走 `nsExec::Exec`，并拒绝 `ExecWait` 写法。
- v2.6.0 追加：托盘 / 小组件三档点击的默认值与旧配置迁移（`click_actions_are_persisted_and_legacy_values_are_accepted`、`general_defaults_are_tray_single_off_and_double_open_app`）、设置页底色常量（浅 `#F3F3F3` / 深 `#202020`）、版本元数据四处同步（`release_version_metadata_is_in_sync`：`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi`）。
- 待验收（D2）追加：`unknown_aumid_sessions_collapse_into_one_unplayable_row`（空 AUMID 会话合并一行、顺序保留、`playable=false` / `process=""` / `display_name="未知播放器"`，正常会话仍可加入）。
- 待验收（滑块标准）追加：`sliders_follow_unified_win11_standard`（滑轨 120×20、间距 6px、数值列 44px 右对齐 14/20 常规文字色 tabular-nums、控件块 170px、两条透明度滑条同规格、拖动不发命令）。
- 当前基线 **892 passed / 0 failed / 1 ignored**，clippy 0 警告。
- 渲染像素、真实热键、卡顿体感必须用户真机看；截图需先征得同意。
- 每组交付前自己跑 `-Task test` / `-Task clippy` 并读汇总，不信自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时正常跳过。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。
- `cargo fmt --check` 在仓库基线上有大量既存格式差异，不能直接全局 `cargo fmt`；当前质量门禁是 test + clippy。
- 本轮界面验收记录见 `docs/UI-ACCEPTANCE.md` 第八节，2026-12-15 用户确认「没问题」。

## 5. 诊断与踩坑

- **日志是追加写**：验收时别用「第 2 行」当判据，用最后一条 `构建：`。
- **日志位置**：默认 `<exe 同级>\data\barline.log`；用户改过数据目录就跟着走；先读日志里的 `构建：… 配置根=… 日志=…`。
- **配置根**：默认 `<exe 同级>\config.json`；exe 目录不可写才回退 `%LOCALAPPDATA%\Barline`。
- **旧配置**：迁移后旧文件改名 `config.json.migrated-<时间戳>.bak`，保留作回滚，不自动删。
- **构建**：PowerShell 7 跑 `build.ps1`；若报 `NativeCommandError`，手工注入 MSVC 环境。
- **构建中断**：关机 / 强杀可能留下损坏 PDB（`LNK1285`）；删掉报错指向的 `target\release\build\barline\...\out\*.pdb` 再编译。
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.ps1` 预览启动器用 UTF-8 BOM + CRLF；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览启动器**：先 `Stop-Process -Name barline -Force` 等互斥体释放，再 `-Task build`；日志按 `<exe 同级>\data\barline.log` 找，先给尾部 20 行，之后每 250ms 增量读。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。
- **拖边无反应**：先确认页面根元素是否带 `window-maximized`（最大化时热区被隐藏）；再确认 `.win-resize` 是否被其它 fixed 元素盖住；正常路径是页面发 `windowResizeStart:left` 等，Rust `begin_resize()` 发 `WM_NCLBUTTONDOWN`。
- **未知播放器识别**：失败时日志 `会话音量：没有匹配的音频会话（…候选=[进程名(pid,peak=…,aumid=…)]）`。LX Music 案例：AUMID `cn.toside.music.desktop`、进程 `lx-music-desktop.exe`、窗口无 AUMID、进程 AUMID 接口返回无身份，最终靠「唯一出声」接管；品牌名另靠静态表。
- **托盘唤醒**：日志看 `点击封面 → 激活结果=… 耗时=…ms`。成功应为 `tray-message`、`uID=3`、约 20ms；若 `tray-message` 超时，先核对 `uID` 是否现场探测到、主窗口是否真的从隐藏变可见；**不要**改回写死 2 或点托盘图标。

## 6. 文档地图

- **现行文档（与当前实现同步）**：`README.md`、`CHANGELOG.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、本文件。
- **设计选型**：`docs/DESIGN-SYSTEMS.md` 只回答“该用哪套设计系统”，具体值以对应官方文档为准；本项目已登记的选型与例外见 `PROJECT-DESIGN.md`。
- **2026-12-15 文档检查（v2.6.0）**：`PROJECT-DESIGN.md`、`docs/DESIGN-SYSTEMS.md` 未受本版影响，已检查、无需修改；`assets/screenshots/` 两张 README 截图只含程序界面与示例歌曲信息，无本地绝对路径、个人信息或 Token；`docs/M1–M4-REPORT.md` 与 `QA-M*-REPORT.md` 里引用的 Python 脚本已在 v2.6.0 删除，报告按历史归档保留、不改写。
- **验收记录**：`docs/UI-ACCEPTANCE.md`，v2.4.0 六项于 2026-12-15 由用户验收通过；v2.6.0 的托盘 / 小组件点击与设置页回退由用户口头验收（2026-12-15「没问题」），未另立验收单。
- **历史归档（只作追溯，不与现行实现同步）**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid`。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -8` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：版本 → 全量测试 → 文档 → 仓库体检/推送 → 打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\`、不擅自清理；提交、出包、发布由主理人执行。
