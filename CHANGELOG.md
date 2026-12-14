# 更新日志

本项目遵循 [Semantic Versioning 2.0.0](https://semver.org/lang/zh-CN/)。完整历史版本与发布资产见 [GitHub Releases](https://github.com/Yi-One1/Barline/releases)。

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