import { defineConfig, type Plugin } from "vite";
import solid from "vite-plugin-solid";
// @ts-expect-error type error without @types/node package
import process from "node:process";
const host = process.env.TAURI_DEV_HOST;

// Every Tauri webview understands woff2. Fontsource and KaTeX CSS also list
// legacy woff/ttf fallbacks for each face; dropping them cuts ~800 kB from the
// bundled font payload without changing what the app can render.
function woff2Only(): Plugin {
  return {
    name: "woff2-only-fonts",
    enforce: "pre",
    transform(code, id) {
      if (!id.includes("@fontsource") && !id.includes("katex")) return null;
      return code.replace(
        /,\s*url\([^)]*\.(?:woff|ttf)\)\s*format\(['"](?:woff|truetype)['"]\)/g,
        "",
      );
    },
  };
}

// Keep the six core Mermaid diagram types (flowchart, sequence, class, state,
// ER, gantt) and the default dagre layout. Stub out the heavy optional layout
// engines (elk ~1.5 MB, cytoscape/cose-bilkent ~520 kB) and esoteric diagram
// parsers (langium ~630 kB + rare diagram packs). Unsupported diagrams fall
// back cleanly to displaying their source code block in MermaidDiagram.
const MERMAID_STUB_ID = "\0mermaid-omitted";
const MERMAID_KEEP_DIAGRAMS = [
  "flowDiagram-",
  "sequenceDiagram-",
  "classDiagram-v2-",
  "stateDiagram-v2-",
  "erDiagram-",
  "ganttDiagram-",
];
const MERMAID_STUB_PATTERN =
  /(?:^|\/)(?:elk-|cose-bilkent-|cytoscape|grid-|swimlanes-|@mermaid-js\/parser)/;
const MERMAID_DIAGRAM_CHUNK =
  /\/chunks\/mermaid\.core\/(?:[a-z0-9]+Diagram-|[a-z0-9]+-definition-|diagram-[A-Z0-9]+\.mjs)/i;

function slimMermaid(): Plugin {
  return {
    name: "slim-mermaid",
    enforce: "pre",
    resolveId(source, importer) {
      if (!importer || !importer.includes("mermaid")) return null;
      if (MERMAID_STUB_PATTERN.test(source)) return MERMAID_STUB_ID;
      if (
        MERMAID_DIAGRAM_CHUNK.test(source) &&
        !MERMAID_KEEP_DIAGRAMS.some((prefix) => source.includes(prefix))
      ) {
        return MERMAID_STUB_ID;
      }
      return null;
    },
    load(id) {
      if (id !== MERMAID_STUB_ID) return null;
      return `export const diagram = { parser: { parse() { throw new Error("Diagram type not bundled"); } }, db: {}, renderer: {} };
export const render = () => { throw new Error("Layout engine not bundled"); };
export default render;`;
    },
  };
}

// https://vite.dev/config/
export default defineConfig(() => ({
  plugins: [woff2Only(), slimMermaid(), solid()],

  resolve: {
    dedupe: ["solid-js", "solid-js/web", "solid-js/store", "katex"],
  },

  // Tauri ships modern webviews (WebView2 / WKWebView / WebKitGTK), so we can
  // target ES2021 and skip legacy transpilation and modulepreload polyfills.
  build: {
    target: "es2021",
    // Tauri webviews understand modern CSS; do not downlevel it for size.
    cssTarget: false,
    minify: "oxc",
    cssMinify: "lightningcss",
    sourcemap: false,
    modulePreload: { polyfill: false },
  },

  // Pre-bundle the hot dependencies once so dev startup does not discover them
  // lazily, and warm the entry files for faster first paint in dev. The repo
  // also hosts reference prototypes with their own HTML; only the app and the
  // visual harness are dependency-scan entries.
  optimizeDeps: {
    entries: ["./index.html", "./tests/visual/harness.html"],
    exclude: ["@rya-ui/solid"],
    include: [
      "solid-js",
      "solid-js/web",
      "@tauri-apps/api/core",
      "@tauri-apps/api/event",
    ],
  },

  // Vite options tailored for Tauri development and only applied in `tauri dev` or `tauri build`
  //
  // 1. prevent Vite from obscuring rust errors
  clearScreen: false,
  // 2. tauri expects a fixed port, fail if that port is not available
  server: {
    port: 1420,
    strictPort: true,
    host: host || false,
    hmr: host
      ? {
          protocol: "ws",
          host,
          port: 1421,
        }
      : undefined,
    warmup: {
      clientFiles: ["./src/index.tsx", "./src/app/App.tsx"],
    },
    watch: {
      // 3. ignore Rust builds, local reference trees and visual-run artifacts
      ignored: ["**/src-tauri/**", "**/references/**", "**/.visual/**"],
    },
  },
}));
