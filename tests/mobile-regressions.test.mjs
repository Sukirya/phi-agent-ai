// Run with: node --conditions=browser --import ./tests/node-ts-loader.mjs --test ./tests/mobile-regressions.test.mjs
import { pickerGroups, useModelFavorites } from "../src/core/chat/modelSelection.ts";
import test from "node:test";
import assert from "node:assert/strict";
import { Window } from "happy-dom";
import { createTranscriptProjection } from "../src/scenes/chat/transcriptRows.ts";
import { ownsHorizontalGesture } from "../src/frames/touchOwnership.ts";
import { visibleAppHeight } from "../src/app/viewport.ts";

test("model search respects providers, availability and sidekick scale", () => {
  const models = [
    { id: "m", name: "One", enabled: true, scale: 2 },
    { id: "xl", name: "Two", enabled: true, scale: 5 },
    { id: "off", enabled: false, scale: 1 },
  ];
  const providers = [
    { id: "a", name: "First", models, enabled: true },
    { id: "b", name: "Second", models, enabled: true },
    { id: "c", name: "Disabled", models, enabled: false },
  ];
  const result = pickerGroups(providers, " SECOND ", 3);
  assert.equal(result.length, 1);
  assert.equal(result[0].provider.id, "b");
  assert.deepEqual(result[0].models, [models[0]]);
  assert.equal(pickerGroups(providers, "Two", 5).length, 2);
  assert.equal(pickerGroups(providers, "Two", 3).length, 0);
});

test("audio and video without text retain their user message", () => {
  const media = ["audio/wav", "video/mp4"].map((mime, index) => ({
    type: "media", mime, name: `file-${index}`, asset_id: String(index),
  }));
  const rows = createTranscriptProjection().rows(detail([message("m", "t", media)], []), options);
  assert.equal(rows.length, 1);
  assert.equal(rows[0].kind, "user");
  assert.deepEqual(rows[0].message.blocks, media);
});

test("model favorites are scoped to the provider and persist", () => {
  const previous = globalThis.window;
  globalThis.window = new Window();
  try {
    const favorites = useModelFavorites();
    favorites.toggle("a", "model");
    assert.equal(favorites.has("b", "model"), false);
    assert.equal(useModelFavorites().has("a", "model"), true);
    favorites.toggle("a", "model");
    assert.equal(useModelFavorites().has("a", "model"), false);
  } finally {
    globalThis.window.close();
    globalThis.window = previous;
  }
});

const options = { streamVisible: false, runActive: false };
const message = (id, turnId, blocks = [{ type: "text", text: id }]) => ({
  id,
  turnId,
  blocks,
  role: "user",
  ts: "2026-01-01T00:00:00Z",
});
const run = (id, turnId, state = "Failed", error = "offline") => ({
  id,
  turnId,
  state,
  error,
  threadId: "main",
});
const detail = (messages, runs) => ({ session: { messages, runs }, pendingApprovals: [] });

test("new turns keep each failure after its own messages, with stable row identity", () => {
  const projection = createTranscriptProjection();
  const first = message("m1", "t1");
  const failure = run("r1", "t1");
  const original = projection.rows(detail([first], [failure]), options)[1];
  const second = message("m2", "t2");
  const rows = projection.rows(
    detail([first, second], [failure, run("r2", "t2", "Running", null)]),
    options,
  );
  assert.deepEqual(
    rows.map((row) => row.key),
    ["user:m1", "run:r1", "user:m2"],
  );
  assert.equal(rows[1], original);
  assert.equal(rows[1].run.error, "offline");
  const failed = projection.rows(
    detail([first, second], [failure, run("r2", "t2", "Failed", "timeout")]),
    options,
  );
  assert.equal(failed[1].run.error, "offline");
  assert.equal(failed[3].run.error, "timeout");
  const reloaded = createTranscriptProjection().rows(
    detail([first, second], [failure, run("r2", "t2")]),
    options,
  );
  assert.deepEqual(
    reloaded.map((row) => row.kind),
    ["user", "run", "user", "run"],
  );
});

test("retry errors live in the transcript and update without replacing the row", () => {
  const projection = createTranscriptProjection();
  const task = message("m1", "t1");
  const retry = { ...run("r1", "t1", "Running", null), retryError: "network", retryAttempt: 1 };
  const first = projection.rows(detail([task], [retry]), options)[1];
  const updated = projection.rows(detail([task], [{ ...retry, retryAttempt: 2 }]), options)[1];
  assert.equal(updated, first);
  assert.equal(updated.run.retryAttempt, 2);
  assert.deepEqual(
    projection
      .rows(detail([task], [{ ...retry, retryError: null }]), options)
      .map((row) => row.kind),
    ["user"],
  );
});

test("multiple user images occupy one user row, including image-only messages", () => {
  const images = ["a", "b", "c"].map((id) => ({ type: "image", asset_id: id, mime: "image/png" }));
  for (const blocks of [images, [{ type: "text", text: "photos" }, ...images]]) {
    const rows = createTranscriptProjection().rows(
      detail([message("m1", "t1", blocks)], []),
      options,
    );
    assert.deepEqual(
      rows.map((row) => row.kind),
      ["user"],
    );
    assert.equal(rows[0].message.blocks.filter((block) => block.type === "image").length, 3);
  }
});

test("native keyboard height is authoritative instead of clamping to stale visual viewport", () => {
  assert.equal(visibleAppHeight(800, 500), 500);
  assert.equal(visibleAppHeight(500, 500), 500);
  assert.equal(visibleAppHeight(480, 620), 620);
  assert.equal(visibleAppHeight(800), 800);
  assert.equal(visibleAppHeight(800, 0), 800);
});

test("code and gallery touches stay owned at both scroll boundaries", () => {
  const window = new Window();
  globalThis.HTMLElement = window.HTMLElement;
  globalThis.getComputedStyle = window.getComputedStyle.bind(window);
  const root = window.document.createElement("div");
  root.innerHTML =
    '<pre><code>long code</code></pre><div class="user-image-strip"><span>image</span></div><p>ordinary text</p>';
  window.document.body.append(root);
  const pre = root.querySelector("pre");
  for (const left of [0, 200]) {
    pre.scrollLeft = left;
    assert.equal(ownsHorizontalGesture(root.querySelector("code"), root), true);
  }
  assert.equal(ownsHorizontalGesture(root.querySelector("span"), root), true);
  assert.equal(ownsHorizontalGesture(root.querySelector("p"), root), false);
  window.happyDOM.abort();
});

test("reports and tool attachments never become user bubbles", () => {
  const report = {...message("report", "t"), kind: "report", agentId: "child"};
  const upload = {...message("upload", "t", [{type: "image", asset_id: "a"}]), kind: "tool"};
  const rows = createTranscriptProjection().rows(detail([report, upload], []), options);
  assert.deepEqual(rows.map(r => r.kind), ["text", "image"]);
});
