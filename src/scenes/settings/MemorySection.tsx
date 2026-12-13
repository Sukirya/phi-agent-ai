import {
  Button,
  IconButton,
  ListGroup,
  Segmented,
  Spinner,
  TextField,
  confirmDialog,
  toast,
} from "@rya-ui/solid";
import { For, Show, createSignal, onMount } from "solid-js";
import {
  addMemory as addMemoryCommand,
  forgetMemories,
  getMemoryStats,
  listMemories,
  searchMemories,
  type AddMemoryScope,
} from "../../bridge";
import { IconPlus, IconSearch, IconTrash, IconX } from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { errorText } from "../../errors";
import { locale, t } from "../../i18n";
import type { MemoryRecord, MemoryStats } from "../../types";
import { SettingsPage } from "./SettingsPage";

const SEARCH_LIMIT = 50;

function formatAge(raw: string): string {
  const ts = Date.parse(raw);
  if (!Number.isFinite(ts)) return raw;
  const days = Math.max(0, Math.round((Date.now() - ts) / 86_400_000));
  if (days === 0) return t("common.today");
  if (days === 1) return t("common.yesterday");
  return new Intl.DateTimeFormat(locale(), { month: "short", day: "numeric" }).format(new Date(ts));
}

function scopeLabel(scope: MemoryRecord["scope"]): string {
  switch (scope) {
    case "user":
      return t("memory.scopeUser");
    case "project":
      return t("memory.scopeProject");
    case "agent":
      return t("memory.scope.agent");
    case "run":
      return t("memory.scope.run");
  }
}

function trustLabel(trust: MemoryRecord["sourceTrust"]): string {
  switch (trust) {
    case "user":
      return t("memory.scopeUser");
    case "system":
      return t("memory.trustSystem");
    case "tool":
      return t("memory.trustTool");
    case "model":
      return t("common.model");
    case "external":
      return t("memory.trustExternal");
  }
}

function stateLabel(state: MemoryRecord["state"]): string {
  switch (state) {
    case "invalidated":
      return t("memory.stateInvalidated");
    case "superseded":
      return t("memory.stateSuperseded");
    default:
      return t("memory.active");
  }
}

export function MemorySection() {
  const chat = useChat();
  const [shown, setShown] = createSignal(50);
  const [memories, setMemories] = createSignal<MemoryRecord[]>([]);
  const [stats, setStats] = createSignal<MemoryStats | null>(null);
  const [query, setQuery] = createSignal("");
  const [filtered, setFiltered] = createSignal(false);
  const [truncated, setTruncated] = createSignal(false);
  const [draft, setDraft] = createSignal("");
  const [scope, setScope] = createSignal<AddMemoryScope>("project");
  const [loading, setLoading] = createSignal(true);
  const [loadError, setLoadError] = createSignal<unknown>();
  const [busy, setBusy] = createSignal(false);

  async function loadAll() {
    const [list, summary] = await Promise.all([listMemories(null), getMemoryStats()]);
    setShown(50);
    setMemories(list);
    setStats(summary);
  }

  async function runSearch(text: string) {
    const hits = await searchMemories(text, SEARCH_LIMIT);
    setShown(50);
    setMemories(hits.map((hit) => hit.record));
    setFiltered(true);
    setTruncated(hits.length >= SEARCH_LIMIT);
  }

  async function reload() {
    if (filtered() && query().trim()) {
      await runSearch(query().trim());
      setStats(await getMemoryStats());
    } else {
      setFiltered(false);
      setTruncated(false);
      await loadAll();
    }
  }

  async function load() {
    setLoading(true);
    setLoadError(undefined);
    try {
      await reload();
    } catch (error) {
      setLoadError(error);
    } finally {
      setLoading(false);
    }
  }
  onMount(() => void load());

  async function handleSearch(event: SubmitEvent) {
    event.preventDefault();
    const text = query().trim();
    if (!text) {
      await clearSearch();
      return;
    }
    setBusy(true);
    try {
      await runSearch(text);
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function clearSearch() {
    setQuery("");
    setFiltered(false);
    setTruncated(false);
    setBusy(true);
    try {
      await loadAll();
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function submitFact(event: SubmitEvent) {
    event.preventDefault();
    const text = draft().trim();
    if (!text || busy()) return;
    setBusy(true);
    try {
      const outcome = await addMemoryCommand(text, scope());
      if (outcome.status === "admitted") {
        toast(t("memory.saved"), "success");
        setDraft("");
      } else if (outcome.status === "duplicate") {
        toast(t("memory.duplicate"));
        setDraft("");
      } else {
        toast(outcome.message, "danger");
      }
      await reload();
      await chat.refresh().catch(() => undefined);
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function removeFact(item: MemoryRecord) {
    const ok = await confirmDialog({
      title: t("memory.deleteTitle"),
      message: item.fact,
      confirmLabel: t("common.delete"),
      tone: "danger",
    });
    if (!ok) return;
    setBusy(true);
    try {
      const report = await forgetMemories([item.id]);
      toast(
        t("memory.deleted", {
          records: report.records,
          episodes: report.episodes,
        }),
      );
      await reload();
      await chat.refresh().catch(() => undefined);
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  return (
    <SettingsPage
      error={loadError()}
      retry={() => void load()}
      title={t("memory.title")}
      description={t("memory.description")}
    >
      <div class="memory-stats">
        <div class="memory-stat-card">
          <span class="memory-stat-val tabular">{stats()?.total ?? memories().length}</span>
          <span class="memory-stat-lbl">{t("memory.total")}</span>
        </div>
        <div class="memory-stat-card">
          <span class="memory-stat-val tabular">{stats()?.active ?? 0}</span>
          <span class="memory-stat-lbl">{t("memory.active")}</span>
        </div>
        <div class="memory-stat-card">
          <span class="memory-stat-val tabular">{stats()?.episodes ?? 0}</span>
          <span class="memory-stat-lbl">{t("memory.sourceExcerpts")}</span>
        </div>
      </div>

      <ListGroup title={t("memory.addTitle")}>
        <form class="memory-add-form" onSubmit={(event) => void submitFact(event)}>
          <TextField
            value={draft()}
            onInput={setDraft}
            maxLength={2000}
            placeholder={t("memory.addPlaceholder")}
            aria-label={t("memory.newFactLabel")}
          />
          <div class="memory-add-bar">
            <Segmented
              size="sm"
              label={t("memory.scopeField")}
              value={scope()}
              options={[
                { value: "project", label: t("memory.scopeProject") },
                { value: "user", label: t("memory.scopeUser") },
              ]}
              onChange={(value) => setScope(value)}
            />
            <Button
              type="submit"
              size="sm"
              variant="primary"
              icon={<IconPlus />}
              loading={busy()}
              disabled={!draft().trim()}
            >
              {t("common.add")}
            </Button>
          </div>
        </form>
      </ListGroup>

      <form class="memory-search" onSubmit={(event) => void handleSearch(event)}>
        <TextField
          value={query()}
          onInput={setQuery}
          shape="pill"
          placeholder={t("memory.filterPlaceholder")}
          aria-label={t("memory.filterLabel")}
          leading={<IconSearch />}
          trailing={
            <Show when={query().length > 0 || filtered()}>
              <IconButton
                size="sm"
                label={t("memory.clearFilter")}
                icon={<IconX />}
                onClick={() => void clearSearch()}
              />
            </Show>
          }
        />
      </form>

      <ListGroup
        title={t("memory.stored", { count: memories().length })}
        footer={filtered() && truncated() ? t("memory.showingMatches") : undefined}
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
            when={memories().length > 0}
            fallback={
              <p class="settings-empty">{filtered() ? t("memory.noMatches") : t("memory.empty")}</p>
            }
          >
            <For each={memories().slice(0, shown())}>
              {(item) => (
                <div class="memory-row" data-superseded={item.state !== "active" || undefined}>
                  <div class="memory-copy">
                    <p class="memory-text">{item.fact}</p>
                    <div class="memory-badges">
                      <span class="pill" data-tone={item.scope === "user" ? "accent" : undefined}>
                        {scopeLabel(item.scope)}
                      </span>
                      <span class="pill">{trustLabel(item.sourceTrust)}</span>
                      <span class="memory-meta tabular">{Math.round(item.confidence * 100)}%</span>
                      <span class="memory-meta">·</span>
                      <span class="memory-meta">{formatAge(item.recordedAt)}</span>
                      <Show when={item.redacted}>
                        <span class="pill" data-tone="warning">
                          {t("memory.redacted")}
                        </span>
                      </Show>
                      <Show when={item.state !== "active"}>
                        <span class="pill" data-tone="warning">
                          {stateLabel(item.state)}
                        </span>
                      </Show>
                    </div>
                  </div>
                  <IconButton
                    size="sm"
                    label={t("memory.delete")}
                    icon={<IconTrash />}
                    disabled={busy()}
                    onClick={() => void removeFact(item)}
                  />
                </div>
              )}
            </For>
            <Show when={memories().length > shown()}>
              <Button onClick={() => setShown((count) => count + 50)}>
                {t("common.showMore")}
              </Button>
            </Show>
          </Show>
        </Show>
      </ListGroup>
    </SettingsPage>
  );
}
