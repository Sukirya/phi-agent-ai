// Plugin message renderers.
//
// Two renderer kinds:
// - declarative: host-rendered allowlisted HTML inside a shadow root, with the
//   plugin's stylesheet and the app's design tokens. No plugin code runs.
// - iframe: a self-contained HTML entry in a sandboxed, script-enabled frame
//   (`allow-scripts`, never `allow-same-origin`). It talks to the host only
//   through postMessage: render content, send a message, open a URL, copy text,
//   report a height, show a toast.

import { toast } from "@rya-ui/solid";
import { Show, createEffect, createResource, createSignal, onCleanup, onMount } from "solid-js";
import { render } from "solid-js/web";
import { pluginAssetText } from "../bridge";
import { platform } from "../platform";
import { t } from "../i18n";
import { RichHtml } from "../components/RichHtml";
import type { PanelRef, RendererRef } from "./registry";

// ─────────────────────────── declarative ───────────────────────────

const styleCache = new Map<string, Promise<string>>();

function styleFor(ref: RendererRef): Promise<string> {
  const path = ref.renderer.style ?? "";
  const key = `${ref.pluginId}:${path}`;
  let cached = styleCache.get(key);
  if (!cached) {
    cached = pluginAssetText(ref.pluginId, path);
    styleCache.set(key, cached);
    cached.catch(() => styleCache.delete(key));
  }
  return cached;
}

export function DeclarativeBlock(props: {
  renderer: RendererRef;
  content: string;
  stateKey?: string;
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
}) {
  let host!: HTMLDivElement;
  const [style] = createResource(
    () => `${props.renderer.pluginId}:${props.renderer.renderer.style ?? ""}`,
    () => styleFor(props.renderer),
  );

  createEffect(() => {
    const css = style();
    if (!host || !css) return;
    const root = host.shadowRoot ?? host.attachShadow({ mode: "open" });
    const styleEl = document.createElement("style");
    styleEl.textContent = css;
    const container = document.createElement("div");
    root.replaceChildren(styleEl, container);
    const dispose = render(
      () => (
        <RichHtml
          html={props.content}
          stateKey={props.stateKey}
          onOpenUrl={props.onOpenUrl}
          onSend={props.onSend}
          rootClass={props.renderer.renderer.rootClass ?? undefined}
          chartClass={props.renderer.renderer.chartClass ?? undefined}
          richAttribute={props.renderer.renderer.richAttribute ?? undefined}
        />
      ),
      container,
    );
    onCleanup(dispose);
  });

  return (
    <Show
      when={!style.error}
      fallback={<p class="plugin-renderer-error">{t("plugins.rendererUnavailable")}</p>}
    >
      <div
        ref={host}
        class="plugin-declarative"
        data-plugin={props.renderer.pluginId}
        data-renderer={props.renderer.renderer.id}
      />
    </Show>
  );
}

// ─────────────────────────── iframe ───────────────────────────

const THEME_TOKENS = [
  "--bg",
  "--bg-subtle",
  "--bg-inset",
  "--surface",
  "--text",
  "--text-primary",
  "--text-muted",
  "--text-faint",
  "--accent",
  "--accent-strong",
  "--border",
  "--border-soft",
  "--danger",
  "--success",
  "--warning",
  "--info",
  "--chart-1",
  "--chart-2",
  "--chart-3",
  "--chart-4",
  "--chart-5",
  "--chart-6",
  "--chart-7",
  "--chart-8",
  "--radius-sm",
  "--radius-md",
  "--radius-lg",
  "--shadow-md",
  "--font-sans",
  "--font-mono",
];

function themeSnapshot() {
  const root = document.documentElement;
  const computed = getComputedStyle(root);
  const tokens: Record<string, string> = {};
  for (const name of THEME_TOKENS) {
    const value = computed.getPropertyValue(name).trim();
    if (value) tokens[name] = value;
  }
  return {
    theme: root.dataset.theme ?? "system",
    input: root.dataset.input ?? "pointer",
    frame: root.dataset.frame ?? "split",
    motion: root.dataset.motion ?? "full",
    tokens,
  };
}

function withCsp(html: string): string {
  // A plugin cannot relax the frame policy by shipping its own CSP meta.
  const stripped = html.replace(/<meta[^>]+http-equiv=["']Content-Security-Policy["'][^>]*>/gi, "");
  const meta =
    "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'; img-src https: data:; script-src 'unsafe-inline'; font-src data:;\">";
  if (/<head[^>]*>/i.test(stripped)) {
    return stripped.replace(/<head[^>]*>/i, (head) => `${head}${meta}`);
  }
  return `<!doctype html><html><head>${meta}</head><body>${stripped}</body></html>`;
}

interface FrameHandlers {
  onSend?: (text: string) => void;
  onOpenUrl?: (url: string) => void;
  onResize?: (height: number) => void;
}

function useFrameBridge(frame: () => HTMLIFrameElement | undefined, handlers: FrameHandlers) {
  const [ready, setReady] = createSignal(false);
  const nonce = `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`;

  onMount(() => {
    const listener = (event: MessageEvent) => {
      const target = frame();
      if (!target || event.source !== target.contentWindow) return;
      const data = event.data as { type?: string; [key: string]: unknown } | null;
      if (!data || typeof data.type !== "string") return;
      switch (data.type) {
        case "phi.ready":
          setReady(true);
          break;
        case "phi.send":
          if (typeof data.text === "string") handlers.onSend?.(String(data.text).slice(0, 8_000));
          break;
        case "phi.openUrl":
          if (typeof data.url === "string" && /^https?:\/\//i.test(data.url)) {
            handlers.onOpenUrl?.(data.url);
          }
          break;
        case "phi.copy":
          if (typeof data.text === "string") {
            void navigator.clipboard
              .writeText(String(data.text).slice(0, 20_000))
              .then(() => toast(t("common.copied")))
              .catch(() => undefined);
          }
          break;
        case "phi.resize": {
          const height = Number(data.height);
          if (Number.isFinite(height)) handlers.onResize?.(Math.max(40, Math.min(4_000, height)));
          break;
        }
        case "phi.toast":
          if (typeof data.message === "string") {
            const tone = data.tone === "danger" ? "danger" : "success";
            toast(String(data.message).slice(0, 500), tone);
          }
          break;
      }
    };
    window.addEventListener("message", listener);
    onCleanup(() => window.removeEventListener("message", listener));
  });

  return {
    ready,
    nonce,
    post(message: Record<string, unknown>) {
      frame()?.contentWindow?.postMessage({ ...message, nonce }, "*");
    },
  };
}

export function IframeBlock(props: {
  renderer: RendererRef;
  content: string;
  fence: string;
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
}) {
  let frame!: HTMLIFrameElement;
  const entry = () => props.renderer.renderer.entry ?? "ui.html";
  const [html] = createResource(
    () => `${props.renderer.pluginId}:${entry()}`,
    () => pluginAssetText(props.renderer.pluginId, entry()),
  );
  const [height, setHeight] = createSignal(200);
  const bridge = useFrameBridge(() => frame, {
    onSend: (text) => props.onSend?.(text),
    onOpenUrl: (url) => props.onOpenUrl?.(url),
    onResize: setHeight,
  });

  const postRender = () => {
    bridge.post({
      type: "phi.render",
      protocol: 1,
      pluginId: props.renderer.pluginId,
      rendererId: props.renderer.renderer.id,
      fence: props.fence,
      content: props.content,
      locale: document.documentElement.lang || "en",
      ...themeSnapshot(),
    });
  };

  createEffect(() => {
    // Track the content so a streaming block updates the frame.
    void props.content;
    if (bridge.ready()) postRender();
  });
  createEffect(() => {
    // Re-render when the user changes theme or motion.
    void document.documentElement.dataset.theme;
    void document.documentElement.dataset.motion;
    if (bridge.ready()) postRender();
  });

  return (
    <Show
      when={!html.error}
      fallback={<p class="plugin-renderer-error">{t("plugins.rendererUnavailable")}</p>}
    >
      <iframe
        ref={frame}
        title={props.renderer.renderer.label || props.renderer.pluginName}
        class="plugin-frame"
        sandbox="allow-scripts"
        srcdoc={html() ? withCsp(html()!) : undefined}
        style={{ height: `${height()}px` }}
        onLoad={() => {
          // The entry may not send `phi.ready`; render after load regardless.
          setTimeout(postRender, 0);
        }}
      />
    </Show>
  );
}

// ─────────────────────────── dispatch ───────────────────────────

export function PluginMessageBlock(props: {
  renderer: RendererRef;
  content: string;
  fence: string;
  stateKey?: string;
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
}) {
  return (
    <Show
      when={props.renderer.renderer.kind === "iframe"}
      fallback={
        <DeclarativeBlock
          renderer={props.renderer}
          content={props.content}
          stateKey={props.stateKey}
          onOpenUrl={props.onOpenUrl}
          onSend={props.onSend}
        />
      }
    >
      <IframeBlock
        renderer={props.renderer}
        content={props.content}
        fence={props.fence}
        onOpenUrl={props.onOpenUrl}
        onSend={props.onSend}
      />
    </Show>
  );
}

/** A plugin page/panel rendered in an isolated frame. */
export function PluginPanel(props: { panel: PanelRef }) {
  let frame!: HTMLIFrameElement;
  const [html] = createResource(
    () => `${props.panel.pluginId}:${props.panel.panel.entry}`,
    () => pluginAssetText(props.panel.pluginId, props.panel.panel.entry),
  );
  const bridge = useFrameBridge(() => frame, {
    onOpenUrl: (url) => {
      void platform.openExternal(url).catch(() => undefined);
    },
  });
  const postRender = () => {
    bridge.post({
      type: "phi.panel",
      protocol: 1,
      pluginId: props.panel.pluginId,
      panelId: props.panel.panel.id,
      locale: document.documentElement.lang || "en",
      ...themeSnapshot(),
    });
  };
  createEffect(() => {
    if (bridge.ready()) postRender();
  });
  return (
    <Show
      when={!html.error}
      fallback={<p class="plugin-renderer-error">{t("plugins.rendererUnavailable")}</p>}
    >
      <iframe
        ref={frame}
        title={props.panel.panel.title}
        class="plugin-panel-frame"
        sandbox="allow-scripts"
        srcdoc={html() ? withCsp(html()!) : undefined}
        onLoad={() => setTimeout(postRender, 0)}
      />
    </Show>
  );
}
