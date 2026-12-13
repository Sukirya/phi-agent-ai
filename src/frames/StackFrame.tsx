import { type JSX, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { env } from "../app/env";
import { nav, type Page } from "../app/nav";
import { t } from "../i18n";
import { SessionList } from "../scenes/sessions/SessionList";
import { Stack } from "./Stack";
import { ownsHorizontalGesture } from "./touchOwnership";

export const DRAWER_MS = 240;

function clampProgress(value: number): number {
  return Math.max(0, Math.min(1, value));
}

function readTranslateX(element: HTMLElement): number {
  const value = getComputedStyle(element).transform;
  if (!value || value === "none") return 0;
  if (typeof DOMMatrixReadOnly !== "undefined") {
    return new DOMMatrixReadOnly(value).m41;
  }
  const match = value.match(/matrix\(([^)]+)\)/);
  if (!match) return 0;
  const parts = match[1].split(",");
  return Number.parseFloat(parts[4] ?? "0") || 0;
}

export function StackFrame(props: {
  chat: JSX.Element;
  renderPage: (page: Page) => JSX.Element;
  drawerRef: (open: () => void) => void;
}) {
  let rootEl!: HTMLDivElement;
  let drawerPane!: HTMLDivElement;
  let drawerInner!: HTMLDivElement;
  let stagePane!: HTMLDivElement;
  let stageCard!: HTMLDivElement;
  let stageContent!: HTMLDivElement;
  let stageVeil!: HTMLButtonElement;
  const [drawerOpen, setDrawerOpen] = createSignal(false);
  let releaseLayer: (() => void) | null = null;

  const drawerLocked = () => nav.pages().length > 0;

  function applyDragProgress(p: number, width: number) {
    const reduced = env.motion() === "reduced";
    stagePane.style.transform = `translate3d(${p * width}px, 0, 0)`;
    if (!reduced) {
      drawerInner.style.transform = `translate3d(${(1 - p) * -24}px, 0, 0)`;
      stageCard.style.transform = `scale(${1 - p * 0.06})`;
    }
    stageVeil.style.opacity = String(p);
  }

  function clearDragStyles() {
    stagePane.style.transform = "";
    drawerInner.style.transform = "";
    stageCard.style.transform = "";
    stageVeil.style.opacity = "";
  }

  function openDrawer() {
    if (drawerLocked()) return;
    setDrawerOpen(true);
  }

  function closeDrawer(instant = false) {
    if (instant || env.motion() === "reduced") {
      rootEl.setAttribute("data-instant", "");
      setDrawerOpen(false);
      void rootEl.offsetWidth;
      rootEl.removeAttribute("data-instant");
      return;
    }
    setDrawerOpen(false);
  }

  createEffect(() => {
    const open = drawerOpen();
    if (drawerPane) drawerPane.inert = !open;
    if (stageContent) stageContent.inert = open;
    if (open) {
      releaseLayer ??= nav.pushLayer(() => closeDrawer());
    } else {
      releaseLayer?.();
      releaseLayer = null;
    }
  });

  createEffect(() => {
    if (nav.pages().length > 0 && drawerOpen()) {
      closeDrawer(true);
    }
  });

  onMount(() => {
    drawerPane.inert = !drawerOpen();
    stageContent.inert = drawerOpen();

    let gesture: {
      startX: number;
      startY: number;
      startP: number;
      width: number;
      lastX: number;
      lastTime: number;
      velocityX: number;
      dx: number;
      p: number;
      dragging: boolean;
    } | null = null;

    const touchStart = (event: TouchEvent) => {
      gesture = null;
      if (drawerLocked() || event.touches.length !== 1) return;
      const target = event.target as HTMLElement | null;
      if (!target) return;
      if (ownsHorizontalGesture(target, rootEl)) return;
      if (target.closest('input, textarea, [role="slider"]')) return;
      const width = drawerPane.offsetWidth;
      if (width <= 0) return;
      const touch = event.touches[0];
      const currentP = clampProgress(readTranslateX(stagePane) / width || (drawerOpen() ? 1 : 0));
      gesture = {
        startX: touch.clientX,
        startY: touch.clientY,
        startP: currentP,
        width,
        lastX: touch.clientX,
        lastTime: performance.now(),
        velocityX: 0,
        dx: 0,
        p: currentP,
        dragging: false,
      };
    };

    const touchMove = (event: TouchEvent) => {
      if (!gesture || event.touches.length !== 1) return;
      const touch = event.touches[0];
      const dx = touch.clientX - gesture.startX;
      const dy = touch.clientY - gesture.startY;
      const now = performance.now();
      const elapsed = now - gesture.lastTime;
      if (elapsed > 0) {
        const instantVelocity = (touch.clientX - gesture.lastX) / elapsed;
        gesture.velocityX = gesture.velocityX * 0.35 + instantVelocity * 0.65;
      }
      gesture.lastX = touch.clientX;
      gesture.lastTime = now;

      if (!gesture.dragging) {
        if (Math.abs(dy) > Math.abs(dx) && Math.abs(dy) > 5) {
          gesture = null;
          return;
        }
        if (Math.abs(dx) <= 6) return;
        if (gesture.startP <= 0.01 && dx < 0) {
          gesture = null;
          return;
        }
        if (gesture.startP >= 0.99 && dx > 0) {
          gesture = null;
          return;
        }
        if (!event.cancelable) {
          gesture = null;
          return;
        }
        gesture.dragging = true;
        rootEl.setAttribute("data-dragging", "");
      }

      event.preventDefault();
      gesture.dx = dx;
      gesture.p = clampProgress(gesture.startP + dx / gesture.width);
      applyDragProgress(gesture.p, gesture.width);
    };

    const touchEnd = () => {
      const current = gesture;
      gesture = null;
      if (!current?.dragging) return;
      const velocityX = performance.now() - current.lastTime < 100 ? current.velocityX : 0;
      const threshold = Math.min(48, current.width * 0.16);
      const nextOpen =
        Math.abs(velocityX) > 0.3 && Math.abs(current.dx) > 8
          ? velocityX > 0
          : Math.abs(current.dx) > threshold
            ? current.dx > 0
            : current.p > 0.5;

      // Re-enable transitions while still at the dragged transform, flush
      // style once, then clear inline overrides so CSS transitions smoothly
      // from the dragged position to the resting open/closed state in 240ms.
      rootEl.removeAttribute("data-dragging");
      void stagePane.offsetWidth;
      clearDragStyles();
      setDrawerOpen(nextOpen);
    };

    rootEl.addEventListener("touchstart", touchStart, { passive: true });
    rootEl.addEventListener("touchmove", touchMove, { passive: false });
    rootEl.addEventListener("touchend", touchEnd);
    rootEl.addEventListener("touchcancel", touchEnd);

    onCleanup(() => {
      releaseLayer?.();
      rootEl.removeEventListener("touchstart", touchStart);
      rootEl.removeEventListener("touchmove", touchMove);
      rootEl.removeEventListener("touchend", touchEnd);
      rootEl.removeEventListener("touchcancel", touchEnd);
    });
  });

  onMount(() => props.drawerRef(openDrawer));

  return (
    <div
      ref={rootEl}
      class="stack-frame"
      data-open={drawerOpen() || undefined}
      data-locked={drawerLocked() || undefined}
    >
      <div ref={drawerPane} class="drawer-pane">
        <div ref={drawerInner} class="drawer-inner">
          <SessionList onNavigate={() => closeDrawer()} />
        </div>
      </div>

      <div ref={stagePane} class="stage-pane">
        <div ref={stageCard} class="stage-card">
          <div ref={stageContent} class="stage-content">
            <Stack root={() => props.chat} renderPage={props.renderPage} />
          </div>

          <button
            ref={stageVeil}
            type="button"
            class="stage-veil"
            data-active={drawerOpen() || undefined}
            tabIndex={drawerOpen() ? 0 : -1}
            aria-hidden={!drawerOpen()}
            aria-label={t("sessions.closeDrawer")}
            onClick={() => closeDrawer()}
          />
        </div>
      </div>
    </div>
  );
}
