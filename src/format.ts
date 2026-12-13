import { lang, t } from "./i18n";

function locale(): string {
  return lang() === "zh-CN" ? "zh-CN" : "en-US";
}

export function formatCompactTokens(value: number): string {
  if (!Number.isFinite(value) || value <= 0) return "0";
  if (value < 1000) return String(Math.round(value));
  if (value < 1_000_000) {
    const scaled = value / 1000;
    if (Math.round(scaled) >= 1000) {
      return `${(value / 1_000_000).toFixed(1)}M`;
    }
    return `${scaled < 100 ? scaled.toFixed(1) : Math.round(scaled)}k`;
  }
  const scaled = value / 1_000_000;
  return `${scaled < 100 ? scaled.toFixed(1) : Math.round(scaled)}M`;
}

export function formatClock(iso: string): string {
  const time = Date.parse(iso);
  if (!Number.isFinite(time)) return "";
  return new Date(time).toLocaleTimeString(locale(), {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
}

/** Localized date + time for hover bubbles on message dots. */
export function formatFullTime(iso: string): string {
  const time = Date.parse(iso);
  if (!Number.isFinite(time)) return "";
  return new Intl.DateTimeFormat(locale(), {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(time));
}

export function formatElapsed(totalSeconds: number): string {
  const seconds = Math.max(0, Math.round(totalSeconds));
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = seconds % 60;
  if (hours > 0) {
    return `${hours}:${String(minutes).padStart(2, "0")}:${String(rest).padStart(2, "0")}`;
  }
  return `${minutes}:${String(rest).padStart(2, "0")}`;
}

export function formatCountdown(expiresAt: string, now: number): string {
  const expires = Date.parse(expiresAt);
  if (!Number.isFinite(expires)) return "";
  const remaining = expires - now;
  if (remaining <= 0) return t("common.expired");
  return formatElapsed(remaining / 1000);
}

/** Compact call duration: 4s, 1m 12s. */
export function formatShortDuration(ms: number): string {
  const seconds = Math.max(0, Math.round(ms / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  return rest === 0 ? `${minutes}m` : `${minutes}m ${rest}s`;
}

/** "Thought for 49s", "Thought for a while", or the live "Thinking". */
export function thoughtTitle(durationMs: number, live: boolean): string {
  if (live) return t("common.thinking");
  if (!Number.isFinite(durationMs) || durationMs < 3000) return t("format.thoughtAWhile");
  return t("format.thoughtFor", { duration: formatShortDuration(durationMs) });
}
