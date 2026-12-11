# 曲栏 Barline — 交接文档（progress.md）

> 最后更新：2026-12-11 ｜ 当前分支：`main` ｜ 当前版本：**v2.1.0**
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

### 1.1 v2.1.0：歌词页收尾（2026-12-11）

本轮把最初 6 项歌词需求拆成 4 组完成，均已通过用户验收：

| 组 | 内容 | 关键改动 |
| --- | --- | --- |
| G1 | 歌词页文案校正 | 「逐字扫光」→「卡拉OK式歌词」；在线歌词小字改为「lrclib 与网易云音乐并发查询，谁先返回可用结果用谁；8 秒内必有结论」；「歌词保存到本地」→「自动下载歌词」，小字动态显示真实下载路径。 |
| G2 | 读取顺序两档 | 原「本地歌词文件优先」布尔开关改为「歌词读取顺序」二选一：**缓存歌词优先 / 本地歌词优先**；内部仍是 `lyrics.local_first` bool，默认缓存优先。用户正式配置为 `local_first=true`，升级后保留本地优先。 |
| G3 | 歌词目录索引缓存 | `src/lyric/locate.rs` 增加按目录根缓存的 `IndexCache`：缓存「归一化文件名→路径」和各层目录 mtime；命中时校验 `path.is_file()`；目录 mtime 未变时未命中也不重扫；只改文件内容仍每次读最新。索引只在内存，不落盘。 |
| G4 | 负缓存与文档 | 在 README、ARCHITECTURE、DATA-STORAGE、PRD 中补齐负缓存、索引缓存、两档读取顺序说明；补充对应测试。 |

**关键语义**：

- **缓存歌词优先**：内存 LRU → 磁盘缓存 → 歌词目录。
- **本地歌词优先**：歌词目录（严格按设置页列表顺序）→ 内存 LRU → 磁盘缓存。
- 两条路之后都是负缓存 → lrclib 与网易云音乐并发查询；8 秒硬截止，换歌即抢占。
- 负缓存是「查不到」的 24 小时备忘录，不是歌词；超时不写负缓存，新增本地 `.lrc` 仍优先命中。
- `lyrics.dirs` 顺序即搜索优先级；`local_first` 只管「本地文件层 vs 缓存层」，和目录之间谁先谁后是两件事。
- 落盘唯一收口 `maybe_write_back`，目标只认 `kind = download` 的那一项；用户本地目录只读，绝不写入。

### 1.2 v2.0.0 基线（已发布）

- tag `v2.0.0` → `93f4860`；Release：`https://github.com/Yi-One1/Barline/releases/tag/v2.0.0`。
- 主要变更：配置根搬到 exe 同级、更新包改放 `<exe>\temp`、配置格式 2→3、歌词目录分「本地只读 / 下载唯一」、拖拽排序、日志绿色化。
- v2.0.0 真实迁移已完成：旧配置已复制到安装目录，旧文件保留为 `config.json.migrated-<时间戳>.bak`；旧歌词已搬到下载目录；C 盘旧 `barline.log` 已按授权删除。
- 不建议降级到 v1.23.0 或更早：旧版本读不懂 `version=3` 的 `dirs`，会表现为歌词目录丢失。

### 1.3 历史版本（只记结论）

v1.0 → v1.23.0 的逐版细节见 `docs/` 历史报告和 GitHub Releases。v1.14.0–v1.14.2 是图标功能中间构建物，不是有效发布包；v1.0.0、v1.1.0–v1.1.9 已不在磁盘。

### 1.4 v2.1.0 发布资产

| 资产 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Barline-v2.1.0-setup.exe`（主安装包） | 617,770 | `14E59803D4149C7714900C399A0C2490DD6AAB0079A99809561F46BA0EB3FA8F` |
| `Barline-v2.1.0-portable.exe`（便携版） | 1,393,152 | `5E9A83052932CA30B12780C9736FFACF04DCC87EFB7EA12CA4C77A99B6D3EFB5` |
| `Barline_v2.1.0_setup.exe`（旧版兼容别名，与主安装包同字节） | 617,770 | 同上 |

- 本地 `dist\` 对应中文名：`曲栏Barline-v2.1.0-setup.exe` / `曲栏Barline-v2.1.0-portable.exe`；兼容别名是 ASCII 名。
- 新客户端只认连字符主资产；v2.0.0 及更早安装版靠下划线别名自动更新。
- 发布 URL：`https://github.com/Yi-One1/Barline/releases/tag/v2.1.0`；tag `v2.1.0` 指向发布提交 `49da654`，资产名与 digest 已核对（GitHub 将中文前缀过滤为上述英文名）。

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

1. **布局**：高度恒定 48px（= 2+22+22+2）；信息区宽 = max(紧凑总宽, 160px)，上限 340px；`limits::TRAILING_RESERVE = 20.0`。
2. **存储**：
   - `platform::data_dir()` 是唯一数据路径入口。
   - 配置根 = `<exe 同级>`（`platform::config_root()`，不可写回退 `%LOCALAPPDATA%\Barline`）。`config.json` / `.tmp` / `.bad.*` / `.migrated-*.bak` 都在这里，不随数据目录迁移。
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

### 2.3 已废弃 / 别重犯

- 不把在线歌词查询放回主循环同步执行。
- 不叠第三个抗抖器；不右缘渐隐、不阴影描边兜底、不自动降级快捷键；`ui_scale` 已删除。
- 不写回已删除的 `config.window`、`accent_source`、`accent_custom`、`LyricsConfig.mode`、`general.widget_hidden`、`lyrics.local_dirs`（v2.0.0 改为只读兼容字段 `legacy_local_dirs`）。
- 不把 `<exe 同级>\lyrics` 当默认歌词目录：v2.0.0 起彻底废弃，不读不写不主动删。
- 菜单不用系统原生 `TrackPopupMenuEx`，不自建 `PeekMessage` 模态循环；动画在自己的消息处理里同步逐帧跑完；滚轮低级钩子必须独立线程。
- 打包不再生成 `.sha256`；发布主资产是 `-setup.exe` 与 `-portable.exe`。

### 2.4 版本与发布

严格按 [SemVer 2.0.0](https://semver.org/lang/zh-CN/)，一次发布只取最高位：

- **PATCH**：向下兼容的问题修正，以及文案、死码、日志、内部重构、测试。
- **MINOR**：向下兼容的功能性新增（新增能力 / 开关项 / 配置字段，默认行为不变）。
- **MAJOR**：不兼容变更（配置格式不兼容、数据目录布局变更、已验收交互契约改变、最低系统要求提升）。
- 预发布与构建元数据本项目不使用，发布即正式版。

**v2.1.0 判定**：新增两档读取顺序设置、索引缓存与负缓存说明，配置格式不变、无破坏性变更 → **MINOR**。

**发布资产命名（v2.1.0 起）**：

- 本地 `dist\` 主资产：`曲栏Barline-v<版本>-setup.exe` / `曲栏Barline-v<版本>-portable.exe`。
- GitHub Release 主资产：`Barline-v<版本>-setup.exe` / `Barline-v<版本>-portable.exe`（中文前缀被过滤）。
- 兼容别名：`Barline_v<版本>_setup.exe`，仅供 v2.0.0 及更早安装版自动更新；新代码只认连字符主资产。
- 便携版不参与自动替换，旧便携版只需打开发布页。

## 3. 未完成待办

### 3.1 本次收尾

- [x] 全量 `-Task test` + `-Task clippy` 最终复跑：**850 passed / 0 failed / 1 ignored**，clippy 0 警告。
- [x] 文档精简、隐私脱敏、历史文档归档策略确认。
- [x] 仓库体检后推送 `main`（文档提交 + v2.1.0 提交）。
- [x] v2.1.0 建 tag、发 GitHub Release；已核对资产名与 digest。
- [x] 已按用户授权删除 A4（`%TEMP%` 测试残留）、A5（旧清理清单）、C（C 盘迁移备份）。
- [x] README 已按主流项目首页重排，并加入任务栏小组件与设置页截图；两张旧截图转为正式配图保留。
- [ ] A1（`target\`）、A2（`dist\` 旧二进制）仍待授权；当前未删除。

### 3.2 后续候选（按需立项，均不阻塞）

1. **签名更新清单**：`latest.json` + Ed25519/minisign 签名，客户端内置公钥验签；比 GitHub digest 多一层独立信任根。本次不做，留作后续独立版本。
2. **G7 遗留 P3 · D2**：完全没有 AUMID 的会话仍在枚举阶段被丢弃；是否显示灰态行属产品口径，待定。
3. **卡顿续查**：`tick.probe` 每秒 `SHAppBarMessage` 偶发 24ms，缺真机证据不盲改。
4. **持续「报时长不报位置」播放器守卫**：连续 N 次 `(0,D)` 视为不报位置；当前日志 0 命中。
5. **配置导出 / 导入**：`config.json` 是唯一需要备份的文件，可做 MINOR 新功能。
6. **会话音量**：枚举/匹配环节失败，暂时禁用；入口 `src/media/wasapi.rs::session_simple_volume`。
7. **汽水音乐托盘态封面激活**：CEF 隐藏后输入管线挂起，搁置；入口 `src/media/launch.rs::tray_click_activate`。

### 3.3 已裁决不再议

- 不修网易云 seek：它恒报 `(0,0)`，改判据会重新打开已验收的歌词钟修复。
- G8-① 三条已知限制、G8-⑤ 判据不再改。
- 不做自动隐藏任务栏 ≤100ms 同步、竖排任务栏旋转、多显示器同时显示、歌词手动偏移校准、备用歌词源（P2）。
- 副任务栏首期只接管主任务栏，其余用 popup 模式兜底。

## 4. 测试与验收

- 单测覆盖纯逻辑：布局、主题/亮度状态机、歌词清洗与择优、配置迁移、SMTC 分层节奏/退避/锚点、perf 阈值、全屏判定、限流器、抓屏统计、心跳门控、更新校验、菜单几何与动画契约、歌词目录归一化/迁移/索引缓存。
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
- **推送**：HTTPS 代理可能 502，优先 SSH。
- **文件编码**：`.bat` 必须 CRLF 无 BOM；`.nsi` 必须 UTF-8 BOM（NSIS 3 读中文要求）；两者有字节级测试锁住。
- **预览目录**：`target\release\` 可能残留验收配置/歌词靶子；预览版与正式版共用源码、不同配置根，任何迁移在预览下必须短路。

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
