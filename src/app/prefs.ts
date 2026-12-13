import { createSignal } from "solid-js";
import {
  normalizeSendKey,
  normalizeTheme,
  type SendKeyPreference,
  type ThemePreference,
} from "../core/settings/preferences";
import { setLang, type Lang } from "../i18n";
import type { Bootstrap } from "../types";

export type MotionPref = "auto" | "full" | "reduced";

export interface Prefs {
  theme: ThemePreference;
  motion: MotionPref;
  lang: Lang;
  sendKey: SendKeyPreference;
}

const STORAGE_KEY = "phi.prefs";

function defaultLang(): Lang {
  if (typeof navigator === "undefined") return "en";
  return navigator.language.toLowerCase().startsWith("zh") ? "zh-CN" : "en";
}

function normalizeMotion(value: unknown): MotionPref {
  return value === "full" || value === "reduced" ? value : "auto";
}

function normalizeLang(value: unknown): Lang {
  return value === "zh-CN" ? "zh-CN" : "en";
}

function readStored(): Prefs {
  const defaults: Prefs = {
    theme: "system",
    motion: "auto",
    lang: defaultLang(),
    sendKey: "enter",
  };
  if (typeof window === "undefined") return defaults;
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return defaults;
    const parsed = JSON.parse(raw) as Partial<Prefs>;
    return {
      theme: normalizeTheme(parsed.theme),
      motion: normalizeMotion(parsed.motion),
      lang: parsed.lang ? normalizeLang(parsed.lang) : defaults.lang,
      sendKey: normalizeSendKey(parsed.sendKey),
    };
  } catch {
    return defaults;
  }
}

function writeStored(next: Prefs) {
  if (typeof window === "undefined") return;
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // Private mode or storage unavailable: keep in memory for this session.
  }
}

const initial = readStored();
setLang(initial.lang);

const [prefs, setPrefsSignal] = createSignal<Prefs>(initial);

export { prefs };

export function setPref<K extends keyof Prefs>(key: K, value: Prefs[K]) {
  if (prefs()[key] === value) return;
  const next = { ...prefs(), [key]: value };
  setPrefsSignal(next);
  if (key === "lang") setLang(value as Lang);
  writeStored(next);
}

export function syncPrefsFromBootstrap(bootstrap: Bootstrap) {
  const next: Prefs = {
    theme: normalizeTheme(bootstrap.preferences.theme),
    motion: prefs().motion,
    lang: normalizeLang(bootstrap.language),
    sendKey: normalizeSendKey(bootstrap.preferences.sendKey),
  };
  if (Object.keys(next).every((key) => next[key as keyof Prefs] === prefs()[key as keyof Prefs]))
    return;
  setPrefsSignal(next);
  setLang(next.lang);
  writeStored(next);
}
