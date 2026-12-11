# 曲栏 Barline — 数据与存放位置清单

| 项目 | 内容 |
| --- | --- |
| 版本基线 | **v2.0.0**（`Cargo.toml` / 标签一致） |
| 核对日期 | 2026-12-11 |
| 核对方式 | 逐文件读源码 + 本机实盘核对（安装目录、注册表、TEMP） |
| 覆盖范围 | 运行期产生的全部数据：磁盘文件、注册表、快捷方式、内核对象、纯内存状态 |
| 不覆盖 | 构建产物（`target\`）、`dist\` 发布包、`docs\` 开发文档——这些不是程序运行产生的 |

---

## 0. 一句话结论

程序只往**三个磁盘根**写东西：**配置根**（只有 `config.json`）、**数据目录**（日志 / 歌词缓存 / WebView2 / **歌词下载目录**）、**用户歌词目录**（只读，程序从不写入）。
另有**注册表 3 处**、**快捷方式 2~3 个**、**1 个内核互斥体**，其余状态全在内存里，退出即失。

---

## 1. 先认清三个「根」

后面所有路径都是相对这三个根说的。**装成安装版时，这三个根都在 exe 同级目录下**（本机 = `D:\10_Apps\Installed\曲栏Barline\Barline\`）。

| 根 | 默认位置 | 能不能改 | 放什么 |
| --- | --- | --- | --- |
| **配置根** | `<exe 同级>`（v2.0.0 起） | **不能改**；exe 目录不可写时回退 `%LOCALAPPDATA%\Barline` | `config.json`、损坏备份、迁移留档 `.bak` |
| **数据目录** | `<exe 同级>\data` | 能改（设置 → 通用 → 数据目录） | `barline.log`、`lyrics-cache\`、`WebView2\` |
| **歌词目录（两类）** | **下载**：`<数据目录>\lyrics`（可改）<br>**本地**：用户自己添加的任意目录 | 下载目录可改路径；本地目录只读、程序绝不写入 | 下载目录：程序落盘；本地目录：用户自己的 `.lrc` |

**回退规则**（`src/platform/mod.rs`）：

- exe 目录不可写（只读盘 / Program Files 老权限）→ 数据目录回退到 `%LOCALAPPDATA%\Barline`。
- 下载目录本来就在数据目录下，数据目录回退时它跟着回退。
- 判定方式是**在父目录写一个探针文件再删掉**（`dir_is_writable`），不看只读属性——Windows 的目录只读位不代表 ACL。

**为什么要分成三个根**（不是设计洁癖）：

- `config.json` 一旦跟着数据目录搬走，用户改错目录就再也找不回自己的设置 → 所以它**永远不跟数据目录走**（v2.0.0 起放 exe 同级，v1.x 放 C 盘）。它必须能在「读到配置之前」被找到（自举），exe 同级同样满足。
- 用户歌词目录是「只读资产」：程序只在里面**找**文件，绝不写入；下载目录是程序自己的产物，所以放在数据目录下。

### 1.1 配置根为什么要搬家（v2.0.0）

老位置 `%LOCALAPPDATA%\Barline` 在 C 盘。用户要求「尽量别往 C 盘写数据」，于是配置根改为 `<exe 同级>`：

- exe 目录**可写** → 用 exe 同级；老配置复制过来，旧文件改名 `config.json.migrated-<时间戳>.bak` 留档。
- exe 目录**不可写**（装到 `Program Files`、只读 U 盘）→ 回退 `%LOCALAPPDATA%\Barline`，行为与 v1.x 一致。
- 复制失败一律退回旧位置——宁可写 C 盘，也不能让设置消失。
- **预览构建（`BARLINE_PREVIEW=1`）不迁移**：预览跑的是 `target\release`，迁移会把正式版配置搬进构建产物、旧文件改名 `.bak`，正式版下次启动就丢设置。

---

## 2. 总表

### 2.1 磁盘文件

| # | 数据 | 位置 | 格式 | 上限 / 清理 | 删了会怎样 |
| --- | --- | --- | --- | --- | --- |
| 1 | 全部设置 | `<exe 同级>\config.json`（不可写回退 `%LOCALAPPDATA%\Barline\config.json`） | 单行压缩 JSON（本机 1,199 B） | 无上限，实际约 1–3 KB | 回到出厂默认，**名单 / 热键 / 歌词目录全丢** |
| 2 | 写盘中间文件 | 同目录 `config.json.tmp` | JSON | 每次保存覆盖，成功后改名消失 | 无影响（残留说明上次写盘被打断） |
| 3 | 配置损坏备份 | 同目录 `config.bad.<YYYYMMDD-HHMMSS>.json` | 原始坏字节 | 不自动清，一次损坏一份 | 无影响，纯留档 |
| 3b | 迁移留档 | 旧配置根 `config.json.migrated-<YYYYMMDD-HHMMSS>.bak` | v1.x 的配置原文 | 一次性，不自动清 | 无影响，可删（新位置已有配置） |
| 4 | 运行日志 | `<数据目录>\barline.log` | 文本，逐行 flush | 单文件 10 MB，轮转 `barline.1~3.log`，最多 4 个文件 | 无影响，丢排查线索 |
| 5 | 歌词**正**缓存 | `<数据目录>\lyrics-cache\<16 位十六进制>.json` | JSON（歌词全文 + 来源 + 保存时间） | TTL **30 天**；整目录合计 **5 MB**，超了按最旧删 | 下次播放重新查（可能联网） |
| 6 | 歌词**负**缓存 | `<数据目录>\lyrics-cache\miss-<16 位十六进制>.json` | JSON（时间 + 失败原因） | TTL **24 小时** | 查不到的歌会被重复请求 |
| 7 | 设置页浏览器数据 | `<数据目录>\WebView2\EBWebView\` | Chromium 用户数据目录 | 不设上限（本机 283 文件 / **32.0 MB**） | 下次打开设置页重建，丢页面缓存与 Cookie，**不丢业务设置** |
| 8 | 用户本地歌词 | `lyrics.dirs` 里 `kind = local` 的目录（任意位置，可多个） | 标准 / 增强 LRC 文本 | 用户自己管；**程序只读，绝不写入** | 该歌回落到缓存 / 在线查询 |
| 9 | 在线歌词落盘 | `lyrics.dirs` 里 `kind = download` 的那一项（默认 `<数据目录>\lyrics`） | **只写行级 LRC**（`[ti:]/[ar:]/[al:]` + 时间轴） | **只新建、绝不覆盖**；名字超 120 码元或路径超 259 码元直接放弃 | 无影响，只是下次还得联网 |
| 10 | 自动更新安装包 | `<exe 同级>\temp\barline-update-<版本>\Barline_v<版本>_setup.exe`（不可写回退 `%TEMP%`） | NSIS 安装包（约 0.6 MB） | **启动期自动清理**（`update::cleanup_stale`，只删带 `barline-update-` 前缀的目录）；同版本重试会先清该目录 | 无影响，白占磁盘 |
| 11 | 程序本体 | `<安装目录>\barline.exe` + `uninstall.exe` | PE 可执行 | — | 程序没了 |

> 第 5、6 项文件名是 `fnv1a64(key)` 的哈希，**不含歌名**——避免非法字符、路径超长、编码问题。想人肉对应某首歌，只能看 JSON 里的 `title` / `artist` 字段。
> 第 6 项哈希的是 `"v2:" + key`：换查询策略时把版本号 +1，旧「查不到」记录自动作废。
> **负缓存不是歌词**：它只记「这个缓存键查过、没结果」；24 小时内同一首歌直接返回「暂无歌词」，不再联网。本地目录检查在它之前，所以新放进去的 `.lrc` 仍会优先命中；设置页「清空缓存」会同时删正缓存和负缓存，8 秒超时不写负缓存。

### 2.2 注册表（全部在 `HKCU`，**不需要管理员权限**）

| # | 键 | 值 | 写入者 | 作用 |
| --- | --- | --- | --- | --- |
| 12 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` | `Barline` = `"<exe 绝对路径>" --autostart` | 程序（`config::autostart`） | 开机自启；`--autostart` 用来区分「开机拉起」与「手动启动」 |
| 13 | `HKCU\Software\Barline` | `InstallDir` = 安装目录 | 安装器（NSIS） | 程序据此判断「我是安装版还是便携版」，决定能否自动更新 |
| 14 | `HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Barline` | `DisplayName` / `DisplayVersion` / `Publisher` / `DisplayIcon` / `InstallLocation` / `UninstallString` / `NoModify` / `NoRepair` | 安装器 | 控制面板「应用和功能」里那一行 |

### 2.3 快捷方式（安装版才有）

| # | 位置 | 内容 |
| --- | --- | --- |
| 15 | `%APPDATA%\Microsoft\Windows\Start Menu\Programs\曲栏 Barline\` | `曲栏 Barline.lnk`（启动）+ `卸载 曲栏 Barline.lnk` |
| 16 | `%USERPROFILE%\Desktop\曲栏Barline.lnk` | 安装最后一步勾选才创建（**默认勾选**，静默安装跳过不建） |

### 2.4 不落盘的东西（退出即失，别去找文件）

| 数据 | 位置 | 说明 |
| --- | --- | --- |
| 单实例锁 | 内核对象 `Local\Barline.SingleInstance.v1` | 只在当前登录会话内有效，跨用户 / 跨 RDP 互不干扰；句柄进程内永不释放 |
| 封面位图缓存 | 内存 | 上限 8 条，按「帧槽位」分桶（双缓冲各一份），不落盘 |
| 歌词内存 LRU | 内存 | 上限 8 条 **且** 512 KB，谁先到按谁淘汰 |
| 歌词目录索引 | 内存 | 每个歌词目录一份「归一化文件名 → 路径」快照 + 各层目录 mtime；不落盘，目录增删改名时重建 |
| SMTC 位置锚点 / 歌词钟记忆 | 内存 | 按 `(AUMID, 歌曲 id)` 记忆，TTL 30 分钟、最多 16 条 |
| 亮度采样 / 黑白文字状态 | 内存 | 启动后重新采样壁纸 |
| 前台进程名缓存 | 内存 | 同 PID 60 秒复用 |
| 菜单 / 悬停 / HUD 动画状态 | 内存 | — |

> 唯一「看起来像缓存、其实是配置」的是 `config.media.app_names`（AUMID → 真实进程名，最多 64 条）。它是**实测结果**，会落盘进 `config.json`，删了只是下次枚举时重新反查。

---

## 3. `config.json` 里到底存了什么

这是**唯一不能丢**的文件。单行 JSON，分 8 组（`src/config/mod.rs`）：

| 组 | 关键字段 | 属于 |
| --- | --- | --- |
| `appearance` | 常规 / 悬停背景模式、两个不透明度、显示器序号 | 用户设置 |
| `ui` | 设置窗口主题（follow/light/dark/custom）、强调色 | 用户设置 |
| `lyrics` | 总开关、卡拉OK式歌词、跑马灯、在线开关、**`dirs`（歌词目录列表：本地 / 下载两类混排，顺序即优先级）**、自动下载开关、读取顺序 | 用户设置（`dirs` 是**用户资产**） |
| `volume` | 滚轮开关、范围（恒为 `system`）、步进、HUD 时长 | 用户设置 |
| `hotkeys` | 总开关、版本号、5 组绑定、冲突已提示标记 | 用户设置 |
| `general` | 自启、自启最小化、关闭窗口行为、语言、双击行为 | 用户设置 |
| `storage` | `data_dir`（自定义目录）、`active_data_dir`（上次实际生效）、两个一次性迁移标志 | **程序写的状态**，别手改 |
| `media` | 总开关、模式（黑/白名单）、两份名单、`app_names` 缓存 | 混合：名单是用户资产，`app_names` 是实测缓存 |

**写盘是原子的**：先写 `config.json.tmp`，再 `rename` 覆盖（Windows 上就是 `MoveFileExW(MOVEFILE_REPLACE_EXISTING)`），断电不会写出半个 JSON。
**读坏了不阻塞启动**：解析失败 → 原文件改名成 `config.bad.<时间戳>.json` → 用默认值重新写一份。

**要备份就只备份这一个文件**，其余全是可再生的缓存。

---

## 4. 迁移与清理规则（最容易搞错的部分）

### 4.1 改「数据目录」

用户在设置里换目录后，**下次启动**才执行（`storage::init_from_config`）：

| 对象 | 怎么处理 |
| --- | --- |
| `lyrics-cache\`、`WebView2\` | 净搬（rename 优先，跨卷退化为复制后删源） |
| `barline.log` + 3 个轮转历史 | 单独搬，且**必须先关写句柄**——Windows 不允许改名打开中的文件；**目标已存在则追加合并后删源**（v2.0.0，v1.x 是跳过） |
| `config.json` | **永远不跟着数据目录搬**（它有自己的迁移：C 盘 → exe 同级，一次性） |
| 目标已存在 | 按「两份都保留」跳过，**不覆盖** |

老用户从 v1.18 及更早升上来时，默认目录从 `%LOCALAPPDATA%\Barline` 变成 `<exe>\data`，此时会**静默搬迁、只搬不删**（旧文件夹原样留着）。

### 4.2 「删除原文件」勾选后

`delete_old_contents` 删掉旧目录下**除 `config.json` / `config.json.tmp` 以外的一切**（连 `config.bad.*` 也删），最后尝试删空文件夹：
- 默认根因为 `config.json` 豁免，必然删不掉 → 保留（只剩一个配置文件）。
- 用户自定义的旧目录腾空后 → 整个文件夹被删。

### 4.3 改「歌词目录」（v2.0.0 两类）

- **本地目录**：只搬 `.lrc`（递归、保留子目录结构、扩展名大小写不敏感），**不碰其它文件**；可选「把原文件夹整个删掉」。
- **下载目录**：只问「把旧目录的 `.lrc` 搬过来」，**不问删目录**——那是程序自己的产物，不给误删用户文件的机会；想回默认位置点「恢复默认」（路径清空 → 重新跟随数据目录）。
- 两者改完都立刻生效，连正在播放那首都重新读。

### 4.3b 老版本落盘污染的一次性搬迁（v2.0.0）

v1.7.0–v1.23 把下载的歌词写进 `<第一个本地目录>\Barline\`。升级首启时：

1. 遍历所有 `kind = local` 的目录，找 `Barline\` 子目录；
2. 把里面的 `.lrc` 搬到下载目录（目标已有同名文件就跳过，**不覆盖**）；
3. 搬空的 `Barline\` 目录删掉；还有非 `.lrc` 文件就保留；
4. 置 `lyrics.legacy_writeback_migrated = true`，**只做一次**——否则用户后来自己建的 `Barline\` 目录也会被搬走。

### 4.4 设置页「清空缓存」

清三样：**内存 LRU + 磁盘正缓存 + 负缓存**。只删 `lyrics-cache` 顶层文件，**不动**用户 `.lrc`，也不删缓存目录本身。

### 4.5 卸载

`installer/barline.nsi`：先 `taskkill barline.exe` → 若 `$INSTDIR\config.json` 存在，**弹窗问是否保留「配置与数据」**（v2.0.0 起两样一起问）；没有配置文件时才单独问 `data\`。选「否」删 `data\`、`config.json`、`.tmp`、`config.bad.*.json`、`.migrated-*.bak`，然后删 exe、卸载器、快捷方式、注册表两项。
`data\` 里的下载目录会被一并删（它就在 `data` 下）；用户自己添加的歌词目录在 `data` 之外，不会被碰。`<exe>\lyrics`（v1.19–v1.23 的旧默认目录）**已废弃**，程序既不读也不写，也不主动删——里面若有 `.lrc`，请手动加进「本地歌词目录」。

---

## 5. 本机实测现状（2026-12-11 17:47，v2.0.0 迁移后）

| 位置 | 内容 | 实测 |
| --- | --- | --- |
| `D:\10_Apps\Installed\曲栏Barline\Barline\` | `barline.exe` / `uninstall.exe` | 1,384,448 B / 150,518 B |
| `…\data\barline.log` | 运行日志 | 迁移后继续写；大小以现场为准 |
| `…\data\lyrics-cache\` | 歌词缓存 | **35 个文件 / 300 KB**（正缓存最大一条 15.9 KB） |
| `…\data\WebView2\EBWebView\` | 设置页浏览器数据 | **283 个文件 / 32.0 MB** ← 最大头 |
| `…\data\lyrics\` | v2.0.0 下载目录 | **11 个 `.lrc`**（迁移搬入 + 真实播放落盘） |
| `…\lyrics\` | 旧默认歌词目录（v1.19–v1.23） | **空**；v2.0.0 起已废弃，不再读写（保留目录本身，不主动删） |
| `%LOCALAPPDATA%\Barline\` | 旧配置根 | 已迁移：只剩 `config.json.migrated-20261211-174756.bak`（1,118 B）；旧 `barline.log` 已于 2026-12-11 按授权删除 |
| `%TEMP%\barline*` | 更新包 + 单测残留 | 已于 2026-12-11 清理，当前 **0 项** |
| 注册表 | Run / InstallDir / Uninstall | 三项齐全，自启已开 |
| 快捷方式 | 开始菜单 | 存在；桌面快捷方式**没有** |

**运行期磁盘占用合计约 34 MB**，其中 WebView2 一个人占 32 MB。

---

## 6. 核对时发现的 5 个问题

按影响排序；问题 1–4 已处理，问题 5 待定。

### 问题 1：配置根的 `barline.log` 每次启动都长一点 ✅ **v2.0.0 G1 已修**

- **现象**：`%LOCALAPPDATA%\Barline\barline.log` 有 10.4 KB、15 次「配置已加载」记录，横跨 12-09 到 12-11。
- **成因**：日志初始化**永远先写到配置根**；启动后期 `log::relocate` 把它搬到数据目录，但 `move_item` 见到目标 `barline.log` **已存在就按「两份都保留」跳过**。于是每次启动都往配置根追加十几行，然后放弃搬迁。
- **修法（已落地）**：`log::initial_path()` = `default_data_dir()/barline.log`，**第一条日志直接写数据目录**（默认数据目录不需要读配置就能算出来）；`relocate` 改用 `log::move_logs`，目标已存在时**追加合并后删源**。
- **残留**：`%LOCALAPPDATA%\Barline\barline.log` 这份历史文件不会再增长，**已于 2026-12-11 按用户授权删除**。

### 问题 2：自动更新的安装包从不清理 ✅ **v2.0.0 G3 已修**

- **现象**：`%TEMP%` 里躺着 9 个版本的 `barline-update-*` 目录，每个含一份约 0.6 MB 的 `setup.exe`。
- **成因**：`update::prepare` 只清理**同版本**目录，装完不删；换版本就再建一个。
- **修法（已落地）**：下载目录改到 `<exe 同级>\temp`（不可写回退 `%TEMP%`）；新增 `update::cleanup_stale()` 在**启动期**清掉所有 `barline-update-*` 目录；NSIS 安装时也 `RMDir /r "$INSTDIR\temp"` 尽力清一次。
- **为什么不能"装完立刻删"**：安装包正在运行，Windows 不允许删除正在执行的 exe。所以实际效果是「装完，下次启动就没了」。

### 问题 3：`lyrics\` 目录是空的，落盘实际写到了别处 ✅ **v2.0.0 G4 已修**

- **现象**：`<exe>\lyrics` 为空；`local_dirs` 只有 `E:\30_Media\Music\LX Music`。
- **实际行为**：在线歌词落盘写的是 **`local_dirs` 第一项** 下的 `Barline\` 子目录（即 `E:\30_Media\Music\LX Music\Barline\`），**不是** `<exe>\lyrics`。
- **推论**：如果用户把 `local_dirs` 清空，在线歌词就**完全不落盘**（`Skip::NoDir`，且不会建目录）。默认 `lyrics` 目录只参与「查找」，不参与「落盘」。
- **修法（已落地）**：目录分成两类——`local`（只读）/ `download`（唯一，默认 `<数据目录>\lyrics`）。落盘只认 `download`，用户目录一个字节都不写；历史污染由 `migrate_legacy_writeback` 一次性搬到下载目录。`<exe>\lyrics` 彻底废弃。

### 问题 4：TEMP 里 30 个单测残留目录 ✅ **2026-12-11 已清理**

- `barline_service_*` / `barline-update-test-*` 是 `cargo test` 造的，正常应自行清理，异常退出会留。属开发侧卫生问题，与用户无关；2026-12-11 已按用户授权把 `%TEMP%` 下全部 `barline*` 残留（86 项）删除。

### 问题 5：WebView2 占 32 MB，而「清空缓存」按钮清不到它

- 设置页「清空缓存」只动 `lyrics-cache`，WebView2 那 32 MB 永远在长（浏览器缓存、GPU cache 等）。
- 不删也对（删了下次重建，只是慢一点），但它是磁盘占用第一名，用户问「为什么这么大」时得有答案。

---

## 7. 一页速查（贴墙上那种）

```text
配置（唯一不能丢）  <exe 同级>\config.json                 不可写回退 %LOCALAPPDATA%\Barline
运行日志            <数据目录>\barline.log (+ .1 .2 .3)
歌词缓存            <数据目录>\lyrics-cache\*.json       可删，会自动重查
设置页浏览器数据    <数据目录>\WebView2\EBWebView\       可删，32MB 大头
用户歌词            <本地歌词目录>\*.lrc                   用户资产，只读
在线歌词落盘        <下载目录>\*.lrc                        默认 <数据目录>\lyrics
更新安装包          <exe 同级>\temp\barline-update-<版本>\  可删，启动期自动清
自启                HKCU\...\CurrentVersion\Run\Barline
安装标记            HKCU\Software\Barline\InstallDir
卸载信息            HKCU\...\Uninstall\Barline
```

默认值：`<数据目录>` = `<exe 同级>\data`（不可写回退 `%LOCALAPPDATA%\Barline`）；`<本地歌词目录>` 由用户在设置里添加（只读）；`<下载目录>` 默认 `<数据目录>\lyrics`，可在设置里改路径。

---

## 8. 相关源码入口

| 主题 | 文件 |
| --- | --- |
| 三个根的解析与回退 | `src/platform/mod.rs`（`barline_dir` / `default_data_dir` / `lyrics_dir` / `data_dir`） |
| 数据目录迁移与删除 | `src/storage.rs` |
| 配置读写与损坏备份 | `src/config/mod.rs` |
| 日志初始化 / 轮转 / 搬迁 | `src/log.rs` |
| 歌词缓存三层 | `src/lyric/cache.rs` |
| 在线歌词落盘 | `src/lyric/writeback.rs` |
| 本地歌词查找目录 | `src/lyric/locate.rs` |
| WebView2 用户数据 | `src/settings/webview.rs` |
| 自动更新下载 | `src/update.rs`、`src/update/download.rs` |
| 自启注册表 | `src/config/autostart.rs` |
| 单实例互斥体 | `src/platform/single_instance.rs` |
| 安装 / 卸载写注册表与快捷方式 | `installer/barline.nsi` |
