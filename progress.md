# 曲栏 Barline — 交接文档（progress.md）

> **用途**：新开对话 / 接手者的唯一入口。只读这一份即可恢复上下文；细节再查 `docs/`（PRD / ARCHITECTURE / QA 报告）。
> **最后更新**：2026-12-10 · 当前 **v1.22.0**（已发布；工作区含未发布改动，见 §1.7）· 测试 **811 个（810 passed + 1 ignored）** · `clippy -D warnings` 0 警告。

---

## 0. 项目速览

Windows 任务栏「媒体小组件」：**Rust + Direct2D 逐像素透明窗口**，内嵌任务栏条带（贴托盘区左侧 8px），通过 **SMTC** 读取/控制媒体会话，含封面 / 播控三键 / 进度条 / 音量 HUD / 逐字卡拉OK歌词 / 壁纸自适应对比度 / 共用一套自绘右键菜单（小组件 + 托盘）/ 全局快捷键 / WebView2 设置页。

| 项 | 值 |
|---|---|
| 栈 | Rust stable (MSVC，当前 1.100.1) + `windows` 0.62.2 + Direct2D / DWM / SMTC + WebView2 |
| 仓库 | `<仓库根>` · 远端 `git@github.com:Yi-One1/Barline.git` · 分支 **main** |
| 当前版本 | **v1.22.0**（`Cargo.toml` + `Cargo.lock` + `assets/barline.rc`（4 处）+ `installer/barline.nsi`，必须同步） |
| 质量 | 测试 **811 个**（810 passed + 1 ignored 联网用例；v1.22.0 发布时 803，本轮新增 8 条）· `clippy -D warnings` 0 警告 · release exe ≈ 1.26 MB |
| 构建 | `pwsh -NoProfile -File scripts\build.ps1 -Task check\|clippy\|test\|build\|package`（**禁止裸 cargo**） |
| 自测 | 根目录 `1. 一键启动预览.bat`（增量构建 + release 预览 + 实时日志；关闭 cmd 即退出） |
| 打包 | `-Task package` → 仅 `target\nsis\曲栏Barline_v<版本>_setup.exe`（**不再生成 `.sha256`**）；发布包放 `dist\` |
| 版本策略 | **严格 SemVer 2.0.0**：不兼容 → MAJOR；向下兼容的新能力 → MINOR；问题修正（含用户可感知的 bug 修复） → PATCH |
| 节奏 | 一次一组 → 全绿测试 → 单提交 → **用户真人验收** → 更新文档 → 下一组；收尾时统一升版本、出包、发 Release |

---

## 1. 已完成事项

### 1.1 版本演进（一览）

| 版本 | 主题 |
|---|---|
| v1.0.0 | M1–M5：骨架 → 小组件 → 歌词引擎 → 托盘/快捷键/在线歌词 → 设置页 → 打包 |
| v1.1.x–v1.3.1 | 菜单设置 / 自启 / 两态背景 / 亮度四道闸 / 快捷键回 `Ctrl+Alt` / lrclib 空 artist 修复 |
| v1.4.x | 在线歌词并发 + 8s 硬截止 + 换歌抢占；SMTC 分层降频 + 事件订阅 + 锚点三规则 |
| v1.5.0–v1.9.0 | 删右上角 × / 全屏遮挡 / 歌词落盘 / 顺序切换 / 媒体黑名单 |
| v1.9.1–v1.10.0 | 黑名单多会话 / 网易云歌词钟归零与连续性 / 双击打开设置 |
| v1.11.0–v1.13.1 | 清空缓存 / 改语言当窗生效 / 分区记忆 / 白名单 + 切换控件 / 暂停不漂移 |
| v1.14.x–v1.15.0 | 双音符图标同源重做 / 小组件改为任务栏子窗口（`WS_CHILD` + `SetParent`） |
| v1.16.0 / v1.17.x | 设置窗口重做 + 安装版 + 自动更新 / digest 校验 + 桌面快捷方式 / 文档校准 + 进程名缓存 |
| v1.18.0 | 设置界面重做：主题色、组标题、SVG 图标、Win11 控件规格、分段控件 |
| v1.19.0 | 16 条问题/需求（见 §1.4） |
| **v1.20.0** | **界面收尾：主题色块、两处右键菜单统一为自绘 jump list flyout（见 §1.2）** |
| **v1.21.0** | **设置页界面改造：媒体筛选品牌名/总开关/三卡合一、歌词与音量总开关独立、恢复默认页面级判据（见 §1.5）** |
| **v1.21.1** | **元数据补丁：GitHub 仓库改名 `Barline`、许可证与 exe 属性署名改「毅One」，无功能改动** |
| **v1.22.0** | **媒体筛选交互修正：空白名单 = 不接管；删手动输入；「已在名单内」胶囊；总开关关闭整页压暗（见 §1.6）** |

### 1.2 v1.20.0 本轮改造（G1–G5，已全部验收）

用户提出界面改造，逐组「实现 → 补测试 → 全绿 → 文档 → 单提交 → 用户验收」。G4 返工五轮、G5 返工三轮，结论都已沉淀到 §2.6。

| 组 | 内容 | 提交 |
|---|---|---|
| G1 | 设置页「主题色」色块改为 32×24、圆角 8px 的圆角矩形 | `38d999d` |
| G2 | 托盘右键菜单改为「主界面 / 设置 / 版本（禁用） / 退出」四项（原生菜单） | `1cce1ad` |
| G3 | 小组件菜单改为「✓ 显示歌词 / ─── / 主界面 / 设置 / 版本（禁用） / 退出」，删 4 个背景项与「关于」 | `3ac89a8` |
| G4 | 小组件菜单改 Win11 任务栏 jump list 风格自绘 flyout（非模态 + 同步逐帧动画） | `6b6ab1c` |
| G5 | 托盘右键菜单复用同一套 flyout（两处五项完全一致，仅落位不同）；G2 的原生实现被整体取代 | `da7a3da` |

- **G1**：`.accent-swatch` 由 26×26 圆形改 32×24 / 圆角 8px，间距 8px，hover 1.08→1.06；契约测试 `accent_swatches_are_rounded_rectangles`。
- **G2**：`ui::tray` 出 `menu_items(lang, version)` 纯函数；删除整条「拉黑/恢复当前应用」托盘链路（媒体筛选只留设置页）；新增 `TrayCommand::OpenMain`，「主界面 / 设置」经 `Effect::OpenSettingsAt` + `forceNav` 强制切页。
- **G3**：`ui::menu` 模型固定五项（勾选态跟随配置、版本项禁用）；删 `BgSlot` / `bg_target` / `set_background` / `menu.bg.*` / `menu.about` 等；背景仍只在设置页「外观」调。
- **G4**：自绘卡片（浅色 245/245/245 α247、深色 32/32/32 α240，1px 边框、8px 圆角、贴边轻阴影），`Segoe Fluent Icons` 图标列（歌词 E890 / 主界面 E80F / 设置 E713 / 版本 E946 / 退出 E7E8，勾选 E73E），行高 36、`pad_x` 16、`icon_w` 20、`text_gap` 14（`text_x`=50），卡高 197、窗口 244×217；入场 180ms 自下方 8px 上滑（首帧即不透明），退出 110ms 下滑 + 淡出。
- **G5**：托盘改走 `App::show_menu_at(GetCursorPos(), MenuOrigin::Tray)`，结果仍由 `WM_BARLINE_MENU_DONE` 回 `apply_menu_command`；`TrayCommand` 只剩「左键双击 → 打开设置」；托盘额外补一次 `platform::force_foreground` 以保证 Esc / ↑↓ 可用；新增 `place_menu_at_cursor`（落位优先级 **右下 > 右上 > 左下 > 左上**，可用区 = 显示器减任务栏条带）。
- **G5 第三轮的关键修复**：删掉 `SetCapture`（堆栈见 §2.6），关闭交给 `WM_ACTIVATE(WA_INACTIVE)`，阴影环 `WM_NCHITTEST → HTTRANSPARENT` 穿透，加 `PopupState::ready` 门，`WM_BARLINE_MENU_DONE` 的 `lparam` 带窗口句柄做迟到消息过滤，`show_menu_at` 改 `close_now(旧句柄)` 再开新；净删 `WM_BARLINE_MENU_REOPEN` / `reopen_at` / `pack_point` / `on_menu_reopen` / `reopen_point_is_ours` / `app::point_in`。`main.rs` 另加 panic hook 落盘。

### 1.3 v1.20.0 收尾

- **版本判定**：菜单外观/行为重做为向下兼容的界面改造，无配置格式与交互契约破坏 → **MINOR → v1.20.0**。
- **全量门禁**：`-Task test` = **778 passed / 0 failed / 1 ignored（共 779）**；`-Task clippy -D warnings` = 0 警告。
- **文档**：本文件按「已完成 / 关键决策 / 未完成待办」重组；`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md` 头部与菜单口径同步；`docs/TASKS.md` 及 `docs/` 历史报告保持存档不动（见 §1.4 末尾说明）。
- **发布**：见 §4.3（`dist\` 三件套 + tag + Release）。

### 1.4 历史版本要点（v1.16.0–v1.19.0，精简）

- **v1.16.0**：设置窗口重做（40px 自绘标题栏 + 两页 + 186px 左栏）；主题四档（跟随/浅/深/自定义 + 5 主题色）、`Ctrl+F` 分区搜索、六节「恢复默认设置」；NSIS per-user 安装版 + 自动更新（`HKCU\Software\Barline\InstallDir` 标记安装版，资产精确匹配，哈希校验后 `/S` 静默安装）。
- **v1.17.0**：自动更新优先读 GitHub 资产 `digest`（`sha256:<hex>`），缺失才回退 `.sha256`；安装器新增「创建桌面快捷方式」（默认勾选）。
- **v1.17.1**：文档校准；`platform::capture::ProcessNameCache` 缓存前台进程名（同 PID 60s 复用），去掉每秒 `OpenProcess`。
- **v1.18.0**：左栏 10 个图标改内联 SVG；每卡组标题、重复小字收敛为悬停提示；少选项下拉改分段控件；Win11 控件规格（40×23 开关、`:focus-visible`、`prefers-reduced-motion`）；预览 bat 注释全 ASCII（GBK 控制台下中文 `rem` 会被误执行）。
- **v1.19.0**（6 组 16 条）：① 双击小组件首次落主界面、中英双名「曲栏 Barline / Barline」、导航顺序、强调色改名主题色；② 版式细节（白底选中态、常显恢复按钮、按钮收窄、不透明度数值右置）；③ 快捷键总开关禁用联动；④ 通用页（启动时最小化只对自启生效、**删除「显示/隐藏小组件」整条功能含右上角 ×**、双击三档 `none/open_main/open_settings`）；⑤ 数据目录与歌词目录默认下沉到 exe 同级（`data\` / `lyrics\`，老用户静默迁移只搬不删，`config.json` 仍留 `%LOCALAPPDATA%\Barline`）；⑥ 标题栏更新胶囊 + 窗口打开/聚焦后台检查（10 分钟节流、失败 60s 退避）。
- **历史报告**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/spike-taskbar-child-2026-11-22.md` 是各阶段的存档，只作追溯，不代表当前实现；`docs/TASKS.md` 已在文首标注「历史规划文档（存档）」。

---

### 1.5 v1.21.0 本轮改造（G1–G6，已全部验收）

设置页界面改造，逐组「实现 → 补测试 → `-Task test` / `-Task clippy` → 文档 → 单提交 → 用户验收」；验收用根目录 `1. 一键启动预览.bat`（`-Task build` + debug 日志），验收阶段不打包。

| 组 | 内容 | 提交 |
|---|---|---|
| G1 | 媒体筛选名单行显示品牌名（进程名进悬停提示），删「浏览器进程名」与「检测到的应用」两条常驻小字 | `a3d5302` |
| G2 | 媒体筛选页总开关 `media.enabled`（默认关、关闭整页禁用、老配置有名单自动置开） | `86fd5a7` |
| G3 | 通用页数据目录 / 缓存位置字体统一为等宽路径（歌词默认目录并入、缓存占用降为说明文字） | `2d0d13b` / `0c6b97e` |
| G4 | 歌词 / 音量总开关独立成组（统一叫「总开关」）；两轮验收回修 | `ce22674` / `87f09bd` / `dabc484` |
| G5 | 媒体筛选三卡合一（保留三个小标题 + 段间分隔线）；回修列表间距 | `b22ff2f` / `62dbd51` |
| G6 | 六节「恢复默认设置」改纯页面级判据；通用页纳入数据目录 | `faffbd2` |

- **G1**：`player_map::display_name_for_process()`（全等、大小写不敏感）+ `display_names()`（按进程名去重）经 `state.mediaNames` 下发；JS 用 `names[entry] || entry`，查不到品牌名时原样显示进程名，绝不换成「未知应用」。
- **G2**：`MediaConfig.enabled`（默认 `false`）→ `MediaIndex.enabled`（`AtomicBool`），`is_filtered()` 首行早退放行；写入只走 `app::reduce_filter_enabled`（幂等 → 改配置 → `index.set` → `sync_list_now` → 落盘 + 回推，关闭时补 `MediaCommand::Refresh`）；`bridge::apply_set` 拒绝 `media.enabled`。迁移看原始 JSON 缺键且名单非空 → 一次性回填 `true`，之后用户主动关掉不再回填。
- **G3**：三处路径统一 `<button class="path">`（Consolas 12.5px、强调色、单行省略、title 悬停全路径）；数据目录行用 `.field-main`；缓存占用 `#lyrics-cache-usage` 从 `.label` 降为 `.desc`。
- **G4**：`#lyrics-enabled` / `#wheel-enabled` 搬到页面顶部独立「总开关」组（`common.master`），依赖项留在原组。两轮回修：① 音量「音量调节」、媒体筛选「媒体筛选」、快捷键组「总开关」+「全局快捷键」；② 音量关闭时依赖组挂 `data-dep="volume"`，`syncVolumeDeps()` 整片 `.dimmed` + 分段按钮 `disabled`；③ `commit_config()` 补 `settings_state_json()` + `push`，右键菜单 / 快捷键改歌词开关与设置页双向同步；④ 菜单动画期间 `show_menu_at` 先 `uninstall_wheel_hook()`，`on_menu_done` 用 `widget_wnd::cursor_over()` 按指针位置重挂（修「右键后鼠标卡住」）；⑤ 「恢复默认设置」不再受总开关管制（`applyFilterEnabledUI` 删掉对 `.section-reset` 的强制禁用）。
- **G5**：媒体筛选页只剩「总开关」+「筛选设置」两组；合并卡内三个 `.sec`（`filter-mode-card` / `filter-list-card` / `detected-card`），段标题 `.sec-head`（12.5px / 600 / `--text-2`），段间 `.sec + .sec { border-top }`；置灰逐段 `.dimmed`，整卡不再压暗。回修：`.sec > .list { padding: 12px 16px 0; gap: 8px }` + `:last-child` 补底 + 行内 8/12；列表与输入行之间去掉分隔线（`.sec > .list + .row { border-top: 0; padding-top: 8px }`）。
- **G6**：`sections_at_defaults` 纯页面级——通用页 `general` + `storage.data_dir`；媒体筛选排除 `app_names` 缓存；快捷键排除 `conflict_notified` / `version`。`reset_section("group-general")` 把 `data_dir` 回默认根；`reduce_reset_section` 发现自定义目录时复用 `ask_migrate_delete` 弹窗，结果写 `pending_migrate` / `pending_delete_old`，重启后执行。
- **契约测试**：G4 `lyrics_and_volume_master_switches_standalone`、`master_switch_names_are_short_and_consistent`、`volume_master_switch_gates_its_rows`（assets）、`menu_and_hotkey_lyrics_toggle_push_settings_state`、`context_menu_pauses_wheel_hook_while_animating`（app）；G5 `filter_three_cards_merge_into_one_with_sec_heads`（assets，含列表内边距）；G6 `sections_at_defaults_is_page_level`（bridge，替换旧 `sections_at_defaults_ignores_storage_and_learned_cache`）、`general_reset_prompts_for_storage_migration`（app）；G1–G3 的契约测试见各条实现（`media_enabled_*`、`filter_master_switch_gates_the_whole_section`、`general_storage_and_cache_paths_share_one_style` 等）。

### 1.6 v1.22.0 本轮改造（G1–G5，全部验收）

| 组 | 内容 | 提交 |
| --- | --- | --- |
| G1 | 三个页级总开关（显示歌词 / 音量调节 / 媒体筛选）删除行下说明小字，词条与旧文案一并清掉 | `c42a8dd` |
| G2 | **白名单空名单 = 一个都不接管**（小组件直接空态）；黑名单空表仍放行全部，两档语义从此不同 | `f9a666f` |
| G3 | 删除手动输入进程名（输入框 / 添加按钮 / datalist / 相关词条与测试）；加名单只走「检测到的应用」，清空按钮移到段标题右侧 | `39b119c` |
| G4 | 只记录仓库改名导致 v1.21.0 自动更新失效的根因（见 §4.5），不加兼容代码 | `531f15b` |
| G5 | 检测行「已在名单内」改为应用名右侧强调色胶囊；媒体筛选总开关关闭时三张 `.sec` 整段压暗（修「只有按钮变灰」） | `afd85a7` |

### 1.7 本轮未发布改动（2026-12-10 起，收尾时统一升版本）

| 组 | 内容 | 提交 |
| --- | --- | --- |
| G1 | 文档同步：§0 测试数 800→804（修正旧值并新增 1 条文案契约测试）、技术栈改记 Rust stable（当前 1.100.1）、README 打包注释去掉已废弃的 SHA-256；设置页两处旧文案（恢复默认确认不再提 v1.19.0 删掉的「小组件显示」；检测行按钮悬停提示不再教用户「手动输入进程名」，该入口 v1.22.0 已删） | `f1faf3e` |
| G2 | 开机自启动默认改为开启（只对新配置生效，老配置原值保留）；启动期把 Run 项与配置对齐（缺失 / 指向旧路径时补写，配置为关绝不删除），预览构建跳过对齐，防止「开关显示开、实际不自启」与污染用户的 Run 项（2 条自启契约测试：判据四组合 + 预览豁免、老配置显式值保留） | `af8927f` |
| G3 | 设置-通用新增「关闭窗口时」两档（隐藏到托盘 / 退出程序，默认隐藏）；从隐藏切到退出先弹应用内二次确认，取消不改设置；点 × / Esc / Alt+F4 统一走该设置，退出用 `Effect::Quit`；Esc 先关确认框、录制快捷键时只退录制；恢复默认回「隐藏到托盘」（4 条契约测试：默认与序列化、白名单写入、设置页接线、关闭分流） | `e40447b` |
| G4 | 小组件右键卡鼠标约 0.5s：`WH_MOUSE_LL` 从 UI 线程搬到专用钩子线程（自带消息循环；卸载用 `PostThreadMessageW(WM_QUIT)` + `join`，并有「先建队列再登记线程 id」的防死锁顺序）；UI 线程的菜单同步动画不再能堵住低级钩子回调；菜单期间仍摘钩子、`ensure_wheel_hook` 在 `menu_open` 时禁止重挂（1 条线程归属契约测试 + 原菜单接线测试补断言） | 本轮 |

---

## 2. 关键决策

### 2.1 铁律（不可违反）

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；该脚本注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版 bump 版本（全部位置）+ 出包；`dist\` 放全部发布包（历史 + 当前），只增不删。**所有打包文件名必须带中英文名**，且**只出两份**：`曲栏Barline_v<版本>_setup.exe`（安装版，也是自动更新资产）/ `曲栏Barline_v<版本>_portable.exe`（便携版）——**不再产出无后缀的 `曲栏Barline_v<版本>.exe`**（它与 setup 是同一份文件，重复资产只是噪音）。GitHub 上传后中文前缀会被过滤。**用户明确说「不打包/不发 Release」时按当轮指令执行**。
3. **本机安全约束**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表读取用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不截屏替代用户验收（截图须先征得同意）。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE。
5. **验收纪律**：用户真人验收为准，工程师自测只是第一层；不要用「测试通过」代替「行为正确」。
6. **交付即冻结**：发交付报告 = 那一刻的源码快照，报告后不许再改 `src/`；反向验证一律在副本里做。
7. **提交纪律**：**禁用 `git add -A` / `git add --renormalize`**，只显式 add 目标文件。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 2+22+22+2）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；删 × 后原位置留空（`limits::TRAILING_RESERVE = 20.0`），总宽与三键位置不变。
2. **存储**：`platform::data_dir()` 是唯一数据路径入口；`config.json` / `.tmp` 永远留默认根，删净时豁免；写盘用 tmp + 原子 rename。
3. **背景体系**：模糊已永久删除；`idle_mode` / `background_mode` 各自 `Translucent | Transparent` + alpha 1..=100；`Theme::apply_bg_config` 是唯一写入口；透明态必须携带 on_light 基色；淡入 120ms / 淡出 200ms。
4. **亮度判定（无 EMA）**：死区 + 连续 2 次确认 + 大幅跳变快速通道 + 反向冷却 2 帧；1px 描边已删除。
5. **歌词链**：内存 LRU → 磁盘缓存 → 本地目录 → 负缓存 → **在线并发**（lrclib 与网易云各起线程，首个命中即返回）。单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；**换歌即抢占**；网络失败最多重试 1 次（3s），超时不重试。缓存键摘平台后缀与首尾装饰，**版本标记（Live / 伴奏 / 翻唱 / 圆括号）一律不摘**；`MIN_PICK_SCORE=60`、时长差 >10s 淘汰；只认带时间轴歌词。
6. **SMTC 轮询**：**禁止改回全量轮询**。分层常量：快 500ms（状态）/ 中 1000ms（时间线）/ 慢 2000ms（元数据 + controls）/ 网易云 `(0,0)`×3 退避 5000ms。主通道是事件：会话级三种 `*Changed` → 回调只置 `AtomicBool` 脏位 → 60ms 下限 forced 全量读。
7. **位置锚点 `position_at`**：三规则（`smtc.rs::anchor_of`）——本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不许退回陈旧 `timeline_at`。
8. **歌词钟连续性**：`timeline_at` 的唯一语义是「`parts.position_ms` 是什么时候采到的」，**写位置必同写时刻、不写位置不许刷时刻**；`LyricClockMemory` 按 `(aumid, track_id)` 记忆（TTL 30min / CAP 16）；`Reset` 前先查记忆；`restorable()` 只放行「离开时 Paused」。
9. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；落盘唯一收口 `maybe_write_back`；落盘名 `歌名 - 歌手.lrc`（保留原始大小写，只新建不覆盖）。
10. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」纯内存；枚举只许「进入分区」+「手点刷新」；`execute()` 入口拦播控且不发假成功；`apply_blacklist` 是唯一写入入口；`media.mode = Blacklist | Whitelist`，**空名单两档都放行全部**。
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
11. 菜单入场 / 收起动画是 UI 线程上的同步 `sleep`（180 / 110ms）。低级鼠标钩子 `WH_MOUSE_LL` 的钩子本体**必须**跑在专用线程（`widget_wnd::run_hook_thread`，自带消息循环），绝不能装回 UI 线程；菜单期间仍按 §2.6 摘钩子。两条同时成立才算合格：只搬线程不摘钩子会多挂全局钩子；只摘钩子不搬线程仍可能被排队回调拖住（2026-12 G4 实证）。
12. **打包永远不再生成 `.sha256`**：校验统一用 GitHub Release 资产自带 digest（`sha256:<hex>`），本地不产生任何校验副本；历史上的 `.sha256` 只作存量，不再新增。**发布资产只出 `_setup.exe` 与 `_portable.exe` 两份**——无后缀的 `曲栏Barline_v<版本>.exe` 与 `_setup` 是同一份文件，永远不再产出、不再上传。

### 2.4 发 Release 的正确顺序

**必须先有 tag，再建 Release**（网页新建 tag 会落在分支当前 HEAD，曾导致 tag 指错）：

```bash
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

1. **动画四禁**：① 禁自建 `PeekMessage/GetMessage` 模态循环（UI 线程被占时与 Explorer 互锁，整条任务栏卡住）；② 禁 `TrackPopupMenuEx`（做不出 jump list 外观）；③ 禁 `SetTimer`/`WM_TIMER`（低优先级消息，「消息队列空了才合成」，首帧实测迟到 0.6–1.2s，`t` 直接 1.000 → 看起来就是「瞬间出现 + 上移一下」）；④ 禁靠消息泵空闲推帧（UI 线程上任何 100–250ms 的活都会把帧挤掉，实测只剩 2 帧/670ms）。
2. **唯一稳的做法**：入场 / 收起各在**自己的消息处理里同步逐帧跑完**（`run_open_animation` / `run_close_animation`，`FRAME_MS=8`，3 倍时长硬上限）。入场约 22 帧 / 180ms（自下方 8px 上滑），收起约 13 帧 / 110ms（反向滑回 + 淡出）。动画期间（≤180ms）自己的线程不派发消息是安全的，因为右键处理早已返回给 Explorer。
3. **首帧必须不透明**：`alpha=0` 的分层窗口会被 DWM 当空窗口延后合成，中间帧全丢；创建即最终尺寸 + 入场起点位置，首帧 `alpha=255` 后 `DwmFlush()`。
4. **绝不 `SetCapture`**：抢捕获会让菜单开着时任务栏悬停/点击全失灵（用户描述「任务栏被锁定」）；托盘/任务栏原生菜单持有捕获时被抢会当场抢回 → 我们在 `SetCapture` 那行**同步**收到 `WM_CAPTURECHANGED` → `DestroyWindow` → 释放 `PopupState`，而 `open()` 还攥着裸指针继续 `begin()` → use-after-free 进程无声退出（日志断在「菜单弹出」之前）。
5. **关闭路径**：`WM_ACTIVATE(WA_INACTIVE)`（点任务栏/桌面/别的窗口都收起，且那次点击本身照常生效）+ Esc + 菜单上右键 + `close_now`。阴影环 `WM_NCHITTEST → HTTRANSPARENT` 让卡片外点击穿透回任务栏。
6. **状态门与迟到消息**：`PopupState::ready` 在入场跑完前忽略一切关闭消息；`WM_BARLINE_MENU_DONE` 的 `lparam` 带窗口句柄，句柄不等就整条丢弃（`close_now` 销毁旧菜单后它的「已关闭」还排在队列里）。
7. **换位置重开**：不抢捕获后第二次右键本来就落在小组件/托盘上，`show_menu_at` 直接 `close_now(旧句柄)` 再按新锚点开新的；不需要回投坐标、不需要归属检查。
8. **图标字体只认自带码位**：勾选态用 `E73E`（`ICON_CHECK`），`"✓"` U+2713 在 `Segoe Fluent Icons` / MDL2 里没有码位，会渲染成豆腐块。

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

1. **G7 遗留 P3 · D2**：前端灰态行已实现；「完全没有 AUMID 的会话」仍在枚举阶段被丢弃（`smtc.rs::enumerate_apps` 的 `if !aumid.is_empty()`），是否显示成灰态行属产品口径，待定。D6 / D5 已关闭。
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

- **数据目录可能已被用户改到自定义路径**，日志跟在那里（不是 `%LOCALAPPDATA%\Barline`）。排查前先确认日志在哪；`%LOCALAPPDATA%\Barline\barline.log` 可能只有启动几行，是历史残留。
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

- **`dist\`（唯一发布目录）**：当前 `v1.22.0` 只含 `曲栏Barline_v1.22.0_setup.exe`（安装版 + 自动更新资产）与 `曲栏Barline_v1.22.0_portable.exe`（便携版），以及 v1.1.10 起的历史包与 `RELEASE-NOTES-*.md`，**只增不删**。发布校验统一用 GitHub Release 资产自带 digest，**不再生成/上传 `.sha256`**；无后缀的 `曲栏Barline_v<版本>.exe` 自 v1.21.0 起不再产出。
- `v1.14.0`–`v1.14.2` 是图标功能的中间构建物，**不是有效发布包**。
- ⚠️ `v1.0.0`、`v1.1.0`–`v1.1.9` 已不在磁盘（早前清理误删，目录在 `.gitignore` 内无法恢复）。
- exe 哈希不可复现，不作身份凭证；交付身份写「源码全文件 + 字节数 + 资源版本」。

### 4.4 测试与验收口径

- 单测覆盖**纯逻辑**（布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约）。
- 渲染像素、真实热键、卡顿体感必须**用户真机看**；截图需先征得用户同意。
- 每组交付前主理人自己跑 `check` / `clippy` / `test` 并读测试汇总，不信工程师自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时属正常跳过。
- 当前 **811 个测试**（810 passed + 1 ignored；v1.22.0 发布时 803，本轮新增 8 条：1 条文案契约、2 条自启契约、4 条关闭窗口与 Esc 契约、1 条滚轮钩子线程归属契约）。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。

### 4.5 v1.21.0 自动更新在仓库改名后失效（已诊断，不补兼容代码）

- **现象**：仓库由 `QuLan-Barline` 改名 `Barline` 后，v1.21.0 安装版「检查更新」失败，用户手动升级到 v1.21.1 才恢复。
- **根因**：v1.21.0 把仓库地址写死为旧名（`REPO` / `RELEASES_PAGE` / `ASSET_PREFIX` 三处）。旧 API 地址会 301 重定向（`api.github.com/repositories/<id>/...`），返回的资产 URL 已是新仓库 `github.com/Yi-One1/Barline/releases/download/...`；而 `validate_request` 用旧的 `ASSET_PREFIX` 做白名单前缀校验，地址对不上 → 直接判为不受信任，更新中止。**GitHub 的 301 救不了这条前缀校验**，所以旧版只能手动升级一次。
- **现状**：v1.21.1 已把三处常量同步到 `Yi-One1/Barline`，从这版起自动更新正常。
- **裁决（2026-12-09）**：只记录、不加兼容代码；未来若再改名，必须同步 `REPO` / `RELEASES_PAGE` / `ASSET_PREFIX`（及测试里的 URL 字面量）并立即发一个 PATCH 版本。

---

## 5. 接手须知（新对话从这里开始）

1. 先读本文件；`git status` / `git log --oneline -8` 确认干净与进度。
2. 检查 `gh auth status` 与 `git remote -v`；推送优先 SSH。
3. 按用户新任务分组推进；每组「实现 → 补测试 → 跑 `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 停下给验收步骤」，用户说「没问题」再做下一组。
4. 工程师不启动 exe、不动 `dist\`、不 commit；提交、出包、发布归主理人。
5. 用户报「没反应 / 卡顿」类问题：**先读日志**（§4.2）+ 设计对照实验，别先改代码；菜单相关问题先读 §2.6。
6. 收尾：全量 `test` + `clippy`，同步文档，按需提交推送、升版本、出包、发 Release（顺序见 §2.4）。
