import { afterEach, expect, spyOn, test } from "bun:test";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { App } from "../src/app/App";
import { env } from "../src/app/env";
import { nav } from "../src/app/nav";
import * as bridge from "../src/bridge";
import { RichHtml, INLINE_UI_MAX_CHARS } from "../src/components/RichHtml";
import { createMarkdownParser, parseBlocks } from "../src/components/markdown/parse";
import { InlineChart, readChartTable } from "../src/components/InlineChart";
import { VirtualTranscript } from "../src/components/VirtualTranscript";
import { MessageImage } from "../src/components/MessageImage";
import { GeneratedImages } from "../src/components/GeneratedImages";
import type { Bootstrap, ImageStatus, ProviderView } from "../src/types";

let dispose: (() => void) | undefined;
let host: HTMLDivElement;
const mocks: ReturnType<typeof spyOn>[] = [];
const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
function mount(build: () => unknown) {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(build as () => never, host);
  return host;
}
afterEach(() => {
  dispose?.();
  dispose = undefined;
  host?.remove();
  for (const mock of mocks.splice(0)) mock.mockRestore();
  nav.settleAt(0);
});

async function mountApp(sessions: Bootstrap["sessions"] = []) {
  mocks.push(
    spyOn(bridge, "getBootstrap").mockResolvedValue({
      lastSessionId: null,
      platform: "web",
      mode: "Normal",
      language: "en",
      preferences: { theme: "system", sendKey: "enter", approvalMode: "standard" },
      providers: [],
      sessions,
    } as unknown as Bootstrap),
  );
  mocks.push(spyOn(bridge, "onPhiEvent").mockResolvedValue(() => {}));
  mocks.push(spyOn(bridge, "onModelStream").mockResolvedValue(() => {}));
  mocks.push(spyOn(bridge, "listProviders").mockResolvedValue([]));
  mount(() => createComponent(App, {}));
  await flush();
}

test("background mode is Android-only and defaults to off", async () => {
  mocks.push(spyOn(env, "platform").mockReturnValue("android"));
  await mountApp();
  nav.showSection("general");
  await flush();
  const control = host.querySelector<HTMLInputElement>('input[role="switch"]');
  expect(control).not.toBeNull();
  expect(control!.checked).toBe(false);
});

test("background mode is hidden on desktop", async () => {
  mocks.push(spyOn(env, "platform").mockReturnValue("windows"));
  await mountApp();
  nav.showSection("general");
  await flush();
  expect(host.querySelector('input[role="switch"]')).toBeNull();
});

test("background setting rolls back when persistence fails", async () => {
  mocks.push(spyOn(env, "platform").mockReturnValue("android"));
  const save = spyOn(bridge, "setAndroidBackgroundEnabled").mockRejectedValue(
    new Error("settings unavailable"),
  );
  mocks.push(save);
  await mountApp();
  nav.showSection("general");
  await flush();
  const control = host.querySelector<HTMLInputElement>('input[role="switch"]')!;
  control.click();
  await flush();
  expect(save).toHaveBeenCalledWith(true);
  expect(control.checked).toBe(false);
});

test("drawer touch gestures open and close via transform state without rAF scrolling", async () => {
  mocks.push(spyOn(env, "frame").mockReturnValue("stack"));
  await mountApp();
  const root = host.querySelector<HTMLDivElement>(".stack-frame")!;
  const pane = host.querySelector<HTMLElement>(".drawer-pane")!;
  const stage = host.querySelector<HTMLElement>(".stage-pane")!;
  Object.defineProperty(pane, "offsetWidth", { configurable: true, value: 320 });
  const requestFrame = spyOn(globalThis, "requestAnimationFrame").mockReturnValue(1);
  mocks.push(requestFrame);
  const touch = (type: string, x: number, y: number) => {
    const event = new Event(type, { bubbles: true, cancelable: true });
    const points = [{ clientX: x, clientY: y }];
    Object.defineProperties(event, {
      touches: { value: type === "touchend" || type === "touchcancel" ? [] : points },
      changedTouches: { value: points },
    });
    stage.dispatchEvent(event);
  };

  // Horizontal right swipe opens the drawer.
  touch("touchstart", 40, 400);
  touch("touchmove", 180, 402);
  expect(root.hasAttribute("data-dragging")).toBe(true);
  touch("touchend", 180, 402);
  expect(root.hasAttribute("data-dragging")).toBe(false);
  expect(root.hasAttribute("data-open")).toBe(true);

  // Horizontal left swipe closes the drawer.
  touch("touchstart", 260, 400);
  touch("touchmove", 100, 402);
  touch("touchend", 100, 402);
  expect(root.hasAttribute("data-open")).toBe(false);

  // Vertical swipe does not open the drawer.
  touch("touchstart", 60, 400);
  touch("touchmove", 62, 560);
  touch("touchend", 62, 560);
  expect(root.hasAttribute("data-open")).toBe(false);
  expect(requestFrame).not.toHaveBeenCalled();
});

test("provider draft and input identity survive headers typing and both frames", async () => {
  const [frame, setFrame] = createSignal<"split" | "stack">("split");
  mocks.push(spyOn(env, "frame").mockImplementation(frame));
  await mountApp();
  nav.showSection("providers");
  await flush();
  const page = { kind: "provider", pool: "chat", providerId: null } as const;
  nav.push(page);
  await flush();
  const addHeader = [...host.querySelectorAll("button")].find(
    (button) => button.textContent?.trim() === "Add header",
  )!;
  expect(addHeader).toBeTruthy();
  addHeader.click();
  const input = host.querySelector<HTMLInputElement>('input[aria-label="Header"]')!;
  input.focus();
  input.value = "X-Request";
  input.dispatchEvent(new Event("input", { bubbles: true }));
  expect(host.querySelector('input[aria-label="Header"]')).toBe(input);
  expect(document.activeElement).toBe(input);
  expect(nav.isGuarded(page)).toBe(true);
  setFrame("stack");
  await flush();
  expect(host.querySelector('input[aria-label="Header"]')).toBe(input);
  expect(input.value).toBe("X-Request");
  expect(nav.isGuarded(page)).toBe(true);
  setFrame("split");
  await flush();
  expect(host.querySelector('input[aria-label="Header"]')).toBe(input);
});

test("oversized HTML is rejected before parsing its source", () => {
  const parse = spyOn(DOMParser.prototype, "parseFromString");
  mocks.push(parse);
  mount(() => RichHtml({ html: "x".repeat(INLINE_UI_MAX_CHARS + 1) }));
  expect(host.textContent).toContain("too large");
  expect(parse.mock.calls.every(([source]) => String(source).length <= INLINE_UI_MAX_CHARS)).toBe(
    true,
  );
});

test("identical inline forms have independent message state, including remounts", () => {
  const html =
    '<script type="application/json" data-ui-state>{"n":0}</script><button aria-label="Increment" data-ui-set="n = n + 1">+</button><p>{{n}}</p>';
  mount(() => RichHtml({ html, stateKey: "message-a" }));
  host.querySelector("button")!.click();
  expect(host.querySelector("p")!.textContent).toBe("1");
  dispose!();
  host.remove();
  mount(() => RichHtml({ html, stateKey: "message-b" }));
  expect(host.querySelector("p")!.textContent).toBe("0");
  expect(host.querySelector("button")!.getAttribute("aria-label")).toBe("Increment");
  dispose!();
  host.remove();
  mount(() => RichHtml({ html, stateKey: "message-a" }));
  expect(host.querySelector("p")!.textContent).toBe("1");
});

test("incremental Markdown matches full parsing while retaining completed blocks", () => {
  const parse = createMarkdownParser();
  const prefix = "# Heading\n\nFirst paragraph\n\n";
  const first = parse(prefix);
  const next = parse(prefix + "Another paragraph");
  expect(next[0]).toBe(first[0]);
  const source =
    prefix +
    "Another paragraph\n\n~~~html\n<p>hello</p>\n~~~\n\n| Key | Value |\n| --- | --- |\n| A | 1 |";
  for (let i = 1; i <= source.length; i++)
    expect(parse(source.slice(0, i))).toEqual(parseBlocks(source.slice(0, i).split("\n")));
});

test("charts reject missing values and oversized series and draw negative bars", () => {
  const table = document.createElement("table");
  table.innerHTML =
    "<thead><tr><th>Key</th><th>Value</th></tr></thead><tbody><tr><td>A</td><td>-5</td></tr><tr><td>B</td><td>8</td></tr></tbody>";
  const data = readChartTable(table)!;
  mount(() => InlineChart({ data }));
  expect(
    [...host.querySelectorAll("rect")].every((rect) => Number(rect.getAttribute("height")) > 0),
  ).toBe(true);
  table.querySelector("td")!.nextElementSibling!.textContent = "unknown";
  expect(readChartTable(table)).toBeNull();
  table.querySelector("tbody")!.innerHTML = "<tr><td>A</td><td>1</td></tr>".repeat(401);
  expect(readChartTable(table)).toBeNull();
});

test("focus keeps long transcripts windowed", async () => {
  const scroll = document.createElement("div");
  const rows = Array.from({ length: 1000 }, (_, index) => ({ key: String(index) }));
  mount(() => {
    host.append(scroll);
    return createComponent(VirtualTranscript, {
      rows,
      scroll: () => scroll,
      estimate: () => 100,
      revision: () => 0,
      render: (row) => {
        const button = document.createElement("button");
        button.textContent = row.key;
        return button;
      },
    });
  });
  scroll.append(...host.querySelectorAll(".virtual-list"));
  await flush();
  scroll.querySelector("button")!.focus();
  await flush();
  expect(scroll.querySelectorAll(".virtual-row").length).toBeLessThan(30);
});

test("image loading errors stay local and generated assets expose previews", async () => {
  let intersect!: IntersectionObserverCallback;
  mocks.push(
    spyOn(globalThis, "IntersectionObserver").mockImplementation(function (
      callback: IntersectionObserverCallback,
    ) {
      intersect = callback;
      return { observe() {}, disconnect() {} } as unknown as IntersectionObserver;
    }),
  );
  mocks.push(spyOn(bridge, "imageAssetDataUrl").mockRejectedValue(new Error("missing image")));
  mount(() => MessageImage({ assetId: "missing", alt: "Example" }));
  intersect([{ isIntersecting: true } as IntersectionObserverEntry], {} as IntersectionObserver);
  await flush();
  expect(host.textContent).toContain("Retry");
  dispose!();
  host.remove();
  mount(() =>
    GeneratedImages({
      result: {
        content: JSON.stringify({
          assets: [{ assetId: "new-image", model: "image-model", promptPreview: "Example" }],
        }),
        isError: false,
      },
      running: false,
    }),
  );
  expect(host.querySelectorAll("figure").length).toBe(1);
  expect(host.textContent).toContain("image-model");
});

test("returning to providers refreshes the retained overview", async () => {
  await mountApp();
  const list = spyOn(bridge, "listProviders").mockResolvedValue([]);
  mocks.push(list);
  nav.showSection("providers");
  await flush();
  nav.push({ kind: "provider", pool: "chat", providerId: null });
  await flush();
  list.mockResolvedValue([
    { id: "p", name: "Saved provider", protocol: "openai_chat", models: [] },
  ] as unknown as ProviderView[]);
  nav.back();
  await flush();
  expect(host.querySelector(".provider-name")?.textContent).toBe("Saved provider");
});

test("role edits register a leave guard and saving commits the draft", async () => {
  const status = {
    enabled: false,
    model: "initial",
    providerId: null,
    maxSize: null,
    egressGranted: false,
    ready: false,
    configured: false,
    reason: null,
  } as ImageStatus;
  mocks.push(spyOn(bridge, "getImageStatus").mockResolvedValue(status));
  const save = spyOn(bridge, "configureImage").mockImplementation(async (input) => ({
    ...status,
    ...input,
  }));
  mocks.push(save);
  await mountApp();
  const page = { kind: "role", role: "image" } as const;
  nav.openSettings();
  nav.push(page);
  await flush();
  const model = host.querySelector<HTMLInputElement>('input[aria-label="Primary model"]')!;
  expect(nav.isGuarded(page)).toBe(false);
  model.value = "updated";
  model.dispatchEvent(new Event("input", { bubbles: true }));
  expect(nav.isGuarded(page)).toBe(true);
  nav.settleAt(0);
  expect(nav.top()).toBe(page);
  [...host.querySelectorAll("button")]
    .find((button) => button.textContent?.trim() === "Save")!
    .click();
  await flush();
  expect(save.mock.calls[0][0].model).toBe("updated");
  expect(save.mock.calls[0][0].maxSize).toBeNull();
  expect(save.mock.calls[0][0]).not.toHaveProperty("maxBytes");
  expect(nav.isGuarded(page)).toBe(false);
  nav.back();
  await flush();
  expect(nav.pages()).toHaveLength(0);
});

test("artifact read failures show a local retry and recover", async () => {
  const read = spyOn(bridge, "readArtifact")
    .mockRejectedValueOnce(new Error("artifact missing"))
    .mockResolvedValue({ kind: "text", content: "Recovered artifact", truncated: false });
  mocks.push(read);
  await mountApp();
  nav.openArtifact({
    title: "Example",
    path: "example.txt",
    name: "example.txt",
    mime: "text/plain",
    kind: "text",
    bytes: 20,
  });
  await flush();
  expect(host.querySelector(".crash-screen")).toBeNull();
  expect(host.querySelector(".artifact-error-banner")?.textContent).toContain("artifact missing");
  host.querySelector<HTMLButtonElement>(".artifact-error-banner button")!.click();
  await flush();
  expect(host.querySelector(".artifact-text")?.textContent).toBe("Recovered artifact");
});

test("memory loading failure is distinct from an empty list and can retry", async () => {
  mocks.push(
    spyOn(bridge, "listMemories")
      .mockRejectedValueOnce(new Error("memory offline"))
      .mockResolvedValue([]),
  );
  mocks.push(
    spyOn(bridge, "getMemoryStats").mockResolvedValue({ total: 0, active: 0, episodes: 0 }),
  );
  await mountApp();
  nav.showSection("memory");
  await flush();
  const error = host.querySelector<HTMLElement>('.settings-empty[role="alert"]')!;
  expect(error.textContent).toContain("memory offline");
  error.querySelector<HTMLButtonElement>("button")!.click();
  await flush();
  expect(host.querySelector('.settings-empty[role="alert"]')).toBeNull();
  expect(host.querySelector(".memory-stats")).toBeTruthy();
});

test("session history mounts in batches and search includes older sessions", async () => {
  const sessions = Array.from({ length: 101 }, (_, index) => ({
    id: String(index),
    title: "Chat " + index,
    updatedAt: "2026-12-06T00:00:00Z",
  })) as Bootstrap["sessions"];
  await mountApp(sessions);
  expect(host.querySelectorAll(".session-row")).toHaveLength(50);
  const more = [...host.querySelectorAll(".sidebar-list button")].find(
    (button) => button.textContent?.trim() === "Show more",
  ) as HTMLButtonElement;
  more.click();
  expect(host.querySelectorAll(".session-row")).toHaveLength(100);
  const search = host.querySelector<HTMLInputElement>(".sidebar-search input")!;
  search.value = "Chat 100";
  search.dispatchEvent(new Event("input", { bubbles: true }));
  expect(host.querySelectorAll(".session-row")).toHaveLength(1);
  expect(host.querySelector(".session-row")?.textContent).toContain("Chat 100");
});

test("generated image figures retain identity when snapshots repeat the same result", () => {
  const content = JSON.stringify({ assets: [{ assetId: "stable-image", model: "image-model" }] });
  const [result, setResult] = createSignal({ content, isError: false });
  mount(() =>
    createComponent(GeneratedImages, {
      get result() {
        return result();
      },
      running: false,
    }),
  );
  const figure = host.querySelector("figure");
  setResult({ content, isError: false });
  expect(host.querySelector("figure")).toBe(figure);
});
