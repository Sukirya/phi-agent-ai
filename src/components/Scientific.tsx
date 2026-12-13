import { createEffect, createSignal, onCleanup, Show } from "solid-js";
import { t } from "../i18n";

type KatexModule = typeof import("katex").default;

let katexLoaded: KatexModule | null = null;
let katexPromise: Promise<KatexModule> | null = null;
const mathCache = new Map<string, string>();
const MAX_MATH_CACHE = 256;

function loadKatex(): Promise<KatexModule> {
  if (katexLoaded) return Promise.resolve(katexLoaded);
  if (!katexPromise) {
    katexPromise = Promise.all([import("katex"), import("katex/dist/katex.min.css")]).then(
      ([{ default: mod }]) => {
        katexLoaded = mod;
        return mod;
      },
    );
  }
  return katexPromise;
}

function renderMathHtml(katex: KatexModule, source: string, display: boolean): string {
  const key = `${display ? "D" : "I"}:${source}`;
  const cached = mathCache.get(key);
  if (cached !== undefined) return cached;
  const html = katex.renderToString(source, {
    displayMode: display,
    output: "html",
    throwOnError: false,
    trust: false,
    strict: "warn",
    maxExpand: 1000,
    maxSize: 20,
  });
  if (mathCache.size >= MAX_MATH_CACHE) {
    const oldest = mathCache.keys().next().value;
    if (oldest !== undefined) mathCache.delete(oldest);
  }
  mathCache.set(key, html);
  return html;
}

export function MathFormula(props: { source: string; display?: boolean }) {
  let element!: HTMLSpanElement;
  createEffect(() => {
    const source = props.source;
    const display = Boolean(props.display);
    if (katexLoaded) {
      element.innerHTML = renderMathHtml(katexLoaded, source, display);
      return;
    }
    element.textContent = source;
    let alive = true;
    void loadKatex().then((katex) => {
      if (alive) element.innerHTML = renderMathHtml(katex, source, display);
    });
    onCleanup(() => {
      alive = false;
    });
  });
  return (
    <span
      ref={element}
      class={props.display ? "math-display" : "math-inline"}
      aria-label={props.source}
    />
  );
}

let sequence = 0;
// Mermaid owns global rendering state, so serialize renders and skip disposed jobs.
let queue = Promise.resolve();
export function MermaidDiagram(props: { source: string }) {
  let host!: HTMLDivElement;
  const [error, setError] = createSignal(false);
  const [ready, setReady] = createSignal(false);
  createEffect(() => {
    const source = props.source;
    let alive = true;
    setReady(false);
    setError(false);
    const timer = window.setTimeout(() => {
      queue = queue.then(async () => {
        if (!alive) return;
        try {
          if (source.length > 50_000) throw new Error("Diagram too large");
          const [{ default: mermaid }, { default: DOMPurify }] = await Promise.all([
            import("mermaid"),
            import("dompurify"),
          ]);
          if (!alive) return;
          mermaid.initialize({
            startOnLoad: false,
            securityLevel: "strict",
            suppressErrorRendering: true,
            theme: "neutral",
            flowchart: { htmlLabels: false },
          });
          const { svg } = await mermaid.render(`phi-diagram-${++sequence}`, source);
          if (!alive) return;
          const fragment = DOMPurify.sanitize(svg, {
            USE_PROFILES: { svg: true, svgFilters: true },
            RETURN_DOM_FRAGMENT: true,
            FORBID_TAGS: ["foreignObject", "image", "a", "script", "iframe"],
            FORBID_ATTR: ["href", "xlink:href"],
          });
          if (!fragment) throw new Error("Diagram sanitization failed");
          // Mermaid's theme stylesheet is generated locally, but forbid external
          // resources even if diagram labels/config managed to affect CSS.
          fragment.querySelectorAll("style").forEach((style) => {
            style.textContent = (style.textContent ?? "").replace(
              /@import[^;]*;|url\([^)]*\)/gi,
              "",
            );
          });
          fragment.querySelectorAll("[style]").forEach((node) => {
            if (/url\s*\(/i.test(node.getAttribute("style") ?? "")) node.removeAttribute("style");
          });
          host.replaceChildren(fragment);
          setReady(true);
        } catch {
          if (alive) setError(true);
        }
      });
    }, 250);
    onCleanup(() => {
      alive = false;
      clearTimeout(timer);
    });
  });
  return (
    <figure class="mermaid-diagram">
      <div ref={host} role="img" aria-label={t("markdown.diagram")} hidden={!ready()} />
      <Show when={!ready()}>
        <pre class="code-pre">
          <code>{props.source}</code>
        </pre>
      </Show>
      <Show when={error()}>
        <figcaption>{t("markdown.diagramPending")}</figcaption>
      </Show>
    </figure>
  );
}
