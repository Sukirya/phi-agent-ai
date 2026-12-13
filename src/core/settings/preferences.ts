export type ThemePreference = "system" | "light" | "dark";
export type SendKeyPreference = "enter" | "mod_enter";
export type ApprovalModePreference = "standard" | "full_access";

export function normalizeTheme(value: unknown): ThemePreference {
  return value === "light" || value === "dark" ? value : "system";
}

export function normalizeSendKey(value: unknown): SendKeyPreference {
  return value === "mod_enter" ? "mod_enter" : "enter";
}

export function normalizeApprovalMode(value: unknown): ApprovalModePreference {
  return value === "full_access" ? "full_access" : "standard";
}

export function isSendKey(
  event: Pick<KeyboardEvent, "key" | "shiftKey" | "ctrlKey" | "metaKey" | "altKey">,
  preference: SendKeyPreference,
): boolean {
  if (event.key !== "Enter" || event.altKey) return false;
  if (preference === "mod_enter") {
    return (event.ctrlKey || event.metaKey) && !event.shiftKey;
  }
  return !event.shiftKey;
}
