import { afterEach, expect, test } from "bun:test";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { Markdown } from "../src/components/Markdown";
import { parseBlocks, parseInline } from "../src/components/markdown/parse";
import { ActivityGroup } from "../src/scenes/chat/ActivityGroup";
import { createTranscriptProjection } from "../src/scenes/chat/transcriptRows";
import type { SessionDetail } from "../src/types";

let dispose: (() => void) | undefined;
let host: HTMLDivElement;
afterEach(() => {
  dispose?.();
  host?.remove();
});
function mount(build: () => unknown) {
  host = document.createElement("div");
  document.body.append(host);
  dispose = render(build as () => never, host);
  return host;
}

test("math delimiters preserve code and escaped currency", () => {
  expect(parseInline("$x^2$ and \\(y\\)").filter((n) => n.kind === "math")).toHaveLength(2);
  expect(parseInline("`$x$` and \\$5 and $10").filter((n) => n.kind === "math")).toHaveLength(0);
  expect(parseBlocks(["$$", "x^2", "$$", "after"])).toEqual([
    { kind: "math", source: "x^2" },
    { kind: "paragraph", lines: ["after"] },
  ]);
  expect(parseBlocks(["\\[x\\]"])).toEqual([{ kind: "math", source: "x" }]);
});

test("KaTeX renders inline and display math without trusted HTML commands", async () => {
  mount(() =>
    createComponent(Markdown, {
      text: "$x^2$\n\n$$\\frac{1}{2}$$\n\n$\\href{javascript:alert(1)}{bad}$",
    }),
  );
  await new Promise((resolve) => setTimeout(resolve, 20));
  expect(host.querySelectorAll(".katex").length).toBeGreaterThanOrEqual(2);
  expect(host.querySelector(".math-display .katex-display")).not.toBeNull();
  expect(host.querySelector('a[href^="javascript:"]')).toBeNull();
});

test("Mermaid source stays visible while awaiting a safe render", () => {
  mount(() => createComponent(Markdown, { text: "```mermaid\ngraph TD\nA --> B\n```" }));
  expect(host.querySelector(".mermaid-diagram")?.textContent).toContain("A --> B");
});

test("appending calls preserves both group and tool disclosure DOM", () => {
  const projection = createTranscriptProjection();
  const options = { runActive: true, streamVisible: false };
  const detail = (count: number) =>
    ({
      session: {
        id: "disclosure-test",
        messages: [
          {
            id: "m-stable",
            role: "assistant",
            ts: "2026-01-01T00:00:00Z",
            blocks: Array.from({ length: count }, (_, i) => ({
              type: "tool_use",
              id: `call-${i}`,
              name: "Read",
              input: { file_path: `file-${i}` },
            })),
          },
        ],
      },
      pendingApprovals: [],
    }) as unknown as SessionDetail;
  const row = projection.rows(detail(1), options)[0];
  if (row.kind !== "group") throw new Error("Missing group");
  mount(() =>
    createComponent(ActivityGroup, {
      groupKey: row.key,
      get items() {
        return row.items;
      },
      resultFor: () => undefined,
      runActive: () => true,
    }),
  );
  const group = host.querySelector<HTMLDetailsElement>(".activity")!;
  const tool = host.querySelector<HTMLDetailsElement>(".step-details")!;
  tool.open = true;
  tool.dispatchEvent(new Event("toggle"));
  projection.rows(detail(2), options);
  expect(host.querySelector(".activity")).toBe(group);
  expect(host.querySelector(".step-details")).toBe(tool);
  expect(tool.open).toBe(true);
  expect(host.querySelectorAll(".step-details")).toHaveLength(2);
});

test("normal tool failure stays collapsed without a danger badge", () => {
  mount(() =>
    createComponent(ActivityGroup, {
      groupKey: "quiet-failure",
      items: [{ kind: "tool", key: "failed", toolUseId: "failed", name: "Read", input: {} }],
      resultFor: () => ({ content: "not found", isError: true }),
      runActive: () => false,
    }),
  );
  expect(host.querySelector<HTMLDetailsElement>(".activity")?.open).toBe(false);
  expect(host.querySelector('[data-tone="danger"]')).toBeNull();
});
