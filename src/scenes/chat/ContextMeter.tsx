import { Overlay, createOverlay } from "@rya-ui/solid";
import { Show, createMemo } from "solid-js";
import { useChat } from "../../core/chat/ChatProvider";
import { formatCompactTokens } from "../../format";
import { t } from "../../i18n";

function clampPercent(value: number): number {
  return Math.max(0, Math.min(100, value));
}

export function ContextMeter() {
  const chat = useChat();
  const overlay = createOverlay();

  const usage = () => chat.detail()?.session.contextUsage ?? null;
  const contextWindow = () => usage()?.contextWindow ?? null;
  const used = () => usage()?.usedTokens ?? 0;

  const ratio = createMemo(() => {
    const win = contextWindow();
    if (!win || win <= 0) return 0;
    return Math.min(1, used() / win);
  });
  const hasUsage = () => contextWindow() !== null && (contextWindow() ?? 0) > 0;
  const percent = createMemo(() => Math.round(ratio() * 100));
  const tone = createMemo(() =>
    !hasUsage() ? "idle" : ratio() > 0.95 ? "danger" : ratio() > 0.8 ? "warning" : "normal",
  );

  const segments = createMemo(() => {
    const u = usage();
    if (!u) return null;
    const chars = u.historyChars + u.toolsChars + u.systemChars;
    const win = contextWindow() ?? u.usedTokens;
    if (chars <= 0) {
      return {
        messages: 0,
        tools: 0,
        system: 0,
        remaining: Math.max(0, win),
        scale: Math.max(1, win),
      };
    }
    const total = u.usedTokens;
    const messages = Math.round((total * u.historyChars) / chars);
    const tools = Math.round((total * u.toolsChars) / chars);
    const system = Math.max(0, total - messages - tools);
    const remaining = contextWindow() !== null ? Math.max(0, (contextWindow() ?? 0) - total) : 0;
    return { messages, tools, system, remaining, scale: Math.max(1, win) };
  });

  const avgSpeed = () => {
    const value = usage()?.averageTps ?? 0;
    return Number.isFinite(value) && value > 0 ? `${value.toFixed(1)} tok/s` : "—";
  };

  const cacheHit = () => {
    const u = usage();
    if (!u || u.totalTokens <= 0) return "—";
    return `${Math.round(u.cacheHit * 100)}%`;
  };

  const radius = 7.5;
  const circumference = 2 * Math.PI * radius;
  const dashOffset = () => circumference * (1 - ratio());

  return (
    <>
      <button
        type="button"
        class="ctx-ring-btn"
        data-tone={tone()}
        aria-label={
          hasUsage() ? t("context.usedPercent", { percent: percent() }) : t("context.usage")
        }
        title={hasUsage() ? t("context.usedPercent", { percent: percent() }) : t("context.usage")}
        {...overlay.trigger}
      >
        <svg viewBox="0 0 20 20" width="20" height="20" aria-hidden="true">
          <circle cx="10" cy="10" r={radius} class="ctx-track" />
          <circle
            cx="10"
            cy="10"
            r={radius}
            class="ctx-fill"
            stroke-dasharray={`${circumference}`}
            stroke-dashoffset={`${dashOffset()}`}
          />
        </svg>
      </button>

      <Overlay
        overlay={overlay}
        label={t("context.window")}
        title={t("context.window")}
        placement="top-end"
        role="dialog"
        class="ctx-surface"
      >
        <div class="ctx-panel">
          <Show when={usage()} fallback={<p class="ctx-empty">{t("context.empty")}</p>}>
            {(u) => (
              <>
                <div class="ctx-head">
                  <span class="ctx-used tabular">
                    {formatCompactTokens(used())} /{" "}
                    {contextWindow() !== null ? formatCompactTokens(contextWindow()!) : "—"}
                  </span>
                  <Show when={hasUsage()}>
                    <span class="ctx-pct tabular">{percent()}%</span>
                  </Show>
                </div>

                <Show when={segments()}>
                  {(seg) => (
                    <>
                      <div class="ctx-bar" aria-hidden="true">
                        <span
                          class="ctx-seg ctx-seg-msg"
                          style={{
                            width: `${clampPercent((seg().messages / seg().scale) * 100)}%`,
                          }}
                        />
                        <span
                          class="ctx-seg ctx-seg-tool"
                          style={{
                            width: `${clampPercent((seg().tools / seg().scale) * 100)}%`,
                          }}
                        />
                        <span
                          class="ctx-seg ctx-seg-sys"
                          style={{
                            width: `${clampPercent((seg().system / seg().scale) * 100)}%`,
                          }}
                        />
                      </div>

                      <dl class="ctx-breakdown">
                        <div class="ctx-row">
                          <dt>
                            <span class="ctx-dot ctx-seg-msg" />
                            {t("context.messages")}
                          </dt>
                          <dd class="tabular">{formatCompactTokens(seg().messages)}</dd>
                        </div>
                        <div class="ctx-row">
                          <dt>
                            <span class="ctx-dot ctx-seg-tool" />
                            {t("context.systemTools")}
                          </dt>
                          <dd class="tabular">{formatCompactTokens(seg().tools)}</dd>
                        </div>
                        <div class="ctx-row">
                          <dt>
                            <span class="ctx-dot ctx-seg-sys" />
                            {t("context.systemPrompt")}
                          </dt>
                          <dd class="tabular">{formatCompactTokens(seg().system)}</dd>
                        </div>
                        <div class="ctx-row">
                          <dt>
                            <span class="ctx-dot ctx-seg-free" />
                            {t("context.remaining")}
                          </dt>
                          <dd class="tabular">
                            {contextWindow() !== null ? formatCompactTokens(seg().remaining) : "—"}
                          </dd>
                        </div>
                      </dl>
                    </>
                  )}
                </Show>

                <div class="ctx-stats">
                  <div class="ctx-stat">
                    <span class="ctx-stat-k">{t("context.turnsSteps")}</span>
                    <span class="ctx-stat-v tabular">
                      {u().turns} / {u().steps}
                    </span>
                  </div>
                  <div class="ctx-stat">
                    <span class="ctx-stat-k">{t("context.speed")}</span>
                    <span class="ctx-stat-v tabular">{avgSpeed()}</span>
                  </div>
                  <div class="ctx-stat">
                    <span class="ctx-stat-k">{t("context.cacheHit")}</span>
                    <span class="ctx-stat-v tabular">{cacheHit()}</span>
                  </div>
                </div>
              </>
            )}
          </Show>
        </div>
      </Overlay>
    </>
  );
}
