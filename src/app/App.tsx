import { Button, ConfirmHost, RyaProvider, ToastHost } from "@rya-ui/solid";
import {
  ErrorBoundary,
  Show,
  createMemo,
  mapArray,
  createSignal,
  onCleanup,
  onMount,
} from "solid-js";
import { ChatProvider, useChat } from "../core/chat/ChatProvider";
import { SplitFrame } from "../frames/SplitFrame";
import { StackFrame } from "../frames/StackFrame";
import { t } from "../i18n";
import { useVisualViewport } from "./viewport";
import { env } from "./env";
import { nav, type Page } from "./nav";
import { createPageScene } from "./PageScene";
import { ChatScene } from "../scenes/chat/ChatScene";
import { CaptionButtons, TrafficLightInset } from "../frames/WindowChrome";

function AppShell() {
  useVisualViewport();
  const chat = useChat();
  const [sidebarCollapsed, setSidebarCollapsed] = createSignal(false);
  let searchInput: HTMLInputElement | undefined;
  let openDrawer = () => {};

  const scenes = createMemo(
    mapArray(nav.pages, (page) => ({ page, content: createPageScene(page) })),
  );
  const renderPage = (page: Page) => scenes().find((scene) => scene.page === page)?.content;
  const chatScene = (
    <ChatScene
      sidebarCollapsed={sidebarCollapsed()}
      onExpandSidebar={() => setSidebarCollapsed(false)}
      onOpenDrawer={() => openDrawer()}
    />
  );

  onMount(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (!(event.metaKey || event.ctrlKey) || event.altKey || event.isComposing) return;
      const key = event.key.toLowerCase();

      if (key === "n") {
        event.preventDefault();
        if (nav.inSettings()) nav.closeSettings();
        void chat.newSession();
      } else if (key === ",") {
        event.preventDefault();
        if (nav.inSettings()) nav.closeSettings();
        else nav.openSettings();
      } else if (key === "b" && env.frame() === "split" && !nav.inSettings()) {
        event.preventDefault();
        setSidebarCollapsed((v) => !v);
      } else if (key === "k" && env.frame() === "split") {
        event.preventDefault();
        if (nav.inSettings()) nav.closeSettings();
        if (sidebarCollapsed()) setSidebarCollapsed(false);
        queueMicrotask(() => searchInput?.focus());
      }
    };
    window.addEventListener("keydown", onKeyDown);
    onCleanup(() => window.removeEventListener("keydown", onKeyDown));
  });

  return (
    <div class="app-shell">
      <Show when={env.frame() === "stack" && env.capabilities().chrome !== "none"}>
        <div class="native-titlebar" data-tauri-drag-region="">
          <TrafficLightInset />
          <CaptionButtons />
        </div>
      </Show>
      <div class="app-frame">
        <Show
          when={env.frame() === "stack"}
          fallback={
            <SplitFrame
              chat={chatScene}
              renderPage={renderPage}
              collapsed={sidebarCollapsed()}
              onToggleCollapse={() => setSidebarCollapsed((v) => !v)}
              searchRef={(el) => {
                searchInput = el;
              }}
            />
          }
        >
          <StackFrame
            chat={chatScene}
            renderPage={renderPage}
            drawerRef={(open) => {
              openDrawer = open;
            }}
          />
        </Show>
      </div>
    </div>
  );
}

export function App() {
  return (
    <RyaProvider
      isSheet={() => env.frame() === "stack"}
      reducedMotion={() => env.motion() === "reduced"}
      pushLayer={(close) => nav.pushLayer(close)}
      cancelLabel={() => t("common.cancel")}
      confirmLabel={() => t("common.confirm")}
    >
      <ErrorBoundary
        fallback={(error, reset) => (
          <div class="crash-screen" role="alert">
            <h1>{t("common.somethingWentWrong")}</h1>
            <p class="mono">{String(error)}</p>
            <Button variant="primary" onClick={reset}>
              {t("common.reload")}
            </Button>
          </div>
        )}
      >
        <ChatProvider>
          <AppShell />
        </ChatProvider>
      </ErrorBoundary>

      <ConfirmHost />
      <ToastHost />
    </RyaProvider>
  );
}

export default App;
