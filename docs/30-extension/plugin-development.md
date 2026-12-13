# 插件开发指南

> 状态：✅ v1 · 最后更新：2026-12-13
> 关联：`plugin-system.md`（架构与安全）、ADR-0020（ABI）、ADR-0021（连接器）

本文面向第三方开发者：从空目录到可安装的插件，覆盖清单、sidecar 协议、SDK、UI、连接器、调试与打包。

---

## 1. 最短路径

一个只提供技能、没有代码的插件：

```
my-plugin/
├── plugin.json
└── skills/my-skill/SKILL.md
```

```json
{
  "id": "com.example.my-plugin",
  "name": "My Plugin",
  "version": "1.0.0",
  "apiVersion": 1,
  "description": "Adds a skill.",
  "platforms": [],
  "skills": ["skills/my-skill/SKILL.md"],
  "permissions": ["skills"],
  "defaultEnabled": false
}
```

```markdown
---
name: my-skill
description: What this skill does and when to use it.
invocation: model
---

# Instructions
…
```

安装：设置 → 扩展 → 插件 → 从文件夹安装；或：

```bash
phi-headless plugins install ./my-plugin
phi-headless plugins enable com.example.my-plugin
phi-headless plugins list
```

---

## 2. 清单字段

| 字段 | 必填 | 说明 |
|---|---|---|
| `id` | ✅ | 全局唯一，小写字母/数字/`.`/`-`/`_`，≤ 64 |
| `name` / `version` | ✅ | 展示名与语义化版本 |
| `apiVersion` | ✅ | 当前为 `1` |
| `description` / `author` / `homepage` | | 展示信息 |
| `platforms` | | `desktop`、`server`、`headless`、`android`、`ios`；空 = 全端 |
| `prompt` / `promptScope` | | 提示词文件；`lead`（默认）或 `all` |
| `skills` | | `SKILL.md` 相对路径数组 |
| `permissions` | | 展示给用户的权限说明 |
| `runtime` | | `{kind:"sidecar", command, args, env, timeoutMs}` |
| `tools` | | 工具 schema（见 §3） |
| `hooks` | | 订阅的事件名（见 §5） |
| `connectors` | | 连接器声明（见 §6） |
| `ui` | | 渲染器、操作、面板、状态项（见 §7） |
| `config` | | 设置字段（见 §8） |
| `defaultEnabled` | | 首次发现时的默认启用状态 |

### 2.1 运行时命令

- `command: "./bin/host"`：包内可执行文件；不能越出包目录。
- `command: "node"` + `args: ["./server.mjs"]`：解释器必须在白名单内（`node`、`bun`、`deno`、`python3`、`python`），脚本必须在包内。
- 移动端禁止 sidecar；`platforms` 应排除移动端。
- `env` 只能加变量，不能覆盖宿主注入的 `PHI_*`。

---

## 3. 工具

```json
{
  "name": "search_issues",
  "description": "Search GitHub issues. Use when the user asks about issues, bugs or PRs.",
  "inputSchema": {
    "type": "object",
    "properties": {
      "query": { "type": "string", "description": "Search text" },
      "limit": { "type": "integer", "description": "Max results, default 10" }
    },
    "required": ["query"]
  },
  "sideEffect": "none",
  "capabilities": ["external_egress"],
  "deferred": true,
  "timeoutMs": 30000,
  "connector": "github"
}
```

- 工具名对齐 Claude Code 的使用习惯；模型看到的名字是 `plugin__<plugin-namespace>__<name>`。
- **默认 deferred**：`ToolSearch` 匹配后才进入模型上下文。常驻工具设 `"deferred": false` 或 `"alwaysLoad": true`，请谨慎使用。
- `sideEffect`：`none` / `reversible` / `irreversible`，是策略初筛，不是判决。
- `capabilities`：`workspace_read`、`workspace_write`、`shell`、`shell_manage`、`external_egress`、`image_generation`、`memory_read`、`memory_write`、`skill_read` 等。
- 未信任插件会额外获得 `plugin_execution` → 每次调用先审批；信任后按声明执行。
- `connector` 指向本插件声明的连接器；连接建立前工具不出现在目录中。

---

## 4. sidecar 协议

### 4.1 传输

- 每行一个 UTF-8 JSON 对象，`\n` 分隔。stdout 只允许协议行；日志写 stderr。
- JSON-RPC 2.0；宿主可以并发发送多个请求，响应按 `id` 匹配。
- 启动后宿主第一个请求是 `initialize`：

```json
{"jsonrpc":"2.0","id":1,"method":"initialize","params":{
  "protocolVersion":1,
  "pluginId":"com.example.my-plugin",
  "hostVersion":"0.1.0",
  "locale":"en",
  "dataDir":"<plugin-data-dir>",
  "config":{"key":"value"}
}}
```

响应：

```json
{"jsonrpc":"2.0","id":1,"result":{"protocolVersion":1}}
```

### 4.2 方法

| 方法 | 方向 | params | result |
|---|---|---|---|
| `initialize` | 宿主→插件 | 见上 | `{protocolVersion}` |
| `shutdown` | 宿主→插件 | `{}` | —（通知，不要求响应） |
| `tool.invoke` | 宿主→插件 | `{tool, callId, input, context, connection, config}` | `{content, isError?, images?}` |
| `hook` | 宿主→插件 | `{event, payload, config}` | 事件相关，见 §5 |
| `connection.begin` | 宿主→插件 | `{connector, label}` | `{url?, instructions?, fields?}` |
| `connection.complete` | 宿主→插件 | `{connector, fields}` | `{account?}` |
| `connection.test` | 宿主→插件 | `{connector, connectionId, connection}` | `{ok, message?}` |
| `connection.revoke` | 宿主→插件 | `{connector, connectionId}` | — |
| `config.changed` | 宿主→插件 | `{config}` | —（通知） |
| `$/cancel` | 宿主→插件 | `{callId}` | —（通知） |
| `tool.progress` | 插件→宿主 | `{callId, message?, fraction?, data?}` | —（通知） |

`tool.invoke` 的 `context`：

```json
{
  "sessionId": "sess_…",
  "turnId": "turn_…",
  "runId": "run_…",
  "agentId": "agent_…",
  "threadId": "main",
  "workspace": "/path/to/workspace",
  "role": "lead",
  "workMode": "shared"
}
```

`connection` 只在工具声明了 `connector` 且已连接时出现：

```json
{ "id": "con_…", "account": "••••1234", "label": "work", "kind": "api_key", "accessToken": null, "fields": {"token":"…"} }
```

### 4.3 错误与取消

- 返回 `{"error":{"code":-32000,"message":"…"}}`；宿主把消息作为工具错误交给模型。
- 长任务应定期检查取消信号并尽快返回；宿主在取消/超时后会终止进程。
- 不要向 stdout 打印日志；诊断信息写 stderr。

---

## 5. Hooks

```json
"hooks": ["run.finished", "tool.beforeInvoke", "context.assemble"]
```

### 5.1 响应

`context.assemble`：

```json
{ "systemAppend": "Additional guidance for this call." }
```

`tool.beforeInvoke`（payload: `{sessionId, runId, toolId, input}`）：

```json
{ "decision": "deny", "reason": "Refuse writes outside the workspace" }
{ "decision": "modify", "input": { "…": "rewritten" } }
{ "decision": "allow" }
```

`tool.afterInvoke`（payload: `{sessionId, runId, toolId, input, output:{content,isError}}`）：

```json
{ "output": { "content": "redacted text", "isError": false } }
```

其他事件忽略返回值即可。

### 5.2 约束

- 只有**启用且被信任**的插件会收到 hook。
- 顺序按插件 id 升序；超时 3 秒；失败记录错误但不阻断主循环。
- 上下文注入有总长度上限；工具结果的截断/压缩/审计规则不因 hook 改变。

---

## 6. 连接器

### 6.1 API key

```json
"connectors": [{
  "id": "demo",
  "name": "Demo",
  "auth": {
    "kind": "api_key",
    "instructions": "Create a token in Demo → Settings → API.",
    "fields": [
      { "key": "token", "label": "API token", "secret": true },
      { "key": "region", "label": "Region", "secret": false }
    ]
  },
  "tools": ["demo_call"],
  "scopes": ["read"]
}]
```

宿主收集字段、保存、把 `connection.fields` 注入工具调用。`secret: true` 的字段不会出现在视图或日志中。

### 6.2 OAuth 2.0

```json
"auth": {
  "kind": "oauth2",
  "oauth": {
    "authorizationUrl": "https://provider.example/authorize",
    "tokenUrl": "https://provider.example/token",
    "clientId": "public-client-id",
    "clientSecret": null,
    "scopes": ["read", "write"],
    "extraAuthorizeParams": { "audience": "api" },
    "extraTokenParams": {},
    "pkce": true
  }
}
```

- 宿主启动 `127.0.0.1` 随机端口回调，生成 PKCE；用户打开授权页后自动完成。
- 浏览器无法回调时，用户可粘贴最终跳转 URL/授权码。
- 过期后用 refresh token 自动续期。
- `clientSecret` 会存入本地密钥文件；公共客户端应省略并使用 PKCE。

### 6.3 自定义流程

`auth.kind: "custom"`，实现 sidecar 的 `connection.begin/complete/test/revoke`：

```json
{ "url": "https://…", "instructions": "…", "fields": [{"key":"code","label":"Code"}] }
```

宿主只负责展示、收集字段、保存非敏感元数据与调用插件；令牌由插件自行管理。

---

## 7. UI

### 7.1 声明式渲染

```json
"ui": {
  "messageRenderers": [{
    "id": "html-blocks",
    "kind": "declarative",
    "fence": "html",
    "rawHtml": true,
    "style": "ui.css",
    "rootClass": "inline-ui",
    "chartClass": "ui-chart",
    "richAttribute": "data-ui-rich"
  }]
}
```

- 宿主在 Shadow DOM 中渲染允许列表 HTML；插件样式只在该 Shadow Root 生效。
- 可用的交互协议（状态岛、`{{ expression }}`、`data-ui-bind/set/send/copy/show`、`data-ui-each`、表单提交）与 Inline UI 相同——参考 `src-tauri/resources/plugins/phi.inline-ui/`。
- 声明式渲染需要信任：它与宿主共享布局与主题作用域。

### 7.2 iframe 渲染

```json
{
  "id": "mermaid",
  "kind": "iframe",
  "fence": "mermaid",
  "entry": "ui.html"
}
```

`ui.html` 必须是自包含单文件（脚本/样式内联；图片用 https 或 data URL）。握手：

```
iframe → host   {type:"phi.ready"}
host → iframe   {type:"phi.render", protocol:1, pluginId, rendererId, fence,
                 content, locale, theme, input, frame, motion, tokens:{…}}
iframe → host   {type:"phi.send", text}
iframe → host   {type:"phi.openUrl", url}
iframe → host   {type:"phi.copy", text}
iframe → host   {type:"phi.resize", height}
iframe → host   {type:"phi.toast", message, tone}
```

宿主只接受来自该 iframe `contentWindow` 的消息；URL 仅允许 `http(s)`；文本有长度上限。面板收到 `type:"phi.panel"` 而非 `phi.render`。

### 7.3 操作、面板、状态项

```json
"ui": {
  "messageActions": [{ "id":"a", "label":"Review", "prompt":"Review:\n\n{text}" }],
  "composerActions": [{ "id":"b", "label":"Commit message", "insert":"Write a commit message." }],
  "panels": [{ "id":"p", "title":"Issues", "entry":"panel.html" }],
  "statusItems": [{ "id":"s", "label":"Issues", "panel":"p" }]
}
```

- 消息操作只写入草稿，不自动发送；`{text}` 展开为消息正文。
- 面板在隔离 iframe 中打开，不创建独立窗口。

---

## 8. 配置

```json
"config": [{
  "key": "endpoint",
  "label": "API endpoint",
  "description": "Base URL for requests.",
  "fieldType": "string",
  "default": "https://api.example.com",
  "placeholder": "https://…"
}]
```

字段类型：`string`、`text`、`number`、`boolean`、`select`（`options:[{value,label}]`）。`secret` 字段在 v1 被拒绝：需要密钥的能力应使用连接器，由宿主统一保存与注入。

- 设置页自动生成表单；保存后宿主发送 `config.changed`。
- sidecar 的 `initialize`/每次调用都带当前 `config`。
- 第三方插件的配置需要信任后才可编辑（与连接器一致）。

---

## 9. TypeScript SDK

`plugins/sdk/phi-plugin.mjs` 处理 JSONL 分帧、请求分发、进度与取消：

```js
import { definePlugin } from "./sdk/phi-plugin.mjs";

definePlugin({
  async onInitialize({ protocolVersion, dataDir, config }) {
    console.error(`plugin starting, protocol ${protocolVersion}`);
    return {};
  },
  tools: {
    async echo({ input, context, progress, signal }) {
      progress("working", 0.5);
      return { content: JSON.stringify({ ...input, sessionId: context.sessionId }) };
    },
  },
  hooks: {
    async "run.finished"(payload, config) {
      // observe only
    },
    async "tool.beforeInvoke"(payload) {
      return payload.input.dangerous ? { decision: "deny", reason: "not allowed" } : {};
    },
  },
  connectors: {
    async test({ connection }) {
      return { ok: Boolean(connection?.fields?.token) };
    },
  },
});
```

启动：`node server.mjs`；清单写 `"command": "node", "args": ["./server.mjs"]`。

---

## 10. 调试

```bash
# 安装、启用、查看贡献
phi-headless plugins install ./my-plugin
phi-headless plugins enable com.example.my-plugin
phi-headless plugins trust com.example.my-plugin
phi-headless plugins show com.example.my-plugin

# 观察 sidecar 日志（stderr）
phi-headless --quiet run --message "call my tool"
```

- sidecar 日志带 `[plugin <id>]` 前缀。
- 工具调用失败会在 `plugins show` 的 errors 中显示。
- 手动测试协议：

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}}' \
  | node server.mjs
```

---

## 11. 打包与分发

- 一个目录就是一个插件；不要包含符号链接。
- 包内可执行文件按平台分包（`bin/<target>/…`），清单按平台声明。
- 分发前至少检查：清单校验通过、无绝对路径、无网络下载的可执行代码、scope 最小化。
- 市场/签名是后续项；当前本地安装由用户自行判断来源。

---

## 12. 性能测量

插件系统的关键指标：

| 指标 | 测量方式 |
|---|---|
| 启动/发现 | 解析 N 个清单的耗时；不启动任何进程 |
| 首次调用延迟 | 从 `tool.invoke` 到 sidecar 首次响应（含进程启动） |
| 热调用延迟 | 已启动 sidecar 的往返 |
| 并发吞吐 | 多个 `tool.invoke` 同时在途的完成时间 |
| 上下文成本 | `definitions()` 中 deferred 工具的 schema 大小；`ToolSearch` 激活前后的请求工具数 |
| 内存 | 每个 sidecar 的常驻内存 |

`examples/plugins/echo-tool` 是测量基线。与 MCP 的可比点：MCP 必须先启动 Server、握手并 `tools/list` 才能发现工具；本方案在发现阶段只读清单，进程启动推迟到首次调用。

2026-12-13 本机（Windows 11，debug 构建，Node 侧车为测试用 Rust 回显进程）实测：

| 项目 | 结果 |
|---|---|
| 200 个包 / 600 个延迟工具 / 200 个技能的发现 | 94 ms，未启动任何进程 |
| 延迟工具 schema 总量 | ~131 KB（未激活时不进入模型上下文） |
| sidecar 首次调用（启动 + initialize + call） | 29 ms |
| 热调用延迟 | p50 0.12 ms / p95 0.18 ms |
| 32 路并发调用 | 2.5 ms 总计（0.08 ms/次） |
| MCP 风格基线：每次进程启动 + initialize | p50 4.5 ms / p95 7.9 ms **每 Server**，之后还要 `tools/list` |

发布构建通常会更快；这些数字用于比较架构成本，不作为 SLA。

---

## 13. 常见错误

| 现象 | 原因 |
|---|---|
| 工具不出现 | 插件未启用；工具 deferred 且未被 `ToolSearch` 命中；依赖的连接器未连接 |
| 每次调用都审批 | 插件未信任（`plugin_execution`）；在插件详情里信任，或对工具单独放行 |
| 技能不在提示词 | 插件未启用；技能 frontmatter 的 `name` 非法或与另一插件重名 |
| UI 不渲染 | fence 与渲染器声明不一致；声明式渲染器未信任；`ui.css`/`ui.html` 路径错误 |
| sidecar 启动失败 | 命令不在包内/解释器不在白名单；移动端不允许 sidecar；脚本路径错误 |
| 连接器测试失败 | 未连接；插件未信任；自定义流程的 `connection.test` 返回 `ok:false` |
