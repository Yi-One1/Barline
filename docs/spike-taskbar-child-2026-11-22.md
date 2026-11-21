# G0 Spike：小组件改挂任务栏（Shell_TrayWnd 子窗口）可行性与根因

> 2026-11-22 · 对应需求「把小组件从任务栏上方的 top-level 窗口改为属于任务栏」。
> 本文件只记录调查结论与实施方案，**不含产品代码改动**。

## 1. 结论摘要

1. **可行**：Windows 8+ 支持 `WS_EX_LAYERED` 用于子窗口，`UpdateLayeredWindow` 同样适用；FluentFlyout 已用 `FindWindow("Shell_TrayWnd")` → 改样式 → `SetParent` 的路径实现任务栏挂载。
2. **但「点桌面冻结」的根因不是窗口层级**：是桌面窗口被误判为全屏，触发 `frozen`，把重绘/动画/几何全部停掉。这个 bug **不改造也会存在**，改造后也**不会自动消失**。
3. 因此建议：先修根因（小改、可单测），再做挂载改造（G2/G3）；挂载改造仍保留 `popup` 回退开关。

## 2. 三个 bug 的根因假设（静态证据）

### Bug 1：点击桌面后小组件冻结 —— 高置信

- `platform/capture.rs:98-143` `foreground_info()`：
  `fullscreen = is_fullscreen_window(rect, monitor)`，**只看矩形，不排除桌面/Shell 窗口**。
- 点击桌面后前景窗口是 `Progman`（或 `WorkerW`），其矩形等于整块显示器 → `fullscreen = true`。
- `app.rs:866-938` `reconcile_fullscreen()` → `occlusion_want()` → `apply_fullscreen_occlusion(true)` → `state.frozen = true`。
- `app.rs:727-730`：`frozen` 时 tick **直接 return**，跳过几何探测、`ensure_on_top`、背景采样与重绘。
- `app.rs:3316`：`frozen` 时跳过 `TIMER_ANIM` / `TIMER_LYRIC`。
- 结果：窗口还在、但画面与动画停止 → 用户感知为「冻结」。

**修复方向**：全屏判定排除 Shell/桌面类（`Progman`、`WorkerW`、`Shell_TrayWnd`、`Shell_SecondaryTrayWnd`），并补单测。

### Bug 2：其他窗口全屏时小组件「有时」仍出现 —— 中置信

- 遮挡判定要求「前景窗口矩形 == 小组件所在显示器」（`platform/capture.rs:153-164` + `occlusion_want`）。
- 漏网场景：全屏应用的前景窗口是子窗/弹窗（矩形更小）、跨屏全屏（矩形 = 两屏并集）、事件到达时前景尚未切换、`SetWindowPos` 失败后仅靠 1s 心跳兜底。
- 子窗口方案能从机制上消除大部分：窗口被父窗口裁剪，任务栏自动隐藏/移出屏幕时自然不可见。

### Bug 3：悬停效果「有时候」不生效 —— 中置信

- 假 `WM_MOUSELEAVE` 已有守卫（`app.rs:1240-1261`），会校验真实光标位置并重新武装。
- 但 `frozen` 时动画定时器被停（`app.rs:3316`），悬停底板即便状态更新也没有重绘帧 → 看起来「不生效」。
- 另外 `WS_EX_LAYERED + UpdateLayeredWindow` 的 top-level 窗口在别的窗口抓鼠标/激活时可能收不到连续 `WM_MOUSEMOVE`。
- 结论：Bug 1 修好后，Bug 3 的大部分症状应一并消失；剩余部分在 G3 用真实光标轮询兜底。

## 3. 子窗口方案可行性

- 微软文档：`WS_EX_LAYERED` 自 **Windows 8** 起同时支持 top-level 与 child；`UpdateLayeredWindow` 的 `hWnd` 参数说明与此一致。
- FluentFlyout 实现（只读源码核实）：`FluentFlyoutWPF/Windows/TaskbarWindow.xaml.cs`
  `FindWindow("Shell_TrayWnd")` → `style = (style & ~WS_POPUP) | WS_CHILD` → `SetParent(...)`。
- **坑**：`SetParent` 不会自动改 `WS_CHILD/WS_POPUP`，必须手动 `SetWindowLong(GWL_STYLE)`；必须先有父窗口句柄，否则 `SetParent(NULL)` 会挂到桌面。

## 4. 触点清单（G2/G3 要改的地方）

| 位置 | 改动 |
|---|---|
| `taskbar/host.rs` | child 模式下：`WS_CHILD` + 父窗口 `Shell_TrayWnd`；去掉 `WS_EX_TOPMOST`；`apply_geometry` 需把屏幕坐标换算成父客户区坐标；运行时验证 `UpdateLayeredWindow` 的 `pptdst` 坐标语义 |
| `platform/appbar.rs` / `app.rs` | child 模式**不再注册 AppBar**（`ABM_NEW` 只接受 top-level）；几何变化改由 1s 心跳兜底 |
| `app.rs` 全屏遮挡 | child 模式下 `z_demoted` 失效（子窗口无 Z 序语义），改为「跟随任务栏裁剪」；保留 popup 分支 |
| 广播 | `TaskbarCreated` / `WM_SETTINGCHANGE` 只发 top-level：由现有隐藏顶层窗（`BarlineMsgWnd` / 托盘窗）接收并转发给 child |
| Explorer 重启 | 父窗口销毁会连带销毁 child → 收到 `TaskbarCreated` 后重建窗口并重挂 |
| 单实例唤起 | `wake_existing` 已有 `BarlineMsgWnd` 兜底（`FindWindow` 不搜子窗口），无需改 |
| 多显示器 | 本版只挂主任务栏 `Shell_TrayWnd`；副屏/`Shell_SecondaryTrayWnd` 留后续 |
| 右键菜单 | child 窗口弹 `TrackPopupMenu` 的前台/焦点行为需实测，必要时临时 `SetForegroundWindow` 到顶层转发窗 |

## 5. 回退开关（用户已确认要保留）

- 环境变量 `BARLINE_WIDGET_HOST`：
  - `taskbar`（默认，1.15.0 起）：child 方案；
  - `popup`：完全走现有 top-level 实现。
- 读取点只在 `TaskbarHost::attach` 与 `App` 的 appbar/遮挡分支，不改任何业务逻辑。

## 6. G0 待运行时确认项

1. child + `UpdateLayeredWindow` 在本机实际能否逐像素透明（文档说可以，需实测）。
2. `pptdst` 在 child 上是屏幕坐标还是父客户区坐标。
3. child 模式下右键菜单、悬停、DPI 缩放是否正常。
4. 点击桌面后是否仍触发 frozen（**修根因前应先复现并留日志**）。

## 7. 建议的后续分组

- **G2**：先修 Bug 1 根因（全屏判定排除 Shell 窗口）+ 单测；再实现 child 宿主 + 回退开关。
- **G3**：广播转发、Explorer 重启重建、可见性/悬停适配。
- **G4**：清理 popup 分支外的冗余（保留开关）、更新 ARCHITECTURE/README。
- **G5**：全量测试、升 1.15.0、5 处版本、出包。
