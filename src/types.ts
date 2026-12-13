import type {
  ContentBlock,
  MessageView,
  PendingApprovalView as GeneratedPendingApprovalView,
  RunView,
  ThinkingEffort,
} from "./generated";

export type {
  ArtifactKind,
  ArtifactPreview,
  ArtifactSummary,
  Bootstrap,
  ContextUsageView,
  ForgetReport,
  ImageAsset,
  MemoryAddOutcome,
  MemoryHit,
  MemoryRecord,
  MemoryScope,
  MemoryState,
  MemoryStats,
  ModelStatus,
  ModelStreamEvent,
  ProviderView,
  SendResult,
  SessionDetail,
  SessionSummary,
  SessionView,
  UiPreferences,
} from "./generated";

export type Platform = "windows" | "macos" | "linux" | "android" | "ios";

export type ThinkingLevel = ThinkingEffort;

export const THINKING_LEVELS: ThinkingLevel[] = ["off", "low", "medium", "high", "xhigh", "max"];

export function isThinkingLevel(value: unknown): value is ThinkingLevel {
  return (
    value === "off" ||
    value === "low" ||
    value === "medium" ||
    value === "high" ||
    value === "xhigh" ||
    value === "max"
  );
}

export type ModelSelection = {
  providerId: string;
  modelId: string;
  thinking: ThinkingLevel;
};

export type Block = ContentBlock;
export type Message = MessageView;
export type Run = RunView;
export type PendingApproval = GeneratedPendingApprovalView;
