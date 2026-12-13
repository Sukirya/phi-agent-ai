import { createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { t } from "../i18n";
import { createCoalesced } from "./inlineUi";

const MAX_RICH_CHARS = 100_000;
const MAX_HEIGHT = 2400;
const MIN_HEIGHT = 72;

const TOKENS = [
  "--bg",
  "--surface",
  "--fill",
  "--line",
  "--line-strong",
  "--text",
  "--text-2",
  "--text-3",
  "--accent",
  "--accent-text",
  "--accent-tint",
  "--on-accent",
  "--success",
  "--success-tint",
  "--success-text",
  "--warning",
  "--warning-tint",
  "--warning-text",
  "--danger",
  "--danger-tint",
  "--danger-text",
  "--font-sans",
  "--font-mono",
  "--s-1",
  "--s-2",
  "--s-3",
  "--s-4",
  "--s-6",
  "--s-8",
  "--s-12",
  "--r-sm",
  "--r-md",
  "--r-lg",
  "--r-xl",
  "--chart-single",
  "--chart-1",
  "--chart-2",
  "--chart-3",
  "--chart-4",
  "--chart-5",
  "--chart-6",
  "--chart-7",
  "--chart-8",
  "--chart-other",
];

const LEGACY_ALIASES = `
  --bg-app: var(--bg);
  --bg-surface: var(--surface);
  --bg-subtle: var(--fill);
  --bg-inset: var(--fill);
  --border-softer: var(--line);
  --border-soft: var(--line);
  --border-strong: var(--line-strong);
  --text-primary: var(--text);
  --text-secondary: var(--text-2);
  --text-muted: var(--text-3);
  --text-faint: var(--text-3);
  --accent-soft: var(--accent-tint);
  --accent-softer: color-mix(in srgb, var(--accent-tint) 40%, transparent);
  --accent-border: var(--accent-tint);
  --accent-ink: var(--accent-text);
  --ok: var(--success);
  --ok-soft: var(--success-tint);
  --ok-border: var(--success-tint);
  --ok-ink: var(--success-text);
  --warn: var(--warning-text);
  --warn-soft: var(--warning-tint);
  --warn-border: var(--warning-tint);
  --warn-ink: var(--warning-text);
  --danger-soft: var(--danger-tint);
  --danger-border: var(--danger-tint);
  --danger-ink: var(--danger-text);
  --font-ui: var(--font-sans);
  --sp-1: var(--s-1);
  --sp-2: var(--s-2);
  --sp-3: var(--s-3);
  --sp-4: var(--s-4);
  --sp-5: var(--s-6);
  --sp-6: var(--s-8);
  --sp-7: var(--s-12);
`;

const BASE_CSS = `
  *, *::before, *::after { box-sizing: border-box; }
  html, body { margin: 0; padding: 0; background: transparent; color-scheme: light dark; }
  body {
    font-family: var(--font-sans);
    font-size: 14px;
    line-height: 1.65;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  h1, h2, h3, h4, h5, h6 { margin: 0.8em 0 0.4em; font-weight: 600; line-height: 1.3; }
  h1 { font-size: 22px; }
  h2 { font-size: 18px; }
  h3 { font-size: 15px; }
  p { margin: 0 0 0.65em; }
  ul, ol { margin: 0 0 0.65em; padding-left: 20px; }
  a { color: var(--accent-text); text-decoration: underline; text-underline-offset: 2px; }
  img { max-width: 100%; height: auto; }
  pre {
    margin: 0 0 0.65em;
    padding: 10px 12px;
    overflow: auto;
    border: 1px solid var(--line);
    border-radius: var(--r-md);
    background: var(--fill);
    font-family: var(--font-mono);
    font-size: 12.5px;
  }
  code { font-family: var(--font-mono); font-size: 0.92em; }
  table { border-collapse: collapse; width: 100%; }
  th, td { padding: 7px 9px; border-bottom: 1px solid var(--line); text-align: left; }
  th { color: var(--text-2); font-size: 12px; font-weight: 520; }
`;

function tokenBlock(): string {
  if (typeof document === "undefined") return ":root{}";
  const styles = getComputedStyle(document.documentElement);
  const scheme = styles.colorScheme || "light dark";
  const values = TOKENS.map((name) => `${name}: ${styles.getPropertyValue(name).trim()};`).join(
    " ",
  );
  return `:root { color-scheme: ${scheme}; ${values} ${LEGACY_ALIASES} }`;
}

function escapeHtml(value: string): string {
  return value.replace(/[&<>"']/g, (char) => {
    switch (char) {
      case "&":
        return "&amp;";
      case "<":
        return "&lt;";
      case ">":
        return "&gt;";
      case '"':
        return "&quot;";
      default:
        return "&#39;";
    }
  });
}

/** Parse inertly, drop active content, and return body markup. Styles that the
 * parser moved into `<head>` (any full document, or a fragment that starts with
 * `<style>`) are carried over in front of the body. */
export function sanitizeRichHtml(html: string, maxChars: number = MAX_RICH_CHARS): string {
  if (html.length > maxChars) return "";
  const doc = new DOMParser().parseFromString(html, "text/html");
  for (const element of Array.from(
    doc.querySelectorAll("script, iframe, object, embed, link, meta, base"),
  )) {
    element.remove();
  }
  for (const element of Array.from(doc.querySelectorAll("*"))) {
    for (const attribute of Array.from(element.attributes)) {
      const name = attribute.name.toLowerCase();
      if (name.startsWith("on")) {
        element.removeAttribute(attribute.name);
        continue;
      }
      if (
        (name === "href" || name === "src" || name === "action" || name === "formaction") &&
        /^\s*(javascript|vbscript|data:text\/html)/i.test(attribute.value)
      ) {
        element.removeAttribute(attribute.name);
      }
    }
  }
  const headStyles = Array.from(doc.head.querySelectorAll("style"), (style) => style.outerHTML);
  return headStyles.join("") + doc.body.innerHTML;
}

/** Wrap sanitized body markup in the script-disabled sandbox document. */
export function buildSandboxDocument(html: string, title: string): string {
  const policy = [
    "default-src 'none'",
    "style-src 'unsafe-inline'",
    "img-src https: data:",
    "font-src 'none'",
    "media-src 'none'",
    "form-action 'none'",
    "base-uri 'none'",
    "frame-src 'none'",
  ].join("; ");
  return [
    '<!doctype html><html><head><meta charset="utf-8">',
    `<meta http-equiv="Content-Security-Policy" content="${policy}">`,
    `<title>${escapeHtml(title)}</title>`,
    `<style>${tokenBlock()}</style>`,
    `<style>${BASE_CSS}</style>`,
    "</head><body>",
    html,
    "</body></html>",
  ].join("");
}

export function RichSandbox(props: {
  html: string;
  title?: string;
  onOpenUrl?: (url: string) => void;
}) {
  const source = createCoalesced(() => props.html, 250);
  const safe = createMemo(() => sanitizeRichHtml(source()));
  const documentSource = createMemo(() =>
    buildSandboxDocument(safe(), t("inline.generatedInterface")),
  );
  const [height, setHeight] = createSignal(160);
  let frame: HTMLIFrameElement | undefined;
  let frameWindow: Window | null = null;
  let frameDocument: Document | null = null;
  let timer: number | undefined;
  let lateTimer: number | undefined;

  function measure() {
    const body = frameDocument?.body;
    if (!body) return;
    const next = Math.ceil(body.getBoundingClientRect().height);
    if (next > 0) setHeight(Math.max(MIN_HEIGHT, Math.min(MAX_HEIGHT, next)));
  }

  function onClick(event: MouseEvent) {
    const target = event.target as Element | null;
    const anchor = target?.closest?.("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") ?? "";
    event.preventDefault();
    if (/^(https?:\/\/|mailto:)/i.test(href)) props.onOpenUrl?.(href);
  }

  function detach() {
    if (timer !== undefined) {
      window.clearTimeout(timer);
      timer = undefined;
    }
    if (lateTimer !== undefined) {
      window.clearTimeout(lateTimer);
      lateTimer = undefined;
    }
    frameWindow?.removeEventListener("load", measure, true);
    frameDocument?.removeEventListener("click", onClick, true);
    frameWindow = null;
    frameDocument = null;
  }

  function attach() {
    detach();
    frameWindow = frame?.contentWindow ?? null;
    frameDocument = frame?.contentDocument ?? null;
    if (!frameWindow || !frameDocument) return;
    frameWindow.addEventListener("load", measure, true);
    frameDocument.addEventListener("click", onClick, true);
    measure();
    timer = window.setTimeout(measure, 300);
    lateTimer = window.setTimeout(measure, 1200);
  }

  onMount(() => {
    const onResize = () => measure();
    window.addEventListener("resize", onResize);
    onCleanup(() => window.removeEventListener("resize", onResize));
  });

  onCleanup(detach);

  return (
    <div class="inline-ui-rich-wrap">
      <div class="inline-ui-rich-bar">
        <span class="inline-ui-rich-dot" aria-hidden="true" />
        {t("inline.generatedInterface")}
      </div>
      <iframe
        ref={(element) => {
          frame = element;
        }}
        class="inline-ui-rich"
        sandbox="allow-same-origin"
        referrerpolicy="no-referrer"
        title={props.title ?? t("inline.generatedInterface")}
        srcdoc={documentSource()}
        style={{ height: `${height()}px` }}
        onLoad={attach}
      />
    </div>
  );
}
