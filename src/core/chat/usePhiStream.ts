import { createEffect, createSignal, type Accessor } from "solid-js";
import { onModelStream, onPhiEvent } from "../../bridge";
import type { Run } from "../../types";
import type { PendingCall } from "./sessionStream";

const TERMINAL_EVENTS = new Set([
  "RunSucceeded",
  "RunFailed",
  "RunAborted",
  "RunAwaitingReconciliation",
  "RunInterrupted",
]);

export type PhiStreamOptions = {
  currentId: Accessor<string | null>;
  currentRun: Accessor<Run | null>;
  refresh: (includeSession: boolean) => Promise<void>;
  notifyError: (error: unknown) => void;

  onRunSucceeded?: (sessionId: string) => void;
};

export function usePhiStream(options: PhiStreamOptions) {
  const [pendingCalls, setPendingCalls] = createSignal<PendingCall[]>([]);
  const streamText = () =>
    pendingCalls()
      .map((call) => call.text)
      .join("\n\n");
  const [streamRunId, setStreamRunId] = createSignal<string | null>(null);
  const [streamEnded, setStreamEnded] = createSignal(false);
  let refreshTimer: number | undefined;
  let refreshing = false;
  let refreshAgain = false;
  let refreshSession = false;
  let active = true;

  function scheduleRefresh(includeSession = true) {
    if (!active) return;
    refreshSession ||= includeSession;
    if (refreshing) {
      refreshAgain = true;
      return;
    }
    if (refreshTimer !== undefined) return;
    refreshTimer = window.setTimeout(async () => {
      refreshTimer = undefined;
      refreshing = true;
      const includeSession = refreshSession;
      refreshSession = false;
      try {
        await options.refresh(includeSession);
      } catch (error) {
        if (active) options.notifyError(error);
      } finally {
        refreshing = false;
        if (refreshAgain) {
          refreshAgain = false;
          scheduleRefresh(false);
        }
      }
    }, 120);
  }

  function resetStream() {
    setPendingCalls([]);
    setStreamRunId(null);
    setStreamEnded(false);
  }

  createEffect(() => {
    if (streamEnded() && pendingCalls().length === 0) resetStream();
  });

  function start() {
    let unlistenEvent: (() => void) | undefined;
    let unlistenStream: (() => void) | undefined;

    void onPhiEvent((payload) => {
      if (!active) return;
      const type = payload?.type;
      const here = payload?.sessionId === options.currentId();
      if (type === "RunScheduled" && here && payload?.threadId === "main") {
        resetStream();
        setStreamRunId(payload.runId ?? null);
      }
      if (type === "ModelCallReturned") {
        setPendingCalls((calls) =>
          calls
            .filter((call) => !call.failed || call.messageId || call.runId !== payload?.runId)
            .map((call) => (call.callId === payload?.callId ? { ...call, completed: true } : call)),
        );
      }
      if (
        type === "MessageAppended" &&
        here &&
        payload?.role === "assistant" &&
        payload.threadId === "main"
      ) {
        setPendingCalls((calls) => {
          const index = calls.findIndex((call) => call.completed && !call.messageId);
          return calls.map((call, i) =>
            i === index ? { ...call, messageId: payload.messageId } : call,
          );
        });
      }
      if (type === "ModelCallFailed" && payload?.callId) {
        setPendingCalls((calls) =>
          calls.map((call) =>
            call.callId === payload.callId ? { ...call, completed: true, failed: true } : call,
          ),
        );
      }
      if (type === "RunSucceeded" && payload?.sessionId) {
        options.onRunSucceeded?.(payload.sessionId);
      }
      if (
        here &&
        type &&
        TERMINAL_EVENTS.has(type) &&
        payload.runId === (streamRunId() ?? options.currentRun()?.id)
      ) {
        setStreamEnded(true);
      }
      if (type !== "ModelCallStarted" && type !== "ModelCallReturned") scheduleRefresh(here);
    })
      .then((fn) => {
        if (active) unlistenEvent = fn;
        else fn();
      })
      .catch((error) => {
        if (active) options.notifyError(error);
      });

    void onModelStream((payload) => {
      if (!active) return;
      if (payload.kind === "text") {
        const text = payload.text ?? "";
        if (!text) return;
        const runId = streamRunId() ?? options.currentRun()?.id;
        if (payload.runId !== runId) return;
        setStreamRunId(payload.runId);
        const callId = payload.callId;
        setPendingCalls((calls) => {
          const index = calls.findIndex((call) => call.callId === callId);
          if (index === -1) {
            return [
              ...calls.filter((call) => !call.failed || call.messageId),
              { callId, runId: payload.runId, text },
            ];
          }
          return calls.map((call, i) => (i === index ? { ...call, text: call.text + text } : call));
        });
      }
    })
      .then((fn) => {
        if (active) unlistenStream = fn;
        else fn();
      })
      .catch((error) => {
        if (active) options.notifyError(error);
      });

    return () => {
      active = false;
      refreshAgain = false;
      if (refreshTimer) window.clearTimeout(refreshTimer);
      unlistenEvent?.();
      unlistenStream?.();
    };
  }

  return {
    setPendingCalls,
    streamText,
    setStreamRunId,
    streamEnded,
    resetStream,
    scheduleRefresh,
    start,
  };
}
