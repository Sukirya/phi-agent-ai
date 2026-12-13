import { createEffect, createRoot, createSignal } from "solid-js";
import { isNativeDesktop, platform as nativePlatform } from "../platform";
import { prefs } from "./prefs";

export type Frame = "split" | "stack";
export type Input = "pointer" | "touch";
export type Motion = "full" | "reduced";
export type HostPlatform = "windows" | "macos" | "linux" | "android" | "ios" | "web";

export interface Capabilities {
  chrome: "caption-buttons" | "traffic-lights" | "none";

  systemBack: boolean;

  revealInFolder: boolean;
}

export const SPLIT_MIN_WIDTH = 760;

const WINDOW_BACKGROUND = { light: "#ffffff", dark: "#18181b" } as const;
const PLATFORMS: readonly HostPlatform[] = ["windows", "macos", "linux", "android", "ios", "web"];

function queryParam(name: string): string | null {
  if (typeof window === "undefined") return null;
  return new URLSearchParams(window.location.search).get(name);
}

function detectInitialPlatform(): HostPlatform {
  const forced = queryParam("platform") as HostPlatform | null;
  if (forced && PLATFORMS.includes(forced)) return forced;
  if (typeof navigator === "undefined") return "web";
  const ua = navigator.userAgent;
  if (/Android/i.test(ua)) return "android";
  if (/iPhone|iPad|iPod/i.test(ua)) return "ios";
  if (isNativeDesktop()) {
    if (/Mac/i.test(ua)) return "macos";
    if (/Win/i.test(ua)) return "windows";
    if (/Linux/i.test(ua)) return "linux";
  }
  return "web";
}

function capabilitiesFor(host: HostPlatform, forced: boolean): Capabilities {
  const nativeChrome = isNativeDesktop() || forced;
  switch (host) {
    case "windows":
    case "linux":
      return {
        chrome: nativeChrome ? "caption-buttons" : "none",
        systemBack: false,
        revealInFolder: true,
      };
    case "macos":
      return {
        chrome: nativeChrome ? "traffic-lights" : "none",
        systemBack: false,
        revealInFolder: true,
      };
    case "android":
      return { chrome: "none", systemBack: true, revealInFolder: false };
    case "ios":
      return { chrome: "none", systemBack: false, revealInFolder: false };
    case "web":
      return { chrome: "none", systemBack: true, revealInFolder: false };
  }
}

function watchMedia(query: string): () => boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return () => false;
  }
  const list = window.matchMedia(query);
  const [matches, setMatches] = createSignal(list.matches);
  list.addEventListener("change", (event) => setMatches(event.matches));
  return matches;
}

export const env = createRoot(() => {
  const forcedPlatform = queryParam("platform") as HostPlatform | null;
  const hasForcedPlatform = Boolean(forcedPlatform && PLATFORMS.includes(forcedPlatform));
  const [hostPlatform, setHostPlatformSignal] = createSignal<HostPlatform>(detectInitialPlatform());

  const capabilities = (): Capabilities => capabilitiesFor(hostPlatform(), hasForcedPlatform);

  const initialWidth =
    typeof document !== "undefined" ? document.documentElement.clientWidth || 1280 : 1280;
  const [width, setWidth] = createSignal(initialWidth);

  if (typeof document !== "undefined" && typeof ResizeObserver !== "undefined") {
    new ResizeObserver(([entry]) => {
      if (entry) setWidth(entry.contentRect.width);
    }).observe(document.documentElement);
  }

  const coarse = watchMedia("(pointer: coarse)");
  const forcedInput = queryParam("input") as Input | null;
  const input = (): Input =>
    forcedInput === "pointer" || forcedInput === "touch"
      ? forcedInput
      : coarse()
        ? "touch"
        : "pointer";

  const frame = (): Frame => (width() < SPLIT_MIN_WIDTH ? "stack" : "split");

  const systemReduced = watchMedia("(prefers-reduced-motion: reduce)");
  const motion = (): Motion => {
    const pref = prefs().motion;
    if (pref === "auto") return systemReduced() ? "reduced" : "full";
    return pref;
  };

  const systemDark = watchMedia("(prefers-color-scheme: dark)");
  const scheme = (): "light" | "dark" => {
    const pref = prefs().theme;
    if (pref === "system") return systemDark() ? "dark" : "light";
    return pref;
  };

  function setHostPlatform(value: string | null | undefined) {
    if (hasForcedPlatform || !value) return;
    if (PLATFORMS.includes(value as HostPlatform)) {
      setHostPlatformSignal(value as HostPlatform);
    }
  }

  if (typeof document !== "undefined") {
    const root = document.documentElement;
    createEffect(() => {
      root.dataset.platform = hostPlatform();
    });
    createEffect(() => {
      root.dataset.frame = frame();
    });
    createEffect(() => {
      root.dataset.input = input();
    });
    createEffect(() => {
      root.dataset.motion = motion();
    });
    createEffect(() => {
      const pref = prefs().theme;
      if (pref === "system") delete root.dataset.theme;
      else root.dataset.theme = pref;
      nativePlatform.setWindowBackground(WINDOW_BACKGROUND[scheme()]);
    });
  }

  return {
    platform: hostPlatform,
    setHostPlatform,
    capabilities,
    width,
    frame,
    input,
    motion,
    scheme,
  };
});
