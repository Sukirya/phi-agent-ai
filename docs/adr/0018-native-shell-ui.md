# 0018. 桌面与 Android 主界面采用 Native Shell（NSH）

- 状态：已接受，迁移待验证
- 日期：2026-12-13
- 决策者：项目维护者
- 部分取代 [ADR-0003](0003-rust-core-typescript-shell.md) 中桌面与 Android 外壳绑定 Tauri + Solid 的决定。共享 Rust 内核、命令与事件流契约、插件语言选择继续有效。

## 背景

长会话中，用户会在模型持续输出时翻阅历史、选择文本、输入中文。现有外壳已做列表虚拟化、增量解析和消息复用。我们希望进一步降低交互延迟和内存占用，同时保留桌面与 Android 共享界面的能力。目前没有同负载实测数据能量化更换外壳的收益。

## 决定

桌面与 Android 共享会话视图、状态和交互规则，平台分别适配窗口、输入、文件选择和生命周期。保留 Markdown 和 LaTeX。Inline UI 与 HTML Sandbox 由插件独立重写，主界面只负责扩展点和缺少渲染器时的降级显示。

### 技术映射

- **已定**　桌面与 Android 的目标框架为 Longbridge 的 [Native Shell（NSH）](https://github.com/longbridge/nsh)。
- **推荐**　先用纯 Rust 实现聊天原型，验证共享组件和平台适配。TSX、各平台渲染后端与具体依赖版本留到原型验证时评估。

## 取舍

NSH 在同一框架中提供移动端适配、[动态列表](https://nsh.dev/docs/lists.md)和[流式 Markdown 与公式](https://nsh.dev/elements/text-view.md)，减少需要自行集成的部分。代价是重写依赖 DOM 和 CSS 的视图，并分别验证各平台的文字排版、输入法和滚动行为。

继续使用现有外壳的改动最少。评估原生方案时，GPUI 的 Android 集成、Rune 的底层依赖维护、CPUI 和 Slint 的富文本适配都需要额外投入。此次优先选择能用同一套组件验证桌面和 Android 聊天体验的方案。

## 后果

按[迁移与验收计划](../60-frontend/nsh-migration.md)逐平台评估切换。现有客户端继续交付并提供性能基线。若实测收益不足、中文输入或公式显示退化，保留对应平台的现有客户端并复审选型。外壳依赖不得进入共享内核或无头入口。
