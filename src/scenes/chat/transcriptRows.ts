import { createSignal, untrack, type Accessor } from "solid-js";
import { createStore, reconcile } from "solid-js/store";
import { ARTIFACT_TOOL_ID } from "../../components/artifact";
import type { Block, Message, PendingApproval, Run, SessionDetail } from "../../types";
import type { ActivityItemRow } from "./ActivityGroup";

export type TranscriptRow =
  | { key: string; kind: "user"; message: Message }
  | { key: string; kind: "image"; assetId: string }
  | { key: string; kind: "text"; text: string; ts: string }
  | { key: string; kind: "redacted" }
  | { key: string; kind: "artifact"; toolUseId: string; input: unknown }
  | { key: string; kind: "generated"; toolUseId: string }
  | { key: string; kind: "group"; items: ActivityItemRow[] }
  | { key: string; kind: "stream" }
  | { key: string; kind: "pending" }
  | {
      key: string;
      kind: "approval";
      approval: Accessor<PendingApproval>;
      update: (approval: PendingApproval) => void;
    }
  | { key: string; kind: "run"; run: Run }
  | ActivityItemRow;

type UserRow = Extract<TranscriptRow, { kind: "user" }>;
type GroupRow = Extract<TranscriptRow, { kind: "group" }>;
type ApprovalRow = Extract<TranscriptRow, { kind: "approval" }>;
type RunRow = Extract<TranscriptRow, { kind: "run" }>;

const STREAM_ROW: TranscriptRow = { key: "stream", kind: "stream" };
const PENDING_ROW: TranscriptRow = { key: "pending", kind: "pending" };
const FAILED_STATES = new Set(["AwaitingReconciliation", "Failed", "Aborted"]);

const userRows = new WeakMap<Message, UserRow>();
const blockRows = new WeakMap<Block, TranscriptRow[]>();

export function isFailedRun(run: Run | null): boolean {
  return Boolean(run && FAILED_STATES.has(run.state));
}

export function isRunActive(run: Run | null): boolean {
  return run?.state === "Scheduled" || run?.state === "Running";
}

export function userText(message: Message): string {
  return message.blocks
    .flatMap((block) => (block.type === "text" && block.text.trim() ? [block.text] : []))
    .join("\n\n");
}

function userRow(message: Message): UserRow {
  let row = userRows.get(message);
  if (!row) {
    row = { key: `user:${message.id}`, kind: "user", message };
    userRows.set(message, row);
  }
  return row;
}

function rowsForBlock(
  message: Message,
  block: Block,
  index: number,
  durationMs = 0,
): TranscriptRow[] {
  const cached = blockRows.get(block);
  if (cached) return cached;
  const key = block.type + ":" + message.id + ":" + index;
  const rows: TranscriptRow[] = [];
  switch (block.type) {
    case "text":
      if (block.text.trim()) rows.push({ key, kind: "text", text: block.text, ts: message.ts });
      break;
    case "thinking":
      if (block.thinking.trim())
        rows.push({ key, kind: "thinking", text: block.thinking, durationMs });
      break;
    case "redacted_thinking":
      rows.push({ key, kind: "redacted" });
      break;
    case "image":
      rows.push({ key, kind: "image", assetId: block.asset_id });
      break;
    case "tool_result":
      rows.push({
        key,
        kind: "result",
        toolUseId: block.tool_use_id,
        name: null,
        content: block.content,
        isError: block.is_error,
      });
      break;
    case "tool_use":
      if (block.name === ARTIFACT_TOOL_ID || block.name === "artifact_publish") {
        rows.push({ key, kind: "artifact", toolUseId: block.id, input: block.input });
      } else {
        rows.push({ key, kind: "tool", toolUseId: block.id, name: block.name, input: block.input });
        if (block.name === "ImageGenerate" || block.name === "image_generate")
          rows.push({ key: "generated:" + block.id, kind: "generated", toolUseId: block.id });
      }
      break;
  }
  blockRows.set(block, rows);
  return rows;
}

function isActivityItemRow(row: TranscriptRow): row is ActivityItemRow {
  return row.kind === "thinking" || row.kind === "tool" || row.kind === "result";
}

export function estimateTranscriptRow(row: TranscriptRow): number {
  switch (row.kind) {
    case "user":
      return row.message.blocks.some((block) => block.type === "image") ? 158 : 58;
    case "generated":
    case "image":
      return 220;
    case "artifact":
      return 84;
    case "text":
      return 96;
    case "redacted":
      return 36;
    case "thinking":
    case "tool":
    case "result":
    case "group":
      return 36;
    case "stream":
      return 72;
    case "pending":
      return 30;
    case "approval":
      return 180;
    case "run":
      return 72;
  }
}

export interface ProjectionOptions {
  streamVisible: boolean;
  runActive: boolean;
}

export function createTranscriptProjection() {
  const groupCache = new Map<
    string,
    { row: GroupRow; update: (items: ActivityItemRow[]) => void }
  >();
  const approvalRows = new Map<string, ApprovalRow>();
  const runRows = new Map<string, { row: RunRow; update: (run: Run) => void }>();

  function runRow(run: Run): RunRow {
    let cached = runRows.get(run.id);
    if (!cached) {
      const [value, update] = createSignal(run);
      cached = {
        row: {
          key: `run:${run.id}`,
          kind: "run",
          get run() {
            return value();
          },
        },
        update,
      };
      runRows.set(run.id, cached);
    } else {
      const update = cached.update;
      untrack(() => update(run));
    }
    return cached.row;
  }

  function approvalRow(approval: PendingApproval): ApprovalRow {
    const existing = approvalRows.get(approval.id);
    if (existing) {
      existing.update(approval);
      return existing;
    }
    const [value, setValue] = createSignal(approval);
    const row: ApprovalRow = {
      key: `approval:${approval.id}`,
      kind: "approval",
      approval: value,
      update: (next) => setValue(next),
    };
    approvalRows.set(approval.id, row);
    return row;
  }

  return {
    rows(detail: SessionDetail, options: ProjectionOptions): TranscriptRow[] {
      const messages = detail.session.messages;

      const toolUseIds = new Set<string>();
      const toolResultIds = new Set<string>();
      const activeTurn = detail.session.runs?.find(
        (r) => isRunActive(r) && (!r.threadId || r.threadId === "main"),
      )?.turnId;
      for (const message of messages) {
        for (const block of message.blocks) {
          if (block.type === "tool_use") toolUseIds.add(block.id);
          else if (block.type === "tool_result") toolResultIds.add(block.tool_use_id);
        }
      }
      // A tool call without its result is still executing; its activity group
      // already shows the live mark, so a separate waiting row would duplicate.
      let runningTool = false;
      for (const id of toolUseIds) {
        if (
          !toolResultIds.has(id) &&
          (!activeTurn ||
            messages.some(
              (m) =>
                m.turnId === activeTurn &&
                m.blocks.some((b) => b.type === "tool_use" && b.id === id),
            ))
        ) {
          runningTool = true;
          break;
        }
      }

      const raw: TranscriptRow[] = [];
      const notices = (detail.session.runs ?? []).filter(
        (run) =>
          (!run.threadId || run.threadId === "main") &&
          (isFailedRun(run) || (isRunActive(run) && Boolean(run.retryError))),
      );
      const lastMessage = new Map<string, Message>();
      for (const message of messages) {
        if (message.turnId && (!message.threadId || message.threadId === "main"))
          lastMessage.set(message.turnId, message);
      }
      const noticesAt = new Map<Message, Run[]>();
      const unmatched: Run[] = [];
      for (const run of notices) {
        const anchor = lastMessage.get(run.turnId);
        if (anchor) noticesAt.set(anchor, [...(noticesAt.get(anchor) ?? []), run]);
        else unmatched.push(run);
      }
      const appendNotices = (message: Message) => {
        for (const run of noticesAt.get(message) ?? []) raw.push(runRow(run));
      };
      let previousTs: number | null = null;
      for (const message of messages) {
        const messageTs = Date.parse(message.ts);
        const delta =
          previousTs !== null && Number.isFinite(messageTs)
            ? Math.max(0, messageTs - previousTs)
            : 0;
        if (Number.isFinite(messageTs)) previousTs = messageTs;

        if (
          message.role === "user" &&
          !message.agentId &&
          !message.toAgentId &&
          (!message.threadId || message.threadId === "main") &&
          (!message.kind || message.kind === "user") &&
          !message.blocks.some((block) => block.type === "tool_result")
        ) {
          if (
            userText(message) ||
            message.blocks.some((block) => block.type === "image" || block.type === "media")
          )
            raw.push(userRow(message));
          for (const [index, block] of message.blocks.entries()) {
            if (block.type === "tool_result" && !toolUseIds.has(block.tool_use_id)) {
              raw.push(...rowsForBlock(message, block, index));
            }
          }
          appendNotices(message);
          continue;
        }

        let durationAssigned = false;
        for (const [index, block] of message.blocks.entries()) {
          if (block.type === "tool_result" && toolUseIds.has(block.tool_use_id)) continue;
          raw.push(...rowsForBlock(message, block, index, durationAssigned ? 0 : delta));
          if (block.type === "thinking") durationAssigned = true;
        }
        appendNotices(message);
      }
      for (const run of unmatched) raw.push(runRow(run));
      const liveRuns = new Set(notices.map((run) => run.id));
      for (const id of runRows.keys()) {
        if (!liveRuns.has(id)) runRows.delete(id);
      }

      // Keep the group and its keyed items stable while results arrive or
      // new calls append; replacing a row remounts every disclosure inside it.
      const compressed: TranscriptRow[] = [];
      const usedGroups = new Set<string>();
      let i = 0;
      while (i < raw.length) {
        const row = raw[i];
        if (!isActivityItemRow(row)) {
          compressed.push(row);
          i += 1;
          continue;
        }
        let end = i + 1;
        while (end < raw.length && isActivityItemRow(raw[end])) end += 1;
        const items = raw.slice(i, end) as ActivityItemRow[];
        const signature = items[0].key;
        usedGroups.add(signature);
        let group = groupCache.get(signature);
        if (!group) {
          const [state, setState] = createStore({ items });
          group = {
            row: {
              key: `group:${signature}`,
              kind: "group",
              get items() {
                return state.items;
              },
            },
            update: (next) => setState("items", reconcile(next, { key: "key" })),
          };
          groupCache.set(signature, group);
        } else {
          const update = group.update;
          untrack(() => update(items));
        }
        compressed.push(group.row);
        i = end;
      }

      for (const signature of groupCache.keys()) {
        if (!usedGroups.has(signature)) groupCache.delete(signature);
      }

      if (options.streamVisible) compressed.push(STREAM_ROW);

      const liveApprovals = new Set<string>();
      for (const approval of detail.pendingApprovals) {
        liveApprovals.add(approval.id);
        compressed.push(approvalRow(approval));
      }
      for (const id of approvalRows.keys()) {
        if (!liveApprovals.has(id)) approvalRows.delete(id);
      }

      // Waiting for the model: the run is live, no text is streaming, no tool
      // is executing and no approval is blocking it.
      if (
        options.runActive &&
        !options.streamVisible &&
        !runningTool &&
        !notices.some(isRunActive) &&
        liveApprovals.size === 0
      )
        compressed.push(PENDING_ROW);

      return compressed;
    },
  };
}
