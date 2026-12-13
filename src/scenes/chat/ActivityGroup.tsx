// Collapsible activity group (thinking + tool calls + unpaired tool results)
// using native <details> and ::details-content with interpolate-size for smooth
// height expansion. Preserves user toggle state across projection refreshes.

import { For, Show, createMemo, createSignal } from "solid-js";
import type { ToolResultInfo } from "../../components/artifact";
import { RippleDots } from "@rya-ui/solid";
import {
  IconAlert,
  IconBrain,
  IconChevronRight,
  IconDatabase,
  IconFilePen,
  IconFileSearch,
  IconFileText,
  IconFolder,
  IconSparkles,
  IconTerminal,
  IconUsers,
} from "../../components/Icons";
import { CopyButton, Markdown } from "../../components/Markdown";
import { thoughtTitle } from "../../format";
import { t } from "../../i18n";

export type ThinkingRowData = {
  key: string;
  kind: "thinking";
  text: string;
  durationMs: number;
};

export type ToolRowData = {
  key: string;
  kind: "tool";
  toolUseId: string;
  name: string;
  input: unknown;
};

export type ResultRowData = {
  key: string;
  kind: "result";
  toolUseId: string;
  name: string | null;
  content: string;
  isError: boolean;
};

export type ActivityItemRow = ThinkingRowData | ToolRowData | ResultRowData;

const disclosureState = new Map<string, boolean>();

function toolIcon(name: string) {
  switch (name) {
    case "Read":
    case "fs_read":
      return <IconFileText />;
    case "Glob":
    case "fs_list":
      return <IconFolder />;
    case "Grep":
    case "fs_search":
      return <IconFileSearch />;
    case "Write":
    case "Edit":
    case "fs_write":
      return <IconFilePen />;
    case "Bash":
    case "BashOutput":
    case "KillShell":
    case "shell_exec":
      return <IconTerminal />;
    case "ToolSearch":
      return <IconFileSearch />;
    case "MemorySearch":
    case "MemoryWrite":
    case "memory_search":
    case "memory_write":
      return <IconDatabase />;
    case "Agent":
    case "SendMessage":
    case "delegate":
      return <IconUsers />;
    default:
      return <IconSparkles />;
  }
}

function toolTitle(name: string): string {
  switch (name) {
    case "Read":
    case "fs_read":
      return t("activity.readFile");
    case "Glob":
      return t("activity.findFiles");
    case "fs_list":
      return t("activity.listDirectory");
    case "Grep":
      return t("activity.searchFiles");
    case "Write":
    case "fs_write":
      return t("activity.writeFile");
    case "Edit":
      return t("activity.editFile");
    case "Bash":
    case "shell_exec":
      return t("activity.runCommand");
    case "BashOutput":
      return t("activity.readCommandOutput");
    case "KillShell":
      return t("activity.stopCommand");
    case "ToolSearch":
      return t("activity.toolSearch");
    case "MemorySearch":
    case "memory_search":
      return t("activity.searchMemory");
    case "MemoryWrite":
    case "memory_write":
      return t("activity.writeMemory");
    case "Agent":
    case "SendMessage":
    case "delegate":
      return t("activity.delegate");
    case "ArtifactPublish":
    case "artifact_publish":
      return t("activity.publishFile");
    default:
      return t("activity.call", { name });
  }
}

function toolTarget(input: unknown): string {
  if (!input || typeof input !== "object") return "";
  const record = input as Record<string, unknown>;
  for (const key of [
    "file_path",
    "path",
    "command",
    "bash_id",
    "shell_id",
    "query",
    "pattern",
    "fact",
    "task",
    "prompt",
  ]) {
    const value = record[key];
    if (typeof value === "string" && value.trim()) return value.trim();
  }
  return "";
}

function prettyJson(value: unknown): string {
  return JSON.stringify(value, null, 2) ?? String(value);
}

export interface ActivityGroupProps {
  groupKey: string;
  items: readonly ActivityItemRow[];
  resultFor: (toolUseId: string) => ToolResultInfo | undefined;
  runActive: () => boolean;
  onOpenUrl?: (url: string) => void;
}

export function ActivityGroup(props: ActivityGroupProps) {
  const summary = createMemo(() => {
    let thoughtMs = 0;
    let hasThought = false;
    let running = false;
    let failed = 0;
    let liveTitle = "";
    const counts = new Map<string, number>();

    const addCount = (label: string) => counts.set(label, (counts.get(label) ?? 0) + 1);

    for (const item of props.items) {
      if (item.kind === "thinking") {
        hasThought = true;
        thoughtMs += item.durationMs;
      } else if (item.kind === "result") {
        addCount(t("activity.toolResult"));
        if (item.isError) failed += 1;
      } else {
        const label = toolTitle(item.name);
        addCount(label);
        const res = props.resultFor(item.toolUseId);
        if (res?.isError) failed += 1;
        if (!res && props.runActive()) {
          running = true;
          liveTitle = label;
        }
      }
    }

    if (running) {
      return { title: liveTitle || t("activity.thinking"), live: true, failed };
    }

    const parts: string[] = [];
    if (hasThought) parts.push(thoughtTitle(thoughtMs, false));
    for (const [label, count] of counts) {
      parts.push(count > 1 ? t("activity.count", { label, n: count }) : label);
    }

    return {
      title: parts.join(" · ") || t("activity.toolCalls"),
      live: false,
      failed,
    };
  });

  const initialOpen = () => {
    const saved = disclosureState.get(props.groupKey);
    if (saved !== undefined) return saved;
    return summary().live;
  };

  const [open, setOpen] = createSignal(initialOpen());
  // Keep the body mounted after the first open so the closing height
  // transition has content to animate instead of collapsing to 0 at once.
  const [everOpen, setEverOpen] = createSignal(open());
  return (
    <details
      class="activity"
      open={open()}
      data-live={summary().live || undefined}
      data-failed={summary().failed > 0 || undefined}
      onToggle={(event) => {
        setOpen(event.currentTarget.open);
        if (event.currentTarget.open) setEverOpen(true);
        disclosureState.set(props.groupKey, event.currentTarget.open);
        if (disclosureState.size > 200)
          disclosureState.delete(disclosureState.keys().next().value!);
      }}
    >
      <summary class="activity-summary">
        <span class="activity-lead" aria-hidden="true">
          <Show when={summary().live} fallback={<IconSparkles />}>
            <RippleDots />
          </Show>
        </span>
        <span class="activity-title" data-shimmer={summary().live || undefined}>
          {summary().title}
        </span>
        <Show when={summary().failed > 0}>
          <span class="pill">{t("activity.failedCount", { n: summary().failed })}</span>
        </Show>
        <span class="activity-chevron" aria-hidden="true">
          <IconChevronRight />
        </span>
      </summary>

      <Show when={everOpen()}>
        <div class="activity-body">
          <ol class="activity-timeline">
            <For each={props.items}>
              {(item) => {
                if (item.kind === "thinking") {
                  return (
                    <li class="activity-step activity-thinking">
                      <span class="step-icon" aria-hidden="true">
                        <IconBrain />
                      </span>
                      <div class="step-content">
                        <div class="step-line">
                          <span class="step-verb">{thoughtTitle(item.durationMs, false)}</span>
                        </div>
                        <div class="thinking-text">
                          <Markdown
                            text={item.text || t("common.empty")}
                            onOpenUrl={props.onOpenUrl}
                          />
                        </div>
                      </div>
                    </li>
                  );
                }

                if (item.kind === "result") {
                  return (
                    <li class="activity-step" data-status={item.isError ? "failed" : "done"}>
                      <span class="step-icon" aria-hidden="true">
                        {item.isError ? <IconAlert /> : <IconSparkles />}
                      </span>
                      <div class="step-content">
                        <div class="step-line">
                          <span class="step-verb">
                            {item.isError ? t("activity.toolFailed") : t("activity.toolResult")}
                          </span>
                        </div>
                        <pre class="step-output mono">{item.content}</pre>
                      </div>
                    </li>
                  );
                }

                const result = () => props.resultFor(item.toolUseId);
                const status = () => {
                  const res = result();
                  if (res) return res.isError ? "failed" : "done";
                  return props.runActive() ? "running" : "done";
                };
                const target = () => toolTarget(item.input);
                const disclosureKey = `${props.groupKey}:${item.toolUseId}`;
                const [expanded, setExpanded] = createSignal(
                  disclosureState.get(disclosureKey) ?? false,
                );
                // Mounted on first open and kept so closing can animate.
                const [everExpanded, setEverExpanded] = createSignal(expanded());

                return (
                  <li class="activity-step" data-status={status()}>
                    <span class="step-icon" aria-hidden="true">
                      <Show when={status() !== "running"} fallback={<RippleDots />}>
                        {toolIcon(item.name)}
                      </Show>
                    </span>
                    <div class="step-content">
                      <details
                        class="step-details"
                        open={expanded()}
                        onToggle={(event) => {
                          setExpanded(event.currentTarget.open);
                          disclosureState.set(disclosureKey, event.currentTarget.open);
                          if (disclosureState.size > 1000)
                            disclosureState.delete(disclosureState.keys().next().value!);
                          if (event.currentTarget.open) setEverExpanded(true);
                        }}
                      >
                        <summary class="step-line step-summary">
                          <span
                            class="step-verb"
                            data-shimmer={status() === "running" || undefined}
                          >
                            {toolTitle(item.name)}
                          </span>
                          <Show when={target()}>
                            <span class="step-target mono" title={target()}>
                              {target()}
                            </span>
                          </Show>
                        </summary>
                        <Show when={everExpanded()}>
                          <div class="step-io">
                            <div class="step-io-head">
                              <span class="step-io-label">{t("activity.input")}</span>
                            </div>
                            <pre class="step-output mono">{prettyJson(item.input)}</pre>
                            <Show
                              when={result()}
                              fallback={
                                <span class="step-io-note">
                                  {props.runActive()
                                    ? t("activity.running")
                                    : t("common.noResultRecorded")}
                                </span>
                              }
                            >
                              {(res) => (
                                <>
                                  <div class="step-io-head">
                                    <span class="step-io-label">
                                      {res().isError ? t("activity.error") : t("activity.output")}
                                    </span>
                                    <CopyButton text={res().content} />
                                  </div>
                                  <pre
                                    class="step-output mono"
                                    data-error={res().isError || undefined}
                                  >
                                    {res().content}
                                  </pre>
                                </>
                              )}
                            </Show>
                          </div>
                        </Show>
                      </details>
                    </div>
                  </li>
                );
              }}
            </For>
          </ol>
        </div>
      </Show>
    </details>
  );
}
