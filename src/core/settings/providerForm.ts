import { t } from "../../i18n";
import type { ProviderInput } from "./types";

export function entries(map: Record<string, string> | undefined): { key: string; value: string }[] {
  return Object.entries(map ?? {}).map(([key, value]) => ({ key, value }));
}

function urlMessage(kind: "base" | "website"): string {
  return kind === "base" ? t("providers.baseUrlScheme") : t("providers.websiteScheme");
}

function urlError(raw: string, kind: "base" | "website"): string {
  const value = raw.trim();
  if (!value) return "";
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? "" : urlMessage(kind);
  } catch {
    return urlMessage(kind);
  }
}

export type FieldErrors = {
  name?: string;
  baseUrl?: string;
  website?: string;
};

export function validateConnection(draft: ProviderInput): FieldErrors {
  const errors: FieldErrors = {};
  if (!(draft.name ?? "").trim()) errors.name = t("providers.nameRequired");
  if (!(draft.baseUrl ?? "").trim()) {
    errors.baseUrl = t("providers.baseUrlRequired");
  } else {
    const baseError = urlError(draft.baseUrl ?? "", "base");
    if (baseError) errors.baseUrl = baseError;
  }
  const websiteError = urlError(draft.websiteUrl ?? "", "website");
  if (websiteError) errors.website = websiteError;
  return errors;
}

export function protocolLabel(protocol: string): string {
  switch (protocol) {
    case "anthropic_messages":
      return t("providers.protocolAnthropic");
    case "openai_chat":
      return t("providers.protocolOpenaiChat");
    case "openai_responses":
      return t("providers.protocolOpenaiResponses");
    default:
      return protocol;
  }
}
