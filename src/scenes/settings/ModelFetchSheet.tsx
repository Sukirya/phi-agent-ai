// Live model discovery sheet: fetch the provider's model list, enrich it with
// catalogue metadata, and add the chosen models to the editor draft. The sheet
// owns fetching/selection state; the editor owns saving and the model draft.

import { env } from "../../app/env";
import { Dynamic } from "solid-js/web";
import { Button, Modal, Sheet, Spinner, TextField } from "@rya-ui/solid";
import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import { describeModels, previewModels, type Gateway } from "../../bridge";
import { IconRefresh, IconSearch } from "../../components/Icons";
import {
  cloneModel,
  modelFromId,
  normalizeModelId,
  type ModelSpec,
} from "../../core/settings/types";
import { errorText } from "../../errors";
import { formatCompactTokens } from "../../format";
import { t, tPlural } from "../../i18n";

export function ModelFetchSheet(props: {
  open: boolean;
  gateway: Gateway;
  providerId: string | null;
  existing: readonly ModelSpec[];
  onClose: () => void;
  onAdd: (models: ModelSpec[]) => void;
}) {
  const [fetching, setFetching] = createSignal(false);
  const [rows, setRows] = createSignal<ModelSpec[]>([]);
  const [checked, setChecked] = createSignal<Record<string, boolean>>({});
  const [query, setQuery] = createSignal("");
  const [error, setError] = createSignal("");

  async function load(providerId: string) {
    setFetching(true);
    setError("");
    try {
      const ids = await previewModels(props.gateway, providerId);
      const seen = new Set<string>();
      const unique: string[] = [];
      for (const raw of ids) {
        const id = raw.trim();
        const key = normalizeModelId(id);
        if (!id || seen.has(key)) continue;
        seen.add(key);
        unique.push(id);
      }

      let described: ModelSpec[] = [];
      if (unique.length > 0) {
        try {
          described = await describeModels(unique);
        } catch {
          // Catalogue metadata is advisory only.
        }
      }

      const byKey = new Map(described.map((spec) => [normalizeModelId(spec.id), spec]));
      const nextRows = unique.map((id) => ({
        ...(byKey.get(normalizeModelId(id)) ?? modelFromId(id)),
        id,
        enabled: true,
      }));
      const existingKeys = existingModelKeys();
      const nextChecked: Record<string, boolean> = {};
      for (const row of nextRows) {
        const key = normalizeModelId(row.id);
        nextChecked[key] = !existingKeys.has(key);
      }
      setRows(nextRows);
      setChecked(nextChecked);
    } catch (cause) {
      setRows([]);
      setError(errorText(cause));
    } finally {
      setFetching(false);
    }
  }

  createEffect(() => {
    if (!props.open) return;
    const providerId = props.providerId;
    if (!providerId) return;
    setQuery("");
    void load(providerId);
  });

  const visible = createMemo(() => {
    const value = query().trim().toLowerCase();
    if (!value) return rows();
    return rows().filter(
      (row) => row.id.toLowerCase().includes(value) || row.name.toLowerCase().includes(value),
    );
  });

  const existingModelKeys = createMemo(
    () => new Set(props.existing.map((model) => normalizeModelId(model.id))),
  );

  // Only selected models that are not already in the draft can be added.
  const selectedCount = () =>
    rows().filter((row) => {
      const key = normalizeModelId(row.id);
      return checked()[key] && !existingModelKeys().has(key);
    }).length;

  function toggleVisible(value: boolean) {
    const next = { ...checked() };
    for (const row of visible()) next[normalizeModelId(row.id)] = value;
    setChecked(next);
  }

  function addSelected() {
    const chosen = rows().filter((row) => checked()[normalizeModelId(row.id)]);
    props.onAdd(chosen.map((row) => cloneModel(row)));
    props.onClose();
  }

  return (
    <Dynamic
      component={env.frame() === "split" ? Modal : Sheet}
      open={props.open}
      onClose={props.onClose}
      closeLabel={t("common.close")}
      label={t("providers.selectModels")}
      title={t("providers.selectModels")}
    >
      <div class="fetch-models-sheet">
        <Show
          when={!fetching()}
          fallback={
            <div class="settings-empty" role="status">
              <Spinner />
              <span>{t("providers.fetchingModels")}</span>
            </div>
          }
        >
          <Show when={error()}>
            <div class="fetch-error">
              <p>{error()}</p>
              <Button
                size="sm"
                variant="secondary"
                icon={<IconRefresh />}
                onClick={() => {
                  if (props.providerId) void load(props.providerId);
                }}
              >
                {t("common.retry")}
              </Button>
            </div>
          </Show>

          <Show when={!error()}>
            <div class="fetch-toolbar">
              <TextField
                value={query()}
                onInput={setQuery}
                shape="pill"
                leading={<IconSearch />}
                placeholder={t("providers.searchModels")}
                aria-label={t("providers.searchModels")}
              />
              <div class="fetch-bulk">
                <Button size="sm" variant="ghost" onClick={() => toggleVisible(true)}>
                  {t("providers.selectAll")}
                </Button>
                <Button size="sm" variant="ghost" onClick={() => toggleVisible(false)}>
                  {t("providers.selectNone")}
                </Button>
              </div>
            </div>

            <Show
              when={visible().length > 0}
              fallback={<p class="settings-empty">{t("providers.noFetchedModels")}</p>}
            >
              <div class="fetch-list">
                <For each={visible()}>
                  {(row) => {
                    const key = normalizeModelId(row.id);
                    return (
                      <label class="fetch-row">
                        <input
                          type="checkbox"
                          aria-label={row.id}
                          checked={Boolean(checked()[key])}
                          onChange={(event) =>
                            setChecked({
                              ...checked(),
                              [key]: event.currentTarget.checked,
                            })
                          }
                        />
                        <span class="fetch-row-copy">
                          <span class="fetch-row-id mono">{row.id}</span>
                          <Show when={row.name && row.name !== row.id}>
                            <span class="fetch-row-name">{row.name}</span>
                          </Show>
                        </span>
                        <Show when={row.contextWindow}>
                          <span class="fetch-row-meta mono">
                            {formatCompactTokens(row.contextWindow!)}
                          </span>
                        </Show>
                      </label>
                    );
                  }}
                </For>
              </div>
            </Show>

            <div class="rename-sheet-actions">
              <Button variant="secondary" onClick={props.onClose}>
                {t("common.cancel")}
              </Button>
              <Button variant="primary" disabled={selectedCount() === 0} onClick={addSelected}>
                {tPlural("providers.addModels", selectedCount())}
              </Button>
            </div>
          </Show>
        </Show>
      </div>
    </Dynamic>
  );
}
