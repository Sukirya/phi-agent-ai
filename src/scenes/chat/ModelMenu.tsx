import { Button, NavRow, Overlay, Switch, TextField, type OverlayHandle } from "@rya-ui/solid";
import { For, Show, createMemo, createSignal } from "solid-js";
import { Star } from "lucide-solid";
import { nav } from "../../app/nav";
import { IconCheck } from "../../components/Icons";
import { ModalDialog } from "../../components/ImageDialog";
import { ModelBrand } from "../../components/ModelBrand";
import { pickerGroups, selectedModel, useModelFavorites } from "../../core/chat/modelSelection";
import { useChat } from "../../core/chat/ChatProvider";
import { formatCompactTokens } from "../../format";
import { t } from "../../i18n";
import type { ModelSelection, ProviderView, ThinkingLevel } from "../../types";

const PICKER_EFFORTS: readonly ThinkingLevel[] = ["low", "medium", "high", "xhigh", "max"];

type Slot = "lead" | "sidekick";

export function effortLabel(effort: ThinkingLevel): string {
  const labels = {
    off: "common.effortOff",
    low: "model.effort.low",
    medium: "model.effort.medium",
    high: "model.effort.high",
    xhigh: "model.effort.xhigh",
    max: "model.effort.max",
  } as const;
  return t(labels[effort]);
}

export function normalizePickerEffort(value: ThinkingLevel | undefined): ThinkingLevel {
  return value && value !== "off" ? value : "high";
}

export function ModelMenu(props: { overlay: OverlayHandle }) {
  const chat = useChat();
  const favorites = useModelFavorites();
  const [slot, setSlot] = createSignal<Slot | null>(null);
  const providers = () => chat.boot()?.providers ?? [];
  const pick = (role: Slot) => (role === "lead" ? chat.selection() : chat.sidekick());
  function label(role: Slot) {
    const current = pick(role);
    if (!current) return role === "lead" ? t("composer.noModel") : t("model.auto");
    const model = selectedModel(providers(), current);
    const provider = providers().find((p) => p.id === current.providerId);
    return `${model?.name || current.modelId} (${provider?.name || current.providerId}) · ${effortLabel(current.thinking)}`;
  }
  function open(role: Slot) {
    props.overlay.close();
    setSlot(role);
  }
  return (
    <>
      <Overlay
        overlay={props.overlay}
        label={t("model.menuLabel")}
        title={t("model.title")}
        placement="top-start"
        role="dialog"
        class="model-menu-surface"
      >
        <div class="model-menu">
          <div class="model-effort-head">
            <span>{t("model.fusion")}</span>
            <Switch checked={chat.fusion()} onChange={chat.setFusion} label={t("model.fusion")} />
          </div>
          <p class="model-meta">{t("model.fusionDescription")}</p>
          <Show
            when={chat.selection()}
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
            <NavRow
              title={t("model.lead")}
              description={label("lead")}
              onClick={() => open("lead")}
            />
            <Show when={chat.fusion()}>
              <NavRow
                title={t("model.sidekick")}
                description={label("sidekick")}
                onClick={() => open("sidekick")}
              />
            </Show>
          </Show>
        </div>
      </Overlay>
      <Show when={slot()} keyed>
        {(role) => (
          <Picker
            role={role}
            initial={pick(role)}
            favorites={favorites}
            close={() => setSlot(null)}
          />
        )}
      </Show>
    </>
  );
}

function Picker(props: {
  role: Slot;
  initial: ModelSelection | null;
  favorites: ReturnType<typeof useModelFavorites>;
  close: () => void;
}) {
  const chat = useChat();
  const sidekick = () => props.role === "sidekick";
  const [draft, setDraft] = createSignal(props.initial);
  const [query, setQuery] = createSignal("");
  const groups = createMemo(() =>
    pickerGroups(chat.boot()?.providers ?? [], query(), sidekick() ? chat.leadScale() : Infinity),
  );
  const starred = createMemo(() =>
    groups().flatMap(({ provider, models }) =>
      models
        .filter((model) => props.favorites.has(provider.id, model.id))
        .map((model) => ({ provider, model })),
    ),
  );
  const title = () => t(sidekick() ? "model.sidekick" : "model.lead");
  function confirm() {
    const pick = draft();
    if (sidekick()) chat.updateSidekick(pick);
    else if (pick) chat.updateSelection(pick);
    props.close();
  }
  function row(provider: ProviderView, model: ProviderView["models"][number], pinned = false) {
    const active = () => draft()?.providerId === provider.id && draft()?.modelId === model.id;
    const favorite = () => props.favorites.has(provider.id, model.id);
    const name = model.name || model.id;
    const fullName = `${name} (${provider.name || provider.id})`;
    return (
      <div class="model-row">
        <button
          type="button"
          class="choice-item model-option"
          aria-pressed={active()}
          data-selected={active() || undefined}
          onClick={() =>
            setDraft({
              providerId: provider.id,
              modelId: model.id,
              thinking: normalizePickerEffort(draft()?.thinking),
            })
          }
        >
          <ModelBrand model={model.id} />
          <span class="model-option-name" title={fullName}>
            {pinned ? fullName : name}
          </span>
          <Show when={model.contextWindow && model.contextWindow > 0}>
            <span class="choice-item-meta mono">{formatCompactTokens(model.contextWindow!)}</span>
          </Show>
          <span class="choice-item-check" aria-hidden="true">
            <Show when={active()}>
              <IconCheck />
            </Show>
          </span>
        </button>
        <button
          type="button"
          class="model-star"
          aria-pressed={favorite()}
          aria-label={t("model.favorite", { model: fullName })}
          onClick={() => props.favorites.toggle(provider.id, model.id)}
        >
          <Star size={16} fill={favorite() ? "currentColor" : "none"} aria-hidden="true" />
        </button>
      </div>
    );
  }
  return (
    <ModalDialog class="modal-dialog" label={title()} close={props.close}>
      <div class="modal-card model-picker">
        <h2 class="modal-title">{title()}</h2>
        <TextField
          value={query()}
          onInput={setQuery}
          placeholder={t("providers.searchModels")}
          aria-label={t("providers.searchModels")}
        />
        <Show when={sidekick()}>
          <p class="model-meta">{t("model.scaleLimit")}</p>
          <button
            type="button"
            class="choice-item"
            aria-pressed={!draft()}
            onClick={() => setDraft(null)}
          >
            {t("model.auto")}
            <Show when={!draft()}>
              <IconCheck />
            </Show>
          </button>
        </Show>
        <div class="model-groups">
          <Show when={starred().length}>
            <div class="model-favorites">
              <div class="model-group-name">{t("model.favorites")}</div>
              <For each={starred()}>{({ provider, model }) => row(provider, model, true)}</For>
            </div>
          </Show>
          <For each={groups()} fallback={<p class="model-menu-empty">{t("model.noMatches")}</p>}>
            {({ provider, models }) => (
              <div class="model-group">
                <div class="model-group-name">
                  {provider.name} · {provider.id}
                </div>
                <For each={models}>{(model) => row(provider, model)}</For>
              </div>
            )}
          </For>
        </div>
        <Show when={draft()}>
          {(pick) => (
            <label class="model-effort-head">
              {t("model.thinkingEffort")}
              <select
                value={pick().thinking}
                onChange={(event) =>
                  setDraft({ ...pick(), thinking: event.currentTarget.value as ThinkingLevel })
                }
              >
                <For each={PICKER_EFFORTS}>
                  {(effort) => <option value={effort}>{effortLabel(effort)}</option>}
                </For>
              </select>
            </label>
          )}
        </Show>
        <div class="modal-actions">
          <Button variant="secondary" onClick={props.close}>
            {t("common.cancel")}
          </Button>
          <Button variant="primary" onClick={confirm}>
            {t("common.confirm")}
          </Button>
        </div>
      </div>
    </ModalDialog>
  );
}
