import type { SessionDetail } from "../../types";

export type PendingCall = {
  callId: string;
  runId: string;
  text: string;
  completed?: boolean;
  failed?: boolean;
  messageId?: string;
};

export function prunePendingCalls(
  calls: PendingCall[],
  detail: SessionDetail | null,
): PendingCall[] {
  const messages = new Set(detail?.session.messages.map((message) => message.id));
  return calls.filter((call) => !call.messageId || !messages.has(call.messageId));
}

export function reuseMessages(prev: SessionDetail | null, next: SessionDetail): SessionDetail {
  if (!prev || prev.session.id !== next.session.id) return next;
  const byId = new Map(prev.session.messages.map((message) => [message.id, message]));
  const messages = next.session.messages.map((message) => byId.get(message.id) ?? message);
  return messages.every((message, index) => message === next.session.messages[index])
    ? next
    : { ...next, session: { ...next.session, messages } };
}
