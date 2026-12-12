# 设计系统选型与 AI 设计规范笔记

> 用途：给 AI 的长期设计指令。先选平台基准，再套对应设计系统；不要混搭。
> 整理日期：2026-12-12
> 适用范围：Windows 桌面工具优先，兼顾 Web / Android / Apple 平台选型。

---

## 0. 先看校对结论

你收集的内容方向是对的，但有 10 处需要修正、6 处明显缺漏。

### 0.1 需要修正的地方

| # | 原说法 | 问题 | 正确写法 |
|---|---|---|---|
| 1 | Fluent 是“Windows 全平台官方设计系统” | Fluent 2 是微软的跨平台设计系统，不只 Windows | Fluent 2 覆盖 Windows、Web、iOS、Android；Windows 原生实现是 WinUI 3 |
| 2 | “Fluent 1（初代）” | 微软没有正式把旧版命名为 Fluent 1 | 写“早期 Fluent（常被民间称作 Fluent 1）”更准确 |
| 3 | Fluent 标准字体栈是“Segoe UI Variable → Segoe UI → Microsoft YaHei UI → 微软雅黑 → 宋体” | 后面两级不是 Fluent 标准配置，而且会把“一个 UI 字体家族”变成多套字体 | 只保留 `Segoe UI Variable`（按字号取 Small / Text / Display）→ `Segoe UI`（Win10 回退）→ `Microsoft YaHei UI`（中文回退）→ `sans-serif` |
| 4 | Fluent 图标就是 `Segoe Fluent Icons` | 这只说了一半 | Windows 系统字形用 `Segoe Fluent Icons`；应用内 SVG 图标用 `Fluent UI System Icons`（MIT），两者不是同一套资产 |
| 5 | WinUI 3、WPF、WinForms 都“原生支持” Fluent | WPF .NET 9+ 有官方 Fluent 主题；WinForms 一直是有限支持（.NET 9 仅实验性深色模式），不是完整 Fluent | WinUI 3 是完整原生实现；WPF 是“官方 Fluent 主题 + 基础控件”；WinForms 只能算有限支持 |
| 6 | Material UI（React）是 Material 3 的官方实现 | MUI 是第三方 React 组件库，不是 Google 官方 | 官方实现看 Jetpack Compose、Flutter、Material Web；MUI 只能算流行第三方实现 |
| 7 | Ant Design 默认字体是“苹方 → 微软雅黑 → 宋体” | 不是它的官方字体栈，且“宋体”不属于常见 UI 字体栈 | Ant Design 默认是系统字体栈：`-apple-system, BlinkMacSystemFont, 'Segoe UI', Roboto, ... 'Noto Sans', sans-serif`，中文由系统字体接管，不打包字体 |
| 8 | Arco Design 标准字体“可选 Inter / HarmonyOS Sans” | 官方规范写的是 Nunito / Byte Number，代码版本默认又可能是 Inter，不能写成固定 HarmonyOS Sans | 写“以系统字体栈为主；官方规范用 Nunito / Byte Number，代码默认可能为 Inter + 系统中文字体，存在版本差异” |
| 9 | Element Plus 是“饿了么（阿里）”持续维护 | 它起源于饿了么前端团队，但现在由 Element Plus 团队维护，不是阿里官方产品 | 写“起源于饿了么前端团队，现由 Element Plus 团队维护” |
| 10 | Qt 的 Fusion 风格“更接近桌面原生观感” | Fusion 是跨平台中性风格，不是 Windows 11 原生 Fluent | Fusion 只能算“中性、跨平台一致”；要 Win11 Fluent 观感，Qt 需要自绘或第三方 Fluent 风格，成本较高 |

### 0.2 主要缺漏

1. **WCAG 2.2 AA**：所有设计系统都应把它当底线，不只是 Web；桌面软件同样要检查对比度、键盘、焦点、缩放、减少动态。
2. **设计令牌标准 DTCG**：设计系统不只是文档，应该有一份可被工具消费的 token 文件；DTCG 是目前最通用的交换格式。
3. **Fluent UI System Icons**：和 `Segoe Fluent Icons` 并列的另一套官方图标资产，做应用内 SVG 图标时用。
4. **WPF / WinForms 的真实支持程度**：这决定技术选型，不能一句“原生支持”带过。
5. **更多主流体系**：Adobe Spectrum、Shopify Polaris、GitHub Primer、Atlassian Design System、Salesforce Lightning、GOV.UK Design System、Semi Design、TDesign。
6. **Linux 桌面规范**：GNOME HIG、KDE HIG；Linux 没有 Windows 那样的单一官方标准，不要默认套 Fluent。

---

## 1. 设计系统到底是什么

设计系统不是“一套好看的组件”，而是下面几层的合集：

- **设计原则**：产品要给人什么感觉，如何做取舍。
- **视觉规范**：颜色、字体、图标、间距、圆角、阴影、材质。
- **交互模式**：导航、表单、反馈、空状态、错误、加载、动效。
- **组件库**：按钮、输入框、菜单、卡片、表格等可复用实现。
- **设计令牌（Design Tokens）**：颜色、字号、间距、圆角、动画等最小决策单位。
- **可访问性标准**：对比度、键盘、焦点、语义、缩放、减少动态。
- **治理方式**：谁维护、如何版本化、如何验收、如何防止各项目漂移。

一句话：**组件库只是设计系统的“代码层”，不是设计系统本身。**

---

## 2. 平台官方设计系统

### 2.1 Microsoft Fluent 2（Windows 桌面首选）

- **出品方**：微软。
- **定位**：微软跨平台设计系统，覆盖 Windows、Web、iOS、Android；Windows 11 原生方向对应 WinUI 3。
- **版本脉络**：
  - 早期 Fluent（常被民间称作 Fluent 1）：亚克力、Reveal Highlight、深度、动效。
  - **Fluent 2（当前主流）**：更简洁的层级、统一圆角、更强可访问性；Windows 11 侧重点包括 Mica 材质。
- **字体**：
  - Windows：`Segoe UI Variable`（可变字体，按字号自动取光学尺寸）。
  - Web：`Segoe UI`。
  - 简体中文回退：`Microsoft YaHei UI`。
  - 不要额外加“微软雅黑 → 宋体”；`Microsoft YaHei` 是同一家族的非 UI 变体，不是第二套设计字体。
- **图标**：
  - Windows 系统字形：`Segoe Fluent Icons`（Win11 系统图标字体，单色、方形 em 字形）。
  - 应用内 SVG：`Fluent UI System Icons`（MIT 开源，Regular / Filled 两套）。
- **代码实现**：
  - Windows 原生：WinUI 3 / Windows App SDK。
  - Web：Fluent UI React v9、Fluent UI Web Components。
  - iOS / Android：Fluent UI Apple、Fluent UI Android。
- **适用场景**：Windows 桌面应用、微软生态工具、WebView2 页面、需要与系统观感一致的产品。
- **注意**：
  - WPF .NET 9+ 有官方 Fluent 主题，但只覆盖基础控件；复杂控件仍需自建或第三方库。
  - WinForms 的 Fluent 支持一直有限（.NET 9 仅实验性深色模式，后续版本有改进），不是完整 Fluent 2。
  - “Windows 平台事实标准”只适用于原生/微软系应用；大量商业软件实际是 Web 风格或自绘，不要把它说成“所有商业软件都遵循”。

### 2.2 Google Material Design 3

- **出品方**：Google。
- **定位**：Google 开源设计系统，Android 官方方向；也是使用最广的开源设计系统之一。
- **核心版本**：Material 3（Material You），支持动态取色、个性化主题、自适应布局。
- **字体**：
  - 西文：Roboto。
  - 中文/日文/韩文：Noto Sans CJK 系列（中文常用 Noto Sans SC）。
  - “思源黑体”与 Noto Sans CJK 同源，但不要把“思源黑体”写成 Material 唯一指定字体。
- **代码实现**：
  - Android：Jetpack Compose。
  - 跨平台：Flutter。
  - Web：Material Web（Web Components）。
  - React 的 MUI 是第三方实现，不是 Google 官方。
- **适用场景**：Android 应用、跨平台产品、Web 应用、偏 Material 风格的桌面端。
- **注意**：不要把 Material 3 硬套到 Windows 原生界面；Windows 桌面优先 Fluent。

### 2.3 Apple Human Interface Guidelines

- **出品方**：苹果。
- **定位**：Apple 全生态官方设计规范，覆盖 macOS、iOS、iPadOS、watchOS、tvOS、visionOS。
- **核心特征**：清晰层级、直接操作、平台一致性、材质（vibrancy / blur）、流畅动效。
- **字体**：
  - 西文/数字：SF Pro 系列。
  - 中文：PingFang SC（苹方）。
  - 等宽：SF Mono。
- **适用场景**：Apple 生态原生应用。
- **注意**：macOS 应用不要套 Fluent；iOS/macOS 的“原生感”来自 HIG + 系统控件，不是换一套颜色。

### 2.4 Linux 桌面（补充）

- **GNOME HIG**：GNOME 桌面官方规范。
- **KDE HIG**：KDE 桌面官方规范。
- Linux 没有 Windows 那样的单一“事实标准”；如果产品要上 Linux，先确定桌面环境，再选 GNOME 或 KDE 规范，不要默认 Fluent。

---

## 3. 通用开源设计系统（Web / 企业级）

### 3.1 Ant Design

- **出品方**：蚂蚁集团。
- **定位**：企业级产品设计系统，国内 B 端 Web 最常用之一。
- **核心特征**：组件覆盖全、成熟稳定、中文生态完善、有可访问性规范。
- **字体**：系统字体栈，不打包字体；默认包含 `-apple-system`、`BlinkMacSystemFont`、`Segoe UI`、`Roboto`、`Noto Sans` 等，中文由系统字体接管。
- **代码实现**：Ant Design（React 官方）、Ant Design Vue（社区）、Ant Design Mobile（官方移动端）。
- **适用场景**：中后台管理系统、企业级 SaaS、复杂工具类 Web。
- **注意**：它是 Web 设计体系，不是 Windows 原生桌面视觉；不要硬套到原生软件。

### 3.2 Arco Design

- **出品方**：字节跳动。
- **定位**：企业级设计系统，React / Vue 双栈，视觉更轻盈。
- **核心特征**：主题配置灵活、组件覆盖全面、开发体验友好。
- **字体**：以系统字体栈为主；官方规范写 Nunito / Byte Number，代码默认可能为 Inter + 系统中文字体，存在版本差异；不要写成固定 HarmonyOS Sans。
- **代码实现**：Arco Design React / Vue。
- **适用场景**：中后台系统、工具类 Web、C 端 Web。
- **注意**：和 Semi Design 同属字节系，但定位不同；Arco 更偏企业级中后台，Semi 更偏抖音业务与 AI/D2C。

### 3.3 Element Plus

- **出品方**：起源于饿了么前端团队，现由 Element Plus 团队维护。
- **定位**：Vue 3 生态最常用的组件体系之一；Element UI 是 Vue 2 版本。
- **核心特征**：轻量易上手、组件实用、Vue 开发者友好。
- **字体**：默认系统字体栈。
- **代码实现**：Element Plus（Vue 3）、Element UI（Vue 2）。
- **适用场景**：中小型后台系统、快速搭建的 Web 工具。
- **注意**：它是组件库/设计体系，不是完整跨平台设计系统；复杂国际化产品要另补设计规范。

### 3.4 Carbon Design System

- **出品方**：IBM。
- **定位**：企业级开源设计系统，React / Web Components 官方支持。
- **核心特征**：严谨商务、可访问性标准高、国际化支持完善。
- **字体**：IBM Plex 开源字体家族（Sans / Mono / Serif）。
- **适用场景**：大型企业系统、国际化 To B 产品。
- **注意**：Carbon 的视觉品牌感很强，不适合直接套到消费级产品；优先学它的 token、无障碍和治理方式。

### 3.5 补充名单（按领域，不必全学）

| 体系 | 出品方 | 适用领域 | 备注 |
|---|---|---|---|
| Adobe Spectrum | Adobe | 创意工具、企业级 Web | 可访问性与设计令牌做得很细 |
| Shopify Polaris | Shopify | 电商后台、商家工具 | 电商运营场景的成熟范式 |
| GitHub Primer | GitHub | 开发者工具、代码平台 | 偏信息密度与工程效率 |
| Atlassian Design System | Atlassian | 协作、项目管理、B 端 | Jira / Confluence 同源 |
| Salesforce Lightning | Salesforce | CRM、企业 SaaS | 企业级组件与模式很全 |
| GOV.UK Design System | 英国政府 | 公共服务、政务 | 无障碍与内容设计的标杆 |
| Semi Design | 字节跳动 / 抖音 | 中后台 React、AI 产品 | 重视 A11y、D2C、设计令牌 |
| TDesign | 腾讯 | 多框架、多端企业级 | Vue / React / 小程序 / Flutter 等 |

---

## 4. 横向标准：无论选哪套都要遵守

### 4.1 可访问性

- 基线：**WCAG 2.2 AA**。
- 桌面软件同样要检查：键盘可操作、焦点可见、对比度、语义标签、200% 缩放、减少动态、高对比度模式。
- 不要只看“看起来好看”；可访问性是设计系统的一部分，不是附加项。

### 4.2 设计令牌

- 把颜色、字体、字号、行高、间距、圆角、阴影、动画、控件高度写成一份 token 源文件。
- 推荐使用 **DTCG（Design Tokens Community Group）** 格式：JSON、厂商中立、可生成 CSS / Rust / Swift / Kotlin 等多端产物。它是 W3C 社区组规范，不在 W3C 标准轨道上，但 2025.10 已发布首个稳定版本，适合生产使用。
- 原则：**代码里不写死 `14px`、`#fff`、`8px`；只引用 token 名称。**
- 一份 token 源，生成多端；不要让 CSS 和 Rust 各维护一份。

### 4.3 字体

- 一个 UI 字体家族，按字号取光学尺寸；一个等宽家族；一个图标家族。
- Windows：`Segoe UI Variable`（Small ≤12 / Text 13–18 / Display ≥20）→ `Segoe UI`（Win10）→ `Microsoft YaHei UI`（中文）→ `sans-serif`。
- 等宽：`Cascadia Mono` → `Consolas`。
- 图标：`Segoe Fluent Icons` → `Segoe MDL2 Assets`（系统字形）；应用内 SVG 用 `Fluent UI System Icons`。
- 不打包系统字体；不把“微软雅黑 / 宋体”当成第二套设计字体。系统字体只在本机渲染，跨平台分发或商用前仍要确认字体许可。
- 字号梯度（Windows / Fluent 2）：
  - Caption：12 / 16
  - Body：14 / 20
  - Body Strong：14 / 20 / 600
  - Subtitle：20 / 28 / 600
  - Title：28 / 36 / 600
- 通用正文不要低于 14px；说明文字不要低于 12px；微软 Windows 指南给出的通用最小值是 **14px / 600** 或 **12px / 400**，更小的文字在部分语言会难读。12px / 600 只用于短标签或单行辅助信息，不用于长正文。

### 4.4 图标与符号

- 一套图标家族，统一描边/填充风格；不要混 emoji、Unicode 字符、彩色位图。
- 应用图标、托盘图标、安装包图标使用同一个 `.ico` 的多尺寸版本。
- 系统字形用字体图标；应用内自定义图标用 SVG；不要用字体图标画品牌 Logo。

### 4.5 动效

- 常用时长：110–180ms（菜单/弹窗），180–250ms（页面/卡片）。
- 常用缓动：ease-out；避免弹跳过多。
- 尊重 `prefers-reduced-motion` / 系统“减少动画”设置。

---

## 5. Windows 桌面技术栈选型

| 技术栈 | 推荐设计系统 | 说明 |
|---|---|---|
| WinUI 3 / Windows App SDK | Fluent 2 | 官方原生控件，观感一致性最高，首选 |
| WPF（.NET 9+） | Fluent 主题 + Fluent tokens | 官方 Fluent 主题覆盖基础控件；复杂控件需自建或第三方 |
| WinForms（.NET 9+） | 有限支持 + 自建/第三方 | 不是完整 Fluent 2；.NET 9 仅实验性深色模式，不要宣称“原生完整支持” |
| WebView2（React） | Fluent UI React v9 | 官方 Fluent 2 Web 实现 |
| WebView2（Vue / Svelte / 原生） | Fluent UI Web Components + tokens | 框架无关，样式走 CSS 变量 |
| Tauri / Electron | Windows：Fluent 2；Android：Material 3；Apple：HIG | 壳不是设计系统；UI 仍由前端框架决定，按平台切换，不要一个皮肤套所有 |
| Qt Widgets / Qt Quick | Fusion 中性风格；Fluent 需自绘/第三方 | Fusion 是跨平台中性风格，不是 Win11 原生 Fluent；Material 适合跨平台统一 |

---

## 6. 针对 Barline / 我的 Windows 工具：硬规则

1. **平台基准**：Windows 11 桌面统一 Fluent 2；不混 Material / Ant Design 的视觉。
2. **技术路线**：能 WinUI 3 就 WinUI 3；自绘 D2D / WebView2 也可以，但必须复用 Fluent tokens。
3. **字体**：只用一个 UI 家族 `Segoe UI Variable`；按字号取 Small / Text / Display；Win10 回退 `Segoe UI`；中文回退 `Microsoft YaHei UI`；不打包字体。
4. **等宽**：`Cascadia Mono` → `Consolas`；只用于路径、进程名、快捷键键帽。
5. **图标**：系统字形 `Segoe Fluent Icons` → `Segoe MDL2 Assets`；应用内 SVG 用 `Fluent UI System Icons`；禁止 emoji / 字符图标 / 彩色位图。
6. **字号**：正文 14/20；说明 12/16；页标题 20/28/600；组标题 14/20/600；任务栏小组件标题 14、歌手 12、歌词 12（歌词不得大于歌手）。
7. **字重**：只保留 400 / 600；不要 500、650 这类中间档。
8. **颜色/间距/圆角**：全部走 token；间距只用 4 的倍数；卡片圆角 12；控件圆角 8。
9. **可访问性**：浅/深色、键盘、焦点、高对比度、150% / 200% 缩放、减少动态都要过。
10. **不堆兜底**：平台兼容回退只保留必要的一级；不要为了“保险”叠三四层字体/图标/逻辑回退。

---

## 7. 给 AI 的固定指令（可直接复制）

```text
你是我的 Windows 11 桌面软件 UI 设计师/工程师。默认遵循 Fluent 2 + Windows 11 设计指南，不要混搭其他设计系统的视觉。

1. 先判断平台：Windows 桌面默认 Fluent 2；Android 默认 Material 3；Apple 默认 HIG；企业 Web 先选一套（Ant Design / Arco / Element Plus / Carbon 等），不要同时套多套。
2. Windows 技术栈：WinUI 3 首选；WPF 只算“官方 Fluent 主题 + 基础控件”；WinForms 不是完整 Fluent；自绘 D2D / WebView2 必须复用 Fluent tokens。
3. 字体：Windows 只用 Segoe UI Variable（≤12 Small / 13–18 Text / ≥20 Display）→ Segoe UI（Win10）→ Microsoft YaHei UI（中文）→ sans-serif。不要加微软雅黑/宋体，不打包系统字体。
4. 等宽：Cascadia Mono → Consolas，只用于路径、进程名、快捷键键帽。
5. 图标：系统字形用 Segoe Fluent Icons → Segoe MDL2 Assets；应用内 SVG 用 Fluent UI System Icons；禁止 emoji、Unicode 字符图标、彩色位图。
6. 字号：正文 14/20；说明 12/16；页标题 20/28/600；组标题 14/20/600；字重只用 400/600。
7. 颜色、间距、圆角、阴影、动画全部走 design tokens；代码里不写死颜色和 px。
8. 每个界面必须检查：浅色/深色、键盘、焦点、高对比度、150%/200% 缩放、长文本省略、减少动态。
9. 不堆多层兜底；平台兼容只保留必要的一级回退。
10. 交付前给验收步骤，并说明哪些地方是平台限制、哪些是设计选择。
```

---

## 8. 验收清单

- [ ] 全软件只有一个 UI 字体家族、一个等宽家族、一个图标家族。
- [ ] 没有 emoji / Unicode 字符图标 / 彩色位图当图标。
- [ ] 字体、颜色、间距、圆角、控件高度都来自 token，没有硬编码。
- [ ] 浅色/深色都检查过，文字对比度达标。
- [ ] 键盘可完成主要操作，焦点可见，Tab 顺序合理。
- [ ] 150% / 200% 缩放下不重叠、不裁切。
- [ ] 长文本有省略/换行策略，不撑破布局。
- [ ] 高对比度模式、减少动态设置下可用。
- [ ] 应用图标 / 托盘 / 安装包使用同一套 `.ico`。
- [ ] 没有混用两套设计系统的组件或视觉语言。
- [ ] 文档写清平台基准、token 来源、例外与理由。

---

## 9. 参考来源

### 微软 / Fluent

- Fluent 2 Typography：https://fluent2.microsoft.design/typography
- Fluent 2 Color：https://fluent2.microsoft.design/color/
- Fluent 2 Iconography：https://fluent2.microsoft.design/iconography
- Fluent 2 Develop（平台与实现）：https://fluent2.microsoft.design/get-started/develop
- Fluent 2 Design（Figma / tokens）：https://fluent2.microsoft.design/get-started/design
- Windows Typography：https://learn.microsoft.com/zh-cn/windows/apps/design/signature-experiences/typography
- Windows Iconography：https://learn.microsoft.com/zh-cn/windows/apps/design/iconography/
- WPF .NET 9 Fluent 主题：https://learn.microsoft.com/zh-cn/dotnet/desktop/wpf/whats-new/net90
- .NET 9 WinForms 更新：https://learn.microsoft.com/zh-cn/dotnet/desktop/winforms/whats-new/

### 其他设计系统

- Material Design 3：https://m3.material.io/get-started
- Apple Human Interface Guidelines：https://developer.apple.com/cn/design/human-interface-guidelines/
- Ant Design Font：https://ant-design.antgroup.com/docs/spec/font
- Arco Design 样式指南：https://arco.design/docs/spec/style-guideline
- Element Plus Design：https://element-plus.org/en-US/guide/design.html
- Carbon Design System：https://www.carbondesignsystem.com/
- Semi Design：https://semi.design/
- TDesign：https://tdesign.tencent.com/

### 标准

- WCAG 2.2 Quick Reference：https://www.w3.org/WAI/WCAG22/quickref/
- Design Tokens Community Group：https://www.designtokens.org/faq/
