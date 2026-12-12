# 设计系统与 AI 软件设计执行规范

> 版本：1.1
> 更新：2026-12-12
> 性质：跨项目基线，不绑定任何具体产品、公司或技术栈。
> 用法：AI 首次读取先看第 0 节；时间紧时只看 0.4 的压缩指令。项目差异写到项目自己的 `PROJECT-DESIGN.md`，不要修改本文件。

**如果只记住一句话：先定平台，选一套设计系统，所有视觉走 tokens，所有界面过可访问性，项目差异单独记录。**

---

## 0. AI 执行摘要（先读这一节）

### 0.1 七步工作流

AI 设计任何软件界面，都按这个顺序走，不要一上来就画控件。读到本文件时，先执行 0.1–0.4，再按需查后面章节；不要把第 2–3 节当成菜单从头到尾选一遍。

1. **定平台**：Windows、Web、Android、Apple、Linux，还是跨平台。
2. **定技术栈**：WinUI 3、WPF、WinForms、WebView2、Tauri/Electron、Qt、React/Vue、Compose、SwiftUI 等。
3. **选一套设计系统**：一个项目只选一套视觉语言，不混搭。
4. **建立 tokens**：颜色、字体、字号、行高、间距、圆角、阴影、动效、控件高度。
5. **列组件与状态**：默认、悬停、按下、焦点、禁用、选中、错误、加载、空状态。
6. **做可访问性**：键盘、焦点、对比度、缩放、减少动态、高对比度、语义。
7. **输出验收步骤**：说明平台限制、设计选择、例外与理由。

### 0.2 平台默认决策树

| 平台 | 默认设计系统 | UI 字体 | 中文回退 | 等宽 | 图标 |
|---|---|---|---|---|---|
| Windows 桌面 | **Fluent 2** | Segoe UI Variable | Microsoft YaHei UI | Cascadia Mono → Consolas | Segoe Fluent Icons；应用内 SVG 用 Fluent UI System Icons |
| Android | **Material 3** | Roboto | Noto Sans SC | Roboto Mono | Material Symbols |
| Apple | **Human Interface Guidelines** | SF Pro | PingFang SC | SF Mono | SF Symbols |
| Web / 企业后台 | **Ant Design / Arco / Element Plus / Carbon 选一套，或自建 tokens + 组件** | 该体系默认系统字体栈 | 系统中文字体 | 该体系默认等宽 | 该体系图标库 |
| Linux 桌面 | **GNOME HIG 或 KDE HIG** | 桌面环境默认字体 | 系统中文字体 | 桌面环境默认等宽 | 桌面环境图标 |
| 跨平台 | **共享 tokens，平台各自原生组件** | 按平台切换 | 按平台切换 | 按平台切换 | 按平台切换 |

规则：

- **平台不明**：只问一个问题“目标平台是什么”；无法询问时，按当前运行环境推断。
- **跨平台不是一套皮肤套所有平台**：品牌色、间距、字号可以共享；导航、控件、窗口装饰、手势必须跟平台走。
- **不要混搭**：Windows 原生界面不套 Material / Ant Design 的视觉；macOS 不套 Fluent；Android 不套 HIG。
- **设计系统只选一套**：组件库可以换实现，视觉语言不能换。
- **用户明确要求其他风格时**：按用户要求执行，但在契约里写明例外与理由；不要在同一界面混两套视觉。

### 0.3 AI 必须输出的设计契约

每次做界面，先给这张表，再画图/写代码：

```text
平台：
技术栈：
设计系统：
字体：
图标：
核心 tokens：
组件清单：
关键状态：
可访问性检查：
验收步骤：
例外与理由：
```

没有这张表，就等于没有设计决策，只是在堆控件。新项目、新界面、新组件必须先给；小改动的文字/颜色修正可以简化为“变更点 + 影响面”。

交付物最低要求：页面/窗口结构、组件清单、关键状态、token 表、可访问性检查、验收步骤。只给一张效果图不算交付。

### 0.4 压缩系统指令（可直接放入 AI 系统提示）

```text
你是软件 UI 设计系统工程师。默认按以下顺序工作：定平台 → 定技术栈 → 选一套设计系统 → 建 tokens → 列组件与状态 → 做可访问性 → 给验收步骤。

平台默认：
- Windows 桌面：Fluent 2。WinUI 3 首选；WPF 只算“官方 Fluent 主题 + 基础控件”；WinForms 不是完整 Fluent；WebView2 / 自绘必须复用 Fluent tokens。
- Android：Material 3，Jetpack Compose / Flutter。
- Apple：HIG，SwiftUI / UIKit。
- 企业 Web：Ant Design / Arco / Element Plus / Carbon 选一套，不混搭。
- 跨平台：共享 tokens，平台各自原生组件。

硬规则：
1. 一个项目只用一个 UI 字体家族、一个等宽家族、一个图标家族。
2. Windows 字体：Segoe UI Variable（≤12 Small / 13–18 Text / ≥20 Display）→ Segoe UI（Win10）→ Microsoft YaHei UI（中文）→ sans-serif。不要加微软雅黑/宋体，不打包系统字体。
3. 图标：系统字形用 Segoe Fluent Icons → Segoe MDL2 Assets；应用内 SVG 用 Fluent UI System Icons；禁止 emoji、Unicode 字符图标、彩色位图。
4. 字号（Windows/Fluent）：正文 14/20；说明 12/16；页标题 20/28/600；组标题 14/20/600；字重只用 400/600。其他平台用各自 type ramp。
5. 颜色、间距、圆角、阴影、动画全部走 design tokens；代码里不写死颜色和 px。
6. 每个界面必须检查：浅色/深色、键盘、焦点、高对比度、150%/200% 缩放、长文本省略、减少动态。
7. 不堆多层兜底；平台兼容只保留必要的一级回退。
8. 交付前给验收步骤，并说明哪些是平台限制、哪些是设计选择。
```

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

### 2.1 Microsoft Fluent 2（Windows 桌面首选，不用于 macOS / Linux 原生）

- **出品方**：微软。
- **定位**：微软跨平台设计系统，覆盖 Windows、Web、iOS、Android；Windows 11 原生方向对应 WinUI 3。
- **版本脉络**：
  - 早期 Fluent（常被民间称作 Fluent 1）：亚克力、Reveal Highlight、深度、动效。
  - **Fluent 2（当前主流）**：更简洁的层级、统一圆角、更强可访问性；Windows 11 侧重点包括 Mica 材质。
- **字体**：
  - Windows：`Segoe UI Variable`（可变字体，按字号取光学尺寸）。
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

### 2.4 Linux 桌面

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

### 3.5 其他常用体系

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
- 点击目标：桌面不小于 32×32；触屏不小于 44×44。

### 4.2 设计令牌

- 把颜色、字体、字号、行高、间距、圆角、阴影、动画、控件高度写成一份 token 源文件。
- 推荐使用 **DTCG（Design Tokens Community Group）** 格式：JSON、厂商中立、可生成 CSS / Rust / Swift / Kotlin 等多端产物。它是 W3C 社区组规范，不在 W3C 标准轨道上，但 2025.10 已发布首个稳定版本，适合生产使用。
- 原则：**代码里不写死 `14px`、`#fff`、`8px`；只引用 token 名称。**
- 一份 token 源，生成多端；不要让 CSS 和 Rust 各维护一份。

默认 token 命名参考（以下偏向 Windows 桌面；Android、Apple、Web 按各自规范调整；值可按项目品牌覆盖）：

```text
color.bg.canvas
color.bg.surface
color.text.primary
color.text.secondary
color.text.disabled
color.accent
color.border
color.focus
color.danger

font.family.ui
font.family.mono
font.size.caption
font.size.body
font.size.subtitle
font.size.title
font.weight.regular
font.weight.semibold

space.1 = 4
space.2 = 8
space.3 = 12
space.4 = 16
space.6 = 24
space.8 = 32

radius.control = 8
radius.card = 12
control.height = 32 / 40
motion.fast = 120ms
motion.normal = 200ms
```

### 4.3 字体

以下为 Windows / Fluent 的字体规则；Android、Apple、Web 按第 0.2 节的平台表切换，不要把 Windows 字体栈套到其他平台。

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
- 不要用 `Segoe UI Symbol` 当 UI 图标字体；它是旧版符号字体，不是 Fluent 图标体系。

### 4.5 动效

- 常用时长：110–180ms（菜单/弹窗），180–250ms（页面/卡片）。
- 常用缓动：ease-out；避免弹跳过多。
- 尊重 `prefers-reduced-motion` / 系统“减少动画”设置。

### 4.6 主题与缩放

- 至少支持浅色、深色；Windows 还要检查高对比度主题。
- 支持 150% / 200% 缩放；布局用弹性布局，不要写死像素宽度。
- 文字用 token 字号，不要用图片代替文字。

---

## 5. 技术栈选型

| 技术栈 | 推荐设计系统 | 说明 |
|---|---|---|
| WinUI 3 / Windows App SDK | Fluent 2 | 官方原生控件，观感一致性最高，Windows 首选 |
| WPF（.NET 9+） | Fluent 主题 + Fluent tokens | 官方 Fluent 主题覆盖基础控件；复杂控件需自建或第三方 |
| WinForms（.NET 9+） | 有限支持 + 自建/第三方 | 不是完整 Fluent 2；.NET 9 仅实验性深色模式，不要宣称“原生完整支持” |
| WebView2（React） | Fluent UI React v9 | 官方 Fluent 2 Web 实现 |
| WebView2（Vue / Svelte / 原生） | Fluent UI Web Components + tokens | 框架无关，样式走 CSS 变量 |
| Tauri / Electron | Windows：Fluent 2；Android：Material 3；Apple：HIG | 壳不是设计系统；UI 仍由前端框架决定，按平台切换，不要一个皮肤套所有 |
| Qt Widgets / Qt Quick | Fusion 中性风格；Fluent 需自绘/第三方 | Fusion 是跨平台中性风格，不是 Win11 原生 Fluent；Material 适合跨平台统一 |
| React / Vue Web | Ant Design / Arco / Element Plus / Carbon 选一套 | 企业后台优先；不要在同一页面混两套组件 |
| Android | Material 3 + Jetpack Compose | 官方方向 |
| Apple | HIG + SwiftUI / UIKit | 官方方向 |
| Flutter | Material 3（或项目自定义主题） | 跨平台一致性好；上 Windows 仍需按 Fluent 调整观感 |

---

## 6. 项目落地：全局基线 + 项目覆盖

本文件是**全局基线**，不写任何具体产品的品牌色、组件尺寸和业务规则。每个项目只写自己的差异，避免复制整份规范。

### 6.1 项目覆盖文件模板

在项目根目录建 `PROJECT-DESIGN.md`：

```text
# 项目设计覆盖

- 基线版本：设计系统与 AI 软件设计执行规范 v1.1
- 平台：
- 技术栈：
- 设计系统：
- 品牌主色：
- 品牌辅助色：
- UI 字体：
- 等宽字体：
- 图标库：
- 组件库：
- 核心 tokens 文件：
- 与基线的差异：
- 例外与理由：
- 验收人：
```

### 6.2 覆盖规则

1. **能不改就不改**：项目优先继承基线，只写真正不同的地方。
2. **改必须记录**：每个差异写清“为什么”，不要默默改。
3. **品牌色可以变，结构不能乱**：颜色、圆角、间距可以按品牌调整；字体家族数量、图标体系、可访问性底线不能降。
4. **项目不复制整份基线**：复制会让版本漂移；用“基线版本 + 差异”的方式引用。
5. **基线升级要回归**：基线升版后，项目按差异表逐项检查，不自动全量覆盖。

### 6.3 版本与治理

- 本文件用语义化版本：`主版本.次版本.修订号`。破坏性规则变更升主版本，新增规则/体系升次版本，澄清与修正升修订号。
- 项目覆盖文件记录所依赖的基线版本。
- 每次设计评审只看三件事：是否符合基线、差异是否有理由、验收是否可复现。

---

## 7. 验收清单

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
- [ ] 桌面点击目标不小于 32×32；触屏不小于 44×44。
- [ ] 文档写清平台基准、token 来源、例外与理由。
- [ ] 项目覆盖文件记录了基线版本与差异。

---

## 8. 常见错误（校对结论）

| # | 常见说法 | 问题 | 正确做法 |
|---|---|---|---|
| 1 | “Fluent 是 Windows 全平台官方设计系统” | Fluent 2 是微软跨平台设计系统，不只 Windows | Fluent 2 覆盖 Windows、Web、iOS、Android；Windows 原生实现是 WinUI 3 |
| 2 | “Fluent 1（初代）” | 微软没有正式把旧版命名为 Fluent 1 | 写“早期 Fluent（常被民间称作 Fluent 1）” |
| 3 | Fluent 字体栈加“微软雅黑 → 宋体” | 会把一个 UI 字体家族变成多套字体 | 只保留 Segoe UI Variable → Segoe UI → Microsoft YaHei UI → sans-serif |
| 4 | “Fluent 图标就是 Segoe Fluent Icons” | 只说了一半 | 系统字形用 Segoe Fluent Icons；应用内 SVG 用 Fluent UI System Icons |
| 5 | “WinUI 3、WPF、WinForms 都原生支持 Fluent” | 三者支持程度不同 | WinUI 3 完整；WPF 是官方 Fluent 主题 + 基础控件；WinForms 有限 |
| 6 | “MUI 是 Material 3 官方实现” | MUI 是第三方 React 组件库 | 官方实现看 Jetpack Compose、Flutter、Material Web |
| 7 | Ant Design 默认字体“苹方 → 微软雅黑 → 宋体” | 不是官方字体栈 | 默认是系统字体栈，中文由系统字体接管 |
| 8 | Arco 标准字体“固定 HarmonyOS Sans” | 官方规范与代码默认存在版本差异 | 官方规范 Nunito / Byte Number；代码可能 Inter + 系统中文字体 |
| 9 | Element Plus 是“阿里官方持续维护” | 归属不准确 | 起源于饿了么前端团队，现由 Element Plus 团队维护 |
| 10 | Qt Fusion“更接近桌面原生观感” | Fusion 是跨平台中性风格 | 要 Win11 Fluent 观感需自绘或第三方风格 |
| 11 | “Material 全球使用最广 / Ant Design 国内第一 / Element Plus 使用率最高” | 排名主观、不可验证 | 改成“使用最广的开源设计系统之一”“国内 B 端常见选择之一” |
| 12 | Apple HIG 标准字体只有 SF Pro | 漏了中文与等宽 | 西文 SF Pro、中文 PingFang SC、等宽 SF Mono |
| 13 | “仅调用系统字体完全符合授权要求” | 太绝对 | 不打包系统字体通常不涉及再分发，但商用/跨平台分发仍需确认许可 |
| 14 | “组件库就是设计系统” | 混淆代码层与体系 | 设计系统 = 原则 + 规范 + 交互 + 组件 + tokens + 可访问性 + 治理 |
| 15 | “多套字体/图标回退更保险” | 会让软件臃肿、风格漂移 | 平台兼容只保留必要的一级回退 |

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
- Adobe Spectrum：https://spectrum.adobe.com/
- Shopify Polaris：https://polaris.shopify.com/
- GitHub Primer：https://primer.style/
- Atlassian Design System：https://atlassian.design/
- Salesforce Lightning：https://www.lightningdesignsystem.com/
- GOV.UK Design System：https://design-system.service.gov.uk/
- Semi Design：https://semi.design/
- TDesign：https://tdesign.tencent.com/

### 标准

- WCAG 2.2 Quick Reference：https://www.w3.org/WAI/WCAG22/quickref/
- Design Tokens Community Group：https://www.designtokens.org/faq/
