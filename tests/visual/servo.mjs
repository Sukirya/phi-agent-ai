// Run the actual Solid UI with fixture data and a prebuilt Servo shell.
// From the project root: node tests/visual/servo.mjs <path-to-servoshell>
import { spawn, execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { setTimeout as delay } from "node:timers/promises";
import { build, preview } from "vite";

const binary = process.argv[2] || process.env.SERVO_PATH;
if (!binary) throw new Error("Pass a path to servoshell or set SERVO_PATH.");
const output = resolve(".visual/servo");
const outDir = resolve(output, "site");
const harness = "tests/visual/harness.html";
const port = 14000 + (process.pid % 10000);
const driver = `http://127.0.0.1:${port}`;
const version = execFileSync(binary, ["--version"], { encoding: "utf8" }).trim();
console.log(version);
mkdirSync(output, { recursive: true });
await build({
  logLevel: "error",
  build: { outDir, rolldownOptions: { input: resolve(harness) } },
});
const server = await preview({ build: { outDir }, preview: { host: "127.0.0.1", port: 0 } });
const page = `http://127.0.0.1:${server.httpServer.address().port}/${harness}`;
const shell = spawn(
  binary,
  ["--headless", `--webdriver=${port}`, "--window-size=1100x760", "about:blank"],
  { windowsHide: true, stdio: "inherit" },
);
let session = "";
async function request(path, body) {
  const result = await fetch(driver + session + path, {
    method: body ? "POST" : "GET",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify(body),
    signal: AbortSignal.timeout(15000),
  });
  const { value } = await result.json();
  if (!result.ok) throw new Error(`${path} ${JSON.stringify(value)}`);
  return value;
}
function inspect() {
  const chat = document.querySelector(".transcript");
  return {
    ready: document.documentElement.dataset.visualReady === "1",
    errors: window.__visualErrors,
    viewport: [innerWidth, innerHeight],
    settings: !!document.querySelector(".settings-page"),
    artifact: !!document.querySelector(".artifact-card"),
    chat: chat && [chat.clientWidth, chat.clientHeight, chat.scrollHeight],
    composer: !!document.querySelector(".composer-input"),
    rows: document.querySelectorAll(".virtual-row").length,
    missingAPIs: ["ResizeObserver", "IntersectionObserver", "visualViewport", "WebSocket"].filter(
      (name) => !(name in window),
    ),
  };
}
try {
  for (let i = 0; i < 80; i++) {
    if (shell.exitCode !== null) throw new Error(`Servo exited with ${shell.exitCode}`);
    if ((await request("/status").catch(() => null))?.ready) break;
    await delay(100);
  }
  const { sessionId, capabilities } = await request("/session", { capabilities: {} });
  if (capabilities.browserName !== "servo") throw new Error("Expected Servo WebDriver");
  session = `/session/${sessionId}`;
  for (const scenario of ["transcript", "long", "settings"]) {
    await request("/url", { url: `${page}?scenario=${scenario}&lang=zh-CN&motion=reduced` });
    let state;
    for (let i = 0; i < 30; i++) {
      await delay(200);
      state = await request("/execute/sync", { script: `return (${inspect})();`, args: [] });
      const mounted =
        scenario === "settings"
          ? state.settings
          : state.composer &&
            state.chat?.[1] > 0 &&
            (scenario === "long"
              ? state.rows > 0 && state.chat[2] > state.chat[1]
              : state.artifact);
      if ((state.ready && mounted) || state.errors?.length) break;
      if (i === 29) process.exitCode = 1;
    }
    console.log(scenario, state);
    writeFileSync(
      resolve(output, `${scenario}.json`),
      JSON.stringify({ version, ...state }, null, 2),
    );
    if (state.errors?.length) process.exitCode = 1;
    // Servo may time out waiting for a stable frame on the virtualized list.
    if (scenario === "transcript") {
      const png = await request("/screenshot");
      writeFileSync(resolve(output, "transcript.png"), Buffer.from(png, "base64"));
    }
  }
} finally {
  shell.kill();
  await server.close();
}
