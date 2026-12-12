# 软件设计系统选型指南

> 定位：跨项目、跨平台的**选型与落地指南**，不是某一套设计系统的规范手册。可复制到任何项目，也可作为团队共享文档；项目只写自己的差异。
> 原则：本文只负责“选哪套、怎么接、去哪里查”；具体字体、颜色、组件、尺寸、图标与版本要求，一律以对应设计系统的**最新官方文件**为准。
> 最后核对：2026-12-12（仅表示本文的选型信息与链接核对时间，不代表各设计系统的版本）。

**怎么用**：创作者看第 2–3 节做选型，再用第 9 节入口查官方细则；AI 助手也按同样顺序工作，不要从本文抄具体值。

---

## 1. 这份文件解决什么问题

它帮助产品、设计、开发和 UI 评审做三件事：

1. 根据平台和产品类型，选一套合适的设计系统。
2. 用正确的方式接入项目，不混搭、不复制过期规范。
3. 知道去哪个官方入口查最新细则。

它**不**解决：

- 具体字号、行高、颜色值、圆角、间距、控件高度；
- 某一版组件的 API、属性、状态；
- 各设计系统的版本差异与迁移步骤。

这些内容会随官方版本变化，本文不复制。需要时直接查第 9 节的官方入口。

---

## 2. 先选平台，再选系统

| 平台 / 场景 | 建议基准 | 说明 |
|---|---|---|
| Windows 桌面 | **Fluent 2** | Windows 11 原生观感的首选；具体实现与控件以微软官方为准 |
| Android | **Material 3** | Android 官方方向；Compose / Flutter / Material Web 等实现按官方文档 |
| Apple 平台 | **Human Interface Guidelines** | macOS、iOS、iPadOS 等 Apple 平台的基准 |
| 企业 Web / 中后台 | **Ant Design、Arco Design、Element Plus、Carbon 选一套** | 按技术栈、团队经验、组件覆盖和维护状态选，不按“看起来好看”选 |
| Linux 桌面 | **GNOME HIG 或 KDE HIG** | 先确定目标桌面环境，再选对应规范 |
| 跨平台产品 | **共享品牌与 tokens，平台各自使用原生组件** | 不要用一套皮肤硬套所有平台 |

选择时的基本规则：

- **平台原生优先**：能跟系统观感一致，就不要为了“统一”牺牲平台习惯。
- **一个产品通常一套主视觉语言**：组件库可以换实现；子品牌或子产品需要明确边界，不要在同一界面混搭。
- **跨平台不等于视觉完全一致**：品牌色、字体气质、间距节奏可以共享；导航、窗口装饰、控件、手势要跟平台走。
- **设计系统是底线，不是创作上限**：品牌表达、插画、动效、内容风格仍由创作者决定，只要不破坏一致性和可用性。
- **不要从本文抄具体值**：本文不保存字号、色值、圆角等会过期的细节。

---

## 3. 选型决策流程

按顺序问自己：

1. **是不是单一平台原生应用？**
   - 是：直接用该平台官方设计系统。
   - 否：进入第 2 步。

2. **是不是跨平台产品？**
   - 是：确定“共享层”和“平台层”。共享品牌色、字体气质、间距节奏、内容语气；平台层用各自原生组件与交互。
   - 否：进入第 3 步。

3. **是不是 Web / 企业后台？**
   - 是：从 Ant Design、Arco Design、Element Plus、Carbon 中选一套，重点看组件覆盖、可访问性、主题能力、团队熟悉度和维护状态。
   - 否：进入第 4 步。

4. **是不是品牌表达很强的消费级产品？**
   - 是：可以自建视觉语言，但建议基于一套成熟系统做扩展，不要从零发明所有控件。
   - 否：优先成熟系统，减少自建成本。

5. **记录选择**：把“选了什么、为什么、官方入口、核对日期、例外”写进项目设计记录（见第 6 节）。

选型时重点看这几项，不必逐条打分，但不要只看视觉截图：

- 平台一致性与原生感；
- 组件覆盖是否够用；
- 主题、设计令牌、深浅色能力；
- 可访问性支持；
- 维护状态、社区与文档质量；
- 许可证是否适合产品分发方式；
- 团队是否熟悉，迁移成本是否可接受。

---

## 4. 各设计系统的定位

### 4.1 平台官方体系

**Microsoft Fluent 2**

- 微软的跨平台设计系统，Windows 11 原生方向以 WinUI 3 / Windows App SDK 为主。
- Web 侧有 Fluent UI React、Fluent UI Web Components 等实现。
- 适合 Windows 桌面、微软生态工具、WebView2 页面。
- 具体字体、图标、材质、控件与实现支持，以微软官方文档为准。

**Google Material 3**

- Google 的开源设计系统，Android 官方方向。
- 常见实现包括 Jetpack Compose、Flutter、Material Web。
- React 的 MUI 是第三方实现，不是 Google 官方；选它时按第三方库的文档和版本管理。
- 具体组件、主题、动态取色与可访问性要求，以 Material 官方为准。

**Apple Human Interface Guidelines**

- Apple 全生态的官方设计规范，覆盖 macOS、iOS、iPadOS 等。
- 适合 Apple 原生应用；具体控件、字体、图标、材质与交互以 Apple 官方为准。
- macOS / iOS 不要套 Fluent 或 Material 的视觉语言。

**Linux 桌面**

- GNOME HIG、KDE HIG 分别对应两大桌面环境。
- Linux 没有 Windows 那样的单一事实标准；先确定桌面环境，再选规范。

### 4.2 通用开源体系

**Ant Design**

- 蚂蚁集团出品，企业级 Web / 中后台常用。
- React 生态完整；Ant Design Vue 为社区维护。
- 适合复杂表单、表格、权限、审批、数据密集的后台产品。
- 具体设计规范、组件行为与主题能力，以 Ant Design 官方为准。

**Arco Design**

- 字节跳动出品，企业级 Web，React / Vue 双栈。
- 视觉更轻盈，适合中后台、工具类和部分 C 端 Web。
- 具体字体、主题、组件规范以 Arco 官方为准。

**Element Plus**

- 起源于饿了么前端团队，现由 Element Plus 团队维护。
- Vue 3 生态常用组件体系；Element UI 对应 Vue 2。
- 适合中小型后台和快速搭建的 Web 工具。
- 具体规范与组件 API 以 Element Plus 官方为准。

**Carbon Design System**

- IBM 出品，企业级开源设计系统，React / Web Components 官方支持。
- 可访问性、设计令牌和国际化有较完整的体系，适合大型企业系统、国际化 To B 产品；视觉品牌感较强，套用前先评估是否匹配产品气质。

### 4.3 其他可参考

Adobe Spectrum、Shopify Polaris、GitHub Primer、Atlassian Design System、Salesforce Lightning Design System、GOV.UK Design System、Semi Design、TDesign。

这些体系各有领域优势，是否采用按项目需求判断，不要求全部了解。

---

## 5. 技术栈与实现注意事项

| 技术栈 | 建议 |
|---|---|
| WinUI 3 / Windows App SDK | Windows 原生 Fluent 2 的首选实现；具体控件与版本能力查微软官方 |
| WPF / WinForms | 可以接入 Fluent 风格，但支持程度随 .NET 版本变化；不要假设“和 WinUI 3 完全一样”，以官方文档为准 |
| WebView2 | Web 侧优先 Fluent UI React 或 Fluent UI Web Components；样式通过 tokens 接入 |
| Tauri / Electron | 壳不是设计系统；UI 仍由前端框架决定，按目标平台切换视觉与交互 |
| Qt Widgets / Qt Quick | Fusion 是跨平台中性风格；要做 Windows 11 Fluent 观感通常需要自绘或第三方风格 |
| React / Vue Web | 从 Ant Design、Arco、Element Plus、Carbon 中选一套；不要在同一页面混两套组件 |
| Android | Material 3 + Jetpack Compose 为官方方向；Flutter 也可用 Material 3 |
| Apple | HIG + SwiftUI / UIKit 为官方方向 |
| Flutter | 可用 Material 3 或自定义主题；上 Windows 时按 Fluent 的观感做适配，而不是直接套 Android 视觉 |

实现层只记住一句话：**框架负责能力，设计系统负责语言；两者都不要用本文代替官方文档。**

---

## 6. 项目落地记录

每个项目只需要一份轻量记录，不必复制整份设计系统规范。

建议在项目根目录建 `PROJECT-DESIGN.md`：

```text
# 项目设计记录

- 平台：
- 技术栈：
- 选用的设计系统：
- 官方入口：
- 核对日期 / 版本：
- 品牌色与品牌字体（如有）：
- 与设计系统默认值的差异：
- 例外与理由：
- 负责人：
```

记录规则：

1. **一个产品选一套主设计系统**；需要扩展时，写清扩展范围和理由。
2. **记录官方入口和核对日期**，方便下次确认是否过期。
3. **差异建议写理由**，方便后来的人知道为什么没跟系统默认值。
4. **不要复制官方规范全文**；项目记录只写“选了什么、改了什么、为什么”。
5. **官方更新后，以官方为准**；项目记录只负责说明当前项目跟到哪一版。

---

## 7. 设计系统通常包含什么

选型时可以用这张清单判断一套系统是否完整，但具体内容仍以官方为准：

- **设计原则**：产品气质、取舍标准。
- **基础规范**：颜色、字体、图标、间距、圆角、阴影、材质。
- **组件**：按钮、输入、菜单、表格、对话框、导航等。
- **交互模式**：表单、反馈、加载、空状态、错误、动效。
- **设计令牌**：颜色、字号、间距、圆角、动效等可复用变量。
- **可访问性**：键盘、焦点、对比度、缩放、减少动态、语义。
- **内容规范**：文案语气、术语、错误信息写法。
- **治理方式**：版本、维护者、贡献流程、废弃策略。

一套系统不必一次全部具备，但选型时至少确认：组件覆盖、主题能力、可访问性、维护状态、许可证、团队是否用得动。

---

## 8. 更新与维护

- 本文是**选型指南**，不是规范镜像；不保证与各设计系统的最新版本同步。
- 设计系统官方更新后，项目应直接跟随官方，不需要等本文更新。
- 建议每 6–12 个月检查一次本文的链接与选型结论；发现官方入口变更、系统停止维护或出现更合适的替代方案时再改。
- 本文列出的系统是**当前可选集合，不是终身推荐**；官方停止维护、生态明显衰退或出现更合适的替代时，应重新选型。
- 不要把本文里的任何具体值复制进代码；代码里的值应来自项目 tokens 或官方规范。
- 如果本文与官方文档冲突，**以官方文档为准**。

---

## 9. 官方入口

### 平台官方

- Fluent 2：https://fluent2.microsoft.design/
- Windows 应用设计：https://learn.microsoft.com/windows/apps/design/
- Material 3：https://m3.material.io/
- Apple Human Interface Guidelines：https://developer.apple.com/design/human-interface-guidelines/
- GNOME HIG：https://developer.gnome.org/hig/
- KDE HIG：https://develop.kde.org/hig/

### 通用开源

- Ant Design：https://ant.design/
- Arco Design：https://arco.design/
- Element Plus：https://element-plus.org/
- Carbon Design System：https://carbondesignsystem.com/
- Adobe Spectrum：https://spectrum.adobe.com/
- Shopify Polaris：https://polaris.shopify.com/
- GitHub Primer：https://primer.style/
- Atlassian Design System：https://atlassian.design/
- Salesforce Lightning：https://www.lightningdesignsystem.com/
- GOV.UK Design System：https://design-system.service.gov.uk/
- Semi Design：https://semi.design/
- TDesign：https://tdesign.tencent.com/

### 通用标准

- WCAG 2.2：https://www.w3.org/TR/WCAG22/
- Design Tokens Community Group：https://www.designtokens.org/

---

## 10. 常见误区

- **把组件库当设计系统**：组件只是代码层，设计系统还包括原则、规范、交互、令牌、可访问性和治理。
- **在同一产品混多套视觉语言**：会让用户觉得“拼装”，也会增加维护成本。
- **把本文当规范手册**：本文只负责选型；具体值查官方。
- **为了跨平台一致，牺牲平台习惯**：用户更在意“像这个平台的应用”，而不是“所有平台长得一样”。
- **复制过期规范**：设计系统会更新，项目应跟官方版本，不要从旧文档抄值。
- **只做浅色主题或只做鼠标操作**：可访问性和主题适配应在选型时就确认，而不是最后补。

---

## 11. 维护记录

- 2026-12-12：初版，定位为跨项目设计系统选型指南；具体规范交由各设计系统官方文档维护。
