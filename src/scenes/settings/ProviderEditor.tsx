// Provider editor (create or update) backed by real gateway commands.
// Supports credentials (with keyHint and clear), model toggling, manual model
// addition with catalogue enrichment, live model fetching, custom headers,
// connection testing, activation, deletion, and a leave guard when dirty.

import {
  Button,
  ChoiceRow,
  FieldRow,
  IconButton,
  ListGroup,
  Spinner,
  SwitchRow,
  TextField,
  confirmDialog,
  toast,
} from "@rya-ui/solid";
import { For, Index, Show, createMemo, createSignal, onMount } from "solid-js";
import { nav, type Page, type Pool } from "../../app/nav";
import {
  describeModels,
  listProviders,
  removeProvider,
  saveProvider,
  setActiveProvider,
  testProvider,
} from "../../bridge";
import {
  IconEye,
  IconEyeOff,
  IconGlobe,
  IconKey,
  IconPlug,
  IconPlus,
  IconRefresh,
  IconTrash,
  IconX,
} from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { useEditGuard } from "../../core/settings/editGuard";
import { poolToGateway } from "../../core/settings/schema";
import { errorText } from "../../errors";
import { formatCompactTokens } from "../../format";
import { t, tPlural } from "../../i18n";
import { entries, protocolLabel, validateConnection } from "../../core/settings/providerForm";
import {
  cloneModel,
  mergeSuggestion,
  modelFromId,
  normalizeModelId,
  type ModelSpec,
  type Protocol,
  type ProviderInput,
  type ProviderView,
} from "../../core/settings/types";
import { ModelFetchSheet } from "./ModelFetchSheet";
import { SettingsPage } from "./SettingsPage";

export interface ProviderEditorProps {
  page: Extract<Page, { kind: "provider" }>;
  pool: Pool;
  providerId: string | null;
}

export function ProviderEditor(props: ProviderEditorProps) {
  const chat = useChat();
  const gateway = () => poolToGateway(props.pool);

  const [loading, setLoading] = createSignal(Boolean(props.providerId));
  const [loadError, setLoadError] = createSignal<unknown>();
  const [view, setView] = createSignal<ProviderView | null>(null);

  const [name, setName] = createSignal("");
  const [protocol, setProtocol] = createSignal<Protocol>(
    props.pool === "chat" ? "anthropic_messages" : "openai_chat",
  );
  const [baseUrl, setBaseUrl] = createSignal("");
  const [apiKey, setApiKey] = createSignal<string | undefined>(undefined);
  const [keyInput, setKeyInput] = createSignal("");
  const [showKey, setShowKey] = createSignal(false);
  const [websiteUrl, setWebsiteUrl] = createSignal("");
  const [notes, setNotes] = createSignal("");
  const [models, setModels] = createSignal<ModelSpec[]>([]);
  const [headers, setHeaders] = createSignal<{ key: string; value: string }[]>([]);
  const [newModelId, setNewModelId] = createSignal("");
  const [addingModel, setAddingModel] = createSignal(false);

  const [saving, setSaving] = createSignal(false);
  const [testing, setTesting] = createSignal(false);
  const [attempted, setAttempted] = createSignal(false);
  const [dirtyBase, setDirtyBase] = createSignal("");

  // Live model fetch sheet state
  const [fetchOpen, setFetchOpen] = createSignal(false);

  function snapshot(): string {
    return JSON.stringify({
      name: name(),
      protocol: protocol(),
      baseUrl: baseUrl(),
      apiKey: apiKey() ?? null,
      websiteUrl: websiteUrl(),
      notes: notes(),
      models: models(),
      headers: headers(),
    });
  }

  function hydrate(existing: ProviderView) {
    setView(existing);
    setName(existing.name);
    setProtocol((existing.protocol as Protocol) || "openai_chat");
    setBaseUrl(existing.baseUrl);
    setApiKey(undefined);
    setKeyInput("");
    setShowKey(false);
    setWebsiteUrl(existing.websiteUrl ?? "");
    setNotes(existing.notes ?? "");
    setModels(existing.models.map(cloneModel));
    setHeaders(entries(existing.headers));
    setDirtyBase(snapshot());
  }

  async function load() {
    setLoadError(undefined);
    if (!props.providerId) {
      setDirtyBase(snapshot());
      return;
    }
    try {
      const list = await listProviders(gateway());
      const found = list.find((candidate) => candidate.id === props.providerId);
      if (found) hydrate(found);
      else throw new Error(t("providers.notFound"));
    } catch (error) {
      setLoadError(error);
    } finally {
      setLoading(false);
    }
  }
  onMount(() => void load());

  const dirty = createMemo(() => !loading() && dirtyBase() !== "" && snapshot() !== dirtyBase());

  useEditGuard(props.page, dirty);

  const draftInput = (): ProviderInput => {
    const cleanHeaders = Object.fromEntries(
      headers()
        .filter((row) => row.key.trim() !== "")
        .map((row) => [row.key.trim(), row.value]),
    );
    const currentModels = models();
    const existingPrimary = view()?.model ?? "";
    const primaryModel =
      currentModels.find((m) => m.id === existingPrimary)?.id ?? currentModels[0]?.id ?? "";

    const input: ProviderInput = {
      ...(view()?.id ? { id: view()!.id } : {}),
      name: name().trim(),
      protocol: protocol(),
      baseUrl: baseUrl().trim(),
      model: primaryModel,
      models: currentModels,
      headers: cleanHeaders,
      websiteUrl: websiteUrl().trim(),
      notes: notes().trim(),
    };
    if (apiKey() !== undefined) {
      input.apiKey = apiKey();
    }
    return input;
  };

  const errors = createMemo(() => validateConnection(draftInput()));
  const hasErrors = () => Object.keys(errors()).length > 0;

  const protocolOptions = [
    { value: "anthropic_messages", label: protocolLabel("anthropic_messages") },
    { value: "openai_chat", label: protocolLabel("openai_chat") },
    { value: "openai_responses", label: protocolLabel("openai_responses") },
  ] as const;

  async function addManualModel() {
    const id = newModelId().trim();
    if (!id || addingModel()) return;
    const key = normalizeModelId(id);
    if (models().some((m) => normalizeModelId(m.id) === key)) {
      toast(t("providers.modelExists"));
      setNewModelId("");
      return;
    }
    setAddingModel(true);
    let spec = modelFromId(id);
    try {
      const [suggested] = await describeModels([id]);
      if (suggested) spec = mergeSuggestion(spec, suggested);
    } catch {
      // Advisory metadata only.
    }
    setModels((list) => [...list, { ...spec, enabled: true }]);
    setNewModelId("");
    setAddingModel(false);
  }

  function toggleModel(id: string, enabled: boolean) {
    setModels((list) => list.map((m) => (m.id === id ? { ...m, enabled } : m)));
  }

  function removeModel(id: string) {
    setModels((list) => list.filter((m) => m.id !== id));
  }

  async function persist(): Promise<ProviderView | null> {
    setAttempted(true);
    if (hasErrors()) {
      const first = Object.values(errors())[0];
      if (first) toast(first, "danger");
      return null;
    }
    setSaving(true);
    try {
      const saved = await saveProvider(gateway(), draftInput());
      hydrate(saved);
      await chat.refresh().catch(() => undefined);
      return saved;
    } catch (error) {
      toast(errorText(error), "danger");
      return null;
    } finally {
      setSaving(false);
    }
  }

  async function saveAndLeave() {
    const saved = await persist();
    if (!saved) return;
    toast(t("providers.saved"), "success");
    nav.back();
  }

  async function runTest() {
    let targetId = view()?.id ?? null;
    if (!targetId || dirty()) {
      const saved = await persist();
      if (!saved) return;
      targetId = saved.id;
    }
    setTesting(true);
    try {
      const res = await testProvider(gateway(), targetId);
      if (res.ok) {
        toast(tPlural("providers.connected", res.modelCount, { ms: res.latencyMs }), "success");
      } else {
        toast(
          t("providers.connectionFailedWith", {
            error: res.error ?? t("providers.connectionFailed"),
          }),
          "danger",
        );
      }
    } catch (error) {
      toast(t("providers.connectionFailedWith", { error: errorText(error) }), "danger");
    } finally {
      setTesting(false);
    }
  }

  async function openFetchModels() {
    if (!view()?.id || dirty()) {
      const saved = await persist();
      if (!saved) return;
    }
    setFetchOpen(true);
  }

  function addFetchedModels(fetched: ModelSpec[]) {
    const existingKeys = new Set(models().map((model) => normalizeModelId(model.id)));
    const added = fetched.filter((model) => !existingKeys.has(normalizeModelId(model.id)));
    if (added.length === 0) return;
    setModels((list) => [...list, ...added]);
    toast(tPlural("providers.addedModels", added.length), "success");
  }

  async function activate() {
    const current = view();
    if (!current) return;
    try {
      await setActiveProvider(gateway(), current.id);
      setView({ ...current, active: true });
      await chat.refresh().catch(() => undefined);
      toast(t("providers.setActiveDone"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  async function remove() {
    const current = view();
    if (!current) return;
    const ok = await confirmDialog({
      title: t("providers.deleteTitle"),
      message: t("providers.deleteMessage", { name: current.name }),
      confirmLabel: t("common.delete"),
      tone: "danger",
    });
    if (!ok) return;
    try {
      await removeProvider(gateway(), current.id);
      setDirtyBase(snapshot());
      await chat.refresh().catch(() => undefined);
      toast(t("providers.deleted"));
      nav.back();
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  const clearingKey = () => apiKey() === "" && Boolean(view()?.keyHint);

  return (
    <SettingsPage
      busy={saving()}
      error={loadError()}
      retry={() => void load()}
      title={view()?.name || t("providers.new")}
      parentTitle={t("providers.title")}
      action={
        <Button
          size="sm"
          variant="primary"
          loading={saving()}
          disabled={!dirty()}
          onClick={() => void saveAndLeave()}
        >
          {t("common.save")}
        </Button>
      }
    >
      <Show
        when={!loading()}
        fallback={
          <div class="settings-empty" role="status">
            <Spinner />
            <span>{t("common.loading")}</span>
          </div>
        }
      >
        <Show when={dirty()}>
          <div class="dirty-banner" role="status">
            <span>{t("settings.unsavedChanges")}</span>
          </div>
        </Show>

        <ListGroup title={t("providers.connection")}>
          <FieldRow
            title={t("providers.name")}
            description={attempted() ? errors().name : undefined}
            stacked
          >
            <TextField
              value={name()}
              onInput={setName}
              invalid={attempted() && Boolean(errors().name)}
              placeholder="Anthropic"
              aria-label={t("providers.nameLabel")}
            />
          </FieldRow>

          <ChoiceRow
            title={t("providers.protocol")}
            value={protocol()}
            options={protocolOptions}
            onChange={(value) => setProtocol(value)}
          />

          <FieldRow
            icon={<IconGlobe />}
            title={t("providers.baseUrl")}
            description={attempted() ? errors().baseUrl : undefined}
            stacked
          >
            <TextField
              value={baseUrl()}
              onInput={setBaseUrl}
              invalid={attempted() && Boolean(errors().baseUrl)}
              mono
              placeholder="https://api.anthropic.com/v1"
              aria-label={t("providers.baseUrl")}
            />
          </FieldRow>

          <FieldRow
            icon={<IconKey />}
            title={t("providers.apiKey")}
            description={
              clearingKey()
                ? t("providers.keyWillClear")
                : view()?.keyHint
                  ? t("providers.savedHint", { hint: view()!.keyHint! })
                  : t("providers.keyKeepHint")
            }
            stacked
          >
            <div class="workspace-field-row">
              <TextField
                value={keyInput()}
                onInput={(value) => {
                  setKeyInput(value);
                  setApiKey(value);
                }}
                type={showKey() ? "text" : "password"}
                mono
                placeholder={view()?.keyHint ? t("providers.keyReplacePlaceholder") : "sk-…"}
                aria-label={t("providers.apiKey")}
                trailing={
                  <IconButton
                    size="sm"
                    label={showKey() ? t("providers.hideKey") : t("providers.showKey")}
                    icon={showKey() ? <IconEyeOff /> : <IconEye />}
                    onClick={() => setShowKey((v) => !v)}
                  />
                }
              />
              <Show when={view()?.keyHint && !clearingKey()}>
                <Button
                  size="sm"
                  variant="ghost"
                  onClick={() => {
                    setKeyInput("");
                    setApiKey("");
                  }}
                >
                  {t("providers.clearKey")}
                </Button>
              </Show>
            </div>
          </FieldRow>
        </ListGroup>

        <ListGroup
          title={t("settings.group.models")}
          action={
            <Button
              size="sm"
              variant="secondary"
              icon={<IconRefresh />}
              onClick={() => void openFetchModels()}
            >
              {dirty() || !view() ? t("providers.saveAndFetch") : t("providers.fetchModels")}
            </Button>
          }
          footer={t("providers.modelsFooter")}
        >
          <Show
            when={models().length > 0}
            fallback={
              <div class="settings-empty">
                <p>{t("providers.noModels")}</p>
              </div>
            }
          >
            <For each={models()}>
              {(model) => (
                <div class="model-edit-row">
                  <SwitchRow
                    title={model.name && model.name !== model.id ? model.name : model.id}
                    description={[
                      model.id,
                      model.contextWindow ? formatCompactTokens(model.contextWindow) : null,
                    ]
                      .filter(Boolean)
                      .join(" · ")}
                    checked={model.enabled}
                    onChange={(checked) => toggleModel(model.id, checked)}
                  />
                  <IconButton
                    size="sm"
                    class="model-remove-btn"
                    label={t("providers.removeModel")}
                    icon={<IconX />}
                    onClick={() => removeModel(model.id)}
                  />
                </div>
              )}
            </For>
          </Show>

          <div class="add-model-row">
            <TextField
              value={newModelId()}
              onInput={setNewModelId}
              mono
              placeholder={t("providers.addModelPlaceholder")}
              aria-label={t("providers.addModelLabel")}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void addManualModel();
                }
              }}
            />
            <Button
              variant="secondary"
              icon={<IconPlus />}
              loading={addingModel()}
              disabled={!newModelId().trim()}
              onClick={() => void addManualModel()}
            >
              {t("common.add")}
            </Button>
          </div>
        </ListGroup>

        <ListGroup title={t("providers.advanced")}>
          <FieldRow
            title={t("providers.website")}
            description={attempted() ? errors().website : undefined}
            stacked
          >
            <TextField
              value={websiteUrl()}
              onInput={setWebsiteUrl}
              invalid={attempted() && Boolean(errors().website)}
              mono
              placeholder="https://example.com"
              aria-label={t("providers.website")}
            />
          </FieldRow>

          <FieldRow title={t("providers.notes")} stacked>
            <TextField
              value={notes()}
              onInput={setNotes}
              placeholder={t("providers.notesPlaceholder")}
              aria-label={t("providers.notes")}
            />
          </FieldRow>

          <FieldRow
            title={t("providers.customHeaders")}
            description={t("providers.headersDescription")}
            stacked
          >
            <div class="headers-editor">
              <Index each={headers()}>
                {(row, idx) => (
                  <div class="header-pair">
                    <TextField
                      value={row().key}
                      onInput={(value) =>
                        setHeaders((list) =>
                          list.map((item, i) => (i === idx ? { ...item, key: value } : item)),
                        )
                      }
                      mono
                      placeholder={t("providers.header")}
                      aria-label={t("providers.header")}
                    />
                    <TextField
                      value={row().value}
                      onInput={(value) =>
                        setHeaders((list) =>
                          list.map((item, i) => (i === idx ? { ...item, value } : item)),
                        )
                      }
                      mono
                      placeholder={t("providers.value")}
                      aria-label={t("providers.value")}
                    />
                    <IconButton
                      size="sm"
                      label={t("providers.removeHeader")}
                      icon={<IconX />}
                      onClick={() => setHeaders((list) => list.filter((_, i) => i !== idx))}
                    />
                  </div>
                )}
              </Index>
              <Button
                size="sm"
                variant="secondary"
                icon={<IconPlus />}
                onClick={() => setHeaders((list) => [...list, { key: "", value: "" }])}
              >
                {t("providers.addHeader")}
              </Button>
            </div>
          </FieldRow>

          <Show when={view() && !view()!.active}>
            <div class="list-row">
              <span class="list-row-main">
                <span class="list-row-title">{t("providers.defaultForPool")}</span>
                <span class="list-row-desc">{t("providers.defaultForPoolDescription")}</span>
              </span>
              <Button size="sm" variant="secondary" onClick={() => void activate()}>
                {t("providers.setActive")}
              </Button>
            </div>
          </Show>
        </ListGroup>

        <div class="editor-footer">
          <Button
            variant="secondary"
            icon={<IconPlug />}
            loading={testing()}
            onClick={() => void runTest()}
          >
            {dirty() || !view() ? t("providers.saveAndTest") : t("providers.testConnection")}
          </Button>

          <div class="editor-footer-right">
            <Show when={view()}>
              <Button variant="ghost" icon={<IconTrash />} onClick={() => void remove()}>
                {t("common.delete")}
              </Button>
            </Show>
            <Button
              variant="primary"
              loading={saving()}
              disabled={!dirty()}
              onClick={() => void saveAndLeave()}
            >
              {t("common.saveChanges")}
            </Button>
          </div>
        </div>
      </Show>

      <ModelFetchSheet
        open={fetchOpen()}
        gateway={gateway()}
        providerId={view()?.id ?? null}
        existing={models()}
        onClose={() => setFetchOpen(false)}
        onAdd={addFetchedModels}
      />
    </SettingsPage>
  );
}
