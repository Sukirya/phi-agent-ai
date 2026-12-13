import { createSignal } from "solid-js";
import { messages, pluralMessages, type MessageKey, type PluralKey } from "./catalog";

export type { MessageKey, PluralKey };

export type Lang = "en" | "zh-CN";

const [current, setCurrent] = createSignal<Lang>("en");

export function setLang(value: string | null | undefined) {
  const next: Lang = value === "zh-CN" ? "zh-CN" : "en";
  setCurrent(next);
  if (typeof document !== "undefined") {
    document.documentElement.lang = next;
  }
}

export function lang(): Lang {
  return current();
}

export function locale(): "zh-CN" | "en-US" {
  return current() === "zh-CN" ? "zh-CN" : "en-US";
}

function fill(template: string, args: Record<string, string | number>): string {
  return template.replace(/\{(\w+)\}/g, (match, name: string) =>
    name in args ? String(args[name]) : match,
  );
}

export function t(key: MessageKey, args?: Record<string, string | number>): string {
  const [english, chinese] = messages[key];
  const template = current() === "zh-CN" ? chinese : english;
  return args ? fill(template, args) : template;
}

export function tPlural(
  key: PluralKey,
  count: number,
  args: Record<string, string | number> = {},
): string {
  const entry = pluralMessages[key];
  if (current() === "zh-CN") {
    return fill(entry.zh, { n: count, ...args });
  }
  const form = new Intl.PluralRules("en").select(count) === "one" ? entry.one : entry.other;
  return fill(form, { n: count, ...args });
}
