# Phi Agent plugin SDK

A small, dependency-free Node.js helper for writing Phi Agent sidecar plugins.
It implements the newline-delimited JSON-RPC protocol, request dispatch,
progress notifications and cancellation plumbing, so a plugin only describes
its tools, hooks and connector flows.

```js
import { definePlugin } from "./phi-plugin.mjs";

definePlugin({
  tools: {
    async echo({ input, context, progress }) {
      progress("working", 0.5);
      return { content: JSON.stringify({ ...input, sessionId: context.sessionId }) };
    },
  },
});
```

## Plugin package

```
my-plugin/
├── plugin.json
├── server.mjs
└── skills/my-skill/SKILL.md
```

```json
{
  "id": "com.example.echo",
  "name": "Echo",
  "version": "1.0.0",
  "apiVersion": 1,
  "platforms": ["desktop", "server", "headless"],
  "runtime": { "kind": "sidecar", "command": "node", "args": ["./server.mjs"] },
  "tools": [{
    "name": "echo",
    "description": "Echo text back.",
    "inputSchema": {
      "type": "object",
      "properties": { "text": { "type": "string" } },
      "required": ["text"]
    },
    "sideEffect": "none",
    "deferred": true
  }]
}
```

## Handler context

Every tool receives:

| field | meaning |
|---|---|
| `input` | parsed tool arguments |
| `context` | session/turn/run/agent ids, workspace, role, work mode |
| `connection` | connector credentials when the tool declares `connector` |
| `config` | current plugin settings |
| `signal` | `AbortSignal` (host cancellation) |
| `progress(message, fraction?)` | throttled progress notification |
| `log(message)` | stderr logging |

Return a string or `{ content, isError?, images? }`. Images are
`[{ mime, data: "<base64>" }]`.

## Hooks

```js
definePlugin({
  hooks: {
    "context.assemble": async (payload, config) => ({ systemAppend: "Extra guidance." }),
    "tool.beforeInvoke": async (payload) => ({ decision: "allow" }),
    "tool.afterInvoke": async (payload) => ({
      output: { content: payload.output.content },
    }),
    "run.finished": async (payload) => { /* observe */ },
  },
});
```

Hook outputs are documented in `docs/30-extension/plugin-development.md` §5.

## Connectors

```js
definePlugin({
  connectors: {
    async begin() { return { url: "https://…", instructions: "…" }; },
    async complete({ params }) { return { account: "me" }; },
    async test({ connection }) { return { ok: Boolean(connection?.accessToken) }; },
    async revoke() { return {}; },
  },
});
```

API-key and OAuth2 connectors normally need no code; only `custom` connectors
implement these methods.

## Debugging

- stdout is the protocol: never `console.log` there. Use `console.error` or the
  `log()` helper.
- Test the handshake manually:

```bash
printf '%s\n' '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":1}}' \
  | node server.mjs
```

- Install and inspect:

```bash
phi-headless plugins install ./my-plugin
phi-headless plugins trust com.example.echo
phi-headless plugins show com.example.echo
```
