# 插件系统与扩展点

> 状态：✅ 已实现 v1 · 最后更新：2026-12-13
> 上游：ADR-0001（微内核）、ADR-0009（必需槽位）、ADR-0020（插件包与 sidecar ABI）、ADR-0021（连接器）
> 关联：`30-extension/plugin-development.md`（开发者指南）、`40-runtime/tools-and-skills.md`、`60-frontend/plugin-ui.md`

本文回答：**插件是什么、能扩展什么、宿主如何加载与约束它。** 设计目标是让第三方开发者不修改宿主源码，就能添加技能、工具、钩子、连接器和界面，并且每个能力都可以独立移除。

---

## 1. 一句话

**插件 = 一个带清单的目录包。** 清单声明技能、提示词、工具 schema、钩子、连接器、UI 贡献与可选的可执行运行时；宿主按清单注册贡献，按需启动 sidecar，所有副作用仍走既有策略、审批与审计。

```
plugin/
├── plugin.json          # 清单（T0，先于代码校验）
├── prompt.md            # 可选：系统提示词片段
├── skills/<name>/SKILL.md
├── bin/<host>           # 可选：sidecar（自带原生二进制或脚本入口）
├── server.mjs           # 可选：Node/Bun/Python 入口
├── ui.css / ui.html     # 可选：声明式或 iframe UI
└── panel.html
```

内置插件编译进二进制（`src-tauri/resources/plugins/`），第三方插件安装在 `<data-dir>/plugins/`。两者走同一清单、同一协议、同一生命周期，没有特权路径。

---

## 2. 五类能力

| 能力 | 作用 | 是否需要代码 | 何时生效 |
|---|---|---|---|
| **Skill** | 知识、流程、资源；按需加载进上下文 | 否（`SKILL.md`） | 模型调用 `Skill` 工具，或用户 `/skill` 显式调用 |
| **Prompt** | 一段系统提示词 | 否（`prompt.md`） | 插件启用且被信任时；默认只注入 Lead |
| **Hook** | 在生命周期、上下文、工具调用前后介入 | 是（sidecar） | 声明的事件发生时；需要信任 |
| **Tool** | 可调用的执行能力 | 是（sidecar） | `ToolSearch` 激活后；调用前过策略/审批 |
| **Connector** | 需要用户授权的一组工具 | 否（API key）或是（OAuth/custom） | 用户完成连接后工具才可见 |
| **UI** | 消息渲染、操作、面板、状态项 | 否（声明式）或是（iframe） | 插件启用时；声明式需要信任 |
| **Config** | 插件自己的设置项 | 否 | 设置页自动生成表单 |

> 一个插件可以只提供其中一项，也可以组合全部。Inline UI 就是「Prompt + Skill + UI」三项组合，没有可执行运行时。

---

## 3. 清单

```json
{
  "id": "com.example.git-tools",
  "name": "Git Tools",
  "version": "1.2.0",
  "apiVersion": 1,
  "description": "Review changes and commit with a conventional message.",
  "author": "Example",
  "homepage": "https://example.com",
  "platforms": ["desktop", "server", "headless"],
  "prompt": "prompt.md",
  "promptScope": "lead",
  "skills": ["skills/review/SKILL.md"],
  "permissions": ["prompt.inject", "skills", "tool", "hook", "connector", "ui.message"],

  "runtime": {
    "kind": "sidecar",
    "command": "node",
    "args": ["./server.mjs"],
    "timeoutMs": 120000
  },

  "tools": [{
    "name": "git_commit",
    "description": "Create a commit with the given message.",
    "inputSchema": {
      "type": "object",
      "properties": { "message": { "type": "string" } },
      "required": ["message"]
    },
    "sideEffect": "irreversible",
    "capabilities": ["process.exec"],
    "deferred": true,
    "timeoutMs": 60000,
    "connector": null
  }],

  "hooks": ["run.finished", "tool.beforeInvoke", "context.assemble"],

  "connectors": [{
    "id": "github",
    "name": "GitHub",
    "description": "Issues and pull requests.",
    "auth": {
      "kind": "oauth2",
      "oauth": {
        "authorizationUrl": "https://github.com/login/oauth/authorize",
        "tokenUrl": "https://github.com/login/oauth/access_token",
        "clientId": "Iv1.…",
        "scopes": ["repo", "read:user"]
      }
    },
    "tools": ["github_search_issues"],
    "scopes": ["repo", "read:user"]
  }],

  "ui": {
    "messageRenderers": [{
      "id": "mermaid",
      "label": "Mermaid",
      "kind": "iframe",
      "fence": "mermaid",
      "entry": "ui.html"
    }],
    "messageActions": [{
      "id": "review",
      "label": "Review this reply",
      "prompt": "Review the following reply for correctness:\n\n{text}"
    }],
    "composerActions": [{
      "id": "commit",
      "label": "Conventional commit",
      "insert": "Write a conventional commit message for the staged changes."
    }],
    "panels": [{ "id": "issues", "title": "Issues", "entry": "panel.html" }],
    "statusItems": [{ "id": "git", "label": "Git", "panel": "issues" }]
  },

  "config": [{
    "key": "remote",
    "label": "Remote",
    "description": "Used for links in the UI.",
    "fieldType": "string",
    "default": "origin"
  }],

  "defaultEnabled": false
}
```

### 3.1 校验（加载期）

- `id`：小写字母/数字/`.`/`-`/`_`，≤ 64；内置 id 保留。
- `apiVersion` 必须等于宿主支持的大版本（当前 `1`）。
- `platforms` 为空表示全端；移动端拒绝 `sidecar`。
- 工具名、Connector id、配置 key 有各自的字符集；工具内部 id 为 `plugin__<namespace>__<name>`，总长 ≤ 64。
- `inputSchema` 必须是 JSON object；`hooks` 必须在已知事件表中；UI entry/style 必须是包内相对路径。
- 非法清单**跳过并显示错误**，不影响其他插件与节点启动。

---

## 4. 工具 ABI

### 4.1 发现：零进程、零上下文

工具 schema 写在清单里，`definitions()` 只读清单与启用状态：

- 插件工具默认 `deferred: true`，**不进入**每次模型请求；
- `ToolSearch` 按名称/描述检索，命中后从下一步开始可调用；
- 工具名与描述对齐 Claude Code 的工具契约，模型已有使用习惯；
- 大量插件/工具共存时，上下文成本只与「已激活的工具」有关。

这与 MCP 的 mandatory 启动 + `tools/list` 发现形成对比：清单发现是 O(文件解析)，不需要拉起进程。

### 4.2 调用

```
run loop
  → role/work-mode 过滤
  → tool.beforeInvoke hooks（可拒绝/改参）
  → policy（能力、sideEffect、审批）
  → plugin sidecar: tool.invoke
       ↳ tool.progress 通知（节流后进入事件流）
  → tool.afterInvoke hooks（可脱敏/改结果）
  → 结果入上下文（截断、Blob、压缩）
```

sidecar 只有在第一次调用或 hook 时才启动，之后保持热进程。请求可并发；取消会发送 `$/cancel`，宿主侧立即返回 `cancelled`，超时则终止进程。

### 4.3 结果

```json
{
  "content": "text shown to the model",
  "isError": false,
  "images": [{ "mime": "image/png", "data": "<base64>" }]
}
```

图片经 `ImagePort` 存入资产库并以 `ContentBlock::Image` 进入下一条消息；文本按现有工具预算截断与压缩。

### 4.4 信任与策略

- 未信任插件：无论声明什么，工具都追加 `plugin_execution` 能力 → 策略 `ask`；
- 已信任插件：按 `sideEffect` 与声明的能力（`workspace_read`、`workspace_write`、`shell`、`external_egress`…）进入现有策略；
- `sideEffect: none` 且无危险能力的已信任工具自动放行；
- **声明不是判决**：策略仍是权威，审批、沙箱、审计一视同仁。

---

## 5. Hooks

### 5.1 事件表

| 事件 | 时机 | 可返回 |
|---|---|---|
| `session.created` / `session.ended` | 会话建立/归档 | 观察 |
| `message.submitted` | 用户消息落库 | 观察 |
| `context.assemble` | 上下文组装后、模型调用前 | `systemAppend` |
| `context.compacted` | 压缩后 | 观察 |
| `model.beforeRequest` | 预留 | 观察 |
| `tool.beforeInvoke` | 策略判定前 | `decision:"allow"\|"deny"\|"modify"`、`reason?`、`input?` |
| `tool.afterInvoke` | 工具结果入上下文前 | `output:{content?,isError?}` |
| `run.started` / `run.finished` | Run 生命周期 | 观察 |
| `agent.started` / `agent.finished` | 子 Agent 生命周期 | 观察 |
| `plugin.enabled/disabled/installed/uninstalled` | 插件生命周期 | 观察 |
| `app.started` / `app.stopping` | 预留 | 观察 |

### 5.2 顺序、超时与失败

- 顺序：插件 id 升序（确定性）；同插件多个同名 hook 由插件自己处理。
- 超时：事件观察 3s；上下文注入 3s；工具前/后 3s。超时或错误记录到插件错误，**不阻断主循环**；工具前的显式 `deny` 立即生效。
- 只有启用且被信任的插件会收到 hook；未信任插件不执行任何 hook。
- hook 返回内容不获得特权：工具结果仍按现有规则截断/压缩，上下文注入有总长度上限（64k 字符）。

---

## 6. 技能

### 6.1 格式

与主流 `SKILL.md` 对齐：

```markdown
---
name: pdf-tools
description: Extract and process PDF files.
invocation: model        # model | user | both
---

# Instructions
…
```

目录可包含 `REFERENCE.md`、`assets/`、`scripts/`；`Skill` 工具按需读取正文或单个文本资源（≤ 512 KB）。

### 6.2 渐进披露

- 启动时只解析 frontmatter；
- 系统提示词只注入**一行一个技能**的索引（名称、截断描述、来源插件），上限 6k 字符；
- 模型调用 `Skill` 后才加载正文；资源再按需读取；
- 无技能时 `Skill` 工具不出现，系统提示词零开销；
- 同名技能：按插件 id 排序，先者生效，后者在插件详情里记录错误。

### 6.3 触发

- 模型：`Skill` 工具（`name`、可选 `resource`；省略 `name` 返回完整索引）；
- 用户：编辑器 `/skill-name` 或技能菜单；选中的技能只在本轮注入正文，不进入永久 transcript；
- `invocation: user` 的技能不允许模型自行调用。

---

## 7. 连接器

见 ADR-0021。要点：

- 安装插件 ≠ 授权账号；
- 依赖连接器的工具在连接前**不进入**模型目录；
- `api_key`：宿主保存字段；
- `oauth2`：授权码 + PKCE；loopback 回调或粘贴最终链接/授权码；refresh token 续期；
- `custom`：插件实现 `connection.begin/complete/test/revoke`；
- 一个连接器可有多个连接实例；工具默认使用最近健康的实例；
- 视图永不返回密钥；密钥在 `<data-dir>/secrets/connectors.json`（0600），不写日志/事件。

---

## 8. 界面扩展

### 8.1 声明式渲染（默认）

```json
"messageRenderers": [{
  "id": "inline-html",
  "kind": "declarative",
  "fence": "html",
  "rawHtml": true,
  "style": "ui.css",
  "rootClass": "inline-ui",
  "chartClass": "ui-chart",
  "richAttribute": "data-ui-rich"
}]
```

- 宿主用允许列表解析 HTML，在 **Shadow DOM** 中渲染；插件 CSS 只作用于该 Shadow Root；
- 应用的设计令牌（CSS 变量）穿透 Shadow 边界，主题/密度/动效自动一致；
- 不执行插件 JS；`data-ui-*` 交互由宿主实现（状态、表达式、表单、发送/复制/打开链接）；
- 声明式渲染需要信任（它与宿主共享布局与样式作用域）。

### 8.2 iframe 渲染（第三方自定义视觉）

- 插件提供自包含 HTML；宿主以 `sandbox="allow-scripts"`（**不加** `allow-same-origin`）加载 `srcdoc`，并注入 CSP；
- 通信只有 `postMessage`：`phi.ready`、`phi.render`、`phi.panel`、`phi.send`、`phi.openUrl`、`phi.copy`、`phi.resize`、`phi.toast`；
- 宿主校验 `event.source`，限制文本长度与 URL 协议；
- 主题：宿主下发 `data-theme/input/frame/motion` 与常用 CSS 变量快照；
- 面板/页面同样运行在隔离 iframe 中，不创建独立窗口。

### 8.3 其他贡献

- `messageActions`：只写入输入框草稿，不自动发送；`{text}` 展开为消息正文；
- `composerActions`：向草稿追加文本；
- `panels`：侧栏/设置中的插件页面；
- `statusItems`：聊天顶栏的静态状态项，可跳转到面板；
- `config`：设置页按字段类型自动生成表单（string/text/number/boolean/select）；`secret` 在 v1 被拒绝，密钥统一走连接器。

---

## 9. 生命周期与热插拔

```
discover → validate → load → (enable) register contributions
                              ↓ first tool/hook
                         start sidecar (lazy)
disable → unregister → stop sidecar (background)
uninstall → remove package + state
```

- 安装：复制目录到 `<data-dir>/plugins/`，默认启用、**不信任**；不执行代码。
- 启用/禁用：原子更新内存与 `plugins.json`；工具、技能、提示、hooks、UI 立即增删，无需重启。
- 卸载：仅限第三方；停止 sidecar、删除包与状态；历史消息保持可读。
- 升级：替换包目录，重置信任（要求重新确认）。
- sidecar 崩溃：当前调用失败并记录错误；下次调用重新启动，不影响节点。
- 在途调用：取消/超时终止进程；进程内没有「半拆」状态。

---

## 10. 安全模型

| 边界 | 措施 |
|---|---|
| 插件代码 | 独立进程；未信任工具审批；移动端禁止 sidecar；**当前继承用户权限，进程沙箱是后续项** |
| 提示词注入 | 需要信任；长度上限；与技能索引分开计数 |
| Hooks | 需要信任；确定性顺序；超时；失败不阻断主循环 |
| 密钥 | 不进视图/日志/事件；文件权限 0600；调用时仅注入所属插件 |
| UI | iframe 不同源；声明式允许列表 + Shadow DOM；无宿主全局对象 |
| 工具结果 | 仍按不可信输入处理；截断、Blob、注入防护不变 |
| 绕过 | 插件无法跳过策略、审批、沙箱或审计；`plugin_execution` 未信任时强制 `ask` |

> 安装界面对第三方代码插件显示「以你的权限运行」，并要求显式信任后才启用提示/hook/连接器。

---

## 11. 版本与兼容

- `apiVersion` 是插件 API 大版本；不兼容的包在加载期拒绝并显示原因。
- 事件、工具 schema、hook payload 只增不改；破坏性变更 = 新版本 + 兼容层 + ADR。
- 插件可声明 `platforms`；不匹配当前端的包不加载（例如移动端的 sidecar 插件）。
- sidecar 协议在 `initialize` 中协商 `protocolVersion`；不匹配则拒绝启动。

---

## 12. 性能

- **发现**：只解析清单与 frontmatter；100 个插件的启动成本是文件 I/O，不拉起进程。
- **上下文**：插件工具默认 deferred；未激活的 schema 不进入模型请求；无技能时无索引。
- **调用**：每插件一个长驻进程，JSONL 请求按 id 并发；本地进程通信的 JSON 开销远低于模型调用。
- **原生**：sidecar 可用任意语言或自带二进制；重活不经过宿主。
- **失效隔离**：单个 sidecar 崩溃/卡死只影响自己的调用。

仓库提供 `cargo test -p phi-plugins --test plugin_system` 覆盖发现、sidecar、hooks、技能、连接器与热禁用。基准脚本见 `plugin-development.md` 的「性能测量」。

---

## 13. 内置插件：Inline UI

`phi.inline-ui` 是插件系统的第一个官方实例：

- 清单：`prompt` + `skills` + 一个 `declarative` 渲染器（`html` fence、raw HTML、`ui.css`）；
- 无 sidecar、无工具、无 hook；
- 默认启用；可独立禁用；
- 禁用后：提示词消失、技能索引消失、渲染器注销，历史 `html` 块以代码块原样显示；
- 重新启用后：历史消息恢复可视化，状态缓存仍在；
- 宿主不再包含任何 Inline UI 专属提示词或样式；渲染引擎是通用的允许列表 HTML 渲染器。

---

## 14. 验收

| 目标 | 验收方式 |
|---|---|
| 技能插件 | `examples/plugins/meeting-notes`：无代码，安装即可在系统提示词看到索引 |
| Hook 插件 | `examples/plugins/notify-done`：`run.finished` 写入本地通知日志 |
| Tool 插件 | `examples/plugins/echo-tool`：延迟工具、`ToolSearch` 发现、进度、原生 sidecar |
| Connector 插件 | `examples/plugins/demo-connector`：API key 授权、多实例、测试/断开 |
| UI 插件 | `examples/plugins/word-count-ui`：iframe 渲染 `wordcount`、消息操作、面板、状态项 |
| 完整插件 | `examples/plugins/full-demo`：Prompt + Skill + Tool + Hook + Connector + UI 同时存在 |
| 可移除性 | `plugin_system` 测试：禁用后工具/提示/技能/hook 立即消失，节点照常 |
| 无宿主改动 | 上述示例均为独立目录，不改 Phi Agent 源码 |
| 官方插件化 | `phi.inline-ui` 默认启用、可禁用、历史可读、重新启用恢复 |

---

## 15. 待办 / 开放问题

- sidecar 的 OS 级进程沙箱（桌面：作业对象/进程组+文件与网络权限；服务端：容器）。
- 插件签名与市场分发（信任根、更新通道、回滚）。
- 动态工具（运行时才发现 schema）的协议扩展。
- 连接器 keychain 适配与按工具指定连接实例。
- 插件命令/快捷键/上下文菜单的宿主渲染（清单字段已预留空间）。
- QuickJS 作为 T1′ 进程内轻量档是否仍需要。
