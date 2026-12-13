import { t, type MessageKey } from "./i18n";

export type Tone = "live" | "ok" | "warn" | "danger" | "idle";

const STATE_LABELS: Record<string, MessageKey> = {
  Scheduled: "status.scheduled",
  Running: "status.running",
  WaitingApproval: "status.waitingApproval",
  Succeeded: "status.succeeded",
  Failed: "status.failed",
  Aborted: "status.aborted",
  AwaitingReconciliation: "status.needsReview",
  Normal: "status.normal",
  Degraded: "status.degraded",
  Maintenance: "status.maintenance",
};

export function stateLabel(state: string | null | undefined): string {
  if (!state) return "";
  const key = STATE_LABELS[state];
  return key ? t(key) : state;
}

export function isActiveState(state: string | null | undefined): boolean {
  return state === "Scheduled" || state === "Running" || state === "WaitingApproval";
}

export function runTone(state: string | null | undefined): Tone {
  switch (state) {
    case "Scheduled":
    case "Running":
      return "live";
    case "WaitingApproval":
    case "AwaitingReconciliation":
      return "warn";
    case "Succeeded":
      return "ok";
    case "Failed":
    case "Aborted":
      return "danger";
    default:
      return "idle";
  }
}

export function riskTagText(level: string): string {
  switch (level) {
    case "high":
      return t("approval.riskHigh");
    case "medium":
      return t("approval.riskMedium");
    default:
      return t("approval.riskLow");
  }
}
