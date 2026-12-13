// Role detail editor wired to the real Rust commands for:
//   - image generation (`get_image_status`, `configure_image`)
//   - decision model (`get_decision_status`, `configure_decision`, `test_decision`)
//   - auxiliary roles (`list_auxiliary_roles`, `set_auxiliary_role`, `clear_auxiliary_role`)
// Always displays backend `reason` verbatim instead of inventing readiness.

import {
  Button,
  ChoiceRow,
  FieldRow,
  InfoRow,
  ListGroup,
  Spinner,
  SwitchRow,
  TextField,
  toast,
} from "@rya-ui/solid";
import { For, Match, Show, Switch, createMemo, createSignal } from "solid-js";
import type { Page, RoleId } from "../../app/nav";
import {
  clearAuxiliaryRole,
  configureDecision,
  configureImage,
  getDecisionStatus,
  getImageStatus,
  listAuxiliaryRoles,
  listProviders,
  setAuxiliaryRole,
  testDecision,
} from "../../bridge";
import { IconPlug, IconStar } from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { createEditorDraft } from "../../core/settings/editGuard";
import { roleSpec } from "../../core/settings/schema";
import { errorText } from "../../errors";
import { t } from "../../i18n";
import {
  normalizeModelId,
  type AuxiliaryRoleView,
  type DecisionStatus,
  type ImageStatus,
  type ModelSpec,
  type ProviderView,
} from "../../core/settings/types";
import { useRoleEditor } from "./roleEditor";
import { THINKING_LEVELS, type ThinkingLevel } from "../../types";
import { SettingsPage } from "./SettingsPage";

const IMAGE_FORMATS = ["png", "jpeg", "webp", "gif", "svg"] as const;
const PROBE_STATE =
  "The agent asks to write a short file inside the workspace. The path is new and the change is easy to revert.";
const DEFAULT_MAX_MB = 20;

function effortLabel(value: ThinkingLevel): string {
  switch (value) {
    case "off":
      return t("common.effortOff");
    case "low":
      return t("roles.effort.low");
    case "medium":
      return t("roles.effort.medium");
    case "high":
      return t("roles.effort.high");
    case "xhigh":
      return t("roles.effort.xhigh");
    default:
      return t("roles.effort.max");
  }
}

function ModelQuickPick(props: {
  models: readonly ModelSpec[];
  current: string;
  onSelect: (id: string) => void;
}) {
  return (
    <Show when={props.models.length > 0}>
      <div class="role-model-chips">
        <For each={props.models}>
          {(spec) => {
            const active = () => normalizeModelId(spec.id) === normalizeModelId(props.current);
            return (
              <button
                type="button"
                class="role-model-chip"
                data-selected={active() || undefined}
                onClick={() => props.onSelect(spec.id)}
              >
                <IconStar />
                <span class="mono">{spec.id}</span>
              </button>
            );
          }}
        </For>
      </div>
    </Show>
  );
}

function createRoleRouting(providers: () => readonly ProviderView[], providerId: () => string) {
  const providerOptions = createMemo(() => {
    const list = providers().map((p) => ({ value: p.id, label: p.name }));
    if (providerId() && !list.some((p) => p.value === providerId()))
      list.push({ value: providerId(), label: providerId() });
    return [{ value: "", label: t("roles.activeProvider") }, ...list];
  });
  const enabledModels = createMemo(() => {
    const chosen = providers().find((p) => (providerId() ? p.id === providerId() : p.active));
    return chosen?.models.filter((m) => m.enabled) ?? [];
  });
  return { providerOptions, enabledModels };
}

export function RoleDetail(props: { roleId: RoleId; page: Page }) {
  return (
    <Switch>
      <Match when={props.roleId === "image"}>
        <ImageRoleDetail page={props.page} />
      </Match>
      <Match when={props.roleId === "decision"}>
        <DecisionRoleDetail page={props.page} />
      </Match>
      <Match when={true}>
        <AuxiliaryRoleDetail roleId={props.roleId} page={props.page} />
      </Match>
    </Switch>
  );
}

/* ── Image generation role ────────────────────────────────────────── */

function ImageRoleDetail(props: { page: Page }) {
  const spec = roleSpec("image");
  const [status, setStatus] = createSignal<ImageStatus | null>(null);
  const [providers, setProviders] = createSignal<ProviderView[]>([]);

  const [draft, setDraft, commit] = createEditorDraft(props.page, {
    enabled: false,
    providerId: "",
    model: "",
    size: "",
    quality: "",
    format: "png",
    maxPerTurn: "4",
    maxMb: String(DEFAULT_MAX_MB),
    egressGranted: false,
  });

  function apply(next: ImageStatus | null) {
    setStatus(next);
    if (!next) return;
    setDraft({
      enabled: next.enabled,
      providerId: next.providerId ?? "",
      model: next.model,
      size: next.size ?? "",
      quality: next.quality ?? "",
      format: next.format,
      maxPerTurn: String(next.maxPerTurn),
      maxMb: String(Math.round((next.maxBytes / (1024 * 1024)) * 10) / 10),
      egressGranted: next.egressGranted,
    });
    commit();
  }

  const {
    loading,
    error: loadError,
    busy,
    reload,
    run,
  } = useRoleEditor(async () => {
    const [list, current] = await Promise.all([listProviders("image"), getImageStatus()]);
    setProviders(list);
    return current;
  }, apply);

  const { providerOptions, enabledModels } = createRoleRouting(providers, () => draft.providerId);

  async function save() {
    await run(async () => {
      const parsedPerTurn = Number.parseInt(draft.maxPerTurn, 10);
      const parsedMb = Number.parseFloat(draft.maxMb);
      const updated = await configureImage({
        enabled: draft.enabled,
        providerId: draft.providerId || null,
        model: draft.model.trim(),
        size: draft.size.trim() || null,
        quality: draft.quality.trim() || null,
        format: draft.format,
        maxPerTurn: Number.isFinite(parsedPerTurn) ? parsedPerTurn : 4,
        maxBytes: Number.isFinite(parsedMb)
          ? Math.round(Math.max(1, Math.min(50, parsedMb)) * 1024 * 1024)
          : DEFAULT_MAX_MB * 1024 * 1024,
        egressGranted: draft.egressGranted,
      });
      apply(updated);
      toast(t("roles.saved"), "success");
    });
  }

  return (
    <SettingsPage
      busy={busy()}
      error={loadError()}
      retry={() => void reload()}
      title={t(spec.title)}
      description={t(spec.description)}
      parentTitle={t("roles.title")}
      action={
        <Button
          size="sm"
          variant="primary"
          loading={busy()}
          disabled={loading() || !status()}
          onClick={() => void save()}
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
        <Show
          when={status()}
          fallback={<p class="settings-empty">{t("roles.imageUnavailable")}</p>}
        >
          {(st) => (
            <>
              <Show when={st().reason && !st().ready}>
                <div class="dirty-banner" role="status">
                  {st().reason}
                </div>
              </Show>

              <ListGroup>
                <SwitchRow
                  title={t("roles.enableImage")}
                  description={t("roles.enableImageHint")}
                  checked={draft.enabled}
                  onChange={(value) => setDraft("enabled", value)}
                />
              </ListGroup>

              <ListGroup title={t("roles.routing")}>
                <ChoiceRow
                  title={t("roles.provider")}
                  description={t("roles.providerHint")}
                  value={draft.providerId}
                  options={providerOptions()}
                  onChange={(value) => setDraft("providerId", value)}
                />
                <FieldRow title={t("roles.primaryModel")} stacked>
                  <div class="role-model-field">
                    <ModelQuickPick
                      models={enabledModels()}
                      current={draft.model}
                      onSelect={(value) => setDraft("model", value)}
                    />
                    <TextField
                      value={draft.model}
                      onInput={(value) => setDraft("model", value)}
                      mono
                      placeholder="gpt-image-2.6"
                      aria-label={t("roles.primaryModel")}
                    />
                  </div>
                </FieldRow>
              </ListGroup>

              <ListGroup title={t("roles.parameters")}>
                <FieldRow title={t("roles.defaultSize")}>
                  <TextField
                    value={draft.size}
                    onInput={(value) => setDraft("size", value)}
                    mono
                    placeholder="1024x1024"
                    aria-label={t("roles.defaultSize")}
                  />
                </FieldRow>
                <FieldRow title={t("roles.defaultQuality")}>
                  <TextField
                    value={draft.quality}
                    onInput={(value) => setDraft("quality", value)}
                    mono
                    placeholder="high"
                    aria-label={t("roles.defaultQuality")}
                  />
                </FieldRow>
                <ChoiceRow
                  title={t("roles.format")}
                  value={draft.format}
                  options={IMAGE_FORMATS.map((value) => ({ value, label: value.toUpperCase() }))}
                  onChange={(value) => setDraft("format", value)}
                />
                <FieldRow title={t("roles.imagesPerTurn")}>
                  <TextField
                    type="number"
                    min={1}
                    max={8}
                    value={draft.maxPerTurn}
                    onInput={(value) => setDraft("maxPerTurn", value)}
                    aria-label={t("roles.imagesPerTurn")}
                  />
                </FieldRow>
                <FieldRow title={t("roles.maxFileSize")}>
                  <TextField
                    type="number"
                    min={1}
                    max={50}
                    value={draft.maxMb}
                    onInput={(value) => setDraft("maxMb", value)}
                    aria-label={t("roles.maxFileSize")}
                  />
                </FieldRow>
              </ListGroup>

              <ListGroup title={t("roles.privacy")}>
                <SwitchRow
                  title={t("roles.imageEgress")}
                  description={t("roles.imageEgressHint")}
                  checked={draft.egressGranted}
                  onChange={(value) => setDraft("egressGranted", value)}
                />
              </ListGroup>

              <div class="editor-footer">
                <span />
                <Button variant="primary" loading={busy()} onClick={() => void save()}>
                  {t("common.saveChanges")}
                </Button>
              </div>
            </>
          )}
        </Show>
      </Show>
    </SettingsPage>
  );
}

/* ── Decision model role ──────────────────────────────────────────── */

function DecisionRoleDetail(props: { page: Page }) {
  const spec = roleSpec("decision");
  const [status, setStatus] = createSignal<DecisionStatus | null>(null);
  const [providers, setProviders] = createSignal<ProviderView[]>([]);
  const [testing, setTesting] = createSignal(false);

  const [draft, setDraft, commit] = createEditorDraft(props.page, {
    enabled: false,
    providerId: "",
    model: "",
    timeoutMs: "8000",
    egressGranted: false,
    triageEnabled: false,
    triageThreshold: "0.92",
    triageTools: "Bash, Write",
    compactionEnabled: false,
    compactionThreshold: "0.8",
    compactionMinChars: "8000",
  });

  function apply(next: DecisionStatus | null) {
    setStatus(next);
    if (!next) return;
    setDraft({
      enabled: next.enabled,
      providerId: next.providerId ?? "",
      model: next.model,
      timeoutMs: String(next.timeoutMs),
      egressGranted: next.egressGranted,
      triageEnabled: next.triageEnabled,
      triageThreshold: String(next.triageThreshold),
      triageTools: next.triageTools.join(", "),
      compactionEnabled: next.compactionEnabled,
      compactionThreshold: String(next.compactionThreshold),
      compactionMinChars: String(next.compactionMinChars),
    });
    commit();
  }

  const {
    loading,
    error: loadError,
    busy,
    reload,
    run,
  } = useRoleEditor(async () => {
    const [list, current] = await Promise.all([listProviders("decision"), getDecisionStatus()]);
    setProviders(list);
    return current;
  }, apply);

  const { providerOptions, enabledModels } = createRoleRouting(providers, () => draft.providerId);

  async function save() {
    await run(async () => {
      const parsedTimeout = Number.parseInt(draft.timeoutMs, 10);
      const parsedTriage = Number.parseFloat(draft.triageThreshold);
      const parsedCompaction = Number.parseFloat(draft.compactionThreshold);
      const parsedMinChars = Number.parseInt(draft.compactionMinChars, 10);
      const updated = await configureDecision({
        enabled: draft.enabled,
        providerId: draft.providerId || null,
        model: draft.model.trim(),
        timeoutMs: Number.isFinite(parsedTimeout) ? parsedTimeout : 8000,
        triageEnabled: draft.triageEnabled,
        triageThreshold: Number.isFinite(parsedTriage) ? parsedTriage : 0.92,
        triageTools: draft.triageTools
          .split(/[\s,]+/)
          .map((value) => value.trim())
          .filter(Boolean),
        compactionEnabled: draft.compactionEnabled,
        compactionThreshold: Number.isFinite(parsedCompaction) ? parsedCompaction : 0.8,
        compactionMinChars: Number.isFinite(parsedMinChars) ? parsedMinChars : 8000,
        egressGranted: draft.egressGranted,
      });
      apply(updated);
      toast(t("roles.saved"), "success");
    });
  }

  async function runProbe() {
    setTesting(true);
    try {
      const response = await testDecision(PROBE_STATE);
      const answer = response.answers.probe;
      if (!answer) {
        toast(t("roles.probeNoResult"));
      } else if (answer.type === "noul") {
        toast(t("roles.probeProbability", { value: answer.probability.toFixed(2) }), "success");
      } else if (answer.type === "choice") {
        toast(
          t("roles.probeChoice", {
            choice: answer.choice,
            value: answer.confidence.toFixed(2),
          }),
          "success",
        );
      } else {
        toast(t("roles.probeScore", { value: answer.score.toFixed(2) }), "success");
      }
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setTesting(false);
    }
  }

  return (
    <SettingsPage
      busy={busy()}
      error={loadError()}
      retry={() => void reload()}
      title={t(spec.title)}
      description={t(spec.description)}
      parentTitle={t("roles.title")}
      action={
        <Button
          size="sm"
          variant="primary"
          loading={busy()}
          disabled={loading() || !status()}
          onClick={() => void save()}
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
        <Show
          when={status()}
          fallback={<p class="settings-empty">{t("roles.decisionUnavailable")}</p>}
        >
          {(st) => (
            <>
              <Show when={st().reason && !st().ready}>
                <div class="dirty-banner" role="status">
                  {st().reason}
                </div>
              </Show>

              <ListGroup>
                <SwitchRow
                  title={t("roles.enableDecision")}
                  description={t("roles.enableDecisionHint")}
                  checked={draft.enabled}
                  onChange={(value) => setDraft("enabled", value)}
                />
              </ListGroup>

              <ListGroup title={t("roles.routing")}>
                <ChoiceRow
                  title={t("roles.provider")}
                  description={t("roles.providerHint")}
                  value={draft.providerId}
                  options={providerOptions()}
                  onChange={(value) => setDraft("providerId", value)}
                />
                <FieldRow title={t("common.model")} stacked>
                  <div class="role-model-field">
                    <ModelQuickPick
                      models={enabledModels()}
                      current={draft.model}
                      onSelect={(value) => setDraft("model", value)}
                    />
                    <TextField
                      value={draft.model}
                      onInput={(value) => setDraft("model", value)}
                      mono
                      placeholder={t("roles.decisionModelId")}
                      aria-label={t("common.model")}
                    />
                  </div>
                </FieldRow>
                <InfoRow title={t("roles.endpoint")} value={st().endpoint || "—"} mono />
                <FieldRow title={t("roles.timeout")}>
                  <TextField
                    type="number"
                    min={1000}
                    max={30000}
                    step={500}
                    value={draft.timeoutMs}
                    onInput={(value) => setDraft("timeoutMs", value)}
                    aria-label={t("roles.timeout")}
                  />
                </FieldRow>
              </ListGroup>

              <ListGroup title={t("roles.triage")}>
                <SwitchRow
                  title={t("roles.triageEnable")}
                  checked={draft.triageEnabled}
                  onChange={(value) => setDraft("triageEnabled", value)}
                />
                <FieldRow title={t("roles.threshold")}>
                  <TextField
                    type="number"
                    min={0}
                    max={1}
                    step={0.01}
                    value={draft.triageThreshold}
                    onInput={(value) => setDraft("triageThreshold", value)}
                    aria-label={t("roles.threshold")}
                  />
                </FieldRow>
                <FieldRow
                  title={t("roles.eligibleTools")}
                  description={t("roles.eligibleToolsHint")}
                  stacked
                >
                  <TextField
                    value={draft.triageTools}
                    onInput={(value) => setDraft("triageTools", value)}
                    mono
                    placeholder="Write"
                    aria-label={t("roles.eligibleTools")}
                  />
                </FieldRow>
              </ListGroup>

              <ListGroup title={t("roles.compaction")}>
                <SwitchRow
                  title={t("roles.compactionEnable")}
                  checked={draft.compactionEnabled}
                  onChange={(value) => setDraft("compactionEnabled", value)}
                />
                <FieldRow title={t("roles.threshold")}>
                  <TextField
                    type="number"
                    min={0}
                    max={1}
                    step={0.01}
                    value={draft.compactionThreshold}
                    onInput={(value) => setDraft("compactionThreshold", value)}
                    aria-label={t("roles.threshold")}
                  />
                </FieldRow>
                <FieldRow title={t("roles.minChars")}>
                  <TextField
                    type="number"
                    min={1000}
                    max={100000}
                    step={1000}
                    value={draft.compactionMinChars}
                    onInput={(value) => setDraft("compactionMinChars", value)}
                    aria-label={t("roles.minChars")}
                  />
                </FieldRow>
              </ListGroup>

              <ListGroup title={t("roles.privacy")}>
                <SwitchRow
                  title={t("roles.decisionEgress")}
                  description={t("roles.decisionEgressHint")}
                  checked={draft.egressGranted}
                  onChange={(value) => setDraft("egressGranted", value)}
                />
              </ListGroup>

              <div class="editor-footer">
                <Button
                  variant="secondary"
                  icon={<IconPlug />}
                  loading={testing()}
                  onClick={() => void runProbe()}
                >
                  {t("providers.testConnection")}
                </Button>
                <Button variant="primary" loading={busy()} onClick={() => void save()}>
                  {t("common.saveChanges")}
                </Button>
              </div>
            </>
          )}
        </Show>
      </Show>
    </SettingsPage>
  );
}

/* ── Text auxiliary role ──────────────────────────────────────────── */

function AuxiliaryRoleDetail(props: { roleId: RoleId; page: Page }) {
  const chat = useChat();
  // Navigation pages are immutable; the role id is fixed for this scene.
  const roleId = props.roleId;
  const spec = () => roleSpec(roleId);
  const [view, setView] = createSignal<AuxiliaryRoleView | null>(null);

  const [draft, setDraft, commit] = createEditorDraft(props.page, {
    providerId: "",
    model: "",
    thinking: "",
    egressGranted: false,
  });

  function apply(next: AuxiliaryRoleView | null) {
    setView(next);
    if (!next) return;
    setDraft({
      providerId: next.providerId ?? "",
      model: next.model,
      thinking: next.thinking ?? "",
      egressGranted: next.egressGranted,
    });
    commit();
  }

  const {
    loading,
    error: loadError,
    busy,
    reload,
    run,
  } = useRoleEditor(async () => {
    const roles = await listAuxiliaryRoles();
    return roles.find((entry) => entry.role === roleId) ?? null;
  }, apply);

  const providers = () => chat.boot()?.providers ?? [];

  const { providerOptions, enabledModels } = createRoleRouting(providers, () => draft.providerId);

  const effortOptions = createMemo(() => [
    { value: "", label: t("roles.providerDefault") },
    ...THINKING_LEVELS.map((value) => ({ value, label: effortLabel(value) })),
  ]);

  async function save() {
    if (!draft.model.trim()) {
      toast(t("roles.auxiliaryEmpty"), "danger");
      return;
    }
    await run(async () => {
      const updated = await setAuxiliaryRole(roleId, {
        providerId: draft.providerId || null,
        model: draft.model.trim(),
        thinking: draft.thinking || null,
        egressGranted: draft.egressGranted,
      });
      apply(updated);
      toast(t("roles.saved"), "success");
    });
  }

  async function unbind() {
    await run(async () => {
      await clearAuxiliaryRole(roleId);
      const roles = await listAuxiliaryRoles();
      apply(roles.find((entry) => entry.role === roleId) ?? null);
      toast(t("roles.unbound"));
    });
  }

  return (
    <SettingsPage
      busy={busy()}
      error={loadError()}
      retry={() => void reload()}
      title={t(spec().title)}
      description={t(spec().description)}
      parentTitle={t("roles.title")}
      action={
        <Button
          size="sm"
          variant="primary"
          loading={busy()}
          disabled={loading() || !draft.model.trim()}
          onClick={() => void save()}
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
        <Show when={view()?.reason && !view()?.ready}>
          <div class="dirty-banner" role="status">
            {view()!.reason}
          </div>
        </Show>

        <ListGroup title={t("roles.routing")}>
          <ChoiceRow
            title={t("roles.provider")}
            value={draft.providerId}
            options={providerOptions()}
            onChange={(value) => setDraft("providerId", value)}
          />
          <FieldRow title={t("common.model")} stacked>
            <div class="role-model-field">
              <ModelQuickPick
                models={enabledModels()}
                current={draft.model}
                onSelect={(value) => setDraft("model", value)}
              />
              <TextField
                value={draft.model}
                onInput={(value) => setDraft("model", value)}
                mono
                placeholder={t("roles.modelId")}
                aria-label={t("common.model")}
              />
            </div>
          </FieldRow>
          <ChoiceRow
            title={t("model.thinkingEffort")}
            value={draft.thinking}
            options={effortOptions()}
            onChange={(value) => setDraft("thinking", value)}
          />
        </ListGroup>

        <ListGroup title={t("roles.privacy")}>
          <SwitchRow
            title={t("roles.auxEgress")}
            description={t("roles.auxEgressHint")}
            checked={draft.egressGranted}
            onChange={(value) => setDraft("egressGranted", value)}
          />
        </ListGroup>

        <div class="editor-footer">
          <Show when={view()?.configured} fallback={<span />}>
            <Button variant="secondary" disabled={busy()} onClick={() => void unbind()}>
              {t("roles.unbind")}
            </Button>
          </Show>
          <Button
            variant="primary"
            loading={busy()}
            disabled={!draft.model.trim()}
            onClick={() => void save()}
          >
            {t("common.saveChanges")}
          </Button>
        </div>
      </Show>
    </SettingsPage>
  );
}
