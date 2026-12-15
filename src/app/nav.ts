import { createRoot, createSignal } from "solid-js";
import { isNativeDesktop, platform as nativePlatform } from "../platform";
import type { ArtifactSummary } from "../types";
import { env } from "./env";

export type ExtensionId = "skills" | "tools" | "hooks" | "plugins";
export type SectionId = "general" | "providers" | "roles" | "memory" | ExtensionId;
export type Pool = "chat" | "image" | "decision";
export type RoleId = "image" | "decision" | "session_title" | "memory_maintenance" | "summarizer";

export type Page =
  | { kind: "settings" }
  | { kind: "section"; section: SectionId }
  | { kind: "provider"; pool: Pool; providerId: string | null }
  | { kind: "role"; role: RoleId }
  | { kind: "artifact"; artifact: ArtifactSummary };

export type Presenter = (update: () => void, from: readonly Page[], to: readonly Page[]) => void;

export type LeaveGuard = () => boolean | Promise<boolean>;

export interface Projection {
  present: Presenter;

  hidden: (page: Page) => boolean;
}

const SETTINGS_KINDS: ReadonlySet<Page["kind"]> = new Set([
  "settings",
  "section",
  "provider",
  "role",
]);

export function isSettingsPage(page: Page): boolean {
  return SETTINGS_KINDS.has(page.kind);
}

const DIRECT: Projection = { present: (update) => update(), hidden: () => false };

export function handleSystemBack(canGoBack: boolean): void {
  if (nav.back()) return;
  if (canGoBack) {
    window.history.back();
    return;
  }
  void nativePlatform.backgroundApp().catch(() => undefined);
}

export const nav = createRoot(() => {
  const [pages, setPages] = createSignal<readonly Page[]>([]);
  let projection = DIRECT;
  const layers: Array<() => void> = [];
  const guards = new Map<Page, LeaveGuard>();
  const [guarded, setGuarded] = createSignal<ReadonlySet<Page>>(new Set());

  async function go(next: readonly Page[]) {
    const from = pages();
    for (const page of from) {
      if (next.includes(page)) continue;
      const guard = guards.get(page);
      if (guard && !(await guard())) return;
      if (pages() !== from) return;
    }
    projection.present(() => setPages(next), from, next);
  }

  const settingsIndex = () => pages().findIndex((page) => page.kind === "settings");

  const api = {
    pages,
    top: (): Page | null => pages().at(-1) ?? null,
    inSettings: () => settingsIndex() >= 0,

    push(page: Page) {
      void go([...pages(), page]);
    },

    settleAt(depth: number) {
      if (
        pages()
          .slice(depth)
          .some((page) => guards.has(page))
      )
        return;
      if (depth < pages().length) setPages(pages().slice(0, depth));
    },

    back(): boolean {
      const layer = layers.at(-1);
      if (layer) {
        layer();
        return true;
      }
      let next = pages().slice(0, -1);
      if (next.length === pages().length) return false;
      while (next.length > 0 && projection.hidden(next[next.length - 1])) next = next.slice(0, -1);
      void go(next);
      return true;
    },

    openSettings() {
      if (settingsIndex() < 0) api.push({ kind: "settings" });
    },

    closeSettings() {
      const index = settingsIndex();
      if (index >= 0) void go(pages().slice(0, index));
    },

    showSection(section: SectionId) {
      const index = settingsIndex();
      const base: readonly Page[] =
        index >= 0 ? pages().slice(0, index + 1) : [...pages(), { kind: "settings" }];
      void go([...base, { kind: "section", section }]);
    },

    openArtifact(artifact: ArtifactSummary) {
      const rest = pages().filter((page) => page.kind !== "artifact");
      void go([...rest, { kind: "artifact", artifact }]);
    },

    closeArtifact() {
      void go(pages().filter((page) => page.kind !== "artifact"));
    },

    pushLayer(close: () => void): () => void {
      layers.push(close);
      return () => {
        const index = layers.lastIndexOf(close);
        if (index >= 0) layers.splice(index, 1);
      };
    },

    guard(page: Page, guard: LeaveGuard): () => void {
      guards.set(page, guard);
      setGuarded(new Set(guards.keys()));
      return () => {
        guards.delete(page);
        setGuarded(new Set(guards.keys()));
      };
    },

    isGuarded: (page: Page | null) => (page ? guarded().has(page) : false),

    project(next: Projection): () => void {
      projection = next;
      return () => {
        if (projection === next) projection = DIRECT;
      };
    },
  };

  if (typeof window !== "undefined") {
    if (isNativeDesktop()) {
      void nativePlatform.onBackButton(handleSystemBack);
    } else if (env.capabilities().systemBack) {
      window.history.pushState({ phi: "trap" }, "");
      window.addEventListener("popstate", () => {
        if (api.back()) window.history.pushState({ phi: "trap" }, "");
      });
    }

    window.addEventListener("keydown", (event) => {
      if (event.key !== "Escape" || event.defaultPrevented || event.isComposing) return;
      if (api.back()) event.preventDefault();
    });
  }

  return api;
});
