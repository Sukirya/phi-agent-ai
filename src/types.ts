// Types crossing the Tauri boundary. The DTOs are generated from the Rust
// definitions by `cargo run -p phi-node --bin export-types`; only UI-only
// helpers and narrower chat-facing views live in this file.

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
  PluginSummaryView,
  PluginDetailView,
  PluginUiContribution,
  PluginUiView,
  PluginToolView,
  PluginConfigField,
  MessageRendererManifest,
  MessageActionManifest,
  ComposerActionManifest,
  PanelManifest,
  StatusItemManifest,
  ConnectorView,
  ConnectionView,
  ConnectorConnectView,
  ConnectorCompleteInput,
  SkillSummary,
  SessionDetail,
  SessionSummary,
  SessionView,
  UiPreferences,
} from "./generated";

/** Host platform reported by the node. */
export type Platform = "windows" | "macos" | "linux" | "android" | "ios";

/** Mirrors the Rust `ThinkingEffort` wire values. */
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

/** The model the composer will call and how hard it should think. */
export type ModelSelection = {
  providerId: string;
  modelId: string;
  thinking: ThinkingLevel;
};

export type Block = ContentBlock;
export type Message = MessageView;
export type Run = RunView;
export type PendingApproval = GeneratedPendingApprovalView;
