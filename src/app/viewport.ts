import { createSignal, onCleanup, onMount } from "solid-js";

export type NativeViewport = {
  height: number;
  ime?: number;
  keyboard: boolean;
  safeTop?: number;
  safeBottom?: number;
};

type ViewportWindow = Window & {
  __PHI_VIEWPORT__?: NativeViewport;
  __phiViewportUpdate?: () => void;
};

export const [keyboardVisible, setKeyboardVisible] = createSignal(false);

export function visibleAppHeight(visualHeight: number, nativeHeight?: number): number {
  return nativeHeight !== undefined && nativeHeight > 0 ? nativeHeight : visualHeight;
}

export function useVisualViewport() {
  onMount(() => {
    const win = window as ViewportWindow;
    const viewport = window.visualViewport;
    const root = document.documentElement;
    let baseline = window.innerHeight;
    let lastKeyboard = false;
    const update = () => {
      if (viewport && Math.abs(viewport.scale - 1) > 0.01) return;
      const native = win.__PHI_VIEWPORT__;
      const height = visibleAppHeight(viewport?.height ?? window.innerHeight, native?.height);
      baseline = Math.max(baseline, window.innerHeight);
      const ime = native?.ime ?? Math.max(0, baseline - height);
      const visible = native?.keyboard ?? ime > 120;
      if (visible !== lastKeyboard) {
        lastKeyboard = visible;
        setKeyboardVisible(visible);
        root.toggleAttribute("data-keyboard", visible);
      }
      root.style.setProperty("--app-height", `${height}px`);
      root.style.setProperty("--app-top", `${viewport?.offsetTop ?? 0}px`);
      root.style.setProperty("--ime-bottom", `${ime}px`);
      if (native?.safeTop !== undefined) {
        root.style.setProperty("--native-safe-top", `${native.safeTop}px`);
      }
      if (native?.safeBottom !== undefined) {
        root.style.setProperty("--native-safe-bottom", `${native.safeBottom}px`);
      }
    };
    const orient = () => {
      baseline = window.innerHeight;
      update();
    };
    win.__phiViewportUpdate = update;
    viewport?.addEventListener("resize", update);
    viewport?.addEventListener("scroll", update);
    window.addEventListener("resize", update);
    window.addEventListener("phi-viewport", update);
    window.addEventListener("orientationchange", orient);
    document.addEventListener("focusin", update);
    document.addEventListener("focusout", update);
    update();
    onCleanup(() => {
      if (win.__phiViewportUpdate === update) delete win.__phiViewportUpdate;
      viewport?.removeEventListener("resize", update);
      viewport?.removeEventListener("scroll", update);
      window.removeEventListener("resize", update);
      window.removeEventListener("phi-viewport", update);
      window.removeEventListener("orientationchange", orient);
      document.removeEventListener("focusin", update);
      document.removeEventListener("focusout", update);
      root.style.removeProperty("--app-height");
      root.style.removeProperty("--app-top");
      root.style.removeProperty("--ime-bottom");
      root.style.removeProperty("--native-safe-top");
      root.style.removeProperty("--native-safe-bottom");
      root.removeAttribute("data-keyboard");
      setKeyboardVisible(false);
    });
  });
}
