# 更新日志

本项目遵循 [Semantic Versioning 2.0.0](https://semver.org/lang/zh-CN/)。完整历史版本与发布资产见 [GitHub Releases](https://github.com/Yi-One1/Barline/releases)。

## [v2.6.1] - 2026-12-16

### 变更

- 设置页滑块对齐 2026-12-16 三项目统一标准：滑轨固定 120×20px，与右侧数值间距 6px，数值列定宽 44px 右对齐（14/20 常规文字色、`tabular-nums`，不再用等宽字体），控件块 170px、滑块行右侧控件区最小宽 170px；外观页「常规不透明度」「悬停不透明度」两条滑条同规格。

### 修复

- 设置页「媒体筛选 → 检测到的应用」不再静默丢弃没有 AUMID 的媒体会话：改为显示一行灰态的「未知播放器」（副文本「无法解析进程名」，「加入」按钮置灰不可点，悬停提示无法识别）；多个此类会话合并为一行。表外播放器继续显示「未知播放器」，不改显示进程名。

### 验证

- `-Task test`：892 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.6.0] - 2026-12-15

### 新增

- 设置「通用 → 启动与显示」新增「左键单击托盘图标」「左键双击托盘图标」「左键双击小组件」三项，均可设为「无操作」或「打开软件界面」；默认依次为无操作 / 打开软件界面 / 打开软件界面。
- 「打开软件界面」首次落主界面，进程内恢复上次关闭窗口时的界面；重启软件后回到主界面。

### 变更

- 原「双击小组件」三档（无操作 / 打开主界面 / 打开设置）改为两档；旧配置中的 `open_main` / `open_settings` 自动迁移为 `open_app`，旧布尔字段继续兼容读取。
- 关于页、Cargo 元数据、当前架构文档、Windows 文件属性与安装器的作者统一为「毅One」；GitHub 账号与仓库 URL 仍为 `Yi-One1`。

### 修复

- 打开设置页不再先闪一帧系统白：窗口客户区在 WebView2 首帧前用页面底色擦除（浅色 `#F3F3F3` / 深色 `#202020`），WebView2 默认背景色同色，切换主题时同步。

### 内部

- 设置页维持 WebView2 + `assets/ui/index.html`，界面与交互与 2.5.1 完全一致；此前「纯手绘 Direct2D 原生设置窗」的尝试因与旧页面偏差过多，已整体回退（`28e2ef3`）。
- WebView2 增加精简启动参数（关闭 `msWebOOUI` / `msPdfOOUI` / SmartScreen、后台联网、组件更新与首次运行流程），并把环境 / controller / 页面导航耗时写进日志。
- 删除 `scripts/` 下 11 个 Python 开发脚本及其在 `.gitignore` 里的痕迹；仓库语言收敛为 Rust + HTML/CSS/JS + PowerShell + NSIS。
- 实测（release）：小组件常驻 9MB 私有内存；设置页打开时 WebView2 整棵树约 257MB 私有（2.5.1 为 282MB）；关窗后浏览器 / GPU / 渲染进程退出，宿主保留约 34MB（与 2.5.1 一致），多次开关不增长。

### 验证

- `-Task test`：890 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.5.1] - 2026-12-15

### 修复

- 自动更新静默安装时不再弹出控制台窗口：NSIS 安装与卸载里的 `taskkill` 从 `ExecWait` 改为 `nsExec::Exec`，由插件隐藏控制台；Rust 启动 setup 仍使用 `CREATE_NO_WINDOW`。

### 验证

- `-Task test`：884 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。
- `-Task package`：NSIS 编译通过，setup FileVersion / ProductVersion 为 2.5.1。

## [v2.5.0] - 2026-12-15

### 变更

- 发布包文件名统一带架构标识：本地为 `曲栏Barline-v2.5.0-x64-setup.exe` / `曲栏Barline-v2.5.0-x64-portable.zip`；上传 GitHub 后中文前缀被过滤为 `Barline-v2.5.0-x64-setup.exe` / `Barline-v2.5.0-x64-portable.zip`。
- 便携版由单 exe 改为 zip：根目录只放 `barline.exe`、`README.txt`、`LICENSE.txt`，解压即用，不套文件夹；构建脚本会解压回读校验。
- 自动更新只认新资产名 `Barline-v<版本>-x64-setup.exe`；v2.5.0 发布时额外上传一份旧名 `Barline-v2.5.0-setup.exe`，仅供 v2.4.0 及更早安装版过渡，之后不再发布旧名文件。

### 验证

- `-Task test`：884 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.4.0] - 2026-12-15

### 新增

- 设置窗口支持拖拽四边 / 四角缩放，最小 720×520；最大化时自动停用边缘热区。
- 任务栏播控三键（上一首 / 播放暂停 / 下一首）悬停轻微放大：1.08 倍，进入 120ms、退出 160ms，命中区不变。

### 变更

- 「歌词磁盘缓存」与「缓存位置」合并为「缓存占用」：显示路径、当前占用与文件数、缓存内容与清理规则（30 天过期、超 5 MB 清最旧），右侧只保留「清空」；确认框改为窗口居中的应用内弹窗。
- 「每次步进」默认值 2% → 5%（仅新装与恢复默认；已有配置不迁移）。
- 页头按钮与分段控件不再被压缩换行，修复窄窗口下「恢复默认设置」断成两行。

### 移除

- 删除「歌词 - 长歌词滚动」设置项，长歌词滚动固定开启；旧配置里的 `lyrics.scroll` 被忽略，新配置不再写出。

### 验证

- `-Task test`：882 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.3.2] - 2026-12-14

### 修复

- 设置页开关悬停时不再显示箭头：轨道 / 圆点层改为指针透明，透明 input 成为唯一命中目标；分段控件与下拉框的禁用态也回落系统箭头。
- 页头「恢复默认设置」改为 BarWright 同款 32px 常规描边按钮，去掉左侧图标，按钮顶端与标题对齐。

### 变更

- 本地预览启动器从 `1. 一键启动预览.bat` 换成中文界面的 `1. 一键启动预览.ps1`：自动关闭旧实例、构建并启动最新版、实时跟随日志，关窗时程序一起退出；删除 `scripts/preview-log.ps1`。

### 验证

- `-Task test`：877 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.3.1] - 2026-12-12

### 变更

- 设置页 Fluent 布局精修：页头两列、组间距 12px、卡片 12px 圆角无阴影、控件 32px / 6px 圆角、主题色块 44×26；覆盖 720–1000px 与 100%–200% 缩放回归。
- 新增 `PROJECT-DESIGN.md`、`docs/DESIGN-SYSTEMS.md` 与 `docs/UI-ACCEPTANCE.md`。

### 验证

- `-Task test`：876 passed / 0 failed / 1 ignored。
- `-Task clippy`：0 警告。

## [v2.3.0] - 2026-12-12

### 变更

- Fluent 字体统一：`Segoe UI Variable` 按 Small / Text / Display 三档族名使用；Win10 回退 `Segoe UI`。
- 小组件歌名 / 歌手 / 歌词统一 12px，两行文字与 32px 封面同高；未唱歌词 60%。
- 设置页字号、字重与胶囊光学居中收敛。

更早版本见 [GitHub Releases](https://github.com/Yi-One1/Barline/releases)。