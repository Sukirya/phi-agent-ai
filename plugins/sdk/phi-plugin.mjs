// Phi Agent plugin SDK (sidecar protocol v1).
//
// A plugin is one long-lived process. The host writes one JSON-RPC 2.0 object
// per line to stdin and reads one object per line from stdout. stderr is the
// log channel. This module hides the framing, request correlation, progress
// notifications and cancellation plumbing.
//
//   import { definePlugin } from "@phi/plugin-sdk";
//   definePlugin({
//     async onInitialize(init) { ... },
//     tools: {
//       async echo({ input, progress }) {
//         progress("working", 0.5);
//         return { content: JSON.stringify(input) };
//       },
//     },
//     hooks: {
//       "run.finished": async (payload, config) => { ... },
//     },
//     connectors: {
//       async test({ connection }) { return { ok: true }; },
//     },
//   });
//
// A tool returns a string (plain text) or `{ content, isError?, images? }`
// where images are `[{ mime, data: "<base64>" }]`.

import { createInterface } from "node:readline";

const PROTOCOL_VERSION = 1;

export function definePlugin(options = {}) {
  const tools = options.tools ?? {};
  const hooks = options.hooks ?? {};
  const connectors = options.connectors ?? {};
  const config = {};
  let pluginId = options.id ?? "";
  let closed = false;
  const inflight = new Map();

  const send = (message) => {
    if (closed) return;
    process.stdout.write(`${JSON.stringify(message)}\n`);
  };
  const notify = (method, params) => send({ jsonrpc: "2.0", method, params });
  const log = (message) => process.stderr.write(`[${pluginId}] ${message}\n`);

  const progress = (callId, message, fraction) => {
    if (!callId) return;
    notify("tool.progress", {
      callId,
      message: message ?? null,
      fraction: typeof fraction === "number" ? fraction : null,
    });
  };

  const reply = (id, result) => send({ jsonrpc: "2.0", id, result });
  const fail = (id, message, code = -32000) =>
    send({ jsonrpc: "2.0", id, error: { code, message: String(message) } });

  async function handle(message) {
    const { id, method, params } = message;
    if (!method) return;
    if (method === "initialize") {
      pluginId = params?.pluginId ?? pluginId;
      Object.assign(config, params?.config ?? {});
      const extra = await options.onInitialize?.(params ?? {});
      reply(id, {
        protocolVersion: PROTOCOL_VERSION,
        pluginId,
        ...(extra && typeof extra === "object" ? extra : {}),
      });
      return;
    }
    if (method === "shutdown") {
      closed = true;
      await options.onShutdown?.();
      process.exit(0);
    }
    if (method === "$/cancel") {
      options.onCancel?.(params ?? {});
      return;
    }
    if (method === "config.changed") {
      Object.assign(config, params?.config ?? {});
      options.onConfigChanged?.(config);
      return;
    }
    if (method === "hook") {
      const handler = hooks[params?.event];
      if (!handler) {
        reply(id, {});
        return;
      }
      const result = await handler(params?.payload ?? {}, params?.config ?? config, {
        pluginId,
      });
      reply(id, result ?? {});
      return;
    }
    if (method === "tool.invoke") {
      const name = params?.tool;
      const handler = tools[name];
      if (!handler) throw new Error(`Unknown tool: ${name}`);
      const callId = params?.callId;
      const controller = new AbortController();
      inflight.set(callId, controller);
      try {
        const result = await handler({
          input: params?.input ?? {},
          context: params?.context ?? {},
          connection: params?.connection ?? null,
          config: params?.config ?? config,
          signal: controller.signal,
          progress: (message, fraction) => progress(callId, message, fraction),
          log,
        });
        reply(id, normalizeToolResult(result));
      } finally {
        inflight.delete(callId);
      }
      return;
    }
    if (method?.startsWith("connection.")) {
      const handler = connectors[method.slice("connection.".length)];
      if (!handler) {
        reply(id, method === "connection.test" ? { ok: true } : {});
        return;
      }
      const result = await handler({
        params,
        config,
        connection: params?.connection ?? null,
        log,
      });
      reply(id, result ?? {});
      return;
    }
    fail(id, `Unknown method: ${method}`, -32601);
  }

  function normalizeToolResult(result) {
    if (typeof result === "string") return { content: result };
    if (result && typeof result === "object") {
      return {
        content: result.content ?? "",
        isError: Boolean(result.isError),
        ...(result.images ? { images: result.images } : {}),
      };
    }
    return { content: String(result ?? "") };
  }

  const reader = createInterface({ input: process.stdin, crlfDelay: Infinity });
  reader.on("line", (line) => {
    if (!line.trim()) return;
    let message;
    try {
      message = JSON.parse(line);
    } catch (error) {
      log(`invalid JSON from host: ${error.message}`);
      return;
    }
    if (message.id === undefined || !message.method) return;
    Promise.resolve(handle(message)).catch((error) => {
      fail(message.id, error?.stack ?? error);
    });
  });
  reader.on("close", () => {
    closed = true;
    process.exit(0);
  });
  process.on("uncaughtException", (error) => log(`uncaught: ${error.stack ?? error}`));
  process.on("unhandledRejection", (error) => log(`unhandled: ${error}`));

  return { notify, log };
}
