import {
  For,
  createEffect,
  createSignal,
  on,
  onCleanup,
  onMount,
  untrack,
  type JSX,
} from "solid-js";
import { env } from "../app/env";
import { nav, type Page } from "../app/nav";
import { createScrollMotion } from "./scrollMotion";

export interface StackProps {
  root: () => JSX.Element;
  renderPage: (page: Page) => JSX.Element;
}

export function Stack(props: StackProps) {
  let scroller!: HTMLDivElement;
  const [rendered, setRendered] = createSignal<readonly Page[]>(nav.pages());
  const [activeDepth, setActiveDepth] = createSignal<number>(nav.pages().length);
  let motion: ReturnType<typeof createScrollMotion>;
  let navigationFrame = 0;
  let scrollingTo: number | null = null;

  const locked = () => nav.pages().some(nav.isGuarded);

  function syncInert(depth: number) {
    setActiveDepth(depth);
    const children = Array.from(scroller.children) as HTMLElement[];
    children.forEach((child, index) => {
      child.inert = index !== depth;
    });
  }

  function restoreFocus(depth: number) {
    const targetView = scroller.children[depth] as HTMLElement | undefined;
    if (!targetView) return;
    if (depth === 0) {
      if (
        scroller.contains(document.activeElement) &&
        !targetView.contains(document.activeElement)
      ) {
        targetView
          .querySelector<HTMLElement>(".stack-view-content")
          ?.focus({ preventScroll: true });
      }
      return;
    }
    const backBtn = targetView.querySelector<HTMLElement>("[data-stack-back]");
    const content = targetView.querySelector<HTMLElement>(".stack-view-content");
    (backBtn ?? content)?.focus({ preventScroll: true });
  }

  function commitSnap(target: Element | null) {
    if (!target || scrollingTo !== null) return;
    const depth = Array.from(scroller.children).indexOf(target);
    if (depth < 0) return;
    if (depth < nav.pages().length && locked()) {
      scroller.scrollTo({ left: nav.pages().length * scroller.clientWidth, behavior: "instant" });
      return;
    }

    scrollingTo = null;
    syncInert(depth);

    if (depth < nav.pages().length) {
      nav.settleAt(depth);
    }
    if (rendered().length > nav.pages().length && depth <= nav.pages().length) {
      setRendered(nav.pages());
    }
    restoreFocus(depth);
  }

  onMount(() => {
    motion = createScrollMotion(scroller);
    const initialDepth = nav.pages().length;
    if (initialDepth > 0) {
      scroller.scrollTo({ left: initialDepth * scroller.clientWidth, behavior: "instant" });
    }
    syncInert(initialDepth);

    const hasSnapEvents = "onscrollsnapchange" in HTMLElement.prototype;
    if (hasSnapEvents) {
      const onSnap = (event: Event) => {
        const snapEvent = event as Event & { snapTargetInline?: Element | null };
        commitSnap(snapEvent.snapTargetInline ?? null);
      };
      scroller.addEventListener("scrollsnapchange", onSnap);
      onCleanup(() => scroller.removeEventListener("scrollsnapchange", onSnap));
    } else if (typeof IntersectionObserver !== "undefined") {
      const observer = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.intersectionRatio >= 0.99) commitSnap(entry.target);
          }
        },
        { root: scroller, threshold: [0.99, 1] },
      );
      const observeAll = () => {
        for (const child of Array.from(scroller.children)) observer.observe(child);
      };
      observeAll();
      const mutation = new MutationObserver(observeAll);
      mutation.observe(scroller, { childList: true });
      onCleanup(() => {
        observer.disconnect();
        mutation.disconnect();
      });
    }

    let width = scroller.clientWidth;
    if (typeof ResizeObserver !== "undefined") {
      const ro = new ResizeObserver(() => {
        if (width === scroller.clientWidth) return;
        width = scroller.clientWidth;
        const target = scrollingTo ?? activeDepth();
        motion.to(target * width, 0, () => {
          scrollingTo = null;
          commitSnap(scroller.children[target]);
        });
      });
      ro.observe(scroller);
      onCleanup(() => ro.disconnect());
    }

    const interrupt = () => {
      motion.cancel();
      scrollingTo = null;
    };
    scroller.addEventListener("pointerdown", interrupt, { passive: true });
    onCleanup(() => {
      motion.cancel();
      cancelAnimationFrame(navigationFrame);
      scroller.removeEventListener("pointerdown", interrupt);
    });
  });

  const navDuration = () =>
    parseFloat(getComputedStyle(scroller).getPropertyValue("--nav-duration")) || 240;

  createEffect(
    on(
      nav.pages,
      (next, prev) => {
        const prevLen = prev?.length ?? 0;
        const nextLen = next.length;
        cancelAnimationFrame(navigationFrame);
        motion?.cancel();

        if (nextLen > prevLen) {
          setRendered(next);
          scrollingTo = nextLen;
          navigationFrame = requestAnimationFrame(() => {
            const multiStep = nextLen - prevLen > 1;
            const reduced = env.motion() === "reduced";
            syncInert(nextLen);
            motion.to(
              nextLen * scroller.clientWidth,
              multiStep || reduced ? 0 : navDuration(),
              () => {
                scrollingTo = null;
                restoreFocus(nextLen);
              },
            );
          });
        } else if (nextLen < prevLen) {
          const atTarget = Math.abs(scroller.scrollLeft - nextLen * scroller.clientWidth) < 0.5;
          const reduced = env.motion() === "reduced";
          const multiStep = prevLen - nextLen > 1;
          if (atTarget || reduced || multiStep) {
            setRendered(next);
            scrollingTo = null;
            scroller.scrollTo({ left: nextLen * scroller.clientWidth, behavior: "instant" });
            syncInert(nextLen);
            restoreFocus(nextLen);
          } else {
            scrollingTo = nextLen;
            syncInert(nextLen);
            motion.to(nextLen * scroller.clientWidth, navDuration(), () => {
              setRendered(nav.pages());
              syncInert(nav.pages().length);
              scrollingTo = null;
              restoreFocus(nav.pages().length);
            });
          }
        } else {
          setRendered(next);
          scrollingTo = null;
          motion.to(nextLen * scroller.clientWidth, 0);
          syncInert(nextLen);
        }
      },
      { defer: true },
    ),
  );

  return (
    <div
      ref={scroller}
      class="stack-scroller"
      data-locked={locked() || undefined}
      data-depth={nav.pages().length}
    >
      <div class="stack-view" data-root="true">
        <div class="stack-view-content" tabIndex={-1}>
          {props.root()}
        </div>
      </div>

      <For each={rendered()}>
        {(page) => {
          const content = untrack(() => props.renderPage(page));
          return (
            <div class="stack-view">
              <div class="stack-view-content stack-view-pushed" tabIndex={-1}>
                {content}
              </div>
            </div>
          );
        }}
      </For>
    </div>
  );
}
