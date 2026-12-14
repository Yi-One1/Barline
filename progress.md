# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-15 ｜ 当前分支：`main` ｜ 当前版本：**v2.4.0**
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

### 1.1 v2.4.0 本轮改动（已完成、已验收）

| 组 | 提交 | 核心改动 |
| --- | --- | --- |
| G1 | `2538266` | 设置窗口四边 / 四角拖拽缩放；页头按钮与分段控件不再压缩换行。 |
| G2 | `bc09c25` | 「缓存占用」合并行；删除「长歌词滚动」设置；「每次步进」默认 5%。 |
| G3 | `70f3335` | 任务栏播控三键悬停轻微放大（1.08 / 120ms / 160ms）。 |
| 文案 | `458be97` | 清空缓存弹窗标题与正文不重复；DATA-STORAGE 补字段说明。 |

六项需求对应关系：

1. **窗口缩放**：页面八块透明热区（四边 6px、四角 12px）按下时发 `windowResizeStart:<edge>`，Rust 侧 `begin_resize()` 映射 `HT*` 后发 `WM_NCLBUTTONDOWN`，交给系统原生缩放 / Aero Snap。最小 720×520；最大化时页面加 `window-maximized` 隐藏热区，Rust 侧再用 `IsZoomed` 兜底。
2. **按钮不换行**：`.btn` / `.seg button` 加 `flex: 0 0 auto; white-space: nowrap`，修掉媒体筛选页头「恢复默认设置」在窄窗口断成两行；六个页头与音量分段一并覆盖。
3. **缓存占用**：原「歌词磁盘缓存」「缓存位置」合并为一行；路径仍可点开，动态占用行为「当前占用 x MB · n 个文件」，静态说明写清「存了什么 / 30 天过期 / 超 5 MB 清最旧」；右侧只留「清空」，确认改为应用内居中 `.modal-backdrop` 弹窗。
4. **长歌词滚动**：设置项删除，行为固定开启；`lyrics.scroll` 字段、前端控件、i18n、bridge 分支、`marquee_frame` 的 `enabled` 入参全部删除；旧配置里的 `scroll` 由 serde 忽略、新配置不再写出。
5. **每次步进**：`volume.step` 默认 `0.02 → 0.05`；**只改新装 / 恢复默认**，已有配置保留原值，不做迁移（用户拍板）。
6. **三键悬停**：`Interaction::button_hover: [f32; 3]` 在 16ms 帧内线性推进（进 120ms / 出 160ms），`ButtonVisual::hover_t` 只放大绘制（1.0 → 1.08）；28×28 命中区不变，按下 0.94 优先；动画结束 `animating=false` 停表。

### 1.2 关键决策及理由

- **拖边为什么走页面热区**：WebView2 子窗口覆盖整个客户区，父窗口运行期收不到边缘的 `WM_NCHITTEST`；标题栏拖动早已改成页面 `mousedown → begin_drag()`，缩放沿用同一条桥接最稳。未采用「给 WebView2 子窗口 `SetWindowSubclass` 返回 `HTTRANSPARENT`」（碰 Chromium 内部窗口，偏脆）和「inset WebView2 bounds」（页面四周会露出 6px 底色带）。
- **按钮换行**：`min-width: 168px` + `flex-shrink: 1` 的 `.right` 会在窄窗口压扁按钮，中文两行、英文更糟；`nowrap` 比调宽度更直接，也覆盖其它页头与分段。
- **缓存合并**：一行承载「路径 + 占用 + 规则 + 清空」，信息密度与 Win11 存储页一致；动态占用行不带 `data-i18n`，避免语言切换把实时数字冲掉。系统 `window.confirm` 固定贴窗口顶部，改用现有 `.modal-backdrop` 居中弹窗。
- **删长歌词滚动**：选择彻底删除而非保留死开关；配置格式不变，旧字段 serde 忽略，避免「开关没了、字段还在」的半状态。
- **步进只改默认**：用户明确选择不迁移，老配置继续 2%，避免升级时静默改用户设置；验收时用「恢复默认」或手点 5% 验证。
- **悬停参数**：1.08 是「能感知但不抢眼」的折中；120ms 进入比退出快，符合按钮反馈惯例；只改绘制不改命中，避免边缘点击失效；结束即停表，保持空闲 CPU≈0。
- **版本判定**：新增窗口缩放与悬停反馈、删除一个设置项，配置格式未变 → **MINOR**，`v2.3.2 → v2.4.0`。

### 1.3 发布资产（v2.4.0）

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.4.0-setup.exe`（主安装包） | 623,502 | `1F6A0545FC1150C8E33A9CE21E75C60F763AF02272228DF4A669269C5C0A886D` |
| `Barline-v2.4.0-portable.exe`（便携版） | 1,410,048 | `4EED0AD35BBB0AEB37606C04DA025E8216733DF04186101E00C6C01A9ABBBA0D` |

- 本地 `dist\` 文件名：`曲栏Barline-v2.4.0-setup.exe` / `曲栏Barline-v2.4.0-portable.exe`；上传 GitHub 后中文前缀被过滤为上面的主资产名。
- GitHub Release 资产 digest 已核对，与本地 SHA-256 一致（小写形式）。
- 发布材料：`dist\RELEASE-NOTES-v2.4.0.md`；清理材料：`dist\CLEANUP-MANIFEST-v2.4.0.txt` / `dist\CLEANUP-REPORT-v2.4.0.txt`；v2.3.2 的安装包与发布材料已移入 `dist\历史版本\`。
- **已发布**：<https://github.com/Yi-One1/Barline/releases/tag/v2.4.0>（2026-12-15，非 Draft、非 Pre-release；两个资产已上传）。

### 1.4 历史版本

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

### 2.3 已废弃 / 别重犯

- 不把在线歌词查询放回主循环同步执行。
- 不叠第三个抗抖器；不右缘渐隐、不阴影描边兜底、不自动降级快捷键；`ui_scale` 已删除。
- 不写回已删除的 `config.window`、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`、`volume.hud_ms`、`lyrics.scroll`。
- 不把 `<exe 同级>\lyrics` 当默认歌词目录：v2.0.0 起彻底废弃，不读不写不主动删。
- 菜单不用系统原生 `TrackPopupMenuEx`，不自建 `PeekMessage` 模态循环；滚轮低级钩子必须独立线程。
- 打包不再生成 `.sha256`；发布主资产是 `-setup.exe` 与 `-portable.exe`；v2.3.0 起不再生成 `_setup` 旧版兼容别名。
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

## 3. 未完成待办

### 3.1 本次收尾（v2.4.0）

- [x] 升版本 `v2.4.0`（`Cargo.toml` / `Cargo.lock` / `barline.rc` / `barline.nsi` / README / 现行文档）。
- [x] 全量 `-Task test` + `-Task clippy`：**882 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 文档收尾提交：`05e7d7a`（`progress.md` / `README.md` / `CHANGELOG.md` / `docs/UI-ACCEPTANCE.md` / `docs/ARCHITECTURE.md` / `docs/PRD.md` / `docs/DATA-STORAGE.md`）。
- [x] 仓库体检、提交并推送 `main`（`9041185..05e7d7a`）。
- [x] 打包 v2.4.0 setup / portable 并放 `dist\`；v2.3.2 安装包与发布材料移入 `dist\历史版本\`。
- [x] 创建并推送 tag `v2.4.0`（指向 `05e7d7a`），GitHub Release 上传两个资产并核对 digest。
- [x] 清理已执行（A+C）：A 部分 18 组（含 31 个空目录）与 C 部分 4 项全部删除，共 2,110,171,779 字节；`dist\CLEANUP-REPORT-v2.4.0.txt` 已生成。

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
- 长歌词滚动不再提供开关，固定开启。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存、音量范围/别名归一化、未知播放器识别判据、封面单击立即派发、Electron 托盘消息常量、字体令牌/字号梯度/胶囊光学居中/小组件对齐、页头与控件几何、四档 DPI 排版。
- v2.4.0 追加：拖边热区到 `HT*` 映射、`windowResizeStart` 源码锁、按钮 `nowrap` 契约、缓存占用行只有「清空」、长歌词滚动设置消失且旧字段被忽略、步进默认 5%、三键 hover 缩放的进入/退出/切换/停表真值表。
- 当前基线 **882 passed / 0 failed / 1 ignored**，clippy 0 警告。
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
- **2026-12-15 文档检查**：`PROJECT-DESIGN.md`、`docs/DESIGN-SYSTEMS.md` 未受 v2.4.0 影响，已检查、无需修改；`assets/screenshots/` 两张 README 截图只含程序界面与示例歌曲信息，无本地绝对路径、个人信息或 Token；历史归档文档不随现行实现同步。
- **验收记录**：`docs/UI-ACCEPTANCE.md`，v2.4.0 六项于 2026-12-15 由用户验收通过。
- **历史归档（只作追溯，不与现行实现同步）**：`docs/ARCH-G7-*`、`docs/PRD-G7-*`、`docs/ARCH-v1.8.0-*`、`docs/PRD-v1.8.0-*`、`docs/M1–M4-REPORT.md`、`docs/QA-M*-REPORT.md`、`docs/TASKS.md`、`docs/spike-taskbar-child-2026-11-22.md`、`docs/class-diagram.mermaid`、`docs/sequence-diagram.mermaid`。
- 历史文档若与现行实现冲突，以现行文档和源码为准；不要按旧报告回滚。

## 7. 接手顺序

1. 读本文件 → `git status` / `git log --oneline -8` / `git tag --sort=-v:refname | Select-Object -First 5` 核对现场。
2. 检查 `gh auth status`、`git remote -v`；推送优先 SSH。
3. 新任务先分组，再按「实现 → 补测试 → `-Task test` + `-Task clippy` → 更新文档 → 单提交 → 给验收步骤」推进。
4. 用户说「没问题」后才进入下一组或收尾；收尾顺序：版本 → 全量测试 → 文档 → 仓库体检/推送 → 打包/tag/Release → 清理清单授权。
5. 不自行启动 exe、不动 `dist\`、不擅自清理；提交、出包、发布由主理人执行。