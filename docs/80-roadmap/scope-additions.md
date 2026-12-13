# 范围增补记录

> 状态：🌿 · 最后更新：2026-12-13
> 上游：原始设计文档集（2026-11-08 版，`00-overview/` 至 `80-roadmap/` 与 `adr/`）
> 用途：记录**原设计文档里没有、后续实现阶段新增**的能力。设计文档描述目标，本文件记录两者之间的增量；被移除的增补也保留，不抹掉历史。

---

## 0. 判定口径

- 只记录「原本没有的」：原始设计文档未描述的界面、协议、命令或产品能力。
- 实现细节（目录、函数、依赖）只在解释增补时点到为止，不写成实现说明。
- 每条记录：是什么、为什么加、落在哪里、当前状态、对文档的影响。
- 新增增补时先在本文件 §1 加一行，再在 §2 加一节；如果某块内容大到值得独立成篇，另起 `docs/` 新文件并在 `docs/README.md` 登记。

---

## 1. 增补一览

| # | 增补 | 类型 | 状态 | 主要位置 |
|---|---|---|---|---|
| 1 | Intelligent UI | 界面 | **已移除**（先被工作台视图取代，现为内联 HTML 界面块） | 残留代码已删除 |
| 2 | 工作台视图（Workbench view） | 界面 + 协议 | **已移除**（被内联 HTML 界面块取代） | 残留代码已删除 |
| 3 | Provider 管理面 | 设置 / CLI | 已实现（后端、CLI、桌面设置页） | `provider_store.rs`、`model_catalog.rs`、`src/scenes/settings/ProvidersSection.tsx` |
| 4 | 多语言（i18n） | 基础设施 | 已实现（含桌面切换入口；前端 2026-12-06 重做为稳定键双语目录，见 #34） | `phi-i18n`、`src/i18n/` |
| 5 | 离线演示模型 | 模型 | **已移除**（2026-11-15，被真实 Provider 与测试夹具取代） | 无（测试用进程内脚本化 HTTP provider） |
| 6 | 无头 CLI | 外壳 | 已实现 | `phi-headless` |
| 7 | 文档增补规则 | 流程 | 已生效 | `AGENT.md` 第 6 条、本文件 |
| 8 | 视觉设计规格 v1 | 界面 | 已实现 | `docs/design/SPEC.md`、`src/App.css` |
| 9 | 记忆 MVP 的落地增量 | 运行时 + 界面 | 已实现（工具、设置页、CLI、golden 集） | `phi-plugins/src/memory/`、`phi-adapters/src/memory_sqlite.rs`、`src/scenes/settings/MemorySection.tsx` |
| 10 | 移除 Run 级预算硬上限 | 运行时 + 界面 | 已移除（保留用量计量与取消） | `loop_plugin.rs`、`src/components/Runbar.tsx` |
| 11 | 模型目录改为可替换数据 | 模型 | 已实现（维护当前模型家族） | `src-tauri/assets/model-catalog.json`、`model_catalog.rs` |
| 12 | 只记 token，不再计价 | 运行时 + 界面 | 已实现（移除全部价格字段） | `phi-contracts`、`model_gateway.rs`、`src/components/Runbar.tsx` |
| 13 | 工具参数损坏与截断的单轮恢复 | 运行时 | 已实现（含无头回归测试） | `model_protocol.rs`、`loop_plugin.rs` |
| 14 | 供应商接入向导 | 设置 / 协议 | 已实现（两步、预览模型、手动勾选） | `src/scenes/settings/ProviderEditor.tsx`、`preview_models` 命令 |
| 15 | 平台原生标题栏与移动端适配 | 界面 | 已实现（Windows/Linux/macOS/Android） | `src/components/Titlebar.tsx`、`src/App.css`、`gen/android/` |
| 16 | 聊天体验重构 | 界面 | 已实现（模型选择、toast、Markdown、流式交接） | `src/components/`、`src/toast.ts` |
| 17 | 内联 HTML 界面块 | 界面 + 提示词 + 状态 | 已实现（取代工作台视图） | `src/components/RichHtml.tsx`、`uiExpression.ts`、`InlineChart.tsx`、`assets/inline-ui-system-prompt.txt` |
| 18 | 动效与字体策略调整 | 界面 / 设计系统 | 已实现（2026-11-22） | `design/SPEC.md`、`src/App.css`、`src/index.tsx`、字体打包 |
| 19 | Matter 事项（取代隐式 Task） | 领域 | 设计中（未实现） | `adr/0012`、`40-runtime/multi-agent.md` §2 |
| 20 | Lead-Sidekick 线程化委派 | 运行时 + 界面 | 后端已实现（桌面 UI 待接） | `adr/0013`、`40-runtime/multi-agent.md` |
| 21 | 文本辅助模型角色（标题/记忆整理） | 模型 + 运行时 + 界面 | 已实现（后端、CLI、桌面设置页） | `adr/0014`、`40-runtime/auxiliary-models.md` |
| 22 | 结构化审批风险等级 | 安全 + 界面 | 已实现（2026-11-22） | `src-tauri/crates/phi-contracts`、`src/status.ts` |
| 23 | 决策模型（Jev 类型化判断） | 模型 + 运行时 + 安全 | 已实现（后端、CLI、桌面设置页） | `adr/0015`、`40-runtime/decision-model.md` |
| 24 | 生图独立配置（用户选模型） | 模型 + 界面 | 已实现（后端、CLI、桌面设置页；见 ADR-0016 / 0017） | `adr/0016`、`adr/0017`、`40-runtime/auxiliary-models.md` §6 |
| 25 | 思考强度扩展（xhigh / max） | 模型 + 界面 | 已实现（2026-11-22） | `phi-contracts`、`model_protocol.rs`、`ModelPicker.tsx` |
| 26 | Janus 风格界面对齐 | 界面 | 已实现（2026-11-22） | `src/components/`、`src/styles/app/` |
| 27 | 上下文占用面板 | 运行时 + 界面 | 已实现（2026-11-22） | `ContextUsageView`、`src/components/ContextMeter.tsx`、`session.rs` |
| 28 | 审批白名单与安全命令自动放行 | 安全 + 运行时 | 已实现（2026-11-22） | `policy.rs`、`tools.rs`、`context.rs` |
| 29 | Agent 文件产物（artifact） | 运行时 + 界面 | 已实现（2026-11-28） | `phi-contracts/src/artifacts.rs`、`phi-plugins/src/artifact.rs`、`tools.rs`、`src/components/ArtifactCard.tsx`、`src/scenes/chat/ArtifactView.tsx` |
| 30 | 设置基础体验补全 | 界面 + 偏好 | 已实现（2026-11-29） | `src/core/settings/`、`src/app/env.ts`、`src/app/prefs.ts`、`src/scenes/settings/`、`phi-adapters/src/config.rs`、`phi-node/src/node.rs` |
| 31 | 梦整理（离线记忆巩固）与上下文压缩 | 运行时 + 记忆 | 已实现（后端、headless、测试；2026-11-29） | `phi-plugins/src/memory/dream.rs`、`phi-plugins/src/loop_plugin/compaction.rs`、`phi-contracts/src/auxiliary.rs`、`phi-node/src/node.rs` |
| 32 | 前端状态清理与独立 UI 交付 | 界面 + 工程 | 已实现（2026-12-06；两轮：UI v2 重写 + 死代码清理） | `70-quality/frontend-cleanup-2026-12-06.md`、`70-quality/frontend-review-2026-12-06.md` |
| 33 | Attach v1：服务端节点与设备附加 | 分布式 + 协议 | 已实现（后端、headless、集成测试；2026-12-06） | `phi-attach`、`50-distributed/attach-protocol.md` |
| 34 | 前端 i18n 稳定键与类型化双语目录 | 工程 + 界面 | 已实现（2026-12-06；取代「英文原文即 key」） | `src/i18n/`、`70-quality/frontend-cleanup-2026-12-06.md` §1.4 |
| 35 | 审批完全访问模式 | 安全 + 运行时 + 界面 | 已实现（2026-12-06） | `phi-contracts/src/services.rs`、`phi-plugins/src/loop_plugin/tool_pipeline.rs`、`phi-adapters/src/config.rs`、`phi-node/src/node.rs`、`src/scenes/settings/GeneralSection.tsx` |
| 36 | 桌面与 Android 外壳迁移 | 界面 | 选型已定，迁移待验证 | [ADR-0018](../adr/0018-native-shell-ui.md)、[验收计划](../60-frontend/nsh-migration.md) |
| 37 | 插件系统 v1 与 Inline UI 插件化 | 扩展机制 + 运行时 + 界面 | 已实现（2026-12-13） | [plugin-system.md](../30-extension/plugin-system.md)、[plugin-development.md](../30-extension/plugin-development.md)、[ADR-0020](../adr/0020-plugin-package-and-sidecar-abi.md)、[ADR-0021](../adr/0021-connectors-authorization.md)、`phi-plugins/src/plugin_system/` |
| 39 | Native GPUI desktop shell | Desktop UI | Static implementation pass; runtime and visual parity pending | [GPUI migration](../60-frontend/gpui-migration.md), `src-gpui/` |
| 40 | WebSearch / WebFetch 网页访问 | 运行时 + 工具 + 网络 | 后端、headless、Tauri 命令已实现；桌面设置页待接 | [web-access.md](../40-runtime/web-access.md)、`phi-plugins/src/web/` |

---

## 2. 逐条记录

### 2.1 Intelligent UI（已移除）

- **是什么**：让模型以 OpenUI 程序作答，桌面端用一个 React 岛屿渲染交互界面；对话消息之外多出一块模型生成的 UI。
- **为什么加**：探索「不只是聊天窗口」的交互方式。
- **为什么移除**：产品定位不是聊天应用；React 岛屿与 Solid 原生外壳的技术选择冲突；模型生成的 UI 代码带来额外的安全与依赖负担。用户明确要求彻底重做，而不是打补丁。
- **移除范围**：`src/OpenUIBlock.tsx`、`src/openui.d.ts`、`scripts/generate-openui-prompt.mjs`、`src-tauri/assets/openui-chat-system-prompt.txt` 全部删除；`package.json` / `bun.lock` 中的 OpenUI 与 React 依赖清零。
- **替代方案**：工作台视图（§2.2）。
- **文档影响**：README 中的 Intelligent UI 章节删除；`AGENT.md` 的对应章节改写为 Workbench view。
- **保留这条记录的原因**：它是一次真实发生的范围变更，后续设计不应无意中走回「模型生成 UI 代码」的老路。

### 2.2 工作台视图（Workbench view）

- **是什么**：主界面改为任务/工作台为中心。Agent 通过 `ui_update` 工具提交一棵声明式视图树，桌面外壳用 Solid 组件注册表渲染在对话旁边；按钮和表单只能把一条消息发回同一会话，或打开 http(s) 链接。
- **与原始设计的区别**：原始文档（ADR-0006 / ADR-0007、`30-extension/plugin-system.md`）里的声明式视图树是给**插件 UI**（D 档）用的；这里扩展为**Agent 驱动的主任务界面**，并补齐了版本化协议与严格校验。
- **新增内容**：
  - 视图树协议 v1：`phi-contracts/src/ui.rs`；节点种类白名单、属性校验、深度/节点数/字节上限、动作白名单。
  - `ui_update` 内置工具（仅 workbench 模式暴露），视图作为 `UiViewUpdated` 事件入库并投影回会话。
  - 按 Run 记录的 workbench 模式开关，以及只在该模式下追加的系统提示词（`assets/workbench-system-prompt.txt`）。
  - Solid 组件注册表（`src/workbench/`），未知组件降级为占位提示，永不执行模型生成的代码。
  - 桌面布局：会话与工作台并排，窄屏自动堆叠。
- **文档影响**：README 新增「A workbench, not a chat window」；`AGENT.md` 新增 Workbench view 章节；原始文档的插件视图树章节不变（两者共存，用途不同）。
- **2026-11-20 移除**：用户要求不再保留独立工作台，界面直接输出到正文流，并用 HTML 表达而不是固定的视图树语法。视图树协议（`phi-contracts/src/ui.rs`）、`ui_update` 工具、`RunView.workbenchMode`、`SessionView.uiView`、运行级 workbench 开关与 `src/workbench/` 全部删除；替代方案见 §2.17。`DomainEvent::UiViewUpdated` 仅保留为反序列化占位，让旧日志可以回放，投影会忽略其中的视图。

### 2.3 Provider 管理面

- **原始设计已有什么**：Provider / ModelSpec 抽象、每 Provider 独立密钥、密钥应走 OS Keychain 或等效加密（`40-runtime/model-gateway.md`）。
- **新增了什么**：
  - 多 Provider 档案的持久化（`providers.json`）：新增、更新、删除、切换当前 Provider。
  - 连接测试与模型列表拉取；自定义 headers、认证模式、定价和模型列表。
  - 凭据引用：`env:NAME`、`literal:VALUE`、`keychain:NAME`；读接口只返回脱敏提示。
  - 桌面命令（`api.rs`）与无头 CLI（`providers list/show/add/update/remove/use/test/models`）两套管理入口。
- **当前状态**：后端、无头 CLI 与桌面设置页（新增/编辑/删除、启用、测试连接、拉取模型、模型角色与自定义请求头）均已接通。
- **与设计约束的偏差**：`keychain:` 适配器尚未实现，使用时会如实报错；`literal:` 会把密钥写入本地档案，属于开发期方案，不是最终形态。
- **2026-11-15 增补**：供应商下的模型从纯字符串升级为结构化 `ModelSpec`（显示名、描述、标签、上下文窗口、输出上限、单价、温度、启用状态、来源）。`model_catalog.rs` 按模型名自动填充这些元数据（可手动覆盖），价格作为保守默认值参与当时的预算预留（该预算机制已于 2026-11-15 移除，见 §2.10）；模型描述与标签为后续模型路由 / 多 Agent 选择提供数据基础。旧 `providers.json` 中的字符串模型继续兼容读取。

### 2.4 多语言（i18n）

- **原始设计**：未提及界面语言。
- **新增内容**：English 语句作为消息 id，中文只存在于翻译目录；Rust 侧 `phi-i18n`（`t` / `t_args`），前端侧 `src/i18n.ts`；无头模式支持 `--lang`；桌面 UI 从 bootstrap 读取语言。（2026-12-06 前端改为稳定键 + 类型化双语目录，Rust 仍用英文 id；见增补 #34。）
- **当前状态**：现有界面文案均有中英对照；桌面设置 → 通用提供语言切换，切换后节点与所有外壳同步。
- **约束**：源码、注释、标识符为英文；中文只能出现在翻译目录。

### 2.5 离线演示模型（已移除）

- **原始设计**：本地模型列入路线图，但未描述没有 Provider 时的体验。
- **是什么**：内置 mock 模型；未配置任何 Provider 时，它可以跑通模型调用、工具执行与审批流程，并产出示例工作台视图（含 `demo write` / `demo shell` 触发词）。
- **为什么加**：让「无 Key 也能离线体验」成为 README 承诺的一部分，同时保证无头测试不依赖网络。
- **为什么移除**（2026-11-15）：产品此时已有完整的真实 Provider 管理面（多协议、凭据、模型目录）。用固定的演示输出冒充模型结果，会让「未配置 Provider」这一状态对用户不可见，也违背「诚实」原则；测试依赖产品内的 mock 分支，等于没有验证真实协议路径。
- **移除范围**：`model_gateway.rs` 的 `mock_invoke` / `mock_workbench_view`、`ModelStatus` 的 `mock` 标识、mock 专用 i18n 文案与触发词全部删除。未配置 Provider 时，运行如实失败并提示到设置中添加。
- **替代方案**：真实 Provider（Anthropic Messages / OpenAI Chat / OpenAI Responses）；离线场景由本地 OpenAI 兼容运行时承担。无头测试改用测试进程内的脚本化 Anthropic HTTP provider，走真实请求/响应与流式解析路径。
- **文档影响**：README（中英）删除「内置演示模型」承诺；`AGENT.md` 无头示例注明需要 Provider；桌面空状态与设置页文案改为提示添加 Provider。

### 2.6 无头 CLI

- **原始设计**：有 headless 外壳/服务端节点的概念（`10-architecture/module-map.md`、`80-roadmap/evolution.md`），但没有具体命令面。
- **新增内容**：`run`、`sessions`、`status`、`approve`、`cancel`、`bootstrap`、`providers` 等命令；明确的退出码；stdout 上的 JSONL 事件流；跨进程控制文件；数据目录独占锁；只读命令不加锁。
- **为什么加**：作为参考外壳，保证每个共享能力都能脱离桌面 UI 被验证（`AGENT.md` 硬规则）。

### 2.7 文档增补规则

- **新增于**：2026-11-14。
- **内容**：凡是在原始设计之外新增的能力，都必须记录进 `docs/`；默认写入本文件，内容较大时另起新文件并在 `docs/README.md` 登记。README 与 `AGENT.md` 只保留指针，不堆放清单。
- **为什么加**：避免「代码里已经有的东西，文档里查不到」，也避免每次补充都往 README/AGENT.md 里堆。

### 2.8 视觉设计规格 v1

- **是什么**：桌面界面的唯一视觉权威（`docs/design/SPEC.md`）：design tokens、字体与数字排版、间距/圆角/阴影、三栏布局、风险分级审批、runbar 用量条（原为预算条，2026-11-15 改为步数/token/耗时读数，随后不再计价）、workbench 组件与动效语言。
- **新增于**：2026-11-14。
- **落地内容**：
  - 自绘无边框标题栏（窗口控制、拖拽区、节点状态 pill、设置入口）。
  - 风险分级的审批卡（low 单行 / medium 卡片 / high 危险边 + 红色倒计时 + 本次批准约束说明）。
  - 常驻 runbar：步数、token、时间三条读数（早期版本曾为预算 meter，2026-11-15 移除）。
  - 工作台视图新增 `steps` 节点（计划/步骤 stepper），与 `ui_update` 协议 v1 同步；`workbench-system-prompt.txt` 已记录该 kind。
  - 字体本地打包：Figtree、Noto Sans SC、Cascadia Code 经 npm 依赖随构建产物一起分发，不访问 CDN。
  - 设置独立成页：模型供应商管理（完整 model-gateway 面）、工作区与界面语言。
  - 工作台改为 Agent 决定是否使用，输入框不再提供用户开关。
- **与原始设计的区别**：原始文档只定义了多端外壳与工作台协议，没有视觉规格；本规格补齐「长什么样、怎么动」。
- **当前状态**：浅色主题已实现；深色 token 表、品牌 logo 正式图形仍为待办。

### 2.9 记忆 MVP 的落地增量

- **原始设计已有什么**：`20-domain/domain-model.md` §7 与 `40-runtime/context-and-memory.md` 已经定义了 MemoryRecord/Episode、准入、双时间、失效不删、版本链、`forget` 跨存储删除、写入侧脱敏、作用域与可见性分离、操作契约与 golden 集目标。
- **新增于**：2026-11-15（M3）。
- **新增了什么**：
  - **Agent 记忆工具**：`memory_search` 与 `memory_write`。设计只描述了「循环结束时把候选交给 `memory.add`」；MVP 不做额外的 LLM 抽取调用，而是让模型显式写入（来源信任固定为 `model`，同样过准入）。写入参数作为对话/工具记录的一部分存在于会话日志中，与普通对话内容同一保留边界。
  - **记忆设置页**（设置 → 记忆）：搜索、手动添加（user/project 作用域）、查看来源/信任/置信度/状态、永久删除。
  - **无头 CLI**：`memory list/search/show/add/invalidate/correct/supersede/forget/stats`，读命令不加锁，写命令走单写者。
  - **存储与检索实现**：SQLite 事实表 + 自建倒排索引 + BM25；分词器确定性处理拉丁词与中文二元组；Agent 作用域绑定项目、Run 作用域绑定运行。
  - **审计与删除边界**：会话日志只记录不含内容的 `Memory*` 元数据事件；`forget` 删除事实、索引与 Episode，审计事件只保留作用域、计数与原因。
  - **Golden 集**：56 条种子事实、64 条查询（含中英文、作用域隔离、时效与密钥脱敏用例），CI 以非阻塞基线方式运行，见 `phi-plugins/tests/memory_golden.rs`。
- **当前状态**：M3 范围内的 SQLite 事实表、BM25、准入、forget/脱敏与 golden 集均已接通；桌面与无头共用同一 `Node`。
- **与设计约束的偏差 / 待办**：
  - 检索目前只有 BM25 一路，向量通道与 RRF 融合留到下一阶段（设计允许「先无向量」）；跨语言查询因此只能命中同语言事实。
  - 记忆库为本地明文 SQLite；加密仍按 `module-map.md` 的推荐作为后续项。
  - 反思/整理（Reflection）未实现（触发条件与预算见设计 §12 待定）。
  - `forget` 覆盖记忆子系统完整链路；会话对话历史属于另一保留边界，不因记忆删除而改写。
  - 记忆内容随上下文发给已配置的模型供应商，暂未单独接入 `EgressGrant`（与普通对话内容的现状一致）。
- **文档影响**：`README`（中英）新增「可以检查的记忆」章节与路线图条目；`AGENT.md` 新增 Memory 章节；`docs/40-runtime/context-and-memory.md` 的目标设计不变。

---

### 2.10 移除 Run 级预算硬上限

- **原始设计**：`40-runtime/agent-loop.md` §3、`70-quality/quality-attributes.md` QAS-6 与 `20-domain/domain-model.md` 把步数/成本/墙钟三重硬上限写成发行基线的不变量，模型网关在调用前预留、调用后结算。
- **为什么移除**（2026-11-15）：默认 20 步 / $0.50 / 600 秒会中止正常任务——一次 Rust 冷编译或完整测试就可能超过 10 分钟；成本预留用字符/字节估算 token，英文场景高估约 4 倍，$0.50 往往几次调用就耗尽；失败调用也按整笔预留结算，一次限流即可触发中止。普通用户关心的是模型能否完成任务，而不是被默认阈值截断。
- **移除内容**：`RunLimits` 与 per-run 上限、`Bootstrap/RunStatus/RunView/RunScheduled` 的 max 字段、`BudgetReserved/BudgetSettled/BudgetExceeded` 事件、`Ledger` 预留/结算、`ModelPort::estimate_cost`、CLI 的 `--max-steps/--max-cost/--max-wall`、Runbar 的三条 meter 与 Composer 的预算提示。
- **保留内容**：每次调用的 `max_output_tokens`；`shell_exec` 的单命令 timeout；审批自身的 `PHI_APPROVAL_TIMEOUT_SECS`；用户取消；`ModelCallReturned` 的 token 记录，Runbar 改为「步数 / token / 耗时」读数（成本记录随后在 §2.12 移除）。
- **运行终止条件**：模型不再调用工具；连续三次被输出上限截断；用户取消；模型请求失败且不可重试。
- **设计记录**：预留/结算与三重上限的设计文本保留在 `agent-loop.md`、`model-gateway.md`、`quality-attributes.md`，标注为历史/可选目标态；如果未来重新引入，必须是显式 opt-in，而不是默认闸门。
- **文档影响**：README（中英）、SECURITY、AGENT.md 的 Runtime loop 一节、`design/SPEC.md` 的 Runbar 规范同步更新。

### 2.11 模型目录改为可替换数据

- **原状**：`model_catalog.rs` 内置一份按模型名匹配的名称/描述/标签/上下文/价格表，设置页 presets 也硬编码了模型 id。
- **为什么改**（2026-11-15）：这些条目已经过时，继续自动填充会误导用户；用户将提供最新的模型清单。
- **当前实现**：目录数据移到 `src-tauri/assets/model-catalog.json`，编译进二进制。目录只维护**当前**模型家族（GPT-6、Claude 5.x / Fable、GLM-5.x、DeepSeek-V4、Kimi-K3、Gemini 4）；未知模型保持 manual spec，只填 id；provider 的模型列表拉取仍是实时来源。匹配用家族 `patterns` 加变体 `requires`，`display` + `anchor` 从 id 解析版本，因此未记录的小版本（如 `gpt-6.5-luna`）显示为 `GPT-6.5 Luna`，Fable 5 / 5.1 / 5.2 共用一条记录。当前模型都支持思考强度，不再维护 `reasoning` 标记与旧模型推断列表。`scale` 为 1–5 的模型规模（Fable / Astra / Carbon 为 5）；目录没有通用回退条目，未记录的变体按 manual spec 处理。规模用于限制子代理调用比自己更大的模型。厂商发布新模型时同步更新本文件。
- **数据字段**：`patterns`（任一命中的大小写不敏感子串，匹配时去掉 vendor 前缀）、`requires`（必须同时命中的变体标记）、`name`（版本解析失败时的回退显示名）、`display`（`{version}` 模板）、`anchor`（版本数字起点）、`description`、`tags`、`contextWindow`、`maxOutputTokens`、`scale`（1–5，缺省 3；`pricing` 已在 §2.12 移除）。
- **文档影响**：`40-runtime/model-gateway.md` 增加目录数据说明；`scope-additions` 记录本变更。

### 2.12 只记 token，不再计价

- **原状**：Provider、`ModelSpec`、模型目录与 Runbar 都有每百万 token 价格；每次调用按价格快照计算 `cost_usd`，写入 `ModelCallReturned`、`RunView` 与 Runbar。
- **为什么改**（2026-11-15）：价格随供应商、缓存与促销频繁变化，内置价格容易过时并误导用户；用户明确要求「去掉定价，只记 token」。token 用量是客观事实，价格不是。
- **移除内容**：`Pricing` 类型及所有 `pricing` / `clearPricing` 字段、`Protocol::default_pricing`、网关的 `compute_cost`、`ModelResponse.cost_usd`、`RunStatus/RunView/ModelCallReturned.cost_usd`、无头 CLI 的 `--pricing-*` 参数与成本输出、设置页全部价格输入、模型目录的 `pricing` 字段。
- **保留内容**：输入/输出 token、缓存读取/写入 token、`estimated_usage`；Runbar 显示输入/输出 token。旧日志里的 `costUsd` 字段在反序列化时被忽略，历史会话仍可打开。
- **当前状态**：桌面与无头共用同一契约；无头 `run` 汇总输出 `tokens_in` / `tokens_out`。
- **文档影响**：README（中英）、SECURITY、AGENT.md、`40-runtime/model-gateway.md`、`70-quality/*`、`design/SPEC.md` 的 Runbar 规范同步更新。

### 2.13 工具参数损坏与截断的单轮恢复

- **原状**：模型流式返回的工具参数只要不是合法 JSON，整个模型响应解析失败，运行终止，已流式输出的助手文本也不会落盘；`length`/`max_tokens` 截断同样立即终止整轮。
- **为什么改**（2026-11-15）：真实模型会偶发输出损坏的 JSON 或被输出上限截断；一次工具参数解析失败不应吞掉已有输出，更不应结束整个会话。用户明确报告「工具参数不是合法 JSON」导致输出被吞。
- **当前实现**：
  - 参数解析永不使整个响应失败：先直接解析，失败后剥离 Markdown 代码围栏并提取最外层平衡的 `{...}`/`[...]`，仍失败则记录 `InvalidToolCall { id, name, rawArguments, error }`，工具块保留（`input` 为空对象）以维持协议历史有效。
  - 循环对非法调用不执行工具，写入带工具名、解析错误与截断原文的成对 `tool_result` 错误，模型可重新发起；同时发 `ToolInvokeFailed` 审计事件。同一运行累计 5 次非法参数后以明确错误终止，避免模型无限重试。
  - 模型调用失败并重试时，被放弃那次的流式文本会从界面移除，避免与重试输出重复；最终失败仍保留已生成的文本。
  - 截断恢复：截断的工具调用不执行，回写成对错误；纯文本截断通过一条**仅注入上下文、不写入会话**的续写指令继续生成。最多恢复 3 次，之后以指明输出上限的错误终止。
  - 模型调用最终失败但已流式输出文本时，把该部分文本作为助手消息持久化，避免输出被吞。
- **测试**：`phi-headless/tests/headless.rs` 覆盖非法参数不执行且恢复、截断工具调用、纯文本续写不出现为人类消息、恢复次数上限；`model_protocol.rs` 覆盖三协议解析与围栏恢复。
- **文档影响**：`AGENT.md` Runtime loop、`40-runtime/model-gateway.md` §6、`40-runtime/agent-loop.md` 的终止条件。

### 2.14 供应商接入向导

- **原状**：新建供应商先展示五张预设卡片；表单同时要求协议/认证/供应商默认值/模型角色/价格；拉取模型会立刻把所有模型写盘，用户无法先选择。
- **为什么改**（2026-11-15）：预设卡片与实际字段重复，价格与默认值过时，模型角色对普通用户是噪音；用户要求先填写连接信息，再自动拉取并手动勾选模型。
- **当前实现**：
  - 删除 `src/settings/presets.ts`、模型角色、供应商默认值与全部价格输入。
  - 两步向导：第一步名称、备注（单行）、官网、API Key、请求地址、请求格式（OpenAI Chat 默认）；认证由协议与密钥推导（空密钥 = 无认证，否则 Anthropic 用 x-api-key、OpenAI 用 Bearer），不再单独选择。
  - 第二步自动调用新增的 `preview_models`（只预览、不落盘），展示全部模型、大小写不敏感的去重与目录映射结果（`Mapped` / `Defaults`），支持搜索、全选/全不选、手动补充；只保存用户勾选的模型，主模型取第一个勾选项；不再有「启用哪个模型」的开关。
  - 编辑页保留连接字段、模型列表与「高级」折叠区（自定义请求头、清除密钥）；未完成的草稿在取消/切换时删除，避免残留。
- **当前状态**：后端新增 `preview_models` Tauri 命令；`fetch_models` 保留给 CLI/兼容用途（仍会落盘）。
- **文档影响**：README（中英）「自带模型」、`40-runtime/model-gateway.md` §5.1。

### 2.15 平台原生标题栏与移动端适配

- **原状**：所有平台都渲染 macOS 红绿灯；窗口最小宽度 760；没有移动端断点、安全区或抽屉侧栏；Android 主题是 DayNight，状态栏图标在浅色界面上不可读。
- **为什么改**（2026-11-15）：项目以 Windows 与 Android 优先，标题栏与交互必须符合平台预期；用户报告「没有移动端适配」。
- **当前实现**：
  - `Bootstrap.platform` 暴露宿主平台。Windows/Linux 使用右侧标准最小化/最大化/关闭按钮（46×32 命中区、关闭红色悬停）；macOS 保留左侧红绿灯；Android/iOS 使用无窗口控件的应用栏（抽屉按钮、标题、设置）。
  - 响应式：≤900px 侧栏变为带遮罩的抽屉，会话选择/新建后自动关闭，Esc 关闭；设置页导航在窄屏变为横向标签；输入区、Workbench、审批卡与工具栏重排；触摸设备命中区 ≥40px；`viewport-fit=cover` 与 `env(safe-area-inset-*)` 覆盖刘海/手势区域。
  - Android：edge-to-edge 透明状态栏/导航栏、强制浅色图标、`adjustResize` 避免键盘遮挡输入框；主题固定为浅色（v1 无深色模式）。
- **文档影响**：README 快速开始/体验描述；`design/SPEC.md` 的标题栏与响应式规范。

### 2.16 聊天体验重构

- **原状**：输入框没有模型选择；错误以卡片堆叠在消息流顶部；助手回复是纯文本；流式文本在 `done`/终止事件后被定时清空，而持久消息尚未刷新，造成闪烁/空白；工具失败只显示通用「工具错误」；Runbar 显示价格。
- **为什么改**（2026-11-15）：用户要求模型选择器、悬浮思考强度子菜单、Markdown 渲染、通知而不是卡片堆叠，并报告输出完成时空白闪烁、工具失败看不出是哪一个。
- **当前实现**：
  - Composer 左下角模型选择器：列出当前供应商启用的模型；桌面悬浮模型弹出思考强度子菜单（off/low/medium/high），触摸设备内联展开；选择按供应商写入 localStorage；发送时携带 `model` 与 `thinking`。当前模型都支持思考强度，因此不再维护「是否支持推理」标记，子菜单对所有模型可用。
  - 通知：`src/toast.ts` + `Toasts.tsx`，按消息去重、最多 4 条、6 秒自动消失；全局错误走 toast，表单错误留在原地，运行失败只保留一条可展开、可复制的紧凑提示。
  - Markdown：安全 JSX 渲染（标题、段落、列表、引用、表格、链接、行内代码、代码块与复制按钮），从不注入 HTML；流式输出同样渲染。
  - 流式交接：`done` 不再清空文本；仅在刷新后的持久助手消息与流式文本匹配时一次性交接，终止后 2 秒兜底刷新；无法匹配时保留文本并标记「Stopped」，不再出现空白。
  - 工具错误：从配对的 `tool_use` 解析工具名，显示「Tool failed: <name>」、可展开正文与复制按钮。
  - Runbar：步数 / token（输入↑ 输出↓）/ 耗时，不再显示成本。
- **文档影响**：README（中英）、`design/SPEC.md`、`AGENT.md`。

### 2.17 内联 HTML 界面块（HTML + 状态/表达式）

- **原状**：Agent 通过 `ui_update` 把声明式视图树写到对话旁的工作台面板；用户要求去掉工作台，界面直接出现在回复正文里。
- **参考**：本地参考项目 `references/open-intelligent-ui`（Open Intelligent UI，基于 OpenUI Lang；https://github.com/thesysdev/open-intelligent-ui）展示了足够强的目标：模型编排组件、输入绑定状态、页面内计算、图表/表单/动作。它本身是一门新语言，模型驾驭成本高；本实现保留它的**能力模型**（组件词汇、状态、表达式、动作），但把表面语言换成模型最熟悉的 HTML。
- **当前实现**：
  - 每次运行的模型调用都追加 `src-tauri/assets/inline-ui-system-prompt.txt`：引导模型在回复中用围栏代码块（语言标记 `html`）写 HTML，并只在需要时叠加 `data-ui-*` 与 `{{ }}`；没有按消息或按运行的用户开关。顶层裸 HTML 块（任意完整标签，空行结束）也进入同一个渲染器，避免 `<span>` 一类行内标签漏成源码。
  - 状态：`<script type="application/json" data-ui-state>` 数据岛，`JSON.parse` 读取，永不执行；每次渲染按块源码缓存，刷新会话时保留用户在块内的选择（进程内）。
  - 表达式：`src/components/uiExpression.ts` 使用固定文法（算术、比较、三元、成员/索引、白名单函数）求值，**不使用 `eval` / `new Function`**；`items.amount` 这类数组取字段、`filter/sort/toggle/sum` 等函数让页面内计算成为可能。
  - 交互：`data-ui-bind` 双向绑定 input/select/textarea；`data-ui-set` 修改状态；`data-ui-send` / `data-ui-copy` / 表单提交沿用会话输入 owner，一次只允许一个运行；`data-ui-show` 条件显示；`<template data-ui-each>` 重复标记（≤200 行）。
  - 组件：宿主 CSS 提供布局原语 `ui-col`、`ui-row`、`ui-box`、`ui-grid`（token 化 `data-gap`、`data-pad`、`data-cols`、`data-align`、`data-justify`、`data-flex`、`data-bg`、`data-border`、`data-radius`、`data-tone`、`data-size`、`data-weight`、`data-text-align`），以及 `ui-card`、`ui-callout`、`ui-badge`、`ui-metrics`、`ui-steps`、`ui-kv`、`ui-chips`、`ui-spacer`、`ui-figure`、`ui-caption`、`ui-carousel`、`ui-icon`、`ui-num` 等词汇；`table.ui-chart` 由 `InlineChart.tsx` 绘制 bar/line/area，并提供无障碍表格；原生 `details`、`progress`、`meter`、表单控件与图片（仅对话中出现过的 https 地址）都可用；SVG 支持基础形状/文本、`{{ }}` 属性表达式与宿主颜色 token。
  - 安全：`RichHtml.tsx` 用 inert `DOMParser` 解析后按标签、class、属性白名单重建；脚本（数据岛除外）、样式、iframe、对象、事件属性、`style` 全部丢弃；链接仅 `http(s)`/`mailto`；图片仅 `https`；表达式错误只显示原文或空值，不执行。富视觉块用 `<template data-ui-rich>` 显式声明，内容经 `RichSandbox.tsx` 清洗后在禁用脚本的 same-origin iframe（独立 CSP、无表单/外链样式/嵌套帧、除 https 图片外无网络）中渲染，宿主文档仍不接收模型 HTML，模型 JS 永不执行。
  - 流式：`inlineUi.ts` 把文本切成正文与 html 段——围栏块与顶层裸 HTML 块都边流边渲染，非 HTML 围栏（如 `js`）保持正文；持久消息由 Markdown 渲染器统一处理。
- **能力差异**：地图、图片搜索、日历、可编辑表格与 OpenUI 的完整组件集未实现；沙盒富视觉块只支持无脚本的 HTML/CSS（`<template data-ui-rich>`，`RichSandbox.tsx`），没有模型编写的 JavaScript。需要用户选择时用表单或 `data-ui-send` 按钮；数据用表格、指标或图表表达。安全承诺不变：永不执行模型生成的代码；宿主文档永不接收模型 HTML。
- **文档影响**：README（中英）、`AGENT.md`、`design/SPEC.md`、`20-domain/domain-model.md`。

### 2.18 动效与字体策略调整（2026-11-22）

- **原状**：SPEC §7.4/§8 要求尊重 `prefers-reduced-motion`；字体按 Noto Sans SC 四个字重 × 101 个 `unicode-range` 子集打包，`dist/assets` 约 12MB、CSS 约 453KB。
- **为什么改**：用户判断动效的性能开销几乎可以忽略，保留动效可提升体验；字体包体积明显偏大，且中文微字号/字体回退存在不一致。
- **当前实现**：
  - 删除 `src/App.css` 的 `prefers-reduced-motion` 降级，动效在所有系统设置下保持启用；SPEC §7.4/§8 同步。
  - Figtree 使用 latin 400/500/600/700；Noto Sans SC 使用 `chinese-simplified` 400/500/600 单子集；Cascadia Code 使用 latin 400/600；`--font-mono` 增加 Noto Sans SC 作为中文回退。
  - 结果：`dist/assets` 约 3.7MB，字体约 3.4MB / 11 个 woff2（含 Figtree 两个斜体），CSS 约 61KB。
  - 恢复视觉规格中的天蓝强调色 token（`#5B9DF8` 系列）；为满足对比度，`--on-accent` 使用深色 `#0B1F33`、`--accent-ink` 使用 `#2565C7`，焦点环改用 accent-ink。
  - 设置页工作区增加目录选择器（`tauri-plugin-dialog`），不再要求手机用户手输绝对路径。
- **取舍**：放弃系统级减少动效适配；`chinese-simplified` 单子集不覆盖繁体/生僻字，回退系统 CJK 字体。
- **文档影响**：`design/SPEC.md` §2.1/§2.2/§7.4/§8（后续在 2026-11-29 迁移到 rya-ui 与系统 CJK 字体 + Maple Mono）。

### 2.19 Matter 事项（取代隐式 Task）

- **原状**：`Task` 是 ADR-0008 引入的顶层目标，但实现只是在每个 Run 调度时惰性创建一个隐藏 Task；没有聚合状态、真实标题、任务树，前端只有 `taskId` 字段。效果上接近「一个会话 / 一轮 = 一个 Task」。
- **为什么改**（2026-11-22）：用户明确不希望 Task 绑定到单个 Session / Turn；接下来要做超级 Agent，需要一个跨会话、跨执行的长期目标单位。调研 Varin 后，采用「事项（matter）」语义：保存理解和关联，不保存实时状态，Run 结束不自动完成。
- **设计**：Matter 是可选聚合，跨 Session / Turn / Run；`Run.matterId` 可选；取消每个 Run 惰性创建 Task；`Task` / `TaskCreated` / `taskId` 直接删除，不保留兼容。详见 ADR-0012 与 `40-runtime/multi-agent.md` §2。
- **当前状态**：设计已定，未实现；Matter 看板、日程、主动跟进属于超级 Agent 阶段。
- **文档影响**：`20-domain/domain-model.md` §3.0（改写为 Matter）、`00-overview/glossary.md`、ADR-0012、ADR-0008 状态。

### 2.20 Lead-Sidekick 线程化委派

- **原状**：单 Agent 运行时；一个 Session 同时只能有一个 Run；没有子 Agent、委派或 Agent 间通信。
- **为什么加**（2026-11-22）：用户偏好 Fusion 的 Lead-Sidekick：规划与执行分离，Lead 是唯一用户接口，Sidekick 用更便宜的模型执行；多个 Sidekick 可并行，但不允许嵌套，Sidekick 之间可以定向交流。相比图编排，这种形态更符合当前单写者、审批绑定、诚实取消的约束。
- **设计**：
  - 同一个 Session 内，根 Run（Lead）+ 子 Run（Sidekick），子 Run 带 `parentRunId`，共享 Turn 与 Matter，不新建用户轮次。
  - 消息按线程隔离：`main` 与 `agent:<id>`，Lead 不读 Sidekick 轨迹，只收 brief / 报告。
  - 每次委派创建持久 `AgentInstance`，Lead 在 `delegate` 时选择模型（scale 不得越级，pinned，不静默回退）。
  - 多 Sidekick、扇出上限、Sidekick 之间 `send_message` 定向通信；Sidekick 没有 `delegate`。
  - 人仍是唯一审批者；`shared` / `read_only` 工作模式，同一时刻只有一个 shared writer；`isolated_write` 后续再做。
  - 报告区分 completed / delivered / read，失败 / 取消 / 部分结果同样形成报告。
- **当前状态**：后端已实现并通过 headless 集成测试（线程、子 Run、delegate/wait/send/cancel、模型 scale 上限、写租约）；桌面监督界面待接。
- **文档影响**：`40-runtime/multi-agent.md`、ADR-0013、`40-runtime/agent-loop.md` §7、`00-overview/glossary.md`；后续实现时更新 `AGENT.md`。

### 2.21 文本辅助模型角色（标题 / 记忆整理）

- **原状**：`40-runtime/model-gateway.md` §8 把辅助模型定义为审批 / 分类 / 抽取的受限调用，但代码没有角色绑定；会话标题固定为 `New session`；记忆没有后台整理。
- **为什么加**（2026-11-22）：用户要求支持会话标题生成、记忆后台整理等辅助模型用途。如果每个功能各自读配置、各自打 provider API，设置、外发授权、用量和审计会散落；如果做成 Agent / Run，又会污染 Turn / Run 语义并引出审批递归。
- **设计**：
  - 文本辅助角色按应用级绑定：`session_title`、`memory_maintenance`、`approval_judge`（后续）、`summarizer` / `embedding`（后续）。
  - 辅助调用是**服务调用 / 后台任务**，不创建 Turn / Run / Step / AgentInstance；有独立审计与用量事件。
  - 未绑定、能力不匹配或缺少外发授权时功能明确禁用，不回退到其他模型。
  - 标题在首条助手回复后生成，只覆盖默认标题，用户改名后不再自动覆盖。
  - 记忆整理按写入阈值 / 空闲 / 显式命令触发，提案过后台准入屏障；安全操作可自动应用，纠正 / 失效待确认，`forget` 永不自动。
- **当前状态**：后端、CLI 与桌面设置页（设置 → 辅助模型）均已接通；记忆整理历史与待确认提案的审批界面待接。
- **文档影响**：`40-runtime/auxiliary-models.md`、ADR-0014、`40-runtime/model-gateway.md` §8、`00-overview/glossary.md`；后续实现时更新 `AGENT.md` 与设置页文档。

### 2.22 结构化审批风险等级（2026-11-22）

- **原状**：审批的视觉等级由前端从 `toolId` 和本地化风险句推断；`src/status.ts` 里还包含中文 `"不可逆"` / `"可逆"` 字面量，违反英文源码规则，也无法适配其他语言。
- **为什么改**：风险等级是安全语义，权威应在内核；前端只应渲染。
- **当前实现**：
  - `ApprovalSpec`、`ApprovalRequested`（`#[serde(default)]`，兼容旧 journal）和 `PendingApprovalView` 增加 `risk_level`。
  - `loop_plugin` 对 `shell_exec` 写 `"high"`，其余审批请求写 `"medium"`；本地化 `risk` 句保持不变。
  - 前端 `PendingApproval.riskLevel` 优先使用该字段；旧 journal 缺失时回退到 tool id 与英文风险句，不再包含中文 literal。
- **文档影响**：`40-runtime/policy-and-approval.md`（如描述审批 DTO/事件）与 `src/types.ts` 注释。

### 2.23 决策模型（Jev 类型化判断）

- **原状**：审批弹窗全部由人处理；长工具输出直接截断或整段塞进上下文；没有可校准的封闭式判断层。
- **为什么加**（2026-11-22）：用户要求接入 Jev 决策模型（BYOK，端点自己填写），用于长工具调用精简、审批弹窗减负等判断点。Jev 不生成文本，而是接收状态和类型化问题（`noul` / `choice` / `score`），返回带校准概率的结构化判定。
- **设计**：
  - 独立 `decision.evaluate` 端口与 `jev_decisions` 协议；`decision.json` 配置端点、Key、模型、超时。
  - 决策点单独配置阈值：`approval_triage`（审批分流）、`tool_output_compaction`（输出压缩策略）；后续可加循环终止 / 路由。
  - 审批分流只在用户预授权的低风险类别内自动放行；高风险 / 不可逆 / 未知风险永远人工；失败 / 低置信度回到人。
  - 长工具输出由决策模型选择策略，真正的摘要由文本 `summarizer` 或确定性截断完成；完整输出保留在 Blob。
  - 事件、审计、撤销、外发授权与 headless 入口齐全。
- **当前状态**：后端、CLI 与桌面设置页（设置 → 决策模型）均已接通；判定的用量汇总待接。
- **文档影响**：`40-runtime/decision-model.md`、ADR-0015、`40-runtime/policy-and-approval.md`、`40-runtime/model-gateway.md` §8、`00-overview/glossary.md`。

### 2.24 生图独立配置（用户选模型）

- **原状**：没有生图能力；聊天 provider 配置只覆盖文本协议。
- **为什么加**（2026-11-22）：用户明确要求生图单独配置，模型由用户选择而非 Agent 选择，并且由 Agent 主动调用工具。
- **设计**：
  - 独立 `image.json`（provider、baseUrl、Key、用户选择的模型、默认参数、上限、外发授权），不复用聊天 provider 或 `auxiliary.json`。
  - 可选 `image.generate` 端口；`image_generate` 工具没有 `model` 参数，运行时注入用户配置的模型；Agent 只决定何时生成与提示词。
  - Agent 主动调用，不是后台任务；默认只给 Lead，是否给 Sidekick 由配置决定。
  - 本地内容寻址资产库；PNG / JPEG / WebP / GIF 可渲染，SVG 只下载不内联；校验 MIME / 尺寸 / 文件大小；提示词外发需 `EgressGrant`。
  - 独立图片模型目录记录能力（4K、蒙版编辑、参考图、GIF / SVG、速度档位），不硬编码未公开分辨率。
- **2026-11-29 修订**：按 ADR-0017，`image.json` 改为绑定模型网关供应商（`providerId` + `model`），端点、凭据与自定义头来自 `providers.json`；设置页模型行提供「设为主模型」图标按钮，供应商编辑器的模型行同样可设主模型。
- **当前状态**：后端、CLI 与桌面设置页（设置 → 生图）均已接通；消息流内的图片渲染与资产库管理界面待接。
- **文档影响**：`40-runtime/auxiliary-models.md` §6、ADR-0016 / ADR-0017、`00-overview/glossary.md`；后续实现时更新 `AGENT.md` 与设置页文档。

### 2.25 思考强度扩展（xhigh / max）

- **原状**：`ThinkingEffort` 只有 `off` / `low` / `medium` / `high`；模型选择器、CLI 帮助与网关映射都只覆盖这四档。
- **为什么改**（2026-11-22）：用户要求增加 `xhigh`（极高）与 `max`（最高），让高难任务可以显式要求更深推理。
- **当前实现**：
  - `ThinkingEffort` 增加 `XHigh` / `Max`，serde 值为 `xhigh` / `max`；`parse` 接受 `xhigh`、`extra-high`、`maximum` 等别名。
  - Anthropic `output_config.effort` 与 OpenAI `reasoning_effort` / `reasoning.effort` 直接传递 `xhigh` / `max`；`off` 仍然省略思考字段。
  - CLI `--thinking` 与帮助文本、模型选择器（桌面悬浮 / 触摸内联）同步；中文标签为「极高」「最高」。
  - `src/generated/ThinkingEffort.ts` 由 `export-types` 重新生成。
- **取舍**：不按模型能力隐藏档位；若某 provider 不认识新值，由 provider 返回错误，不在客户端静默降级。
- **文档影响**：`AGENT.md`、`40-runtime/model-gateway.md`、`src/types.ts`、`src/components/ModelPicker.tsx`、`src/i18n.ts`。

### 2.26 Janus 风格界面对齐（2026-11-22）

- **原状**：正文是「头像 + 名字 + 时间」文档流；工具调用是带边框的折叠卡片；会话列表是两行卡片 + 左侧强调条；常驻灰色 Runbar 在 composer 上方；使用平台原生滚动条。
- **为什么改**：用户以 janus-test 为参照，明确喜欢「单行 + 贴近指针的悬浮详情」关系、紧凑工具行、下拉菜单与 Custom Scrollbar；同时要求保留 phi 的强调色。
- **当前实现**：
  - 会话列表改为单行「标题 + 悬停删除」，悬停弹出 Alt 玻璃气泡（状态/消息数/时间/id），删除两步确认，运行中的会话禁止删除；新建按钮移到分区标题右侧。
  - Alt 气泡：Portal + 跟随指针 + 贴边翻转 + 半透明/模糊/分层阴影；会话行、消息时间、上下文面板共用。
  - 正文：用户右侧浅灰气泡；Agent 左侧 7px 状态点 + 全宽文档流；不再有头像/名字/时间行。
  - 工具/思考合并为紧凑活动行；连续 ≥2 个低噪音活动压缩成 janus 式摘要（思考时长 + read/search/list 计数，含 `shell_exec` 里的 `cat/rg/ls/git status/git grep` 分类）；失败/写操作不压缩；活动组左侧 1px 竖轨。
  - 模型菜单改为 janus Select 风格（80ms 上滑、选中加粗 + 浅灰底）；触发器保持无边框纯灰 hover。
  - 自绘 3px 方形滚动条；原生滚动条隐藏，避免挤占布局宽度。
  - i18n 增加 `tPlural`（one/other）与 `Intl.ListFormat` 连接，避免 “1 messages” 与 “Called 3 tools” 之类句子。
- **移除**：常驻 Runbar 组件及其样式。运行状态由「发送按钮变为停止」承接，用量移入上下文面板。
- **文档影响**：`docs/design/SPEC.md` §4.2 / §4.3 / §5.3 / §6.3 / §6.6 / §7.2 / §10；`src/i18n.ts`。

### 2.27 上下文占用面板（2026-11-22）

- **原状**：界面只在 Runbar 显示累计步数与 token；没有上下文窗口占用、组成、平均速度或缓存命中。
- **为什么加**：用户希望像参照产品一样，在模型选择器旁用一个小圆环按需查看上下文组成、速度与缓存命中，并去掉 composer 上方的灰色块。
- **当前实现**：
  - `ModelCallIssued` 记录系统提示 / 工具定义 / 历史消息的字符数与 `contextWindow`；`ModelCallReturned` 记录调用耗时。
  - Session 投影维护最近一次 prompt 的真实 token 数、组成字符数、调用耗时与输出 token，对外新增 `ContextUsageView`（`SessionView.contextUsage`）。
  - Composer 右侧圆环显示最近一次 prompt / 模型窗口；点击/悬停打开 Alt 面板；「上下文窗口」可折叠；组成按字符比例把真实已用 token 分摊到三段，并明确标注估算；会话统计只显示轮次/步数、累计 token、平均速度、缓存命中率。
  - 圆环颜色：正常 accent；≥80% warn；≥95% danger。
- **取舍**：不在本地跑 tokenizer，组成只做字符比例估算；不显示峰值/最近速度与 TTFT，避免伪造不可得数据。
- **文档影响**：`docs/design/SPEC.md` §5.3 / §6.6；README 用量说明；`src/generated/ContextUsageView.ts`。

### 2.28 审批白名单与安全命令自动放行（2026-11-22）

- **原状**：工作区内所有 `fs_write` 与全部 `shell_exec` 都进入审批；用户反馈审批过于频繁。
- **为什么改**：用户要求「白名单直接放行，非白名单再交给辅助模型和审批卡片」。
- **当前实现**：
  - `fs_write` 在工作区内直接放行（旧内容仍会备份）；工作区外仍拒绝。
  - `shell_exec` 先过危险模式拒绝表，再由保守的 shell 分类器判定：
    - 只读命令（`ls/cat/head/tail/rg/grep/findstr/git status/git diff/...`）直接放行；
    - 项目验证命令（`bun test`、`bun run test|build|lint|typecheck`、`cargo test|check|build|clippy|fmt`、`npm/pnpm/yarn test|run <验证脚本>` 等）直接放行；
    - 其余命令返回 `Ask`，进入辅助模型判定或人工审批卡；重定向、命令替换、`%VAR%`、单个 `&` 等无法可靠解析的写法一律回到 `Ask`。
  - 决策模型的 triage 工具表是用户显式预授权；未列出的工具不会外发判定。triage 默认关闭，需要配置决策模型与外发授权。
  - 工具描述、系统提示、README 安全说明同步改为「安全动作自动、其余询问」。
- **安全边界**：白名单是保守的**展示前分类**之外的另一套实现（Rust 侧），不复用前端的展示分类；任意命令仍以人工审批卡为最终边界；审批仍绑定 action digest。
- **测试**：`policy.rs` 单元测试覆盖只读/验证/未知/重定向/危险命令；headless 32 个集成测试覆盖自动写入、审批放行/拒绝、triage 自动放行、取消与崩溃恢复、会话删除。
- **文档影响**：`docs/40-runtime/policy-and-approval.md` §5.2；README / README.zh-CN；`tools.rs`、`context.rs`、`loop_plugin.rs`。

### 2.29 Agent 文件产物（artifact，2026-11-28）

- **原状**：模型只能把内容写进回复正文；生成的文件（报告、网页、表格）需要用户自己到工作区里找，或者模型把整份内容粘进消息。
- **为什么加**：用户要求模型可以主动把文件放进正文流，客户端能打开：文本 / Markdown / HTML 在侧栏预览，其他类型打开所在文件夹。
- **设计**：
  - 新增内建工具 `artifact_publish`（仅 Lead）：参数 `path`（工作区相对路径，经沙箱解析）、可选 `title` / `description`。工具只发布已存在的文件；新内容先用 `fs_write` 落盘再发布，发布本身不读取、不修改文件。
  - 工具结果是 `ArtifactSummary` JSON（标题、路径、文件名、MIME、类型、字节数、描述），只含元数据；正文既不进入模型上下文，也不进入事件日志。类型按扩展名加 UTF-8 / NUL 嗅探判定为 `text` / `markdown` / `html` / `other`。
  - 桌面端把该工具调用渲染为正文流里的文件卡片，而不是折叠的工具活动行。文本类打开右侧 `ArtifactView`：`read_artifact` 重新经沙箱解析路径并最多读取 1 MB；Markdown 走安全渲染器，HTML 复用富视觉块的禁用脚本沙盒，纯文本原样显示，超限给出截断提示。其他类型通过 `artifact_absolute_path` 与系统文件管理器的「在文件夹中显示」定位文件。
  - 移动端不支持「打开文件夹」，会得到明确提示；预览面板是桌面外壳能力。
  - 系统提示词新增一条：可交付文件应写入工作区并用 `artifact_publish` 发布，用一句话说明而不是粘贴全文。
- **安全边界**：路径解析复用 `SandboxPort`，工作区外一律拒绝；HTML 预览沿用既有沙箱（无脚本、表单与网络，除 https 图片），模型生成的 HTML 不会进入宿主文档。
- **测试**：`phi-plugins` 单元测试覆盖分类、工作区逃逸、BOM/换行归一、截断与二进制拒绝；headless 集成测试覆盖成功发布与越界拒绝；前端 `tests/artifact.test.ts` 覆盖结果解析与展示标签。
- **文档影响**：`AGENT.md` 新增 Artifacts 一节；README / README.zh-CN 新增「文件会自己送到你面前」；`src/generated/ArtifactKind.ts`、`ArtifactSummary.ts`、`ArtifactPreview.ts` 由 `export-types` 生成。

### 2.30 设置基础体验补全（2026-11-29）

- **原状**：桌面设置只有「通用 / 模型供应商 / 记忆」三页；外观固定浅色；输入框固定 Enter 发送；生图、决策模型、辅助角色只有 CLI 配置入口；用户无法在界面上看到节点版本与数据目录。
- **为什么加**：用户要求补全基础体验，设置缺少常用能力。
- **当前实现**：
  - 设置信息架构改为三组：偏好（通用）、模型（供应商、生图、决策模型、辅助模型）、数据（记忆）。
  - **外观**：跟随系统 / 浅色 / 深色。偏好存入 `config.json` 并经 `Bootstrap.preferences` 同步到所有外壳；`src/ui/theme.ts` 把解析后的模式写到 `<html data-theme>`，rya 的 `light-dark()` 令牌随之为整个界面换色；深色图表色板单独校验对比度；首帧读取本地缓存并在原生窗口上同步背景色，避免闪白。
  - **发送键**：Enter 发送（Shift+Enter 换行）或 Ctrl/⌘+Enter 发送；输入框占位符与键位判断读取同一偏好。
  - **关于**：显示节点版本、节点 ID、数据目录与宿主平台；桌面外壳可一键在文件管理器中定位数据目录。
  - **生图 / 决策模型 / 辅助模型**：三个独立设置页接通既有后端端口——生图（供应商、从供应商模型列表设定的主模型、默认参数、每轮上限、外发授权），决策模型（端点、密钥、模型、超时、审批分流与输出压缩阈值、连接探测），辅助角色（`session_title` / `memory_maintenance` / `summarizer` 的供应商、模型、思考强度、外发授权、解绑）。状态徽标显示就绪 / 待完善 / 关闭及后端给出的原因。桌面外壳在观察到 `RunSucceeded` 后调用 `settle_auxiliary`，让标题生成与阈值触发的记忆整理在桌面端真正生效。
  - 生态接口补充：`ImageStatus` / `DecisionStatus` 增加 `keyHint`（仅脱敏提示）与 `maxBytes`；相关配置 DTO 由 `export-types` 生成到 `src/generated/`。
- **测试**：`phi-headless/tests/preferences.rs` 用同一个 `Node` 验证默认值、持久化与非法值拒绝；`tests/preferences.test.ts` 覆盖主题解析与发送键判断，`tests/theme.test.ts` 覆盖 `data-theme` 应用与缓存；`tests/settingsSchema.test.ts` 覆盖新的分组与顺序。
- **文档影响**：`AGENT.md` 的 Shell 与设置说明；`docs/design/SPEC.md` §1.7 与 §10；README / README.zh-CN 增加外观与可选模型设置的用户说明。

### 2.31 梦整理（离线记忆巩固）与上下文压缩（2026-11-29）

- **原状**：记忆维护只基于活跃事实做合并/supersede 提案（`memory_maintenance` 角色，事实阈值 20）；上下文超过预算时由 `trim_history` 从最旧消息开始丢弃，只保证首个任务消息保留。
- **为什么加**：用户要求学习 Claude 与 Codex 的 dreaming 机制，并落地为两个能力：一个整理记忆，一个压缩上下文。
- **当前实现**：
  - **梦整理**：`memory dream`（默认 dry-run）读取活跃事实 + 最近至多 100 个会话 transcript，经 `memory_maintenance` 角色产出 merge / supersede / correct / invalidate / add 提案，写出 `<data-dir>/memory/dreams/<dream_id>/` 新一代独立存储（`MEMORY.md` 索引 ≤ 200 行 / 25k 字符、条目文件、存根、报告、状态）。输入 SQLite 与旧快照不变；`--apply` 才把安全操作经记忆端口落地并移动 `dreams/current.json`。合并/取代只写 `MOVED TO [[slug]]` 存根；下一次梦整理仅在目标仍存在于新代时清理存根。纠正、失效与 user 作用域变更待确认，`forget` 永不自动。模型响应不可解析时保留 `failed-partial` 快照。
  - **触发**：回合结束的 `settle_auxiliary` 在角色就绪、活跃事实较上次 +20、且距上次成功整理 ≥ 6 小时冷却时运行；dry-run 不消耗冷却。`memory dream-status` 暴露上次运行、代数与状态。
  - **上下文压缩**：循环每步在历史达到预算 60%（`PHI_COMPACTION_THRESHOLD`）时对请求副本分层压缩——L1 相同工具调用只留最新结果、L2 重复失败留一条代表、L3 长错误留首行与栈尾、L4 丢弃过期签名思考块并压缩超长输出、L5 钉住任务与最近消息（`PHI_COMPACTION_KEEP_RECENT`，默认 6）。压缩后把 Remember / Fix / Forget 恢复简报追加到系统提示，并记录仅含计数的 `ContextCompacted` 事件。持久 transcript 不改写。
  - **边界**：压缩是同一窗口机制，不写记忆库；梦整理是跨会话机制，不改写会话。两者共享「保留证据、只产出元数据」的原则。
- **安全边界**：外发 transcript 先脱敏、跳过运行中会话；新增事实走既有准入屏障（trust `model`、secret 检测）；整理永不硬删记忆；存根清理需要独立的存在性校验且至少跨一代；`forget` 同时删除梦整理快照（派生副本），失败如实报错。
- **测试**：`phi-plugins` 单元测试覆盖 slug/计划校验/快照与 sweep、压缩五层与恢复桶；headless 集成测试覆盖 dry-run 不动输入库、`--apply` 后事实可检索与 sweep、压缩触发与恢复简报；全 workspace 测试通过。
- **文档影响**：新增 `docs/40-runtime/dreaming.md`；更新 `docs/40-runtime/context-and-memory.md` §12 / §12.1；`AGENT.md` 的 Runtime loop、辅助角色与 Memory 章节；`phi-i18n` 增补中文文案。

---

### 2.32 前端状态清理与独立 UI 交付（2026-12-06）

- 用户授权修复前端审查问题、删除旧兼容路径，rya-ui 独立维护。主应用改为固定 npm 0.1.0；源码交付到 `Sukirya/rya-ui`，不再依赖嵌套目录或路径别名。两个包的旧 `0.0.0-stage`、`0.0.1` 删除被 npm 2FA 策略拒绝，用户决定先完成其余工作、记录受阻。
- 删除重复 `SettingsIndex`，设置首页复用 `GeneralSection`；页面所有权从 frame 移到 AppShell。统一未保存保护与失败重试，供应商按钮明确表达“保存并测试连接 / 保存并获取模型”。
- `image_generate` 结果按 `assets[].assetId` 展示图片，兼容当前 assistant image 内容块；点击打开预览并可通过系统保存对话框导出。新增桌面 `export_image_asset` 命令，复用 `Node::image_asset_bytes`，与已有 headless 图片导出走同一数据入口。未增加新的后端图像存储机制。
- 会话与记忆列表分批展示；原始图片读取与列表传输仍使用现有后端接口。没有新增缩略图服务或数据库分页。
- 前端直接使用结构化 `riskLevel`，移除 §2.22 所述旧日志英文句子/tool id 推断及专属测试。服务端旧数据反序列化和持久文件不在本轮修改范围。
- 检查与边界见 [清理记录](../70-quality/frontend-cleanup-2026-12-06.md)；未本地编译 Rust，也未进行原生保存、窗口按钮或手势的实机验证。

### 2.33 Attach v1：服务端节点与设备附加（2026-12-06）

- **原状**：设计与路线图（M4）只说了「v1 服务端节点 + 同机/局域网 attach」，没有命令面、身份载体、配对方式或线协议；代码里也没有任何网络传输。
- **为什么加**：让一个常开的无头节点可以被本机或局域网内的另一台设备查看与控制，同时保留「外壳只发命令、写者仍是节点」的单写者模型。实现前参考了 `references/Varin` 的多设备流程（一次性二维码/连接链接、每设备凭据、设备列表与吊销、连接候选与 LAN 可达性提示）。
- **新增内容**：
  - `phi-attach` crate：TLS WebSocket 之上的「命令 + 事件流」契约、Ed25519 节点/设备身份、一次性连接链接、设备登记与吊销、命令幂等/过期、按 seq 续传。
  - `phi-headless serve`：组合与桌面相同的可写 `Node`，常驻并暴露 attach 端点（默认回环，`--lan` 开放局域网），`RunSucceeded` 后触发既有的 `settle_auxiliary`。
  - `phi-headless attach`：参考客户端（pair / invite / devices / revoke / sessions / show / create / send / approve / cancel / watch）。
  - `EventBus::current_seq` / `records_since`：只读的高水位与续读 API，供 attach 的补发与实时衔接使用。
- **与原始设计的差异**：
  - 身份与鉴权完全按 `topology-and-sync.md` §3：节点密钥对即身份、每次连接签名挑战；没有采用 bearer token 作为长期凭据。
  - 传输统一为 TLS WebSocket（含回环），自签名证书按连接链接中的指纹固定；同机不另走 IPC 路径。
  - 配对产品面（一次性链接、哈希存储、设备列表、吊销、LAN 可达性提示）是原设计未展开的部分，按 Varin 的经验落地。
- **当前状态**：服务端、客户端、CLI 与真实 TLS 的集成测试均已完成；桌面/移动前端的 attach 适配层不在本次范围，后续按同一线协议接入。
- **文档影响**：新增 `docs/50-distributed/attach-protocol.md`；`topology-and-sync.md` 增加实现状态；`AGENT.md` 增加 attach 章节与 crate 布局；`phi-i18n` 增补中文文案。

### 2.35 审批完全访问模式（2026-12-06）

- **原状**：白名单之外的命令一律进入人工审批卡，用户只能在每次弹窗里逐条决定；没有节点级的「不再询问」开关（无头 CLI 的 `--approval allow` 只作用于单次运行）。
- **为什么加**：用户要求在设置页提供完全访问模式，不弹审批弹窗、一律批准，适合受控环境或连续执行长任务。
- **当前实现**：
  - `config.json` 增加 `approvalMode`（`standard` / `full_access`），经 `Bootstrap.preferences` 同步到所有外壳；写入走 `Node::set_approval_mode` 与桌面命令 `set_approval_mode`，非法值被拒绝且不改变状态。
  - 运行时状态由组合根注入；工具管线在策略返回 `Ask` 且完全访问开启时，直接以带审计理由的 `Allow` 继续，不创建审批请求、不进入 `WaitingApproval`。
  - `Deny` 不受影响：危险命令模式、工作区之外的文件工具、角色/工作模式限制、写租约与沙箱检查照常执行。
  - 设置页「审批」分组提供「先询问 / 完全访问」选择；切换到完全访问前有危险色调的确认对话框，并说明哪些操作仍会被拒绝。
- **安全边界**：这是用户显式管理操作，模型、技能或工具请求不能隐式开启；每次决策仍写入 `ToolInvokeDecided` 审计事件，只是理由变为「完全访问模式已开启」。
- **测试**：`phi-headless/tests/preferences.rs` 覆盖默认值、持久化与非法值；`phi-headless/tests/headless.rs` 覆盖完全访问下 `Ask` 直接执行，以及完全访问不能越过危险命令的 `Deny`。
- **文档影响**：`AGENT.md` 设置章节、`docs/40-runtime/policy-and-approval.md` §5.3；README / README.zh-CN 安全说明同步。

### 2.36 桌面与 Android 外壳迁移（2026-12-13）

为改善长会话流式输出时的输入与滚动体验，目标外壳改用 Native Shell。选型已定，尚未切换。现有 Tauri + Solid 客户端继续交付。主界面保留 LaTeX，Inline UI 与 HTML Sandbox 由插件独立重写。见 [ADR-0018](../adr/0018-native-shell-ui.md) 与[分平台验收计划](../60-frontend/nsh-migration.md)。

### 2.37 插件系统 v1 与 Inline UI 插件化（2026-12-13）

- **原状**：插件系统只有 ADR 级设计与三档 ABI（声明式 / TypeScript QuickJS / 原生）；运行时只有编译期插件元数据，没有第三方加载、工具发现、技能注入、hooks、连接器或 UI 扩展；MCP 接入是工具扩展的唯一规划；Inline UI 的提示词与样式硬编码在宿主。
- **为什么加**：用户要求一套真正可用的开放插件系统，允许第三方在不修改宿主的前提下添加 Skill、Hook、Tool、Connector 与 UI，并把 Inline UI 迁为第一个官方插件；明确不实现 MCP。
- **新增内容**：
  - **插件包与清单**：`plugin.json`（id/version/apiVersion/platforms/prompt/skills/runtime/tools/hooks/connectors/ui/config/permissions）。
  - **sidecar ABI**：每插件一个长驻进程，stdin/stdout 上的换行分隔 JSON-RPC 2.0；并发请求、initialize 协商、`tool.invoke`、`hook`、`connection.*`、`tool.progress`、`$/cancel`、超时终止；语言无关，移动端禁止。
  - **工具**：schema 来自清单，发现零进程；插件工具默认 deferred，经 `ToolSearch` 激活；未信任插件的工具带 `plugin_execution` 能力，策略默认 `ask`；工具前后 hook 可拒绝/改参/脱敏。
  - **技能**：`SKILL.md` frontmatter + 渐进披露；系统提示只放紧凑索引；`Skill` 工具按需加载正文/资源；用户可 `/skill` 显式调用。
  - **Hooks**：会话、消息、上下文、工具前后、Run/Agent、插件生命周期；确定性顺序、超时、失败隔离。
  - **连接器**：API key / OAuth2 PKCE + loopback / 自定义流程；多连接实例；安装与授权分离；依赖连接的工具在连接前隐藏；密钥 0600 存储且永不进入视图/日志。
  - **UI**：声明式渲染（Shadow DOM + 允许列表 HTML + 插件 CSS）与 iframe 渲染（sandbox、postMessage 桥）；消息操作、输入框操作、面板、状态项、插件配置表单；插件/连接器管理页；技能 `/` 菜单。
  - **官方插件**：`phi.inline-ui` 默认启用，贡献精简提示词、完整技能与声明式 `html` 渲染器；禁用后提示/技能/渲染器立即消失，历史消息回落为代码块；重新启用恢复。
  - **SDK 与示例**：`plugins/sdk/phi-plugin.mjs`；六类示例（技能、hook、工具、连接器、UI、完整组合）。
- **与原始设计的差异**：
  - 放弃「T1 默认内嵌 QuickJS」的实现路径，改为 sidecar（ADR-0020）；QuickJS 降为可选未来档。
  - **取代** `tools-and-skills.md` §4 的 MCP 接入规划；不实现 MCP 客户端/适配层。
  - 插件工具与内置工具走同一策略/审批/审计；可移除性、信任模型与连接器授权按 P5/P10/ADR-0010 落地。
- **当前状态**：后端、桌面命令、前端管理页、Inline UI 插件、headless 命令、集成测试与示例已完成；OS 级 sidecar 沙箱、签名/市场、keychain 适配是后续项。
- **文档影响**：重写 `30-extension/plugin-system.md`；新增 `30-extension/plugin-development.md`、`60-frontend/plugin-ui.md`、ADR-0020/0021；修订 `40-runtime/tools-and-skills.md`、`10-architecture/module-map.md`、`AGENT.md`。

### 2.38 后端拆分回退：实现层合并与端口收敛（2026-12-13）

- **原状**：上一轮重构把 `phi-plugins` 按 bounded context 拆成 `phi-gateway`、`phi-session`、`phi-tools`、`phi-memory`、`phi-runtime`、`phi-auxiliary`、`phi-extensions`，并把 `phi-contracts` 从 `phi-domain` 中独立出来；跨 crate 调用依赖 13 个单实现 port trait。
- **为什么回退**：拆分没有带来行为简化，仓库从 9 个 crate 膨胀到 15 个，每个实现 crate 重复声明 kernel/domain/contracts/i18n 依赖，跨 crate 端口层只增加了 `Arc<dyn Trait>` 间接和默认空实现。
- **当前实现**：
  - 7 个实现 crate 与 `phi-adapters` 合并为单个 `phi-plugins`，内部按 `gateway/`、`runtime/`、`session/`、`tools/`、`memory/`、`auxiliary/`、`extensions/`、`adapters/` 分目录。
  - `phi-contracts` 合并进 `phi-domain/src/contracts/`；`phi-domain` 只保留领域模型、跨 shell DTO、provider 配置和 redaction 等纯数据/纯函数。
  - 删除 13 个单实现 port trait，运行期依赖改为具体类型；`ToolPort`/`StreamPort` 因多实现保留。
  - 删除旧协议别名、字符串模型兼容反序列化、未实现的 keychain 引用、未完成的 reference-image 参数、`ProviderFile.version` 迁移补丁及一批死代码。
- **测试影响**：保留 headless 端到端、策略/沙箱/redaction、记忆与协议解析测试；删除约 500 行兼容性/重复测试。
- **文档影响**：`AGENT.md` Layout、`docs/10-architecture/backend-refactor-blueprint.md`。

### 2.39 Native GPUI desktop shell (2026-12-13)

- **Change**: added a native desktop projection in `src-gpui/`, using the same
  `phi-node` backend and the existing Tauri scenes and Rya tokens as the visual
  and interaction contract. This is an additional shell while migration is
  in progress; Tauri remains available.
- **Behavior**: split/stack navigation, native window controls, grouped settings,
  provider/model management, session actions, virtualized chat history,
  approvals, image attachments and bounded artifact previews.
- **Status**: the current pass was restricted to static source analysis and
  edits by the user. Runtime, visual parity and end-to-end checks are pending;
  native rich text still differs from the web HTML/CSS/SVG and plugin surfaces.
- **Record**: [GPUI migration](../60-frontend/gpui-migration.md) lists the
  implementation contracts, data-directory behavior and remaining gaps.

### 2.40 WebSearch / WebFetch 网页访问（2026-12-13）

- **原设计**：工具清单只有本地文件、命令、记忆、生图等能力；没有联网搜索或网页抓取。
- **新增了什么**：
  - 内置 `web` 能力插件，提供 `WebSearch`（Tavily keyless / Tavily key / SearXNG）与 `WebFetch`（单页 http(s) 抓取 → 可读 Markdown）。
  - `<data-dir>/web.json` 配置；搜索与抓取各有独立的外发授权、每 turn 限额和大小/超时上限。
  - 新 `WebAccess` capability；`WebSearch` / `WebFetch` 只在配置就绪时进入模型工具列表，且只对 Lead 暴露。
  - headless `web status|configure|search|fetch`；Tauri `get_web_status` / `configure_web`。
- **为什么加**：模型需要获取训练数据之外的最新信息；搜索与抓取是两条不同风险的能力，必须能分别授权。
- **安全边界**：WebFetch 拒绝私网/环回/链路本地/ULA/CGNAT 等地址，连接时过滤 DNS，禁用代理绕过，限制重定向与响应体；网页内容标记为不可信数据，不执行/不渲染。
- **当前状态**：后端、headless、Tauri 命令与测试已实现；桌面设置页、Brave/Exa 适配器、搜索缓存与 robots.txt 尚未接入。
- **文档影响**：新增 [web-access.md](../40-runtime/web-access.md)；更新 `40-runtime/tools-and-skills.md`、`AGENT.md`、`docs/README.md`。

## 3. 维护约定

- 新增原设计之外的能力：先在 §1 加一行，再在 §2 加一节。
- 能力被移除或替换：更新状态并保留记录，写明原因和替代方案。
- 本文件记录的是**增量**；当前实现状态与缺口以代码和测试为准，需要时另行成文。
