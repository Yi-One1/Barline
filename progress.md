# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-12 ｜ 当前分支：`main` ｜ 当前版本：**v2.3.0**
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

### 1.1 v2.3.0：Fluent 字体统一与小组件排版（已完成、已验收、已打包）

按用户选定的 B 方案统一全软件字体：不只换字体族，字号梯度、字重与回退链一起对齐 Windows 11 Fluent；小组件 48px 高度不变。

| 组 | 内容 | 关键改动 |
| --- | --- | --- |
| F1 | 设置页字体令牌与字号 | `assets/ui/index.html` 新增 `--font-small` / `--font` / `--font-display` / `--font-mono`；正文 14/20、说明 12/16、标题 20/28/600、组标题 14/20/600；删除 650/500 字重；名单行中文回到 UI 字体，进程名单独等宽。`src/settings/assets.rs` 新增 `fluent_font_tokens_and_type_ramp_are_locked`。 |
| F2 | 小组件与托盘菜单 | 小组件歌名 / 歌手 / 歌词 / HUD 统一 `12px`（歌名 600，歌手与歌词 400），全部用 Small 光学尺寸；两行各 16px，文字块与 32px 封面同高。菜单文字 14px、图标 15px，图标只留 Fluent → MDL2。新增 `widget_type_ramp_matches_fluent`、`menu_type_and_icon_chain_are_fluent`。 |
| F3 | 构建预览页、文档与全量验证 | `build.rs` 图标预览页字体栈同步；README / PRD / ARCHITECTURE / 本文件更新；跑全量 test + clippy。 |
| F4 | 字体改后排版回归 | 720×520 / 1000×720、中英文逐行量 DOM：无溢出、重叠、裁切，行标签与右侧控件中心差 ≤1px。修正胶囊标签旧字体的上内边距：`.badge` / `.dir-tag` 改 `0 7px 1px`，`.update-pill` 改 `0 7.5px 1px 8.5px`；实测三者墨迹中心回到 0.0。 |
| F5 | 小组件两行文字与封面同高 | `TITLE_PX 14→12`、`LYRIC_LINE_H 22→16`、删除 `LYRIC_LIFT`；标题格式改用 `Segoe UI Variable Small`。歌名行上沿贴封面顶、歌词行下沿贴封面底，封面/文字块/三键中心线一致；新增 `cover_text_block_and_buttons_share_the_centerline`，覆盖 1.0/1.25/1.5/2.0 缩放。 |
| F6 | 歌词未唱可读性 | 未唱透明度最终定为 **60%**（`0x99`）：55% 在浅色壁纸发虚，65% 仍与已唱偏近；60% 为当前视觉折中，属登记例外。已唱保持 100%。PRD / ARCHITECTURE 同步。 |

**关键决策**

- UI 设计上只有一个字体家族（同一个 `SegUIVar.ttf` 可变字体）。WebView2/Chromium 实际以三个带后缀的族名暴露它：`Segoe UI Variable Small`（≤12）/ `Text`（13–19）/ `Display`（≥20）；三档全名是必须写法，裸名会回退 `Segoe UI`，不是第二套字体。
- `Segoe UI` 仅作 Win10 回退；`Microsoft YaHei UI` 仅作中文回退；`Cascadia Mono` → `Consolas` 仅用于等宽文本。这些是平台兼容，不是第二套设计字体。
- 字重只保留 400 / 600；不再使用 500、650。
- 图标只保留 `Segoe Fluent Icons` → `Segoe MDL2 Assets` 两级，删除 `Segoe UI Symbol`。
- 小组件两行文字各 16px，与 32px 封面同高；进度条仍贴条带底部，不并入内容中心线。
- 歌词未唱 60% 低于项目 78% 的自动对比度下限，是视觉优先的登记例外；若未来要求 WCAG AA，改用 `theme.dim_alpha`。
- v2.3.0 起不再生成 `Barline_v<版本>_setup.exe` 旧版兼容别名；v2.0.0 及更早安装版需手动下载一次。

### 1.2 v2.3.0 发布资产

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.3.0-setup.exe`（主安装包） | 622,463 | `70650F0918A3C7E1EFFC5A699D6D97A7CEAAA1C08A8243BEE01CCAD1FDDAC500` |
| `Barline-v2.3.0-portable.exe`（便携版） | 1,406,976 | `4977B9D464060B178C8F2FDADE31EEAC0E0C42882C81F671A9EE07CFA4DE219F` |

- 本地 `dist\` 文件名：`曲栏Barline-v2.3.0-setup.exe` / `曲栏Barline-v2.3.0-portable.exe`；上传 GitHub 后中文前缀会被过滤为上面的主资产名。
- 本次不附旧版兼容别名。
- 发布 URL：`https://github.com/Yi-One1/Barline/releases/tag/v2.3.0`（**Release 尚未创建**；tag 已推送）。tag `v2.3.0` 指向 `469a37a`（收尾提交）。
- 版本判定：新增设计系统文档与字体/排版能力，配置格式与存储布局不变 → **MINOR**，`v2.2.1 → v2.3.0`。

### 1.3 上一版基线 v2.2.1

- 筛选项下两段模式说明小字已删除；筛选语义只在 README / PRD 保留。
- 托盘隐藏的 Electron 播放器只走 `Electron_NotifyIconHostWindow` 的 `WM_APP+1` / `WM_LBUTTONDOWN`；图标 id 用 `Shell_NotifyIconGetRect` 现场探测，不写死、不模拟点击托盘图标、不重启自身、不外部 `ShowWindow`。
- 非 Electron 隐藏窗口才用 `ShowWindow` + 前台轮换。
- 封面单击立即派发，250ms 内第二下吞掉；四按钮仍走 250ms 单击判定。
- v2.0.0 起配置格式为 v3；v2.1.0 及以上可直接覆盖升级。

### 1.4 界面设计优化（2026-12-12，进行中）

按 Fluent 2 / Windows 11 规范校准设置页，参考 BarWright 的壳与节奏，保留 Barline 的功能分组与信息架构。验收前不升版本、不打包、不发布。

| 组 | 状态 | 核心改动 |
| --- | --- | --- |
| G1 | 已完成（`0225f1d`） | 明确三档 `Segoe UI Variable` 族名是同一个可变字体的必要写法；README / PRD / ARCHITECTURE / 本文件同步；新增 DirectWrite 解析回归测试。 |
| G2 | 已完成（`896a5cc`） | 页头改为 `.page-head` 两列，去掉恢复按钮的绝对定位；页头下边距 24；组间距 12；卡片去阴影；主题磁贴间距 8。 |
| G3 | 已完成（`8ef3fa8`） | 容器 12 / 控件 6 / 内嵌 4；按钮 30→32；主题卡、预览、色块改为 44×26/6，模态标题 18/24、说明 14/20。 |
| G4 | 已完成（`622977c`） | 720×520 / 1000×720 × 100/125/150/200% 逐页回归；页头中心差 0、行对齐 ≤1px、组间距 12；小组件与托盘菜单四档 DPI 测试；胶囊 / 目录标签 / 更新提示保持槽位。 |
| G5 | 已交付验收（等待用户确认） | 新增 `PROJECT-DESIGN.md` 与 `docs/UI-ACCEPTANCE.md`，README 补文档入口；验收单见 `docs/UI-ACCEPTANCE.md`。 |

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

### 2.3 已废弃 / 别重犯

- 不把在线歌词查询放回主循环同步执行。
- 不叠第三个抗抖器；不右缘渐隐、不阴影描边兜底、不自动降级快捷键；`ui_scale` 已删除。
- 不写回已删除的 `config.window`、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`、`volume.hud_ms`。
- 不把 `<exe 同级>\lyrics` 当默认歌词目录：v2.0.0 起彻底废弃，不读不写不主动删。
- 菜单不用系统原生 `TrackPopupMenuEx`，不自建 `PeekMessage` 模态循环；滚轮低级钩子必须独立线程。
- 打包不再生成 `.sha256`；发布主资产是 `-setup.exe` 与 `-portable.exe`；v2.3.0 起不再生成 `_setup` 旧版兼容别名。
- 不把音量 HUD 改回「复用整条进度条」。
- 不为未知播放器做品牌名自动猜测。
- 不写死 Electron 托盘图标 id；不模拟点击托盘图标；不恢复 `second-instance` 重启自身。
- 不恢复「媒体筛选 → 筛选方式」下两段模式说明小字。
- 不新增第三套图标字体；不把名单行整行设成 Consolas；不使用 500 / 650 等中间字重。
- 不把小组件歌词未唱透明度改回 55% 或 `theme.dim_alpha`；60% 是已验收的视觉折中。

## 3. 未完成待办

### 3.1 v2.3.0 发布收尾

- [x] 全量 `-Task test` + `-Task clippy`：**871 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 升版本 v2.3.0（`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi` / README / 现行文档）。
- [x] 打包：`target\nsis\曲栏Barline-v2.3.0-setup.exe`；便携版已放 `dist\`，字节与 SHA-256 见 §1.2。
- [x] 推送 `main`；建 tag `v2.3.0` 并推送（tag 指向 `469a37a`）。
- [x] 仓库体检：已跟踪文件无 token / 私钥 / 密码；`dist`、`target`、本机记录均被忽略。
- [ ] 创建 GitHub Release 并上传两个资产：当前环境没有 `gh`、GitHub API token；SSH 只能推 git。需按 `dist\GITHUB-RELEASE-HOWTO-v2.3.0.md` 在网页手动创建。
- [x] 清理 A：已删除 `%TEMP%` 下 66 项 Barline 测试/审计残留、`.screenshots\.tmp` 空目录，以及 `dist` 中 3 个旧 notes/manifest；**`dist` 内全部 84 个 exe 保持原样，未删任何一个**。`target`、`.workbuddy` 未动。
- [x] `dist` 归档整理：82 个旧版本 exe 已移入 `dist\历史版本`；根目录只保留 v2.3.0 的 setup / portable、release notes 和清理记录。84 个 exe 集合与清理清单比对无差异。结果见 `dist\CLEANUP-REPORT-v2.3.0.txt`。
- [ ] Release 发布后回填实际结果。

### 3.2 后续候选（按需立项，均不阻塞）

1. **签名更新清单**：`latest.json` + Ed25519/minisign 签名，客户端内置公钥验签；比 GitHub digest 多一层独立信任根。
2. **G7 遗留 P3 · D2**：完全没有 AUMID 的会话仍在枚举阶段被丢弃；是否显示灰态行属产品口径，待定。
3. **卡顿续查**：`tick.probe` 每秒 `SHAppBarMessage` 偶发 24ms，缺真机证据不盲改。
4. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中。
5. **配置导出 / 导入**：`config.json` 是唯一需要备份的文件，可做 MINOR 新功能。
6. **表外播放器显示进程名**：目前显示「未知播放器」；可改成显示 `xxx.exe`，待用户决定。

### 3.3 已裁决不再议

- 不修网易云 seek：它恒报 `(0,0)`，改判据会重新打开已验收的歌词钟修复。
- G8-① 三条已知限制、G8-⑤ 判据不再改。
- 不做自动隐藏任务栏 ≤100ms 同步、竖排任务栏旋转、多显示器同时显示、歌词手动偏移校准、备用歌词源（P2）。
- 副任务栏首期只接管主任务栏，其余用 popup 模式兜底。
- 不做未知播放器的品牌名自动猜测（Windows 无接口）。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据、封面单击立即派发、Electron 托盘消息常量、字体令牌/字号梯度/胶囊光学居中/小组件对齐。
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
- **构建中断**：关机 / 强杀可能留下损坏 PDB（`LNK1285`）；删掉报错指向的 `target\release\build\barline\...\out\*.pdb` 再编译。
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.bat` 必须 CRLF 无 BOM；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。
- **未知播放器识别**：失败时日志 `会话音量：没有匹配的音频会话（…候选=[进程名(pid,peak=…,aumid=…)]）`。LX Music 案例：AUMID `cn.toside.music.desktop`、进程 `lx-music-desktop.exe`、窗口无 AUMID、进程 AUMID 接口返回无身份，最终靠「唯一出声」接管；品牌名另靠静态表。
- **托盘唤醒**：日志看 `点击封面 → 激活结果=… 耗时=…ms`。成功应为 `tray-message`、`uID=3`、约 20ms；若 `tray-message` 超时，先核对 `uID` 是否现场探测到、主窗口是否真的从隐藏变可见；**不要**改回写死 2 或点托盘图标。

## 6. 文档地图

- **现行文档（与当前实现同步）**：`README.md`、`docs/PRD.md`、`docs/ARCHITECTURE.md`、`docs/DATA-STORAGE.md`、本文件。
- **设计选型**：`docs/DESIGN-SYSTEMS.md` 只回答“该用哪套设计系统”，具体值以对应官方文档为准；本项目已登记的选型与例外见 `PROJECT-DESIGN.md`。
- **本轮验收**：`docs/UI-ACCEPTANCE.md`，按页面顺序列出验收步骤与预期结果。
- **历史归档（只作追溯，不与现行实现同步）**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid`。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -8` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：全量测试 → 文档 → 仓库体检/推送 → 版本升级/打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\`、不擅自清理；提交、出包、发布由主理人执行。
