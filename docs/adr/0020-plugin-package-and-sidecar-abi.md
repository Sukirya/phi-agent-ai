# 0020. 插件包与 sidecar ABI（取代 MCP 接入与 QuickJS 默认档）

- 状态：已接受
- 日期：2026-12-13
- 决策者：Sukirya
- 取代：ADR-0005 中「T1 默认内嵌 QuickJS」的实现路径、`tools-and-skills.md` §4 的 MCP 接入规划

## 背景

插件系统需要同时满足：

- 第三方开发者不修改宿主即可添加技能、工具、钩子、连接器与界面；
- 工具发现与调用足够快、启动成本低，能承载大量工具；
- 性能敏感的工具可以达到原生性能；
- 插件崩溃、卡死、热插拔不得拖垮宿主；
- 桌面、服务端、移动端、headless 与远程 attach 行为一致。

ADR-0005 原计划用内嵌 QuickJS 跑 TypeScript 插件。它作者门槛低，但有两个现实问题：宿主需要维护 JS 引擎绑定与三端构建；工具发现必须启动引擎并执行代码后才能拿到 schema，和「大量工具共存、上下文成本低」的目标冲突。MCP 同样要求启动 Server、握手、`tools/list` 之后才能发现工具，且协议面与宿主安全模型并不对齐。

## 决定

1. **插件 = 目录包**：`plugin.json` 清单 + 可选 sidecar 可执行文件 + 可选 UI 资源。内置与第三方共享同一清单、同一协议、同一生命周期。
2. **工具 schema 在清单中静态声明**，执行体在 sidecar 中。发现工具只解析清单，不启动进程；插件工具默认 `deferred`，由 `ToolSearch` 按需激活。
3. **sidecar ABI**：每个插件一个长驻子进程，stdin/stdout 上跑 **换行分隔的 JSON-RPC 2.0**。
   - 请求可按 id 并发；宿主用一个 reader 任务按 id 分发。
   - 支持 `initialize` / `shutdown` / `tool.invoke` / `hook` / `connection.*`。
   - 支持 `tool.progress` 通知、`$/cancel` 取消、超时后终止进程。
   - stderr 是日志通道；stdout 只允许协议行。
   - 语言无关：Node、Bun、Python、Rust、Go、自带原生二进制均可；移动端默认禁止 sidecar。
4. **声明式优先**：能 T0 解决就不写代码。提示词片段、技能、API-key 连接器、声明式 UI（宿主渲染的允许列表 HTML）均不需要可执行体。
5. **UI 两档**：
   - `declarative`：宿主在 Shadow DOM 中渲染允许列表 HTML，插件只提供 CSS 与 fence 声明；不执行插件 JS。
   - `iframe`：插件提供自包含 HTML，在 `sandbox="allow-scripts"`（**不含** `allow-same-origin`）的 iframe 中运行，只能通过 `postMessage` 与宿主交互。
6. **不支持 MCP**：不实现 MCP 客户端、适配层或兼容层。MCP 仅作为需求与缺陷的参考。插件工具与内置工具走同一注册表、策略、审批与审计。
7. **信任模型**：sidecar 是用户权限下的可信代码。安装不等于信任；提示词注入、hooks、连接器授权与声明式 UI 需要显式信任。未信任插件的工具可运行，但带 `plugin_execution` 能力，策略默认 `ask`。
8. **进程级沙箱是后续项**：当前 sidecar 继承用户权限；文档与 UI 必须明确这一点，不得声称已隔离。移动端不支持 sidecar；桌面的 OS 沙箱适配是下一步。

## 取舍

- 选 sidecar 而非内嵌 JS：换来原生性能、语言自由、崩溃隔离与热插拔；代价是进程启动（懒启动，只在首次调用）与每插件一个进程的内存。
- 选清单静态 schema：换来零成本发现与 `ToolSearch` 的上下文优势；代价是动态工具（运行时才知道 schema）需要重启插件或后续扩展协议。
- 选 JSON-RPC/JSONL 而非二进制协议：换来调试简单、SDK 成本低；JSON 开销在本地进程通信中可接受，重活由 sidecar 内部原生完成。
- 放弃 MCP 兼容：换来宿主与插件之间单一的权限、审批、审计模型；代价是无法直接复用现有 MCP Server 生态。
- 放弃「内嵌 QuickJS 默认档」：QuickJS 仍可作为未来的进程内轻量档（T1′），但不再是默认路径。

## 后果

- 新增 `phi-contracts::plugin`（清单、视图、Hook 端口）与 `phi-plugins::plugin_system`（发现、sidecar、技能、连接器、hooks、工具）。
- `Node` 组合根加载插件管理器；run loop 注入插件提示/技能索引与上下文 hook；工具管线在策略前执行 `tool.beforeInvoke`、在结果入上下文前执行 `tool.afterInvoke`。
- `ToolSearch` 成为插件工具的默认发现入口；插件工具默认延迟加载。
- 内置 Inline UI 迁为 `phi.inline-ui` 官方插件，宿主删除其提示词与 CSS。
- 新增 TypeScript SDK（`plugins/sdk/phi-plugin.mjs`）与六类示例插件。
- 文档中「MCP 接入」「QuickJS 默认档」的实现规划被本 ADR 取代；`tools-and-skills.md` 同步修订。
