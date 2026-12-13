import {
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
  type JSX,
} from "solid-js";
import { isSettingsPage, nav, type Page, type SectionId } from "../app/nav";
import { SessionList } from "../scenes/sessions/SessionList";
import { SettingsNav } from "../scenes/settings/SettingsNav";

type TransitionKind =
  "settings-enter" | "settings-leave" | "drill-in" | "drill-out" | "section" | null;

type ArtifactPage = Extract<Page, { kind: "artifact" }>;

const SECTION_ORDER: readonly SectionId[] = ["general", "providers", "roles", "memory"];

function classifyTransition(from: readonly Page[], to: readonly Page[]): TransitionKind {
  const fromSettings = from.some(isSettingsPage);
  const toSettings = to.some(isSettingsPage);
  if (!fromSettings && toSettings) return "settings-enter";
  if (fromSettings && !toSettings) return "settings-leave";
  if (!fromSettings && !toSettings) return null;

  const fromTop = from.at(-1);
  const toTop = to.at(-1);
  const isDetail = (p?: Page) => p?.kind === "provider" || p?.kind === "role";
  if (!isDetail(fromTop) && isDetail(toTop)) return "drill-in";
  if (isDetail(fromTop) && !isDetail(toTop)) return "drill-out";
  const sectionIndex = (p?: Page) =>
    p?.kind === "section"
      ? SECTION_ORDER.indexOf(p.section)
      : p?.kind === "settings"
        ? SECTION_ORDER.indexOf("general")
        : -1;
  const fromSection = sectionIndex(fromTop);
  const toSection = sectionIndex(toTop);
  if (fromSection >= 0 && toSection >= 0 && fromSection !== toSection) return "section";
  return null;
}

export interface SplitFrameProps {
  chat: JSX.Element;
  renderPage: (page: Page) => JSX.Element;
  collapsed: boolean;
  onToggleCollapse: () => void;
  searchRef?: (el: HTMLInputElement) => void;
}

export function SplitFrame(props: SplitFrameProps) {
  let activeTransition: { skipTransition?: () => void } | null = null;

  const releaseProjection = nav.project({
    hidden: (page) => page.kind === "settings",
    present: (update, from, to) => {
      const kind = classifyTransition(from, to);
      const doc = document as Document & {
        startViewTransition?: (opts: { update: () => void; types?: string[] }) => {
          skipTransition?: () => void;
          finished: Promise<void>;
        };
      };
      if (!kind || typeof doc.startViewTransition !== "function") {
        update();
        return;
      }
      activeTransition?.skipTransition?.();
      try {
        const vt = doc.startViewTransition({ update, types: [kind] });
        activeTransition = vt;
        void vt.finished.finally(() => {
          if (activeTransition === vt) activeTransition = null;
        });
      } catch {
        update();
      }
    },
  });
  onCleanup(releaseProjection);

  const inSettings = () => nav.inSettings();

  const activeSection = createMemo<SectionId>(() => {
    const pages = nav.pages();
    const top = pages.at(-1);
    if (top?.kind === "provider") return "providers";
    if (top?.kind === "role") return "roles";
    for (let i = pages.length - 1; i >= 0; i--) {
      const page = pages[i];
      if (page.kind === "section") return page.section;
    }
    return "general";
  });

  const artifactPage = createMemo<ArtifactPage | null>(() => {
    const found = nav.pages().find((page) => page.kind === "artifact");
    return found?.kind === "artifact" ? found : null;
  });

  const [visibleArtifact, setVisibleArtifact] = createSignal<ArtifactPage | null>(null);
  const [artifactClosing, setArtifactClosing] = createSignal(false);
  let artifactTimer: number | undefined;
  createEffect(() => {
    const page = artifactPage();
    if (page) {
      if (artifactTimer !== undefined) {
        window.clearTimeout(artifactTimer);
        artifactTimer = undefined;
      }
      setArtifactClosing(false);
      setVisibleArtifact(page);
      return;
    }
    if (!untrack(visibleArtifact)) return;
    setArtifactClosing(true);
    if (artifactTimer !== undefined) window.clearTimeout(artifactTimer);
    artifactTimer = window.setTimeout(() => {
      artifactTimer = undefined;
      setVisibleArtifact(null);
      setArtifactClosing(false);
    }, 220);
  });
  onCleanup(() => {
    if (artifactTimer !== undefined) window.clearTimeout(artifactTimer);
  });

  const effectivelyCollapsed = () => !inSettings() && props.collapsed;

  return (
    <div class="split-frame" data-collapsed={effectivelyCollapsed() || undefined}>
      <div class="split-sidebar" inert={effectivelyCollapsed() || undefined}>
        <div class="split-sidebar-inner">
          <Show
            when={inSettings()}
            fallback={
              <SessionList onCollapse={props.onToggleCollapse} searchRef={props.searchRef} />
            }
          >
            <SettingsNav activeSection={activeSection()} />
          </Show>
        </div>
      </div>

      <main class="split-main">
        <Show
          when={inSettings()}
          fallback={
            <div class="split-workspace">
              <div class="split-chat-pane">{props.chat}</div>

              <Show when={visibleArtifact()}>
                {(art) => (
                  <div class="split-artifact-pane" data-closing={artifactClosing() || undefined}>
                    {props.renderPage(art())}
                  </div>
                )}
              </Show>
            </div>
          }
        >
          {nav.top() && props.renderPage(nav.top()!)}
        </Show>
      </main>
    </div>
  );
}
