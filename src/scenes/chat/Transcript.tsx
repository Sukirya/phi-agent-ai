// Chat transcript scroller with auto-stick to bottom, scroll-to-bottom FAB,
// virtualized windowing for long conversations, live streaming (Markdown +
// inline HTML blocks), compressed activity groups, approvals, artifacts, and
// run notices.

import {
  For,
  Index,
  Show,
  createEffect,
  createMemo,
  createSignal,
  on,
  type Accessor,
} from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { type ToolResultInfo } from "../../components/artifact";
import { ArtifactCard } from "../../components/ArtifactCard";
import { IconArrowDown, IconChevronRight } from "../../components/Icons";
import {
  createCoalesced,
  createInlineUiSplitter,
  type InlineUiSegment,
} from "../../components/inlineUi";
import { CopyButton, Markdown } from "../../components/Markdown";
import { GeneratedImages } from "../../components/GeneratedImages";
import { MessageImage } from "../../components/MessageImage";
import { RippleDots } from "@rya-ui/solid";
import { VirtualTranscript } from "../../components/VirtualTranscript";
import { PluginMessageBlock } from "../../plugins/PluginBlock";
import { MessageActions } from "../../plugins/PluginActions";
import {
  buildPluginRegistry,
  rendererForSegment,
  splitterOptions,
  type PluginRegistry,
} from "../../plugins/registry";
import { useChat } from "../../core/chat/ChatProvider";
import { formatClock, formatFullTime } from "../../format";
import { t } from "../../i18n";
import { runTone, stateLabel } from "../../status";
import type { Run } from "../../types";
import { ActivityGroup } from "./ActivityGroup";
import { ApprovalCard } from "./ApprovalCard";
import {
  createTranscriptProjection,
  estimateTranscriptRow,
  isRunActive,
  userText,
  type TranscriptRow,
} from "./transcriptRows";

function firstLine(text: string | null | undefined): string {
  if (!text) return "";
  const line = text.split(/\r?\n/).find((value) => value.trim());
  return line?.trim() ?? "";
}

// Entrance motion belongs to a genuinely new message. Rows remounted because
// virtualization scrolled them out and back must not animate in again.
const animatedRows = new WeakSet<object>();

function firstRender(row: object): boolean {
  if (animatedRows.has(row)) return false;
  animatedRows.add(row);
  return true;
}

function RunNoticeRow(props: { run: Run; now: number }) {
  const retrying = () => isRunActive(props.run) && Boolean(props.run.retryError);
  const title = () => (retrying() ? t("chat.retryError") : stateLabel(props.run.state));
  const tone = () => (runTone(props.run.state) === "danger" ? "danger" : "warning");
  const details = () =>
    [props.run.error, props.run.retryError, props.run.stopConfirmation]
      .map((value) => value?.trim())
      .filter((value): value is string => Boolean(value))
      .join("\n\n");
  const summary = () => {
    if (retrying()) {
      const seconds = Math.max(
        0,
        Math.ceil((Date.parse(props.run.retryAt ?? "") - props.now) / 1000),
      );
      return seconds > 0
        ? t("chat.retryCountdown", { seconds, attempt: props.run.retryAttempt ?? 1 })
        : t("chat.retryWaiting");
    }
    return (
      firstLine(props.run.error) || firstLine(props.run.stopConfirmation) || t("chat.noDetails")
    );
  };

  return (
    <div class="row-notice" data-tone={tone()} role={tone() === "danger" ? "alert" : "status"}>
      <Show
        when={details()}
        fallback={
          <div class="notice-line">
            <span class="notice-dot" aria-hidden="true" />
            <span class="notice-title">{title()}</span>
            <span class="notice-preview">{summary()}</span>
          </div>
        }
      >
        <details class="notice-details">
          <summary class="notice-line">
            <span class="notice-dot" aria-hidden="true" />
            <span class="notice-title">{title()}</span>
            <span class="notice-preview">{summary()}</span>
            <span class="notice-toggle">
              <span>{t("common.details")}</span>
              <IconChevronRight />
            </span>
          </summary>
          <div class="notice-body">
            <div class="notice-body-actions">
              <CopyButton text={details()} />
            </div>
            <pre class="notice-pre mono">{details()}</pre>
          </div>
        </details>
      </Show>
    </div>
  );
}

function segmentText(segment: InlineUiSegment): string {
  return segment.kind === "text" ? segment.text : "";
}

function segmentHtml(segment: InlineUiSegment): string {
  return segment.kind === "html" ? segment.html : "";
}

function segmentFence(segment: InlineUiSegment): string {
  return segment.kind === "html" ? segment.fence : "";
}

function StreamingRow(props: {
  segments: Accessor<InlineUiSegment[]>;
  ended: boolean;
  registry: PluginRegistry;
  onOpenUrl: (url: string) => void;
  onSend: (text: string) => void;
}) {
  return (
    <div class="row-assistant row-streaming" data-ended={props.ended || undefined}>
      <Index each={props.segments()}>
        {(segment, idx) => {
          const isLast = () => idx === props.segments().length - 1;
          return (
            <Show
              when={segment().kind === "html"}
              fallback={
                <Show when={segmentText(segment()).trim()}>
                  <Markdown
                    text={segmentText(segment())}
                    streaming={!props.ended && isLast()}
                    onOpenUrl={props.onOpenUrl}
                    onSend={props.onSend}
                    renderers={props.registry}
                  />
                </Show>
              }
            >
              <Show
                when={rendererForSegment(props.registry, segmentFence(segment()))}
                fallback={
                  <pre class="code-pre plugin-raw-block">
                    <code>{segmentHtml(segment())}</code>
                  </pre>
                }
              >
                {(renderer) => (
                  <PluginMessageBlock
                    renderer={renderer()}
                    content={segmentHtml(segment())}
                    fence={segmentFence(segment())}
                    stateKey={`stream:${idx}`}
                    onOpenUrl={props.onOpenUrl}
                    onSend={props.onSend}
                  />
                )}
              </Show>
            </Show>
          );
        }}
      </Index>
      <Show when={!props.ended}>
        <span class="row-pending" role="status" aria-label={t("chat.waiting")}>
          <RippleDots />
        </span>
      </Show>
      <Show when={props.ended}>
        <div class="row-notice" data-tone="neutral">
          <div class="notice-line">
            <span class="notice-dot" aria-hidden="true" />
            <span class="notice-title">{t("chat.stopped")}</span>
          </div>
        </div>
      </Show>
    </div>
  );
}

export interface TranscriptProps {
  onScrolledChange: (scrolled: boolean) => void;
}

export function Transcript(props: TranscriptProps) {
  const chat = useChat();
  const [scrollerEl, setScrollerEl] = createSignal<HTMLDivElement>();
  const [awayFromBottom, setAwayFromBottom] = createSignal(false);

  const coalescedText = createCoalesced(() => chat.streamText(), 64);
  const registry = createMemo(() => buildPluginRegistry(chat.boot()?.pluginUi));
  const splitter = createInlineUiSplitter(splitterOptions(registry()));
  createEffect(
    on(registry, (value) => {
      splitter.configure(splitterOptions(value));
    }),
  );
  const streamSegments = createMemo(() => splitter.update(coalescedText()));

  const run = () => chat.currentRun();
  const runActive = () => isRunActive(run());

  const toolResults = createMemo(() => {
    const map = new Map<string, ToolResultInfo>();
    for (const message of chat.detail()?.session.messages ?? []) {
      for (const block of message.blocks) {
        if (block.type === "tool_result") {
          map.set(block.tool_use_id, { content: block.content, isError: block.is_error });
        }
      }
    }
    return map;
  });

  const streamVisible = createMemo(() => chat.streamText().length > 0);

  const projection = createTranscriptProjection();
  const rows = createMemo<TranscriptRow[]>(() => {
    const detail = chat.detail();
    if (!detail) return [];
    return projection.rows(detail, {
      streamVisible: streamVisible(),
      runActive: runActive(),
    });
  });

  function updateScrollState() {
    const el = scrollerEl();
    if (!el) return;
    props.onScrolledChange(el.scrollTop > 4);
    const distance = el.scrollHeight - el.scrollTop - el.clientHeight;
    setAwayFromBottom(distance > 140);
  }

  function scrollToBottom(instant = false) {
    const el = scrollerEl();
    if (!el) return;
    const reduced = env.motion() === "reduced";
    el.scrollTo({ top: el.scrollHeight, behavior: instant || reduced ? "instant" : "smooth" });
  }

  createEffect(
    on(chat.currentId, () => {
      setAwayFromBottom(false);
      props.onScrolledChange(false);
      requestAnimationFrame(() => scrollToBottom(true));
    }),
  );

  // Announce pending approvals for assistive tech.
  const approvalCount = createMemo(() => chat.detail()?.pendingApprovals.length ?? 0);
  const [approvalNotice, setApprovalNotice] = createSignal("");
  createEffect(() => {
    const count = approvalCount();
    setApprovalNotice(count > 0 ? t("chat.approvalsAnnounce", { count }) : "");
  });

  const revision = () => `${coalescedText().length}:${chat.streamEnded() ? 1 : 0}`;
  const openArtifactPath = () => {
    const top = nav.top();
    return top?.kind === "artifact" ? top.artifact.path : null;
  };

  function renderRow(row: TranscriptRow) {
    switch (row.kind) {
      case "user":
        return (
          <div class="row-user" data-fresh={firstRender(row) || undefined}>
            <Show when={userText(row.message)}>
              <div class="user-bubble" title={formatFullTime(row.message.ts)}>
                {userText(row.message)}
              </div>
            </Show>
            <Show when={row.message.blocks.some((block) => block.type === "image")}>
              <div class="user-image-strip" aria-label={t("composer.attachedImages")}>
                <For each={row.message.blocks.filter((block) => block.type === "image")}>
                  {(block) => (
                    <MessageImage
                      assetId={block.asset_id}
                      alt={t("image.attached")}
                      variant="thumbnail"
                    />
                  )}
                </For>
              </div>
            </Show>
            <time class="user-time tabular" dateTime={row.message.ts}>
              {formatClock(row.message.ts)}
            </time>
          </div>
        );
      case "generated":
        return <GeneratedImages result={toolResults().get(row.toolUseId)} running={runActive()} />;
      case "image":
        return (
          <div class="row-user" data-fresh={firstRender(row) || undefined}>
            <MessageImage assetId={row.assetId} alt={t("image.attached")} variant="inline" />
          </div>
        );
      case "text":
        return (
          <div class="row-assistant">
            <Markdown
              stateKey={row.key}
              text={row.text}
              renderers={registry()}
              onOpenUrl={chat.openUrl}
              onSend={(text) => void chat.handleInlineSend(text)}
            />
            <MessageActions text={row.text} registry={registry()} />
          </div>
        );
      case "redacted":
        return (
          <div class="row-notice" data-tone="neutral">
            <div class="notice-line">
              <span class="notice-dot" aria-hidden="true" />
              <span class="notice-preview">{t("chat.reasoningHidden")}</span>
            </div>
          </div>
        );
      case "group":
        return (
          <div class="row-activity">
            <ActivityGroup
              groupKey={row.key}
              items={row.items}
              resultFor={(toolUseId) => toolResults().get(toolUseId)}
              runActive={runActive}
              onOpenUrl={chat.openUrl}
            />
          </div>
        );
      case "artifact": {
        const result = () => toolResults().get(row.toolUseId);
        return (
          <div class="row-artifact">
            <ArtifactCard
              row={row}
              result={result}
              runActive={runActive}
              isOpen={
                Boolean(openArtifactPath()) && result()?.content.includes(openArtifactPath()!)
              }
              onOpen={chat.openArtifact}
              onReveal={(path) => void chat.revealArtifact(path)}
            />
          </div>
        );
      }
      case "pending":
        return (
          <div class="row-pending" role="status">
            <RippleDots />
            <span class="sr-only">{t("chat.waiting")}</span>
          </div>
        );
      case "stream":
        return (
          <StreamingRow
            segments={streamSegments}
            ended={chat.streamEnded()}
            registry={registry()}
            onOpenUrl={chat.openUrl}
            onSend={(text) => void chat.handleInlineSend(text)}
          />
        );
      case "approval":
        return (
          <div class="row-approval">
            <ApprovalCard
              approval={row.approval()}
              now={chat.now()}
              onResolve={(approved) => chat.resolveApproval(row.approval().id, approved)}
            />
          </div>
        );
      case "run":
        return <RunNoticeRow run={row.run} now={chat.now()} />;
      default:
        return null;
    }
  }

  return (
    <div class="transcript-shell">
      <div
        ref={(el) => setScrollerEl(el)}
        class="transcript"
        tabIndex={0}
        role="log"
        aria-label={t("chat.conversation")}
        onScroll={updateScrollState}
      >
        <div class="transcript-inner">
          <div class="sr-only" role="status" aria-live="polite" aria-atomic="true">
            {approvalNotice()}
          </div>

          <VirtualTranscript
            rows={rows()}
            scroll={() => scrollerEl()}
            estimate={estimateTranscriptRow}
            render={renderRow}
            revision={revision}
          />
        </div>
      </div>

      <button
        type="button"
        class="scroll-bottom-btn"
        data-visible={awayFromBottom() || undefined}
        aria-label={t("chat.scrollToBottom")}
        tabIndex={awayFromBottom() ? 0 : -1}
        onClick={() => scrollToBottom(false)}
      >
        <IconArrowDown />
      </button>
    </div>
  );
}
