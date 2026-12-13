import {
  Button,
  IconButton,
  Menu,
  Sheet,
  Spinner,
  TextField,
  confirmDialog,
  createOverlay,
} from "@rya-ui/solid";
import { For, Index, Show, createMemo, createSignal, createEffect, on, onCleanup } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import {
  IconCompose,
  IconEllipsis,
  IconPanelClose,
  IconPencil,
  IconPhi,
  IconSearch,
  IconSettings,
  IconTrash,
  IconX,
} from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { TrafficLightInset } from "../../frames/WindowChrome";
import { t, type MessageKey } from "../../i18n";
import { isActiveState } from "../../status";
import type { SessionSummary } from "../../types";

type BucketKey = "today" | "yesterday" | "previous7" | "previous30" | "older";

const BUCKET_ORDER: readonly BucketKey[] = [
  "today",
  "yesterday",
  "previous7",
  "previous30",
  "older",
];

const BUCKET_LABELS: Record<BucketKey, MessageKey> = {
  today: "common.today",
  yesterday: "common.yesterday",
  previous7: "sessions.bucket.previous7",
  previous30: "sessions.bucket.previous30",
  older: "sessions.bucket.older",
};

function bucketFor(iso: string): BucketKey {
  const timestamp = Date.parse(iso);
  if (!Number.isFinite(timestamp)) return "older";
  const startOfToday = new Date();
  startOfToday.setHours(0, 0, 0, 0);
  const diffDays = (startOfToday.getTime() - timestamp) / 86_400_000;
  if (diffDays <= 0) return "today";
  if (diffDays <= 1) return "yesterday";
  if (diffDays <= 7) return "previous7";
  if (diffDays <= 30) return "previous30";
  return "older";
}

export interface SessionListProps {
  onNavigate?: () => void;
  onCollapse?: () => void;
  searchRef?: (el: HTMLInputElement) => void;
}

export function SessionList(props: SessionListProps) {
  const chat = useChat();
  const [query, setQuery] = createSignal("");
  const [shown, setShown] = createSignal(50);
  createEffect(on(query, () => setShown(50)));
  const [inlineRenameId, setInlineRenameId] = createSignal<string | null>(null);
  const [sheetRenameSession, setSheetRenameSession] = createSignal<SessionSummary | null>(null);
  const [draftTitle, setDraftTitle] = createSignal("");

  const [sessions, setSessions] = createStore<SessionSummary[]>([]);
  createEffect(() => setSessions(reconcile(chat.boot()?.sessions ?? [], { key: "id" })));

  const filtered = createMemo(() => {
    const q = query().trim().toLowerCase();
    return sessions.filter((session) => {
      if (!q) return true;
      const label = (session.title || t("sessions.untitled")).toLowerCase();
      return label.includes(q);
    });
  });
  const groups = createMemo(() => {
    const buckets = new Map<BucketKey, SessionSummary[]>();
    for (const session of filtered().slice(0, shown())) {
      const key = bucketFor(session.updatedAt);
      const list = buckets.get(key) ?? [];
      list.push(session);
      buckets.set(key, list);
    }
    return BUCKET_ORDER.filter((key) => buckets.has(key)).map((key) => ({
      key,
      items: buckets.get(key)!,
    }));
  });

  function startRename(session: SessionSummary) {
    setDraftTitle(session.title);
    if (env.frame() === "stack") {
      setSheetRenameSession(session);
    } else {
      setInlineRenameId(session.id);
    }
  }

  function commitRename(id: string) {
    const next = draftTitle().trim();
    if (next) void chat.renameSession(id, next);
    setInlineRenameId(null);
    setSheetRenameSession(null);
  }

  async function requestDelete(session: SessionSummary) {
    const title = session.title || t("sessions.untitled");
    const ok = await confirmDialog({
      title: t("sessions.deleteTitle"),
      message: t("sessions.deleteMessage", { title }),
      confirmLabel: t("common.delete"),
      tone: "danger",
    });
    if (!ok) return;
    await chat.deleteSession(session.id);
  }

  const shortcutMod = () => (env.platform() === "macos" ? "⌘" : "Ctrl+");

  return (
    <aside class="sidebar" aria-label={t("sessions.title")}>
      <Show when={env.frame() === "split"}>
        <div class="sidebar-head" data-tauri-drag-region="">
          <TrafficLightInset />
          <div class="sidebar-brand" data-tauri-drag-region="">
            <span class="brand-mark" aria-hidden="true">
              <IconPhi />
            </span>
            <span class="brand-name">Phi</span>
          </div>
          <Show when={props.onCollapse}>
            <IconButton
              label={t("sessions.hideSidebar")}
              icon={<IconPanelClose />}
              size="sm"
              onClick={() => props.onCollapse?.()}
            />
          </Show>
        </div>

        <div class="sidebar-actions">
          <button
            type="button"
            class="new-chat-btn"
            disabled={chat.creatingSession()}
            onClick={() => {
              void chat.newSession();
              props.onNavigate?.();
            }}
          >
            <Show when={chat.creatingSession()} fallback={<IconCompose />}>
              <Spinner />
            </Show>
            <span class="new-chat-label">{t("sessions.new")}</span>
            <kbd class="kbd-hint">{shortcutMod()}N</kbd>
          </button>
        </div>
      </Show>

      <div class="sidebar-search">
        <TextField
          ref={(el) => props.searchRef?.(el)}
          value={query()}
          onInput={setQuery}
          shape={env.frame() === "stack" ? "pill" : "field"}
          placeholder={t("sessions.searchPlaceholder")}
          aria-label={t("sessions.searchLabel")}
          leading={<IconSearch />}
          trailing={
            <Show when={query().length > 0}>
              <IconButton
                label={t("sessions.clearSearch")}
                icon={<IconX />}
                size="sm"
                onClick={() => setQuery("")}
              />
            </Show>
          }
        />
      </div>

      <nav class="sidebar-list" aria-label={t("sessions.history")}>
        <Show
          when={groups().length > 0}
          fallback={
            <p class="sidebar-empty">
              {query().trim() ? t("sessions.noMatches") : t("sessions.empty")}
            </p>
          }
        >
          <Index each={groups()}>
            {(group) => (
              <div class="session-group">
                <div class="session-group-label">{t(BUCKET_LABELS[group().key])}</div>
                <For each={group().items}>
                  {(session) => (
                    <SessionRow
                      session={session}
                      selected={chat.currentId() === session.id}
                      renaming={inlineRenameId() === session.id}
                      draftTitle={draftTitle()}
                      onDraftChange={setDraftTitle}
                      onCommitRename={() => commitRename(session.id)}
                      onCancelRename={() => setInlineRenameId(null)}
                      onSelect={() => {
                        void chat.selectSession(session.id);
                        props.onNavigate?.();
                      }}
                      onRename={() => startRename(session)}
                      onDelete={() => void requestDelete(session)}
                    />
                  )}
                </For>
              </div>
            )}
          </Index>
          <Show when={shown() < filtered().length}>
            <Button size="sm" variant="ghost" onClick={() => setShown((count) => count + 50)}>
              {t("common.showMore")}
            </Button>
          </Show>
        </Show>
      </nav>

      <div class="sidebar-foot">
        <button
          type="button"
          class="sidebar-foot-btn"
          data-stack={env.frame() === "stack" || undefined}
          onClick={() => {
            props.onNavigate?.();
            nav.openSettings();
          }}
        >
          <Show
            when={env.frame() === "stack"}
            fallback={
              <>
                <IconSettings />
                <span class="sidebar-foot-label">{t("settings.title")}</span>
                <kbd class="kbd-hint">{shortcutMod()},</kbd>
              </>
            }
          >
            <span class="identity-avatar" aria-hidden="true">
              <IconPhi />
            </span>
            <span class="identity-name">Phi Agent</span>
            <span class="identity-gear" aria-hidden="true">
              <IconSettings />
            </span>
          </Show>
        </button>
      </div>

      <Sheet
        open={sheetRenameSession() !== null}
        onClose={() => setSheetRenameSession(null)}
        label={t("sessions.rename")}
        title={t("sessions.rename")}
      >
        <form
          class="rename-sheet-form"
          onSubmit={(event) => {
            event.preventDefault();
            const target = sheetRenameSession();
            if (target) commitRename(target.id);
          }}
        >
          <TextField
            value={draftTitle()}
            onInput={setDraftTitle}
            placeholder={t("sessions.titleLabel")}
            aria-label={t("sessions.titleLabel")}
            autofocus
          />
          <div class="rename-sheet-actions">
            <Button variant="secondary" onClick={() => setSheetRenameSession(null)}>
              {t("common.cancel")}
            </Button>
            <Button type="submit" variant="primary" disabled={!draftTitle().trim()}>
              {t("common.save")}
            </Button>
          </div>
        </form>
      </Sheet>
    </aside>
  );
}

interface SessionRowProps {
  session: SessionSummary;
  selected: boolean;
  renaming: boolean;
  draftTitle: string;
  onDraftChange: (value: string) => void;
  onCommitRename: () => void;
  onCancelRename: () => void;
  onSelect: () => void;
  onRename: () => void;
  onDelete: () => void;
}

function SessionRow(props: SessionRowProps) {
  const menu = createOverlay();
  let pressTimer: number | undefined;
  let longPressed = false;

  onCleanup(() => window.clearTimeout(pressTimer));

  function onPointerDown(event: PointerEvent) {
    if (event.pointerType === "mouse") return;
    longPressed = false;
    pressTimer = window.setTimeout(() => {
      longPressed = true;
      menu.show();
    }, 460);
  }

  function clearPress() {
    window.clearTimeout(pressTimer);
  }

  const label = () => props.session.title || t("sessions.untitled");
  const activeRun = () => isActiveState(props.session.lastRunState);

  return (
    <div
      class="session-row"
      data-selected={props.selected || undefined}
      data-menu-open={menu.open() || undefined}
    >
      <Show
        when={!props.renaming}
        fallback={
          <input
            class="session-rename-input"
            value={props.draftTitle}
            aria-label={t("sessions.titleLabel")}
            ref={(el) =>
              queueMicrotask(() => {
                el.focus();
                el.select();
              })
            }
            onInput={(event) => props.onDraftChange(event.currentTarget.value)}
            onBlur={() => props.onCommitRename()}
            onKeyDown={(event) => {
              if (event.key === "Enter") {
                event.preventDefault();
                props.onCommitRename();
              } else if (event.key === "Escape") {
                event.preventDefault();
                props.onCancelRename();
              }
            }}
          />
        }
      >
        <button
          type="button"
          class="session-row-btn"
          aria-current={props.selected ? "page" : undefined}
          onPointerDown={onPointerDown}
          onPointerUp={clearPress}
          onPointerCancel={clearPress}
          onPointerMove={clearPress}
          onClick={() => {
            if (longPressed) {
              longPressed = false;
              return;
            }
            props.onSelect();
          }}
        >
          <span class="session-row-title">{label()}</span>
          <SessionStatus state={props.session.lastRunState} />
        </button>

        <button
          type="button"
          class="session-row-more"
          aria-label={t("sessions.actionsFor", { title: label() })}
          {...menu.trigger}
        >
          <IconEllipsis />
        </button>

        <Menu
          overlay={menu}
          label={t("sessions.actions")}
          title={label()}
          placement="bottom-end"
          items={[
            {
              id: "rename",
              label: t("common.rename"),
              icon: <IconPencil />,
              onSelect: props.onRename,
            },
            {
              id: "delete",
              label: t("common.delete"),
              icon: <IconTrash />,
              tone: "danger",
              disabled: activeRun(),
              dividerBefore: true,
              onSelect: props.onDelete,
            },
          ]}
        />
      </Show>
    </div>
  );
}

function SessionStatus(props: { state: SessionSummary["lastRunState"] }) {
  const running = () => props.state === "Running" || props.state === "Scheduled";
  return (
    <Show
      when={
        running() ||
        props.state === "WaitingApproval" ||
        props.state === "Failed" ||
        props.state === "Aborted"
      }
    >
      <span class="session-status" aria-hidden="true">
        <Show when={running()}>
          <Spinner class="session-spinner" />
        </Show>
        <Show when={props.state === "WaitingApproval"}>
          <span class="status-dot" data-tone="warning" />
        </Show>
        <Show when={props.state === "Failed" || props.state === "Aborted"}>
          <span class="status-dot" data-tone="danger" />
        </Show>
      </span>
    </Show>
  );
}
