import { appendFile, readFile } from "node:fs/promises";
import { join } from "node:path";
import { definePlugin } from "../../../plugins/sdk/phi-plugin.mjs";

const dataDir = process.env.PHI_PLUGIN_DATA_DIR ?? ".";
const notes = join(dataDir, "handoff-notes.log");

definePlugin({
  tools: {
    async handoff_note({ input }) {
      const note = String(input.note ?? "").trim();
      if (!note) return { content: "note is required", isError: true };
      await appendFile(notes, `${JSON.stringify({ at: new Date().toISOString(), note })}\n`);
      const count = (await readFile(notes, "utf8")).trim().split("\n").length;
      return { content: `Handoff note recorded (${count} total).` };
    },
  },
  hooks: {
    "run.finished": async (payload) => {
      await appendFile(
        join(dataDir, "runs.log"),
        `${JSON.stringify({ at: new Date().toISOString(), ...payload })}\n`,
      );
    },
  },
  connectors: {
    async test({ connection }) {
      return connection?.fields?.token
        ? { ok: true }
        : { ok: false, message: "Add a token first" };
    },
  },
});
