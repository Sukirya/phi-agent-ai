// A hook-only plugin: no tools, no UI. It records completed runs.
import { appendFile, mkdir } from "node:fs/promises";
import { dirname, join } from "node:path";
import { definePlugin } from "../../../plugins/sdk/phi-plugin.mjs";

const dataDir = process.env.PHI_PLUGIN_DATA_DIR ?? ".";

async function record(event, payload, config) {
  const name = String(config.logFile || "notifications.log").replace(/[\/]/g, "_");
  const file = join(dataDir, name);
  await mkdir(dirname(file), { recursive: true });
  const line = JSON.stringify({
    at: new Date().toISOString(),
    event,
    sessionId: payload.sessionId,
    runId: payload.runId,
    status: payload.status,
    error: payload.error,
  });
  await appendFile(file, `${line}\n`, "utf8");
}

definePlugin({
  hooks: {
    "run.finished": (payload, config) => record("run.finished", payload, config),
    "agent.finished": (payload, config) => record("agent.finished", payload, config),
  },
});
