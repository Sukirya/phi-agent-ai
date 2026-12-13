import { Button, Overlay, Switch, type OverlayHandle } from "@rya-ui/solid";
import { For, Show, createMemo } from "solid-js";
import { nav } from "../../app/nav";
import { IconCheck, IconChevronLeft, IconChevronRight } from "../../components/Icons";
import { ModelBrand } from "../../components/ModelBrand";
import { useChat } from "../../core/chat/ChatProvider";
import { formatCompactTokens } from "../../format";
import { t } from "../../i18n";
import type { ThinkingLevel } from "../../types";

const PICKER_EFFORTS: readonly ThinkingLevel[] = ["low", "medium", "high", "xhigh", "max"];

export function effortLabel(effort: ThinkingLevel): string {
  switch (effort) {
    case "off":
      return t("common.effortOff");
    case "low":
      return t("model.effort.low");
    case "medium":
      return t("model.effort.medium");
    case "high":
      return t("model.effort.high");
    case "xhigh":
      return t("model.effort.xhigh");
    case "max":
      return t("model.effort.max");
  }
}

export function normalizePickerEffort(value: ThinkingLevel | undefined): ThinkingLevel {
  return value && value !== "off" ? value : "high";
}

export function ModelMenu(props: { overlay: OverlayHandle }) {
  const chat = useChat();

  const groups = createMemo(() => {
    const providers = chat.boot()?.providers ?? [];
    return providers
      .map((provider) => ({ provider, models: provider.models.filter((model) => model.enabled) }))
      .filter((entry) => entry.models.length > 0);
  });

  const currentEffort = () => normalizePickerEffort(chat.selection()?.thinking);
  const effortIndex = () => Math.max(0, PICKER_EFFORTS.indexOf(currentEffort()));

  function stepEffort(delta: number) {
    const next = PICKER_EFFORTS[effortIndex() + delta];
    if (next) chooseEffort(next);
  }

  function chooseModel(providerId: string, modelId: string) {
    chat.updateSelection({
      providerId,
      modelId,
      thinking: currentEffort(),
    });
    props.overlay.close();
  }

  function chooseEffort(thinking: ThinkingLevel) {
    const current = chat.selection();
    if (!current) return;
    chat.updateSelection({ ...current, thinking });
  }

  return (
    <Overlay
      overlay={props.overlay}
      label={t("model.menuLabel")}
      title={t("model.title")}
      placement="top-start"
      role="dialog"
      class="model-menu-surface"
    >
      <div class="model-menu">
        <Show
          when={groups().length > 0}
          fallback={
            <div class="model-menu-empty">
              <p>{t("model.openSettings")}</p>
              <Button
                size="sm"
                variant="secondary"
                onClick={() => {
                  props.overlay.close();
                  nav.showSection("providers");
                }}
              >
                {t("settings.title")}
              </Button>
            </div>
          }
        >
          <div class="model-groups">
            <For each={groups()}>
              {(group) => (
                <div class="model-group">
                  <div class="model-group-name">{group.provider.name}</div>
                  <For each={group.models}>
                    {(model) => {
                      const active = () =>
                        chat.selection()?.providerId === group.provider.id &&
                        chat.selection()?.modelId === model.id;
                      const displayName = () =>
                        model.name && model.name !== model.id ? model.name : model.id;
                      return (
                        <button
                          type="button"
                          class="choice-item model-option"
                          aria-pressed={active()}
                          data-selected={active() || undefined}
                          onClick={() => chooseModel(group.provider.id, model.id)}
                        >
                          <ModelBrand model={model.id} />
                          <span class="model-option-name">{displayName()}</span>
                          <Show when={model.contextWindow && model.contextWindow > 0}>
                            <span class="choice-item-meta mono">
                              {formatCompactTokens(model.contextWindow!)}
                            </span>
                          </Show>
                          <span class="choice-item-check" aria-hidden="true">
                            <Show when={active()}>
                              <IconCheck />
                            </Show>
                          </span>
                        </button>
                      );
                    }}
                  </For>
                </div>
              )}
            </For>
          </div>

          <div class="model-effort">
            <div class="model-effort-head">
              <span class="model-effort-label">{t("model.fusion")}</span>
              <Switch checked={chat.fusion()} onChange={chat.setFusion} label={t("model.fusion")} />
            </div>
            <p class="model-meta">{t("model.fusionDescription")}</p>
          </div>
          <div class="model-effort">
            <div class="model-effort-head">
              <span class="model-effort-label">{t("model.thinkingEffort")}</span>
            </div>
            <div class="effort-stepper">
              <button
                type="button"
                class="effort-step-btn"
                aria-label={t("model.effortDown")}
                disabled={effortIndex() <= 0}
                onClick={() => stepEffort(-1)}
              >
                <IconChevronLeft />
              </button>
              <span class="effort-step-value" aria-live="polite">
                {effortLabel(currentEffort())}
              </span>
              <button
                type="button"
                class="effort-step-btn"
                aria-label={t("model.effortUp")}
                disabled={effortIndex() >= PICKER_EFFORTS.length - 1}
                onClick={() => stepEffort(1)}
              >
                <IconChevronRight />
              </button>
            </div>
          </div>
        </Show>
      </div>
    </Overlay>
  );
}
