# 曲栏 Barline — 交接文档（progress.md）

> **用途**：新开对话 / 接手者的唯一入口。只读这一份即可恢复上下文；细节再查 `docs/`（PRD / ARCHITECTURE / QA 报告）。
> **最后更新**：2026-12-08 · 当前 **v1.19.0**（v1.20.0 开发中）· 测试 **759 passed + 1 ignored（共 760）** · `clippy -D warnings` 0 警告。

---

## 0. 项目速览

Windows 任务栏「媒体小组件」：**Rust + Direct2D 逐像素透明分层窗口**，内嵌任务栏条带（贴托盘区左侧 8px），通过 **SMTC** 读取/控制媒体会话，含封面 / 播控三键 / 进度条 / 音量 HUD / 逐字卡拉OK歌词 / 壁纸自适应对比度 / 托盘菜单 / 全局快捷键 / WebView2 设置页。

| 项 | 值 |
|---|---|
| 栈 | Rust 1.99.1 (MSVC) + `windows` 0.62.2 + Direct2D / DWM / SMTC + WebView2 |
| 仓库 | `<仓库根>` · 远端 `git@github.com:Yi-One1/QuLan-Barline.git` · 分支 **main** |
| 当前版本 | **v1.19.0**（`Cargo.toml` + `Cargo.lock` + `assets/barline.rc` 4 处 + `installer/barline.nsi` 默认值，必须同步） |
| 质量 | 测试 **760 个**（759 passed + 1 ignored 联网用例）· `clippy -D warnings` 0 警告 |
| 构建 | `pwsh -NoProfile -File scripts\build.ps1 -Task check\|clippy\|test\|build\|package`（**禁止裸 cargo**） |
| 自测 | 根目录 `1. 一键启动预览.bat`（增量构建 + release 预览 + 实时日志；关闭 cmd 即退出） |
| 打包 | `-Task package` → `target\nsis\曲栏Barline_v<版本>_setup.exe` + `.sha256`；发布包放 `dist\` |
| 版本策略 | **严格 SemVer 2.0.0**：不兼容 → MAJOR；向下兼容的新能力 → MINOR；问题修正（含用户可感知的 bug 修复） → PATCH |
| 节奏 | 一次一组 → 全绿测试 → 单提交 → **用户真人验收** → 更新文档 → 下一组；用户要求时才出包/发 Release |

---

## 1. 已完成事项

### 1.1 历史总览（按版本）

| 阶段 | 内容 | 版本 |
|---|---|---|
| M1–M5 | 骨架 → 完整小组件 → 歌词引擎 → 托盘/快捷键/在线歌词 → WebView2 设置页 → 打包；四份 QA 报告全通过 | v1.0.0 |
| 第二轮（12 项） | 歌词入任务栏 / 数据目录自定义 / 音量步进 / 两态背景 / 封面激活 / 删除循环随机 | v1.1.0–v1.1.21 |
| 第三轮（12 项 / 6 组） | 菜单设置 / 自启 / 悬停下拉 / 亮度四道闸 / 快捷键回 Ctrl+Alt / lrclib 空 artist 修复 | v1.1.22–v1.3.1 |
| 第四轮 | 歌词并发查询 + 8s 硬截止 + 换歌抢占；SMTC 分层降频 + 事件订阅 + 锚点三规则 | v1.4.0–v1.4.4 |
| 第五轮 | 右上角 × / 全屏遮挡 / 悬停按下反馈 / 歌词落盘 / 顺序切换 / 死码清理 / 媒体黑名单 | v1.5.0–v1.9.0 |
| 第六轮 | 黑名单多会话 / 网易云歌词钟归零与连续性 / 双击打开设置 | v1.9.1–v1.10.0 |
| 第七轮 | 清空缓存 / 改语言当窗生效 / 分区记忆 / 白名单与切换控件 | v1.11.0–v1.13.0 |
| 第八轮 | 暂停不漂移（粘性会话优先级） | v1.13.1 |
| 第九轮 | 双音符图标重做（全部出口同源） | v1.14.0–v1.14.3 |
| 第十轮 | 小组件改为任务栏子窗口（`WS_CHILD` + `SetParent`） | v1.15.0 |
| 第十一轮 | 图标换新：白底 + 紫→红彩虹渐变、72% 音符 | v1.15.0（源码） |
| 第十二轮 | **设置窗口重做 G1–G6 + 安装版 + 自动更新** | **v1.16.0** |
| 第十三轮 | **自动更新改用 GitHub digest；安装器可选桌面快捷方式** | **v1.17.0** |
| 第十四轮 | **文档校准 + 前台进程名缓存（卡顿续查）** | **v1.17.1** |
| 第十五轮 | **设置界面重做：主题色 / 组标题 / SVG 图标 / Win11 规范 / 分段控件** | **v1.18.0** |
| 第十六轮 | **16 条问题/需求：窗口落地、版式细节、快捷键禁用、通用页、数据目录下沉、标题栏更新提醒** | **v1.19.0** |

### 1.2 v1.16.0 设置窗口重做（G1–G6，历史）

用户要求参考同机 `BarWright` 项目重做设置窗口，只做设置窗口，任务栏小组件外观 / 行为不动。

- **G1 窗口壳**：40px 自绘标题栏（图标 + 曲栏 + 版本 / 最小化·最大化·关闭），可缩放，默认 880×620、最小 720×520；功能页（歌词 / 音量 / 媒体筛选）+ 设置页（外观 / 快捷键 / 通用 / 关于）两页，186px 左栏；全部 section id、设置项与中英双语保留。
  - 拖动：页面 `mousedown` → `windowDragStart` → `begin_drag()`（`ReleaseCapture` + `WM_NCLBUTTONDOWN / HTCAPTION`）；双击两次 `mousedown` 500ms 判定。
- **G2 主题四档 + 强调色**：`config.ui.theme` = `follow / light / dark / custom`；`ui.accent` = `orange / pink / green / blue / purple`（仅 `custom` 生效）。页面 `[data-theme]` 驱动，Rust 同步 DWM 明暗；只写 `cfg.ui`，不碰小组件 `cfg.appearance`。
- **G3 设置页搜索**：`Ctrl+F` 聚焦，只过滤分区；匹配分区标题 / 副标题 / 组标题 / 行标签与说明；无结果两处空态。
- **G4 每节恢复默认**：6 个可恢复分区右上角「恢复默认设置」（关于页没有），已默认时置灰；确认后 `resetSection`，同时补齐自启注册表、DWM、热键、托盘语言、小组件可见性、背景重采样等系统副作用。
- **G5 关于页 + 检查更新**：版本与作者 / 仓库与许可 / 歌词来源 / 更新四组；手动点按钮才联网查 GitHub Releases，五种状态；`openRepo` / `openIssues` / `openReleases` 三个固定外链。
- **G6 安装包 + 全量自动更新**：
  - `installer/barline.nsi`：NSIS 3、`RequestExecutionLevel user`、per-user 安装到 `%LOCALAPPDATA%\Programs\Barline`；写 `HKCU\Software\Barline\InstallDir`（安装版标记）、开始菜单快捷方式、卸载项；静默安装成功后在 `.onInstSuccess` 拉起新版本；安装前 `taskkill` 旧进程。
  - `scripts/build.ps1 -Task package`：release 构建 + `makensis` + 输出 `target\nsis\Barline_v<version>_setup.exe` 与同名 `.sha256`。
  - `src/update.rs` + `update/{download,sha256}.rs`：安装版判定 = exe 父目录 == `InstallDir`；Release 资产精确匹配 `Barline_v<版本>_setup.exe` / `.sha256`；WinHTTP 下载（允许跨主机 302）→ SHA-256 校验 → `/S` 静默安装并退出；版本 / URL / 文件名三重校验，防页面注入任意下载。
  - 便携版发现新版本只提示并打开发布页。
  - 预览退出联动：`BARLINE_PREVIEW=1` 时 `main.rs` 在 `log::init()` 前 `AttachConsole(ATTACH_PARENT_PROCESS)`，关闭 cmd 窗口曲栏一起退出。

### 1.3 v1.17.0 更新校验与桌面快捷方式（历史）

- **自动更新优先读 GitHub digest**：Release 资产元数据自带 `digest`（`sha256:<64 位十六进制>`），页面检查更新时一并取出，随 `installUpdate` 传给 Rust；`src/update.rs::parse_digest` 校验格式后直接用于比对下载包。
  - 兼容旧客户端：`.sha256` 资产仍然保留并上传；新客户端只有在 digest 缺失时才回退下载 `.sha256`。
  - 安全边界不变：版本必须更高、安装包 URL 必须是本仓库 Release 资产且文件名精确匹配、哈希必须校验通过。
- **安装器新增桌面快捷方式选项**：`installer/barline.nsi` 在「选择安装位置」之后增加自定义页，复选框「创建桌面快捷方式」**默认勾选**；勾选时创建 `$DESKTOP\曲栏Barline.lnk`，卸载时一并删除。静默安装（自动更新）跳过页面，不额外创建桌面快捷方式。
  - 卸载器补 `SetShellVarContext current`，确保按当前用户桌面路径删除。
- 测试：**+2**（`parse_digest` 格式、digest-only 请求解析；另加安装器桌面快捷方式契约断言）；**756 passed + 1 ignored**；`clippy -D warnings` 0 警告。

### 1.4 v1.17.1 文档校准 + 进程名缓存（上一轮）

- **过程**：用户按组验收，每组「实现 → 补测试 → 全量门禁 → 本地单提交」；G1、G2 用户均回复「没问题」；G3 由用户拍板不做。
- **G1 文档校准**（提交 `715f38d`）：
  - 修正 `progress.md` 过期待办：移除已完成的 D-6、G7 P3 的 D6/D5、`.gitattributes` 三条；D2 按实况改写。
  - `ARCHITECTURE.md` 头部同步；`PRD.md` 头部版本号与交付形态校准；`README.md` 截图说明补全。
  - 新增 `release_version_metadata_is_in_sync` 契约测试：锁住 `Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi` 四处版本一致。
- **G2 前台进程名缓存**（提交 `3681f02`）：
  - 1s 心跳原来每秒 `OpenProcess` + `QueryFullProcessImageNameW` 判截图工具；新增 `platform::capture::ProcessNameCache`，同一 PID 在 `limits::CAPTURE_NAME_CACHE_TTL_MS`（60s）内复用，PID 变化立刻重查，`pid == 0` 不查。
  - `App::detect_capture_with` 接入缓存；截图工具判定语义不变。
  - 测试 **+3**。
- **G3 不做**：`note_state_jump()` seam 抽取属测试工程债，用户拍板暂不做（见 §3.4）。
- **版本判定**：本轮均为内部优化 / 文档与测试，无新能力、无不兼容变更 → **PATCH → v1.17.1**。
- **门禁**：`-Task test` = 760 passed / 0 failed / 1 ignored；`-Task clippy`（`-D warnings`）0 警告。
- **发布包（`dist\`）**：
  - 安装版 `曲栏Barline_v1.17.1.exe` = 581,528 B，SHA256 `2FE3E7D0C6AE5DAD4D9534E65F8D773380D02AE5BE46D48590C00D5E616CAE54`
  - 便携版 `曲栏Barline_v1.17.1_portable.exe` = 1,285,632 B，SHA256 `227E76FA47A233F19DBD2FDA34B09BF1E91F1B5DDE30D23D5919B099C1CED71C`
  - 自动更新用 `曲栏Barline_v1.17.1_setup.exe` + `.sha256`（与安装版同一文件）
- **Release 资产**：GitHub 会过滤中文前缀，实际资产为 `Barline_v1.17.1.exe`、`Barline_v1.17.1_portable.exe`、`Barline_v1.17.1_setup.exe`、`Barline_v1.17.1_setup.exe.sha256`；Release 页 https://github.com/Yi-One1/QuLan-Barline/releases/tag/v1.17.1 。
- **旧客户端兼容**：v1.16.x 只认 `.sha256`，所以本版必须带 `Barline_v1.17.1_setup.exe.sha256`；v1.17.0 起客户端优先读 GitHub digest。

### 1.5 v1.18.0 UI 重做（已完成）

用户提出 5 项界面问题，按组推进；每组全量测试 + clippy 通过后本地提交、用户验收。

- **G1 主题色变量统一**（已完成）：新增 `--raw-*` 五套原始色，强调色块与「自定义」磁贴预览圆点共用；`applyUiTheme` 把当前强调色写到 `data-accent-dot`，圆点随粉/绿/蓝/紫切换；新增 `custom_theme_dot_follows_current_accent` 契约测试。
- **G2 卡片标题 + 小字精简**（已完成）：16 张卡片全部包进 `.group`，补齐「主题 / 小组件背景 / 歌词显示 / 滚轮与步进 / 筛选方式 / 检测到的应用 / 全局快捷键 / 启动与显示」等组标题；删除 9 条重复说明，长说明收敛为一行（本地优先、缓存、数据目录等），完整细节改为组标题悬停提示；契约测试锁住「卡片数 = 分组数 = 组标题数」。
- **G3 左栏图标重绘**（已完成）：左栏 3 个功能项 + 设置入口 + 返回/搜索 + 4 个设置项，共 10 个图标全部换为内联 SVG symbol（16 设计盒、`currentColor`、1.5 描边）；外观、关于、通用（滑杆）、齿轮、返回、搜索沿用 BarWright 同款几何，歌词（双八分音符）、音量（扬声器 + 声波）、筛选（漏斗）、键盘按同风格新画。新增 `nav_icons_are_geometric_svgs` 契约测试：锁 10 个 symbol、10 处 `use` 引用、禁止字符图标回归；测试 **762 passed + 1 ignored**。
- **G4 Win11 规范修正 + 细节打磨**（已完成，含一轮返工）：补全局 `:focus-visible`（2px 强调色、偏移 2px）与 `prefers-reduced-motion`；开关改为 Win11 规格 40×23（滑块 15px、行程 17px）；滑条 168px、行右侧控件区最小 168px、下拉高 28px、常规按钮 30px / 紧凑 24px；新增 `windows_11_control_specs_are_locked` 契约测试。预览日志脚本改为轮询 `barline` 进程，程序退出（含被下一次启动关闭）后脚本立即返回，旧 cmd 窗口自动关闭。
  - **返工（首轮验收后）**：歌词「本地歌词目录」与「检测到的应用」的操作按钮移到组标题右侧，删除独占整行的空行；媒体筛选改为「使用名单」行 + 黑/白名单分段控件；进程名输入改两行式（标签/说明/输入在左，添加/清空在右）；缓存路径独立成一行可点文本；外观 2 个、音量 2 个、语言 1 个少选项下拉框改为分段控件（支持方向键），单选项「调节范围」改为静态值；测试 **764 passed + 1 ignored**。
  - **预览 bat 乱码修复**：`.bat` 中的中文 `rem` 注释在中文 Windows 的 GBK 控制台下被错误解码，个别字节对会让 cmd 把注释后半截当命令执行；注释全部改为 ASCII 英文，并新增字节级契约（CRLF、无 BOM、全 ASCII），测试 **764 passed + 1 ignored**。
- **版本判定**：新增可见 UI 能力（SVG 图标、组标题、分段控件、Win11 焦点态）属向下兼容的功能性新增 → **MINOR → v1.18.0**。
- **门禁**：`-Task test` = 764 passed / 0 failed / 1 ignored（共 765）；`-Task clippy`（`-D warnings`）0 警告。
- **发布包（`dist\`）**：
  - 安装版 `曲栏Barline_v1.18.0.exe` = 582,522 B，SHA256 `68792C7EAD22E7227B9B4DD89317BC45EFB47137C37EBBC83C9C9038A7767B6F`
  - 便携版 `曲栏Barline_v1.18.0_portable.exe` = 1,292,800 B，SHA256 `26224D0F59476D4C4B8A520A33BBD2168C0EBB79A0401D93FCB824D84D43772D`
  - 自动更新用 `曲栏Barline_v1.18.0_setup.exe` + `.sha256`（与安装版同一文件）
- **Release**：tag `v1.18.0` → `bb6c5ab`；资产经 GitHub 过滤中文前缀后为 `Barline_v1.18.0.exe`、`Barline_v1.18.0_portable.exe`、`Barline_v1.18.0_setup.exe`、`Barline_v1.18.0_setup.exe.sha256`；页面 https://github.com/Yi-One1/QuLan-Barline/releases/tag/v1.18.0 。
  - 旧客户端兼容：v1.16.x 只认 `.sha256`，所以本版必须带 `Barline_v1.18.0_setup.exe.sha256`；v1.17.0 起客户端优先读 GitHub digest。

---

## 1.6 v1.19.0 分批改造（已完成，6/6 组全部验收）

用户 2026-12-07 一次提出 16 条问题 / 修改 / 新增，合并为 6 组，逐组「实现 → 补测试 → 全绿 → 文档 → 单提交 → 用户验收」。版本号在全部组完成后统一 bump 到 v1.19.0（新增能力 = MINOR；数据目录默认位置变更带静默迁移与回退，不破坏既有数据，按用户裁决不走 MAJOR）。

| 组 | 内容 | 状态 |
|---|---|---|
| G1 | 窗口落地 + 命名文案（需求 1/2/3/5/7） | ✅ 已完成，已验收 |
| G2 | 版式与控件细节（需求 4/6/11/16 + 15 删按钮） | ✅ 已完成，已验收 |
| G3 | 快捷键禁用联动（需求 15 行为部分） | ✅ 已完成，已验收 |
| G4 | 通用页行为改造（需求 12/13/14） | ✅ 已完成，已验收 |
| G5 | 数据目录与本地歌词（需求 9/10） | ✅ 已完成，已验收 |
| G6 | 标题栏更新提示 + 自动检查（需求 8） | ✅ 已完成，已验收 |

### G1 窗口落地 + 命名文案（已完成）

- **首次打开落主界面**：`Effect::OpenSettings` 改带入口 `SettingsEntry`（`Widget` = 双击小组件，`Settings` = 托盘 / 右键菜单 / 第二实例）。未开过窗口时 `Widget → group-lyrics`（主界面第一项）、`Settings → group-general`（设置页第一项）；已开过且停在别的分区时 `last_section` 优先（v1.12.0 契约不变）。HTML 首帧 `section.active` 同步改为 `group-lyrics`。
- **中英双名**：`app.name` 中文改为「曲栏 Barline」，英文「Barline」；标题栏与功能页品牌区共用一条词条。
- **导航顺序**：设置页左栏 通用 / 外观 / 快捷键 / 关于；「设置」入口指向 `group-general`；`SETTINGS_SECTIONS` 顺序同步。
- **改名**：「强调色」行标签 → 「主题色」（英文 Theme color）；`ui.accent` 字段与色值不变。
- **关于页产品后缀**：`#about-product-kind` 按 `state.installed`（`update::is_installed()`）显示「（安装版）/（便携版）」。
- **测试**：新增 `first_open_lands_on_main_page_and_defaults_exist`（app.rs，锁两个默认分区 + HTML 首帧）与 `naming_and_nav_order_are_locked`（assets.rs，锁双名 / 导航顺序 / 改名 / 产品后缀）；改写 4 条 `Effect::OpenSettings` 静态断言以适配入口参数。

### G2 版式与控件细节（已完成）

- **自定义主题选中态**：五套 `--nav-sel` 由淡主题色 tint 改为 `#FFFFFF`，配 `--shadow` 读作白底卡片。
- **恢复默认常显**：`.section-reset` 改常显描边小按钮（24px / `--ctl` 底 / `--ctl-border` 描边，与 `.btn.compact` 同规格）；`atDefaults` 时 `opacity: .45` + 不可点。
- **左下「设置」按钮**：`rail-foot` 改 `padding: var(--s2) var(--s2) var(--s3)` —— 按钮收成 154px、水平居中，离下边界 12px；`.settings-entry` 本体仍 `width: 100%`（设置页「返回」共用同款，不受收窄影响，首轮验收 2026-12-07 纠正过这里）。
- **不透明度数值**：移到滑轨右侧（定宽 40px 右对齐、等宽数字，带 %），拖动实时刷新，滑轨不被数字宽度带着跳。
- **删「全部恢复默认」**：快捷键卡底部按钮与其词条删除，`hotkeys.reset` 配置路径同步从白名单移除（写入会被拒并记日志），整节恢复统一走右上角；逐行 `hotkeys.reset.<action>` 保留。
- **测试**：新增 `layout_details_are_locked`（assets.rs，锁白底选中态 / 常显恢复按钮 / 按钮收窄 / 数值位置 / 按钮删除），改写 `reset_unknown_action_is_rejected`（现在断言整组重置被拒且不改配置）。
- **验收返工（2026-12-07）**：「返回」与「设置」共用 `.settings-entry`，首版 `fit-content` 把「返回」一起改窄。改为本体回满宽、`.rail-foot` 加左右 8px 内边距——「设置」自然收成 154px 水平居中，「返回」恢复 170px。

### G3 快捷键禁用联动（已完成）

- `renderHotkeys` 按 `hk.enabled` 计算 `off`：整行挂 `.dimmed`，「更改」与行内「↺」都 `disabled`。
- 禁用态下若正在录制 → 立即清 `recording` 并 `post` 停止（Rust 侧热键挂起状态必须收干净）；`startRecord()` 首行再挡一次，键盘/脚本触发也进不了录制。
- **测试**：新增 `hotkey_rows_follow_the_master_switch`（assets.rs）。**768 passed + 1 ignored**，clippy 0 警告。

### G4 通用页行为改造（已完成）

- **需求 12「启动时最小化」**（默认开，只对开机自启生效）：
  - 新增 `GeneralConfig::start_minimized: bool`，设置页「通用」页新行（开关 + 一行说明「只在开机自启动时生效；手动启动不受影响」）。
  - Run 值改为 `"<exe>" --autostart`（`autostart::run_command()`）。`is_enabled()` 改走 `exe_from_run_value()` 取干净路径（旧的 `trim_matches('"')` 会把带参数的值剥成 `\...exe" --autostart` 而误判「指向别处」）；老版本写下的无参数值就地重写自愈。
  - `started_by_autostart()` 只查命令行。`bootstrap()` 末尾判「自启拉起 + 未勾选最小化」才 `apply([Effect::OpenSettings(SettingsEntry::Widget)])` —— 也就是勾选时自启静默、取消勾选时自启直接摊开主界面；手动启动两档都不弹窗。
- **需求 13「删显示小组件」**：删 `general.widget_hidden`、托盘「显示 / 隐藏小组件」项（含 `CMD_TOGGLE` / `toggle_checked` / `TrayCommand::ToggleWidget`）、`Ctrl+Alt+H`（`HotkeyAction::ToggleWidget`，热键 6→5，`id 6` 变为未知 wParam 直接忽略）、设置页整行 + `general.widget` / `hk.toggle_widget` / `menu.toggle_widget` 词条。
  - **G4b 追加（用户本轮验收裁决）**：「本软件的用处就是小组件，不存在隐藏小组件的需求」→ **隐藏功能整体删除，连小组件右上角 × 一并去掉**。删除清单：`AppState.user_hidden` / `AppState.dismissed`、`WidgetInput::ClickDismiss`、`HitTarget::Dismiss`（含 `is_pressable` 分支）、`WidgetLayout.dismiss` / `hit_dismiss` / `dismiss_bg_rect()`、`painter::draw_dismiss` / `fill_cross`、`limits::DISMISS_ICON/HIT/GAP/RIGHT_MARGIN/LINE/ALPHA/BG_HOVER/BG_PRESSED/BG_RADIUS`、`GLOW_RADIUS_DISMISS` / `GLOW_GROW_DISMISS`、`sync_visibility` 里的隐藏取反、托盘与设置页残余注释。`compute_visible()` 只剩「任务栏自动收起」一门。
  - 空间处理按用户「空出来的空间不动、保持空着」：新增 `limits::TRAILING_RESERVE = 20.0`（原 4 + 14 + 2 那一列），`fixed_width()` 与 `compute_full` 的固定件照旧含这 20*s —— **窗口宽度与三键位置一个像素没变**，那块命中 `HitTarget::None`（双击按 `general.double_click`）。
- **需求 14「双击三档」**：`DoubleClickAction{none, open_main, open_settings}`（`Default = OpenMain`，手写 `Serialize` 字符串 + `Deserialize` Visitor 同时接受 `bool`（true→open_main、false→none）与字符串），字段名 `general.double_click` 挂 `#[serde(alias = "double_click_open_settings")]`。`App::double_click_effects` 仍是唯一读点（`none` → 空 `Vec` = 零动作）。设置页由开关改为 `seg data-seg="double-click"` 三档，`setSegValue` / `bindSeg(..., "str")`。
- **测试**：**748 passed + 1 ignored**（G4b 删掉 24 条只测 × 的用例、新增 3 条留白契约），clippy 0 警告。新增 `double_click_row_is_three_state_seg`、`start_minimized_row_exists_and_widget_toggle_is_gone`、`hotkey_page_lists_five_actions`（assets.rs）、`run_value_parsing_strips_quotes_and_flags` / `run_command_carries_autostart_flag` / `test_process_is_not_flagged_as_autostart_launch`（autostart.rs）、`tray_menu_has_no_toggle_widget_item`（tray.rs）；`double_click_action_truth_table` 覆盖三档真值表，`double_click_action_is_persisted_and_legacy_bool_is_accepted` 覆盖旧 `bool` 兼容；改写热键/托盘/`GeneralConfig` 相关 6 处断言（6 组 → 5 组、`toggle_checked` 删除）。
- **验收要点**：设置「通用」页 → ① 三行（开机自启动 / 启动时最小化 / 双击小组件）顺序与文案；② 双击三档拨动后重开窗口仍保持；③ 托盘右键只剩「设置 / 拉黑或恢复 / 退出」；④ 快捷键页 5 行、无「显示 / 隐藏小组件」；⑤ 小组件右上角**不再有 ×**，原来那块留空（总宽与三键位置不变），双击那块等同双击空白；⑥ 勾掉「启动时最小化」并重启（自启拉起）才看得到主界面自动打开——手动启动不应弹窗。

### G5 数据目录与本地歌词（已完成，待验收）

- **需求 9「默认数据目录 / 歌词目录改到 exe 同级」**：
  - `platform::default_data_dir()` = `<exe 同级>\data`；`platform::lyrics_dir()` = `<exe 同级>\lyrics`。两者都用「在父目录写探针文件」判可写（**故意不先把 `data/`、`lyrics/` 建出来**——`move_item` 见到已存在的目标会按「两份都保留」跳过，先建目录等于把迁移废掉）。exe 目录不可写时分别回退 `%LOCALAPPDATA%\Barline` 与 `<数据目录>\lyrics`。
  - `config.json` **不动**：仍永远在 `%LOCALAPPDATA%\Barline`（用户裁决）。`storage::init_from_config` 的迁移源仍是这个老默认根，新默认目标换成 `default_data_dir()`。
  - **老用户静默迁移**（用户裁决「只搬不删」）：`data_dir` 为空 + `active_data_dir == 老默认根` + 没有待执行的 `pending_*` 三条同时成立 → 自动 `migrate_dirs`（`lyrics-cache` / `WebView2`）+ `migrate_lyrics_dir`（`lyrics` → `<exe>\lyrics`）+ 日志搬迁，旧文件夹原样留着。用户明确点过「不迁移」时 `active_data_dir` 已是自定义目录，不会落进这条分支。
  - `MIGRATE_DIRS` 去掉 `lyrics`（参见 `migrate_lyrics_dir`）。目录创建挪到迁移之后、`config.save()` 之后。
  - 卸载询问（`installer\barline.nsi`）：`IfFileExists "$INSTDIR\data\*.*"` → `MessageBox ... IDYES data_done`，选「否」`RMDir /r "$INSTDIR\data"`。**`lyrics`（用户自己的 .lrc）永不删**，`RMDir "$INSTDIR"` 因此会失败、安装目录保留。
- **需求 9「本地歌词默认目录」**：`lyric::locate::search_dirs` 改为「用户目录 → `platform::lyrics_dir()`」，**删掉 `%USERPROFILE%\Music`** 与旧的 `data_dir()/lyrics`；用户手动添加同一路径时去重。设置页「本地歌词目录」卡新增只读「默认目录」行（`#lyrics-default-dir`，点击 → `openLyricsDefaultDir` 打开文件夹），路径来自 `state.lyricsDir`（Rust 下发，JS 不拼）。
- **需求 10「缓存卡片并入数据目录」**：删掉歌词分区整张「歌词磁盘缓存」卡；`#lyrics-cache-dir` / `-usage` / `-clear` / `-open` 原样搬进通用页新分组「数据与缓存」的同一张卡（数据目录在上、缓存在下）。`requestCacheStats` 的触发点从 `group-lyrics` 改到 `group-general`（`activateNav` 与首帧 state 两处）。
- **测试**：**756 passed + 1 ignored**（共 757），clippy 0 警告。新增 `default_data_dir_is_exe_data_or_config_root` / `lyrics_dir_ends_with_lyrics`（platform）、`migrate_lyrics_dir_moves_to_the_lyrics_root` / `migrate_lyrics_dir_noop_when_target_is_itself`（storage）、`search_dirs_has_no_music_folder_and_keeps_user_first` / `search_dirs_dedupes_the_default_lyrics_dir`（locate）、`cache_card_is_merged_into_the_general_storage_card` / `lyrics_default_dir_row_is_wired`（assets）、`state_json` 增 `lyricsDir` 断言；改写 `migrate_moves_dirs_and_keeps_old_on_cross_volume`（`lyrics` 换成 `WebView2`）。
- **验收要点**：① 便携版解压后首次启动，exe 同级出现 `data\` 与 `lyrics\`；`%LOCALAPPDATA%\Barline` 只剩 `config.json`（老用户的 `lyrics-cache` / `lyrics` / `WebView2` 已被搬走、旧文件仍在）；② 「通用 → 数据与缓存」卡：数据目录在上、缓存位置与占用在下，点路径能开文件夹，「清空缓存」可用；③ 歌词页「本地歌词目录」卡多一行「默认目录」，点开是 `<exe>\lyrics`；④ 往 `<exe>\lyrics` 放一个 `歌手 - 歌名.lrc` 能命中（不再读 `我的音乐`）；⑤ 卸载选「否」时 `data\` 被删、`lyrics\` 仍在。

### G6 标题栏更新提醒 + 后台检查（已完成，已验收）

- **需求 8「标题栏胶囊」**：`titlebar-brand` 内、版本号右侧新增 `#titlebar-update`（默认 `hidden`）：「新版本 v{版本}」胶囊 +「更新」按钮。显示条件唯一 = 发现新版本；`renderTitlebarUpdate()` 挂在 `updateUi()` 开头，语言切换跟着变。
- **拖动区外**：标题栏 `mousedown` / `dblclick` 都加 `closest(".titlebar-update")` 早退（否则点胶囊会变成拖窗口 / 双击最大化）。胶囊可点（`role=button`，Enter/Space 同效）→ 打开发布页；「更新」按钮 → `checkForUpdates()`，与关于页同一条动作（安装版直接下载安装、便携版开 release 页）。
- **后台检查 + 节流**：`fetchLatestRelease()` 从 `checkForUpdates` 抽出共用；触发点 = 首次 / 每次 state（窗口打开必推一次）、`window` `focus`、`visibilitychange` 恢复可见。`UPDATE_CHECK_INTERVAL_MS = 10 * 60 * 1000`，时间戳写 `localStorage["barline.update.last_check_at"]`（WebView2 数据目录持久化，关窗重开不重扫），**只有成功检查才写**；失败不写，但 60 秒 `updateAutoCheckAttemptAt` 闸门挡住「每推一次 state 重打一次 API」。后台失败静默，不覆盖关于页状态。
- **测试**：**757 passed + 1 ignored**（共 758），clippy 0 警告。新增 `titlebar_update_pill_and_auto_check_contract`（assets.rs）：锁位置顺序（版本号 → 胶囊 → 拖动区）、默认 hidden、两个处理器都排除 `.titlebar-update`、中英词条、10 分钟常量与时间戳键、共享拉取函数里 `markUpdateChecked` 的位置、触发点与失败静默。内联 JS 另外用 `node --check` 过了一遍语法（页面契约测试不解析 JS）。
- **验收要点**：① 当前已是 v1.18.0 最新版 → 标题栏**不出现**胶囊（这是正常的，别误判没做）；② 想看胶囊：`dist\` 里的旧版更直观——等 v1.19.0 包出来后，用旧版启动并打开设置窗口，聚焦后应出现「新版本 v1.19.0」+「更新」；③ 点胶囊 → 浏览器开发布页；点「更新」（安装版）→ 直接下载安装，便携版 → 开发布页；④ 胶囊和按钮能点、点它们不会拖动窗口，双击它们不会最大化；⑤ 断网后反复开关设置项，日志/网络里不应出现每次 state 都打 GitHub API 的请求。

### 1.7 v1.19.0 发布结果（2026-12-07）

- **版本判定**：向下兼容的功能性新增（新设置项、标题栏更新提醒、数据目录默认位置变更且带静默迁移）→ **MINOR → v1.19.0**。
- **门禁**：`-Task test` = 757 passed / 0 failed / 1 ignored（共 758）；`-Task clippy`（`-D warnings`）0 警告。
- **发布包（`dist\`）**：
  - 安装版 `曲栏Barline_v1.19.0.exe` = 587,773 B，SHA256 `24EEC282E621B7D69274C1A8F14CD21D24F768942249E157CBE039F8421096B2`
  - 便携版 `曲栏Barline_v1.19.0_portable.exe` = 1,308,672 B，SHA256 `0553A913A18BDBDA4592DFD6E4BA54BA74E3F0FC6D9DD285E1C8A13803E76861`
  - 自动更新用 `曲栏Barline_v1.19.0_setup.exe` + `.sha256`（与安装版同一文件）
- **Release**：tag `v1.19.0` → 发布提交；GitHub 过滤中文前缀后资产为 `Barline_v1.19.0.exe`、`Barline_v1.19.0_portable.exe`、`Barline_v1.19.0_setup.exe`、`Barline_v1.19.0_setup.exe.sha256`；页面 https://github.com/Yi-One1/QuLan-Barline/releases/tag/v1.19.0 。
- **旧客户端兼容**：自动更新仍按 `Barline_v<版本>_setup.exe` + `.sha256` 精确匹配；v1.17.0 起客户端优先读 GitHub 资产 digest。

### 1.8 v1.20.0 分批改造（进行中，2026-12-08）

用户提出 3 条界面改造，拆成 4 组，逐组「实现 → 补测试 → 全绿 → 文档 → 单提交 → 用户验收」。收尾、版本 bump、打包与 Release 等用户另行安排。

| 组 | 内容 | 状态 |
|---|---|---|
| G1 | 外观主题色块改 32×24、圆角 8px 的 Apple 风格圆角矩形 | ✅ 已验收（提交 `38d999d`） |
| G2 | 托盘右键菜单改为「主界面 / 设置 / 版本 vX.X.X（禁用） / 退出」 | ✅ 已验收（提交 `1cce1ad`） |
| G3 | 小组件菜单保留「显示歌词」，删 4 个背景项，底部改「主界面 / 设置 / 版本（禁用） / 退出」 | ✅ 已验收（提交 `3ac89a8`） |
| G4 | 小组件菜单按 Win11 任务栏 jump list 重做（自绘 + 非模态 + 图标行） | 🟢 已实现，待验收（本次提交） |

#### G1 主题色块改圆角矩形（已验收）

- `assets/ui/index.html`：`.accent-swatch` 从 `26×26`、`border-radius: 50%` 改为 `32×24`、`border-radius: 8px`；去掉 2px 透明边框，色块本体即 32×24；加 `flex: 0 0 auto` 防挤压，内描边用 `color-mix` 保持深浅主题都有轮廓。
- 五块间距 `10px → 8px`（`5×32 + 4×8 = 192px`），仍在一行内；hover 缩放 `1.08 → 1.06`，避免相邻色块视觉重叠。
- `src/settings/assets.rs` 新增 `accent_swatches_are_rounded_rectangles` 契约测试：锁 32×24、8px 圆角、禁止退回 50%、间距 8px。
- 门禁：`-Task test` = **758 passed / 0 failed / 1 ignored（共 759）**；`-Task clippy` 0 警告。
- 文档：`docs/PRD.md` §7.1「5 色圆点」改为「5 个圆角矩形色块（32×24、圆角 8px）」。
- 用户已按验收步骤目视确认并回复「没问题」；本地提交 `38d999d`。

#### G2 托盘右键菜单改四项（已验收）

- `src/ui/tray.rs`：新增 `TrayMenuItem` 与 `menu_items(lang, version)` 纯函数，固定四项「主界面 / 设置 / 版本 vX.Y.Z（禁用） / 退出」；`show_menu(lang, version)` 只负责 AppendMenu 与 `TrackPopupMenuEx`。
- 删除整条「拉黑 / 恢复当前应用」托盘链路：`IgnoreMenuItem`、`CMD_IGNORE`、`clamp_label`、`App::toggle_ignore_current`、`App::ignore_menu_item`、`TrayCommand::ToggleIgnoreCurrent` 及 5 条 `menu.*` 词条；媒体筛选只保留设置页入口。
- 新增 `TrayCommand::OpenMain`；托盘「主界面 / 设置」走 `Effect::OpenSettingsAt`，由 `forceNav` 强制落到入口默认分区，窗口已开且停在其他页时也会切页（前端 `navApplied || msg.forceNav`）。
- 测试：`tray_menu_has_exactly_four_items_in_order`、`tray_menu_is_bilingual_and_versioned`、`tray_menu_commands_force_default_pages`、`forced_state_carries_force_nav_flag`、`force_nav_bypasses_the_one_shot_guard`、`menu_main_and_version_labels_exist`；测试总数 **761（760 passed + 1 ignored）**，`clippy -D warnings` 0 警告。
- README「系统托盘」条目同步为四项菜单，并移除「托盘项随筛选模式换口径」的旧说明。
- 用户已按验收步骤确认并回复「没问题」；本地提交 `1cce1ad`。

#### G3 小组件菜单内容改造（已验收）

- `src/ui/menu.rs`：菜单模型固定五项「✓ 显示歌词 / ─── / 主界面 / 设置 / 版本 vX.Y.Z（禁用） / 退出」，`menu_items` 纯函数锁顺序、勾选态与禁用态；`show` 只负责 AppendMenu 与 `TrackPopupMenuEx`。
- 删除 4 个背景项与「关于」入口：`MenuCommand::IdleTransparent / IdleTranslucent / HoverTransparent / HoverTranslucent / ShowAbout`、`BgSlot`、`bg_target()`、`App::set_background()`、`App::show_about()` 及 `menu.bg.*`、`menu.about`、`about.title/text` 词条与相关测试全部删除；背景仍在设置页「外观」里调。
- 「主界面 / 设置」复用 G2 的 `Effect::OpenSettingsAt` + `forceNav`，窗口已开也强制切页；「显示歌词」保持最上方并保留勾选态。
- 测试：`menu_has_exactly_five_items_in_order`、`menu_is_bilingual_and_lyrics_check_follows_config`、`ids_are_unique_and_roundtrip`、`widget_menu_commands_open_forced_pages` 等；总数 **760（759 passed + 1 ignored）**，`clippy -D warnings` 0 警告。
- 本版仍是 Windows 原生菜单；G4 改为自绘 jump list 风格 flyout（见下）。
- 用户已按验收步骤确认并回复「没问题」；本地提交 `3ac89a8`。

#### G4 小组件菜单改 Win11 jump list 风格 flyout（待验收）

- **结论：回到自绘，但改成「非模态 + 定时器驱动」**。G4 一共三轮：① 自绘模态循环 → 真机卡住；② 改用原生 `TrackPopupMenuEx` → 不卡，但用户明确表示要的是截图里那种任务栏 jump list 风格（圆角卡片 + 图标行 + 淡入上滑），原生菜单做不出来；③ 本轮：自绘外观 + 去掉模态循环，两个问题一起解决。
- **卡住的真正根因**：任务栏宿主模式下小组件是 `Shell_TrayWnd` 的 child，Explorer 的 UI 线程会同步等我们的右键处理返回；自绘旧版在这段处理里创建分层窗口、抢前台、再跑自建 `PeekMessage/GetMessage` 循环，两边互相拖 → 界面卡住，要等鼠标移到菜单上、输入队列被冲刷才恢复，180ms 动画早跑完。
- **新结构（关键改动）**：`flyout::open()` 创建窗口 → `ShowWindow` → `SetForegroundWindow` → `SetFocus` → `SetCapture` → `begin()`（内含入场动画，见第六轮）→ 返回。关闭时 `finish()` 先 `PostMessage(WM_BARLINE_MENU_DONE, id)` 再跑收起动画，最后 `DestroyWindow`。右键那次 `WM_RBUTTONUP` 早就已经返回给 Explorer，动画跑在后续投递的 `WM_BARLINE_MENU` 里，所以不与任务栏互相等。
- **关闭路径**：`WM_ACTIVATE(WA_INACTIVE)` / `WM_CAPTURECHANGED` / Esc / 右键 / 点菜单外（按下即关，`closing` 标记防重入）。结果不再用返回值，`app.rs` 新增 `on_menu_done(wparam)` + `apply_menu_command(cmd)`，`WM_BARLINE_MENU_DONE = WM_APP + 7`。
- **外观对齐 jump list**：行高 36px、左内边距 16px、20px 图标槽 + 14px 图标文字间隔、`Segoe Fluent Icons`（缺失退回 `Segoe MDL2 Assets` / `Segoe UI Symbol`）；图标码位 E890（歌词/眼睛）、E80F（主界面/房子）、E713（设置/齿轮）、E946（版本/信息）、E7E8（退出/电源）；勾选态用 E73E CheckMark 画强调色；卡片浅色 245/245/245 alpha 247、深色 32/32/32 alpha 240；边框 1px、圆角 8px、7 层贴边轻阴影（近边约 7% 黑）；hover 圆角 4px 内缩。
- `menu.rs` 保留模型 + 几何：`MenuItem` 新增 `glyph`，`MenuMetrics` 新增 `icon_w` / `text_gap` / `text_x()`，行高 32→36、`pad_x` 8→16、卡高 197、窗口 244×217；新增 `MenuTarget { owner, notify }` 收两个句柄，绕开 clippy 7 参上限。
- 测试：`menu_metrics_are_locked`（新尺寸 + `text_gap`）、`card_width_clamps_and_uses_measure`、`placement_follows_taskbar_edge_and_clamps`、`placement_clamps_near_screen_corners`、`hit_test_skips_disabled_and_separator`、`keyboard_navigation_skips_disabled_and_wraps`、`every_item_carries_an_icon_glyph`、`menu_closes_on_focus_loss_and_capture_change`、`easing_starts_fast_and_ends_exactly`、`menu_result_returns_as_a_message`、`widget_menu_runs_from_the_posted_message`；`clippy -D warnings` 0 警告。
- **第四轮验收修正（本次提交）**，三个真机问题：
  1. **右键没反应、鼠标一移开菜单才瞬间出现、动画全无**：根因是首帧用 `alpha = 0` 呈现——全透明的分层窗口会被 DWM 当成空窗口延后合成，中间帧全丢，等下一次输入才刷出来；同时窗口先建成 1×1 再靠 `UpdateLayeredWindow` 撑大，也拖慢首帧。改法：创建时就用最终尺寸 + 入场起点位置；首帧直接 `alpha = 255` 呈现后 `DwmFlush()` 等一帧合成；每帧 `SetWindowPos` 带尺寸并真正重新置顶（原先带 `SWP_NOZORDER` 等于没动 Z 序）；`SetTimer` 失败就直接落终态。入场改由 8px 滑入承担，收起补 110ms 淡出。
  2. **图标与文字太挤**：`pad_x` 12→16、新增 `text_gap = 14`（`text_x = 16+20+14 = 50`），`card_width` 的 leading 同步为 16+20+14；卡片宽度下限仍是 224。
  3. **勾选态图标是豆腐块**：代码用 `"✓"`（U+2713）配图标字体，Segoe Fluent Icons / MDL2 里没这个码位 → 渲染成方框。改成图标字体自带的 CheckMark 码位 `E73E`，并用 `ICON_CHECK` 常量钉住。
  - 加了两条源码锁测试：`check_mark_uses_the_icon_font_codepoint`、`first_frame_is_opaque_and_close_hands_the_result_first`（后者同时锁「结果消息先于收起动画」）。总数 **773（772 passed + 1 ignored）**。
- **第五轮验收修正（本次提交）**：入场/收起动画彻底改驱动方式。
  - 现象：右键后菜单**瞬间出现**、没有入场动画；鼠标离开小组件的一瞬间菜单**上移一下**；点外面关也没有收起动画。
  - 根因（日志实证）：动画帧原来挂在 `SetTimer` + `WM_TIMER` 上，而 `WM_TIMER` 是「消息队列空了才合成」的**低优先级消息**。埋点里首帧的 `t` 反复是 `1.000`，`菜单弹出` 到 `菜单动画首帧` 间隔 0.6–1.2 秒——180ms 的动画在计时器还没送到时就已经「过期」了，于是直接跳到终态：用户先看到第一帧（滑入起点），等下一帧到达时已经 t=1，位置再一跳到终点 = 「上移一下」。收起同理，淡出帧全被吃掉。
  - 改法：动画不再用计时器。消息泵（`ui::run_message_loop`）在队列排空后，若 `flyout::next_frame_wait_ms()` 返回 `Some(8)` 就先睡 8ms 再调 `flyout::pump_frame()`，后者同步 `SendMessageW(WM_BARLINE_MENU_TICK)` 给菜单窗口推一帧；没有动画时仍然走 `GetMessageW` 阻塞，语义不变。菜单侧删掉 `SetTimer`/`KillTimer`/`timer_on`，改用 `ANIM_ON` + `ANIM_HWND` 两个原子变量广播「现在有动画」。
  - 顺带保留：首帧不透明、创建即最终尺寸、每帧带尺寸重新置顶、结果消息先于收起动画投递、`SetTimer` 相关的失败兜底已不再需要。
  - 测试：`menu_is_non_modal_and_pump_driven`（禁 `SetTimer`/`GetMessageW`，必须提供 `pump_frame` + `next_frame_wait_ms`）、`ui::mod::tests::message_loop_pumps_menu_frames`（消息泵必须真的推帧）。总数 **774（773 passed + 1 ignored）**。
- 限制：分层窗口拿不到 DWM 亚克力（ARCH H2），卡片近乎不透明 + 贴边轻阴影来近似，不做真模糊。
- 文档：README、PRD §4.3、ARCHITECTURE（模块树 / 模块表 / A8 取舍 / child 前台历史）已同步为 jump list 自绘口径。
- **第六轮验收修正（本次提交）**：消息泵推帧也没用，改成「动画同步跑完」。
  - 现象：仍然瞬间出现、无入场动画；鼠标离开小组件的一瞬间菜单上移一下。用户同时明确：**入场要上滑出现、退出要下滑退出**。
  - 实证（读了用户 05:35 那一轮的日志）：首帧 `t=0.104` 距 `菜单弹出` 只有 10ms（首帧已经很快），但 `菜单入场动画结束：2 帧 / 670ms`——两帧之间隔了 650ms，中间日志一片空白，说明 **UI 线程被别的活占住了**（主题采样、心跳、`UpdateLayeredWindow`，单条 100–250ms 级）。结论：只要帧是「靠别人来喊我」（`WM_TIMER` 也好、消息泵空闲推也好），就一定会被这些活挤掉，180ms 的动画永远只剩首尾两帧。
  - 改法：入场 / 收起各在自己的消息处理里跑**有硬上限的同步帧循环**（`run_open_animation` / `run_close_animation`，8ms 一帧，3 倍时长兜底）。入场约 22 帧、180ms；收起约 13 帧、110ms，并且**反向滑回**（`window → window+slide`）+ 淡出，视觉上就是「往下沉回任务栏」消失。删掉 `ANIM_ON`/`ANIM_HWND`/`pump_frame`/`next_frame_wait_ms` 与 `WM_BARLINE_MENU_TICK`（`WM_APP+8` 号位就此空出）；`ui::run_message_loop` 回到教科书式 `GetMessageW` 循环，不再给动画留钩子。
  - 代价与安全性：动画期间（≤180ms）我们自己的 UI 线程不派发消息，但这段时间 Explorer 不等我们（右键处理早已返回），所以不会复现第一版的整体卡死；`退出` 项跳过收起动画，立刻退出。
  - 测试：`menu_animates_synchronously_without_timer_or_pump`（必须有 `run_open_animation`/`run_close_animation` + `sleep(FRAME_MS)`，禁 `SetTimer`/`pump_frame`/`GetMessageW`/`PeekMessageW`）、`ui::tests::message_loop_stays_a_plain_get_message_loop`（消息泵必须是标准 `GetMessage` 循环，不再推动画）。总数 **774（773 passed + 1 ignored）**，clippy 0 警告。
- 用户验收结果：**「没问题」**（G4 通过，`6b6ab1c`）。

#### G5 托盘右键菜单复用同一套 flyout（待验收）

- 用户需求：托盘的右键菜单改成和小组件**完全一致**（含「显示歌词」，只有弹出位置不同），顺便共用代码、压体积。
- 做法：托盘彻底抛弃系统原生 `CreatePopupMenu` + `TrackPopupMenuEx` 链路（删掉 `TrayMenuItem`、`CMD_*`、`append()`、`Tray::show_menu()`）。
  - `ui::menu::menu_items` 改成 `Vec<MenuItem>`，**两处共用一份模型**；新增 `MenuOrigin { Widget, Tray }` 只表达「宿主 / 锚点」差别。
  - `ui::tray` 的右键回调不再同步弹菜单，改为取 `GetCursorPos()` 后调 `App::show_menu_at((x, y), MenuOrigin::Tray)`；选中结果仍从 `WM_BARLINE_MENU_DONE` 回到 `apply_menu_command`，与小组件同一条路。
  - `TrayCommand` 收成一个变体：只剩「左键双击 → 打开设置」，菜单命令全部并入 `MenuCommand`。
  - 托盘来源额外补一次 `platform::force_foreground(托盘窗口)`：托盘点击是 Explorer 转交的**投递**消息，我们并不持有「最后的输入事件」，不这么做 `SetForegroundWindow` 会被拒，菜单虽然能靠鼠标捕获关闭，但 Esc / ↑↓ 收不到键。这段在 v1.19.0 的原生托盘菜单里就是同一处、同一时序，已长期验证不会与 Explorer 互锁。
- 测试：`ui::tray::tray_menu_shares_the_widget_model`（托盘源码里禁 `CreatePopupMenu`/`TrackPopupMenuEx`/`AppendMenuW`，共用模型五项顺序锁死）、`app::tests::tray_right_click_opens_the_shared_flyout`（托盘右键必须走 `show_menu_at(..., MenuOrigin::Tray)`，不许回到 `t.show_menu`；`apply_menu_command` 必须强制落主界面 / 设置页）。总数 **774（773 passed + 1 ignored）**，clippy 0 警告，包体 1284 KB（复用一套菜单后比上一版略降）。
- 文档：README 托盘条目、PRD §4.3 两行、ARCHITECTURE（模块表 `ui/tray.rs` / `ui/menu.rs` / `ui/flyout.rs`、托盘消息表、A8）已同步。
- **G5 第二轮修正**，两个真机问题：
  1. **小组件上连按两次右键，第二次不会在新位置立刻弹出**，要先把鼠标移开小组件才行。
     - 根因：第二次右键被菜单的**鼠标捕获**吃掉了（`SetCapture` 在菜单窗口上），小组件窗口根本收不到 `WM_RBUTTONDOWN/UP`；而菜单的旧逻辑是「右键按下就 `finish`」，抬起时窗口早已销毁，新的锚点也无处可去。用户看到的就是「第二次右键没反应」。
     - 改法：`WM_RBUTTONDOWN` 一律**不动作**；`WM_RBUTTONUP` 先算落点，`card_contains` 判断是在卡片上还是卡片外——卡片上就 `finish`（只关），卡片外就 `reopen_at()`：投递 `WM_BARLINE_MENU_DONE` + 新增的 `WM_BARLINE_MENU_REOPEN`（`lparam` 打包屏幕坐标，低 32 位 x / 高 32 位 y），再立刻销毁窗口。`App::on_menu_reopen` 解包后做归属检查（小组件查 `target_rect`、托盘查 `geometry.tray_rect`），只在这点仍属于自己时才重开——否则等于把别的程序的右键菜单抢过来。
  2. **托盘菜单位置不对**：原来沿用了「贴任务栏那一侧、以鼠标水平居中」的小组件定位，卡片会横跨图标、甚至压住任务栏。
     - 改法：新增 `menu::place_menu_at_cursor`，以右键点为锚，按 **右下 > 右上 > 左下 > 左上** 的优先级挑第一个能完整放下的角；可用区是 `usable_rect`＝显示器减去任务栏条带，所以四个角都差一点放不下时（托盘图标的典型位置）会夹到「贴屏幕右边 + 贴任务栏上沿」，与 Windows 托盘菜单观感一致。入场仍是「从下方 8px 升上来」。
- 测试新增：`ui::menu::tests::tray_placement_prefers_right_down_then_right_up_and_avoids_the_taskbar`、`tray_placement_slides_up_like_the_widget_menu`、`usable_rect_trims_the_taskbar_band`、`ui::flyout::tests::right_click_outside_closes_and_reopens_at_the_new_point`、`packed_point_roundtrips`、`app::tests::menu_reopen_only_when_the_point_is_still_ours`。总数 **780（779 passed + 1 ignored）**，clippy 0 警告，包体 1285 KB。（注：本轮的「菜单回投落点重开」在第三轮被整体替换，见下。）
- **G5 第三轮验收修正（本次提交，两个真机问题同一个根因）**：
  1. **右键任务栏空白后再右键小组件，进程直接退出**；
  2. **菜单开着时任务栏像被锁住**：悬停高亮与点击全都不响应，必须先点一下把菜单关掉。

  根因是同一个：`flyout::open` 里那句 `SetCapture(菜单窗口)`。

  - 捕获把**整机**鼠标消息都交给菜单窗口，任务栏的 `WM_MOUSEMOVE` / `WM_LBUTTONDOWN` 全被截走 → 悬停高亮不亮、点击不触发；点别处的关闭又发生在「按下」那一下，那次点击本身就被吞了，所以必须先点一下、再点第二下才生效。
  - 更早的托盘 / 任务栏原生菜单本身也持有捕获。我们抢它的捕获会让它当场抢回去，于是我们在 `SetCapture` 那一行**同步**收到 `WM_CAPTURECHANGED` → `finish` → `DestroyWindow` → `WM_NCDESTROY` 释放 `PopupState`；而 `open()` 手里还攥着那个裸指针继续 `begin()` —— **use-after-free**，进程无声退出（日志停在「菜单弹出」之前，正是这段）。

  改法（净删代码）：

  - **不再 `SetCapture`**。关闭改由 `WM_ACTIVATE(WA_INACTIVE)` 负责：点任务栏 / 桌面 / 别的窗口都会让菜单失焦 → 收起，而那次点击本身照常生效（任务栏图标会正常打开应用）。
  - 卡片外那圈 10px 阴影改为 `WM_NCHITTEST → HTTRANSPARENT`：点击直接穿到下面的任务栏，压着任务栏边缘也能点图标。
  - 「菜单开着时再右键换位置」不再需要菜单回投落点：不抢捕获后那次右键本来就落在小组件 / 托盘图标上，`App::show_menu_at` 直接 `flyout::close_now(旧句柄)` 再按新锚点开新的。`WM_BARLINE_MENU_REOPEN`、`reopen_at`、`pack_point` / `unpack_point`、`on_menu_reopen`、`reopen_point_is_ours`、`app::point_in` 全部删除。
  - `WM_BARLINE_MENU_DONE` 的 `lparam` 改为带**窗口句柄**：`close_now` 销毁那份旧菜单时它已投递的「已关闭」还排在队列里，App 用句柄对不上就整条丢弃，不会把刚开的新菜单状态打回「已关闭」。
  - 新增 `PopupState::ready`：入场跑完之前收到的任何关闭消息一律忽略，从根上堵住「`open()` 期间窗口被销毁 → 裸指针继续用」这类崩溃。
  - `flyout::open` / `menu::open` 返回 `Option<HWND>`（App 存进 `menu_hwnd`）；抢前台失败会 `log_warn` 留痕（那种情况下 Esc / 点别处关闭会失效）。
- 测试：删除 `right_click_outside_closes_and_reopens_at_the_new_point`、`packed_point_roundtrips`、`menu_reopen_only_when_the_point_is_still_ours`；新增 `ui::flyout::tests::menu_never_takes_mouse_capture_and_closes_by_activation`（钉死不许 `SetCapture` / 必须有 `WM_ACTIVATE` + `HTTRANSPARENT` + `ready` 门）、`app::tests::reopening_the_menu_closes_the_previous_one_first`（`show_menu_at` 必须先 `close_now`、`on_menu_done` 必须按句柄过滤）。总数 **779（778 passed + 1 ignored）**，clippy 0 警告。


---

## 2. 关键决策

### 2.1 铁律（不可违反）

1. **构建**：只走 `scripts/build.ps1`（PowerShell 7），禁裸 cargo；该脚本注入 MSVC `link.exe` 与 Windows SDK 的 `LIB` / `INCLUDE`。
2. **交付**：发版 bump 版本（全部位置）+ 出包；`dist\` 放全部发布包（历史 + 当前），只增不删。**所有打包文件名必须带中英文名**：`曲栏Barline_v<版本>.exe` / `曲栏Barline_v<版本>_setup.exe` / `曲栏Barline_v<版本>_portable.exe`（GitHub 上传后中文前缀会被过滤）。**用户明确说「不打包/不发 Release」时按当轮指令执行**。
3. **本机安全约束**：禁 `reg.exe` / `Add-Type` / `cmd.exe`；注册表读取用 Rust API；结束进程用 `Stop-Process -Name barline -Force`；不自行启动 exe、不截屏替代用户验收。
4. **文档纪律**：验收通过后同步 `progress.md` + 受影响的 PRD / README / ARCHITECTURE。
5. **验收纪律**：用户真人验收为准，工程师自测只是第一层；不要用「测试通过」代替「行为正确」。
6. **交付即冻结**：发交付报告 = 那一刻的源码快照，报告后不许再改 `src/`；反向验证一律在副本里做，禁止把工作区留在改坏态。
7. **提交纪律**：**禁用 `git add -A` / `git add --renormalize`**，只显式 add 目标文件（`.gitattributes` 的 `.ps1` 编码规则会让全量 add 报错）。

### 2.2 架构不变量（保命）

1. **布局**：高度恒定 48px（= 2+22+22+2）；信息区宽 = max(紧凑总宽, 160px)，上限 340px。
2. **存储**：`platform::data_dir()` 是唯一数据路径入口；`config.json` / `.tmp` 永远留默认根，删净时豁免；写盘用 tmp + 原子 rename。
3. **背景体系**：模糊已永久删除；`idle_mode` / `background_mode` 各自 `Translucent | Transparent` + alpha 1..=100；`Theme::apply_bg_config` 是唯一写入口；透明态必须携带 on_light 基色；淡入 120ms / 淡出 200ms。
4. **亮度判定（无 EMA）**：死区 + 连续 2 次确认 + 大幅跳变快速通道 + 反向冷却 2 帧；1px 描边已删除。
5. **歌词链**：内存 LRU → 磁盘缓存 → 本地目录 → 负缓存 → **在线并发**（lrclib 与网易云各起线程，首个命中即返回）。单源预算 5.5s、单请求 receive 4s、全局硬截止 8s；**换歌即抢占**，旧代结果直接丢弃；网络失败最多重试 1 次（3s），超时不重试。缓存键摘平台后缀与首尾装饰，**版本标记（Live / 伴奏 / 翻唱 / 圆括号）一律不摘**；`MIN_PICK_SCORE=60`、时长差 >10s 淘汰；只认带时间轴歌词。
6. **SMTC 轮询**：**禁止改回全量轮询**。分层常量：快 500ms（状态）/ 中 1000ms（时间线）/ 慢 2000ms（元数据 + controls）/ 网易云 `(0,0)`×3 退避 5000ms。主通道是事件：会话级三种 `*Changed` → 回调只置 `AtomicBool` 脏位 → 60ms 下限 forced 全量读；订阅跟随 AUMID 重挂/摘除。
7. **位置锚点 `position_at`**：三规则（`smtc.rs::anchor_of`）——本轮读了时间线 → 用读取时刻；没读但 `track_id` 变了 → 用检测时刻；其余 → 沿用上一份锚点。绝不许退回陈旧 `timeline_at`（网易云恒报 `(0,0)`）。
8. **歌词钟连续性**：`timeline_at` 的唯一语义是「`parts.position_ms` 是什么时候采到的」，**写位置必同写时刻、不写位置不许刷时刻**；`LyricClockMemory` 按 `(aumid, track_id)` 记忆离开时的钟（TTL 30min / CAP 16），挂在全部 `self.last` 丢弃点；`Reset` 前先查记忆；Carry 锚点用 `PlaybackInfoChanged` 事件到达时刻；`restorable()` 只放行「离开时 Paused」。
9. **歌词层序与落盘**：`lyrics.local_first` 默认 false；`false → [Mem, Disk, Local]`、`true → [Local, Mem, Disk]`；一个 `Step` 数组表达两条顺序；落盘唯一收口 `maybe_write_back`（内存 / 磁盘 / 在线三条路径都触发）；落盘名 `歌名 - 歌手.lrc`（保留原始大小写，只新建不覆盖）。
10. **媒体筛选**：判定三级回退「缓存 → 静态表 → AUMID 末段」纯内存；枚举只许「进入分区」+「手点刷新」两处，零定时器；`execute()` 入口拦播控且不发假成功；ignored 轮次绝不清 parts / cadence / 事件订阅；`apply_blacklist` 是唯一写入入口。
    - 模式 `media.mode = Blacklist | Whitelist`，默认黑名单；**空名单两档都是放行全部**；白名单非空只接管名单内应用；两份名单允许重叠（切模式即换规则）。
11. **快捷键**：`HOTKEYS_VERSION=2`，默认 `Ctrl+Alt+P / ← / → / L / M / H`；迁移只认「6 组全等于上一版默认」。
12. **单实例**：互斥体 `Local\Barline.SingleInstance.v1`。
13. **性能口径**：`perf::Span` 埋点保留；`smtc.*` 8ms、`paint.frame / cover.decode / msg.mouse` 等 50ms、`tick.capture / probe / ontop / backdrop` + `sampler.capture` 16ms；同段 60s 限流 ≤10 条；统计日志 60s 一条。
14. **亮度采样降载**：静止态背景采样心跳 3s，前台同屏全屏跳过；悬停 / 换壁纸 / 几何变化 / 退出截图态立即采样。
15. **窗口宿主**：默认把小组件挂成 `Shell_TrayWnd` 的 `WS_CHILD` 子窗口；`BARLINE_WIDGET_HOST=popup` 回退旧顶层窗口。child 收不到广播，由托盘窗口代收转发；Explorer 重启后靠 1s 心跳 `IsWindow` + 重建自愈。
16. **设置窗口**：40px 自绘标题栏 + 两页；`ui.theme` / `ui.accent` 只影响设置窗口，不影响小组件。
17. **自动更新安全**：只接受本仓库 Release 资产、文件名精确匹配、版本必须更高；校验优先用 GitHub 资产 digest（`sha256:<hex>`），缺失才回退 `.sha256`；任何哈希校验失败都删除半成品并拒绝执行。
18. **前台进程名缓存**：截图工具探测的 `pid → 进程名` 走 `ProcessNameCache`，同一 PID 在 60s 内复用；PID 变化立刻重查，`pid == 0` 不查。

### 2.3 已废弃 / 明确禁止（别重犯）

1. 不许把在线歌词查询放回主循环同步执行（v1.4.0 教训）。
2. 不许叠第三个抗抖器；不许右缘渐隐、阴影描边兜底、自动降级快捷键；`ui_scale` 已删除。
3. 任何「状态不满足就整帧跳过」的绘制守卫，扩展新状态时必须重审。
4. 改外观必须即时生效（`apply_bg_config` 就地同步 + Redraw）。
5. 调 SMTC 的节奏永远优先事件、其次降频轮询；跨进程调用次数当预算管。
6. `config.window` 整棵、`accent_source`、`accent_custom`、`LyricsConfig.mode` 已删除，别再写回。
7. `src/main.rs` 有全局 `#![allow(dead_code)]`，死码编译器不报，清理只能人工逐符号盘点（且先验证 `rg` 能跑）。
8. 大段批量改测试后必须跑一次 `--list` 核对总数（曾有大段替换吞掉 `#[test]`）。

### 2.4 发 Release 的正确顺序

**必须先有 tag，再建 Release**（网页新建 tag 会落在分支当前 HEAD，曾导致 tag 指错）：

```bash
git tag v<版本> <确认过的 commit>
git push origin refs/tags/v<版本>
gh release create v<版本> --title "..." --notes-file <文件> <资产...>
```

tag 指错时只能 `git tag -f` + `git push --force origin refs/tags/<tag>` 修正（Release 页面按 tag 名实时解析，附件不用重传）。

**推送通道**：HTTPS 走代理时常年 `CONNECT 502`，SSH 一次就成；校验远端状态优先用 GitHub API 而不是紧跟 push 的 `git fetch`。

### 2.5 版本规则（用户 2026-11-14 拍板，永久生效）

严格按 [SemVer 2.0.0](https://semver.org/lang/zh-CN/)，一次发布只取最高位，不掺自定义条款：

- **PATCH**：向下兼容的问题修正，以及文案、死码、日志、内部重构、测试。**修 bug 一律 PATCH**。
- **MINOR**：向下兼容的功能性新增（新增能力 / 开关项 / 配置字段，默认行为不变）。
- **MAJOR**：不兼容变更（配置格式不兼容、数据目录布局变更、已验收交互契约改变、最低系统要求提升）。
- 预发布与构建元数据本项目不使用，发布即正式版。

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

1. **G7 遗留 P3 · D2**：前端灰态行（`.dimmed` + 按钮禁用）已实现；但「完全没有 AUMID 的会话」仍在枚举阶段被丢弃（`smtc.rs::enumerate_apps` 的 `if !aumid.is_empty()`），是否要显示成灰态行属产品口径，待定。
   - D6 `BlacklistOutcome::BadPath` 已有三条路径专测、D5 刷新按钮复位已有 `detectFailed` 接线锁测试，两项均已关闭。
2. **卡顿续查（剩一件）**：`tick.probe`（每秒 `SHAppBarMessage`）偶发 24ms，缺真机证据不盲改；`detect_capture` 的每秒 `OpenProcess` 已按 PID 缓存（见 §1.4）。
3. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中，等真机撞上再加。

### 3.4 已裁决不再议

- **G3 `note_state_jump()` seam 抽取**：2026-12-07 用户拍板暂不做；它只提升测试手段、不改行为，而歌词钟是全项目最怕回归的部分。
- **不修 seek**：网易云 SMTC 恒报 `(0,0)`，手动拖进度后歌词不跟随；改判据会重新打开 G8-②/④ 两个已验收修复。
- **G8-① 三条已知限制**：隐藏态 ≤1 次/秒低频枚举、UI 同帧隐藏 ≤50ms、`plan.props=false` 过渡轮次 ≤2s 混合快照——均按用户拍板不修。
- **G8-⑤ 判据不再改**：判据层 `position == 0` 管跃迁 + 写入口 `position != 0 || duration != 0` 管 seek；后人不得据此改判据。
- **不做**：自动隐藏任务栏滑出 ≤100ms 同步（需 `SetWinEventHook`）、竖排任务栏内容旋转 90°、M2 时代 8 项真机补验。
- **副任务栏**：首期只接管主任务栏，副任务栏由 popup 模式兜底。
- **多显示器同时显示小组件**、歌词手动偏移校准、双击手势自定义、备用歌词源：仍属 P2。

---

## 4. 其他需记录

### 4.1 本机环境（踩过的坑）

- **数据目录可能已被用户改到自定义路径**，日志跟在那里（不是 `%LOCALAPPDATA%\Barline`）。**排查前先确认日志在哪**——`%LOCALAPPDATA%\Barline\barline.log` 可能只有启动几行，是历史残留。
- 构建首选 PowerShell 7 跑 `build.ps1`；Bash 里调 powershell 会被安全策略拦。
- 若 `build.ps1` 报 `NativeCommandError`，用手工注入 MSVC 环境的方式（`PATH` / `LIB` / `INCLUDE`，并显式给 `CC` / `CXX` 绝对路径）。只设 PATH 不够：`cc-rs` 找不到 `cl.exe` 时必须显式给绝对路径。
- `git worktree` 检出 `.ps1` 会触发 working-tree-encoding 转码失败；重建历史包用「detached checkout → build → 拷 exe → 回 main」。
- push 遇代理 502 时走 SSH：`git@github.com:Yi-One1/QuLan-Barline.git`。
- 用户日常用**网易云 / 汽水音乐 / Edge（B 站）**测试；网易云 SMTC 恒报 `(duration=0, position=0)`，进度条/时长对它不可用。
- `.bat` 必须是 **CRLF 无 BOM**（cmd.exe 只认 CRLF）；`.nsi` 必须 **UTF-8 BOM**（NSIS 3 读中文要求）。两者都有字节级测试锁住。

### 4.2 诊断日志关键字（排查时直接 grep）

| 关键字 | 含义 |
|---|---|
| `[perf] <段> 耗时=NNNms` | 分段慢记录（tick.* / sampler.capture ≥16ms；paint.frame / cover.decode / msg.mouse ≥50ms；smtc.* ≥8ms） |
| `Xs 内已记满 10 条，后续丢弃` | 该段 60s 限流触发 |
| `[perf] smtc 轮询统计 60s：…` | 每分钟调用量（playback≈120/min 正常；暴增=事件风暴）；含 `capture=N 慢M capture最慢=Xms` |
| `前台全屏 WxH → 暂停静止态心跳采样` | 同屏全屏命中，心跳跳过 |
| `歌词查询：… 耗时=Xms 超时=?` | 在线歌词结果与耗时；`丢弃过期在线结果` = 代次守卫生效 |
| `歌词内存/磁盘命中：… 耗时=Xms` | 缓存命中耗时（应毫秒级） |
| `时间线连续 3 次为 (0,0)…退避` | 网易云式退避生效 |
| `热键已注册/失败/触发` | 热键链路（1409=被占用） |
| `widget rect 变化 / 位置漂移 / 几何变化` | 窗口位移归因 |
| `文字色翻转` | 黑白切换路径 |
| `截图态` | 截图遮罩冻结生效范围 |

### 4.3 发布包现状

- **`dist\`（唯一发布目录）**：当前 `v1.19.0` 的安装版 / 便携版 / `曲栏Barline_v1.19.0_setup.exe` + `.sha256`，以及 v1.1.10 起的历史包与发布说明，**只增不删**。所有打包文件名都带「曲栏Barline」中英文名。
- `v1.14.0`–`v1.14.2` 是图标功能的中间构建物，**不是有效发布包**。
- ⚠️ `v1.0.0`、`v1.1.0`–`v1.1.9` 已不在磁盘（早前清理误删，目录在 `.gitignore` 内无法恢复）。
- exe 哈希不可复现，不作身份凭证；交付身份写「源码全文件 + 字节数 + 资源版本」。

### 4.4 测试与验收口径

- 单测覆盖**纯逻辑**（布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验）。
- 渲染像素、真实热键、卡顿体感必须**用户真机看**；截图需先征得用户同意。
- 每组交付前主理人自己跑 `check` / `clippy` / `test` 并读测试汇总，不信工程师自述。
- 1 个 `#[ignore]` 联网用例（lrclib），不联网时属正常跳过。
- 当前 **758 个测试**（757 passed + 1 ignored）。
- 测试二进制是 bin 包，无 lib target；用 `-Task test`，不要 `cargo test --lib`。

---

## 5. 接手须知（新对话从这里开始）

1. 先读本文件；`git status` / `git log --oneline -8` 确认干净与进度。
2. 检查 `gh auth status` 与 `git remote -v`；推送优先 SSH。
3. 按用户新任务分组推进；每组「实现 → 补测试 → 跑 `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 停下给验收步骤」，用户说「没问题」再做下一组。
4. 工程师不启动 exe、不动 `dist\`、不 commit；提交、出包、发布归主理人。
5. 用户报「没反应 / 卡顿」类问题：**先读日志**（§4.2）+ 设计对照实验，别先改代码。
6. 收尾：全量 `test` + `clippy`，同步文档，按需提交推送、升版本、出包、发 Release。
