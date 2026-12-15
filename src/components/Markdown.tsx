import { toast } from "@rya-ui/solid";
import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  createUniqueId,
  onCleanup,
  type JSX,
} from "solid-js";
import { t } from "../i18n";
import { platform } from "../platform";
import { IconCheck, IconCopy } from "./Icons";
import {
  createMarkdownParser,
  parseBlocks,
  parseInline,
  type BlockNode,
  type InlineNode,
} from "./markdown/parse";
import { MathFormula, MermaidDiagram } from "./Scientific";
import { RichHtml } from "./RichHtml";

function openExternal(url: string, onOpenUrl?: (url: string) => void) {
  if (onOpenUrl) {
    onOpenUrl(url);
    return;
  }
  void platform.openExternal(url).catch(() => undefined);
}

async function writeClipboard(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function CopyButton(props: { text: string; class?: string }) {
  const [copied, setCopied] = createSignal(false);
  let timer: number | undefined;

  onCleanup(() => {
    if (timer) window.clearTimeout(timer);
  });

  async function copy(event: MouseEvent) {
    event.stopPropagation();
    if (!(await writeClipboard(props.text))) return;
    setCopied(true);
    toast(t("common.copiedToClipboard"));
    if (timer) window.clearTimeout(timer);
    timer = window.setTimeout(() => setCopied(false), 1500);
  }

  return (
    <button
      type="button"
      class={`code-copy ${props.class ?? ""}`.trim()}
      onClick={(event) => void copy(event)}
    >
      <Show when={copied()} fallback={<IconCopy />}>
        <IconCheck />
      </Show>
      <span>{copied() ? t("common.copied") : t("common.copy")}</span>
    </button>
  );
}

// ─────────────────────────── inline rendering ───────────────────────────

type InlineContext = { onOpenUrl?: (url: string) => void };

function renderInline(nodes: InlineNode[], context: InlineContext): JSX.Element[] {
  return nodes.map((node) => {
    switch (node.kind) {
      case "text":
        return node.value;
      case "math":
        return <MathFormula source={node.value} />;
      case "code":
        return <code class="prose-code">{node.value}</code>;
      case "link":
        return (
          <a
            class="prose-link"
            href={node.url}
            title={node.url}
            onClick={(event) => {
              event.preventDefault();
              openExternal(node.url, context.onOpenUrl);
            }}
          >
            {renderInline(node.label, context)}
          </a>
        );
      case "strong":
        return <strong>{renderInline(node.children, context)}</strong>;
      case "del":
        return <del>{renderInline(node.children, context)}</del>;
      case "em":
        return <em>{renderInline(node.children, context)}</em>;
    }
  });
}

function Inline(props: { text: string } & InlineContext) {
  return <>{renderInline(parseInline(props.text), { onOpenUrl: props.onOpenUrl })}</>;
}

// ─────────────────────────── block rendering ───────────────────────────

function CodeBlock(props: { lang: string; code: string }) {
  return (
    <div class="code-block">
      <div class="code-head">
        <span class="code-lang mono">{props.lang || t("markdown.code")}</span>
        <CopyButton text={props.code} />
      </div>
      <pre class="code-pre">
        <code>{props.code}</code>
      </pre>
    </div>
  );
}

function ListItems(props: {
  items: string[][];
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
  stateKey?: string;
}) {
  return (
    <For each={props.items}>
      {(item, index) => (
        <li>
          <Show when={item.length > 1} fallback={<Inline text={item[0] ?? ""} />}>
            <BlockList
              stateKey={props.stateKey + ":item:" + index()}
              blocks={parseBlocks(item)}
              onOpenUrl={props.onOpenUrl}
              onSend={props.onSend}
            />
          </Show>
        </li>
      )}
    </For>
  );
}

function renderBlock(
  block: BlockNode,
  props: {
    onOpenUrl?: (url: string) => void;
    onSend?: (text: string) => void;
    stateKey?: string;
  },
) {
  switch (block.kind) {
    case "paragraph":
      return (
        <p class="prose-p">
          <For each={block.lines}>
            {(line, position) => (
              <>
                <Show when={position() > 0}>
                  <br />
                </Show>
                <Inline text={line} onOpenUrl={props.onOpenUrl} />
              </>
            )}
          </For>
        </p>
      );
    case "heading": {
      const level = block.level;
      const content = <Inline text={block.text} onOpenUrl={props.onOpenUrl} />;
      switch (level) {
        case 1:
          return <h1 class="prose-h">{content}</h1>;
        case 2:
          return <h2 class="prose-h">{content}</h2>;
        case 3:
          return <h3 class="prose-h">{content}</h3>;
        case 4:
          return <h4 class="prose-h">{content}</h4>;
        case 5:
          return <h5 class="prose-h">{content}</h5>;
        default:
          return <h6 class="prose-h">{content}</h6>;
      }
    }
    case "math":
      return <MathFormula source={block.source} display />;
    case "code":
      if (block.lang.toLowerCase() === "mermaid") return <MermaidDiagram source={block.code} />;
      if (["math", "latex", "tex"].includes(block.lang.toLowerCase()))
        return <MathFormula source={block.code} display />;
      return <CodeBlock lang={block.lang} code={block.code} />;
    case "html":
      return (
        <RichHtml
          stateKey={props.stateKey}
          html={block.html}
          onOpenUrl={props.onOpenUrl}
          onSend={props.onSend}
        />
      );
    case "quote":
      return (
        <blockquote class="prose-quote">
          <BlockList
            stateKey={props.stateKey + ":quote"}
            blocks={parseBlocks(block.lines)}
            onOpenUrl={props.onOpenUrl}
            onSend={props.onSend}
          />
        </blockquote>
      );
    case "list":
      return (
        <Show
          when={block.ordered}
          fallback={
            <ul class="prose-list">
              <ListItems
                stateKey={props.stateKey}
                items={block.items}
                onOpenUrl={props.onOpenUrl}
                onSend={props.onSend}
              />
            </ul>
          }
        >
          <ol class="prose-list prose-ol" start={block.start}>
            <ListItems
              stateKey={props.stateKey}
              items={block.items}
              onOpenUrl={props.onOpenUrl}
              onSend={props.onSend}
            />
          </ol>
        </Show>
      );
    case "rule":
      return <hr class="prose-hr" />;
    case "table":
      return (
        <div class="prose-table-wrap">
          <table class="prose-table">
            <thead>
              <tr>
                <For each={block.header}>
                  {(cell) => (
                    <th>
                      <Inline text={cell} onOpenUrl={props.onOpenUrl} />
                    </th>
                  )}
                </For>
              </tr>
            </thead>
            <tbody>
              <For each={block.rows}>
                {(row) => (
                  <tr>
                    <For each={row}>
                      {(cell) => (
                        <td>
                          <Inline text={cell} onOpenUrl={props.onOpenUrl} />
                        </td>
                      )}
                    </For>
                  </tr>
                )}
              </For>
            </tbody>
          </table>
        </div>
      );
    default:
      return null;
  }
}

function BlockList(props: {
  blocks: BlockNode[];
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
  stateKey?: string;
  streaming?: boolean;
}) {
  const key = props.stateKey ?? createUniqueId();
  return (
    <For each={props.blocks}>
      {(block, index) => (
        <div
          class="stream-block"
          data-settled={props.streaming && index() < props.blocks.length - 1 ? "" : undefined}
        >
          {renderBlock(block, {
            stateKey: key + ":" + index(),
            onOpenUrl: props.onOpenUrl,
            onSend: props.onSend,
          })}
        </div>
      )}
    </For>
  );
}

export function Markdown(props: {
  text: string;
  streaming?: boolean;
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
  stateKey?: string;
}) {
  const parse = createMarkdownParser();
  const key = props.stateKey ?? createUniqueId();
  const blocks = createMemo(() => parse(props.text));
  let prose!: HTMLDivElement;
  let previous = "";
  createEffect(() => {
    const text = props.text;
    if (!props.streaming || !prose) return;
    const start = text.startsWith(previous) ? previous.length : text.length;
    previous = text;
    if (start === text.length || document.documentElement.dataset.motion === "reduced") return;
    // Animate only the newly rendered suffix; do not mutate Solid's text nodes.
    const tail = prose.lastElementChild;
    if (!tail || tail.querySelector("pre, .katex, svg, iframe") || !tail.animate) return;
    const walker = document.createTreeWalker(tail, NodeFilter.SHOW_TEXT);
    let node: Node | null = walker.lastChild();
    while (node && node.lastChild) node = node.lastChild;
    if (!(node instanceof Text) || !node.length) return;
    const range = document.createRange();
    range.setStart(node, Math.max(0, node.length - (text.length - start)));
    range.setEnd(node, node.length);
    const rect = range.getClientRects()[0];
    if (!rect) return;
    const box = tail.getBoundingClientRect();
    const y = Math.max(0, rect.top - box.top);
    const x = Math.max(0, rect.left - box.left);
    const mask = `linear-gradient(#000 0 0) top / 100% ${y}px no-repeat, linear-gradient(#000 0 0) 0 ${y}px / ${x}px ${rect.height}px no-repeat, linear-gradient(rgba(0,0,0,var(--reveal)) 0 0)`;
    tail.animate(
      [
        { mask, "--reveal": "0.35" },
        { mask, "--reveal": "1" },
      ],
      { duration: 170, easing: "ease-out" },
    );
  });
  return (
    <div ref={prose} class="prose">
      <BlockList
        stateKey={key}
        blocks={blocks()}
        streaming={props.streaming}
        onOpenUrl={props.onOpenUrl}
        onSend={props.onSend}
      />
    </div>
  );
}
