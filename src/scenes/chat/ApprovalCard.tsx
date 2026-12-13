import { Button } from "@rya-ui/solid";
import { Show, createSignal } from "solid-js";
import { IconShieldAlert, IconShieldCheck } from "../../components/Icons";
import { formatCountdown } from "../../format";
import { t } from "../../i18n";
import { riskTagText } from "../../status";
import type { PendingApproval } from "../../types";

function previewText(value: unknown): string {
  if (value && typeof value === "object" && "command" in value) {
    const command = (value as { command?: unknown }).command;
    if (typeof command === "string") return `$ ${command}`;
  }
  return JSON.stringify(value, null, 2);
}

export function ApprovalCard(props: {
  approval: PendingApproval;
  now: number;
  onResolve: (approved: boolean) => Promise<void>;
}) {
  const [busy, setBusy] = createSignal(false);
  const level = () => props.approval.riskLevel;
  const expired = () => {
    const expires = Date.parse(props.approval.expiresAt);
    return Number.isFinite(expires) && expires <= props.now;
  };
  const countdown = () => formatCountdown(props.approval.expiresAt, props.now);

  async function resolve(approved: boolean) {
    if (busy()) return;
    setBusy(true);
    try {
      await props.onResolve(approved);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Show
      when={level() !== "low"}
      fallback={
        <div class="approval-low" role="region" aria-label={t("approval.required")}>
          <IconShieldCheck />
          <code class="approval-low-cmd mono">{previewText(props.approval.argsPreview)}</code>
          <div class="approval-low-actions">
            <Button
              size="sm"
              variant="ghost"
              disabled={busy() || expired()}
              onClick={() => void resolve(false)}
            >
              {t("approval.deny")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={busy() || expired()}
              onClick={() => void resolve(true)}
            >
              {t("approval.approve")}
            </Button>
          </div>
        </div>
      }
    >
      <section class="approval-card" data-risk={level()} aria-label={t("approval.required")}>
        <div class="approval-head">
          <span class="approval-shield" aria-hidden="true">
            {level() === "high" ? <IconShieldAlert /> : <IconShieldCheck />}
          </span>
          <span class="approval-title">{props.approval.toolId}</span>
          <span class="pill" data-tone={level() === "high" ? "danger" : "warning"}>
            {riskTagText(level())}
          </span>
          <span class="approval-timer tabular" data-expired={expired() || undefined}>
            <Show when={!expired()} fallback={<span>{t("common.expired")}</span>}>
              {t("approval.expiresIn", { time: countdown() })}
            </Show>
          </span>
        </div>

        <p class="approval-reason">{props.approval.risk}</p>

        <pre class="approval-cmd mono">
          <code>{previewText(props.approval.argsPreview)}</code>
        </pre>

        <div class="approval-digest mono" data-strong={level() === "high" || undefined}>
          {t("approval.digest", {
            digest: `${props.approval.actionDigest.slice(0, 24)}…`,
          })}
        </div>

        <div class="approval-actions">
          <Show when={level() === "high"}>
            <span class="approval-note">{t("approval.scopeNote")}</span>
          </Show>
          <div class="approval-action-btns">
            <Button
              variant="secondary"
              disabled={busy() || expired()}
              onClick={() => void resolve(false)}
            >
              {t("approval.deny")}
            </Button>
            <Button
              variant={level() === "high" ? "danger" : "primary"}
              disabled={busy() || expired()}
              onClick={() => void resolve(true)}
            >
              {level() === "high" ? t("approval.approveAndRun") : t("approval.approve")}
            </Button>
          </div>
        </div>
      </section>
    </Show>
  );
}
