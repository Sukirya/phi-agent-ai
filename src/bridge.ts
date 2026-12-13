// Typed wrappers around the Tauri command/event boundary.
//
// The Rust side is the source of truth. DTOs in `src/types.ts` and
// `src/core/settings/types.ts` re-export the generated bindings; regenerate them
// with `cargo run -p phi-node --bin export-types` after changing a Rust DTO.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ArtifactPreview,
  Bootstrap,
  ForgetReport,
  ImageAsset,
  MemoryAddOutcome,
  MemoryHit,
  MemoryRecord,
  MemoryStats,
  ModelStreamEvent,
  SendResult,
  SessionDetail,
  SessionSummary,
  PluginSummaryView,
  PluginDetailView,
  ConnectorView,
  ConnectorConnectView,
  ConnectorCompleteInput,
  ThinkingLevel,
  UiPreferences,
} from "./types";
import type {
  AuxiliaryRoleInput,
  AuxiliaryRoleView,
  DecisionConfigInput,
  DecisionResponse,
  DecisionStatus,
  ImageConfigInput,
  ImageStatus,
  ModelSpec,
  ProviderInput,
  ProviderTestView,
  ProviderView,
} from "./core/settings/types";

// ─────────────────────────── bootstrap / workspace ──────────────────────────

export function getBootstrap(): Promise<Bootstrap> {
  return invoke<Bootstrap>("get_bootstrap");
}

export function setLanguage(language: string): Promise<string> {
  return invoke<string>("set_language", { language });
}

export function setWorkspace(path: string): Promise<string> {
  return invoke<string>("set_workspace", { path });
}

export function setTheme(theme: string): Promise<UiPreferences> {
  return invoke<UiPreferences>("set_theme", { theme });
}

export function setSendKey(sendKey: string): Promise<UiPreferences> {
  return invoke<UiPreferences>("set_send_key", { sendKey });
}

export function setAndroidBackgroundEnabled(enabled: boolean): Promise<UiPreferences> {
  return invoke<UiPreferences>("set_android_background_enabled", { enabled });
}

export function setApprovalMode(mode: string): Promise<UiPreferences> {
  return invoke<UiPreferences>("set_approval_mode", { mode });
}

// ─────────────────────────── sessions / runs ────────────────────────────────

export function createSession(title: string | null = null): Promise<SessionSummary> {
  return invoke<SessionSummary>("create_session", { title });
}

export function deleteSession(sessionId: string): Promise<boolean> {
  return invoke<boolean>("delete_session", { sessionId });
}

export function renameSession(sessionId: string, title: string): Promise<void> {
  return invoke<void>("rename_session", { sessionId, title });
}

export function getSession(sessionId: string): Promise<SessionDetail> {
  return invoke<SessionDetail>("get_session", { sessionId });
}

export type SendMessageInput = {
  sessionId: string;
  text: string;
  providerId?: string;
  model?: string;
  thinking?: ThinkingLevel;
  attachmentIds?: string[];
  fusion?: boolean;
  /** Skill the user explicitly invoked from the composer. */
  skill?: string;
};

export function sendMessage(input: SendMessageInput): Promise<SendResult> {
  return invoke<SendResult>("send_message", input);
}

/** Upload a local image and bind it to a session (or to no session yet). */
export function addImageAttachment(sessionId: string | null, path: string): Promise<ImageAsset> {
  return invoke<ImageAsset>("add_image_attachment", { sessionId, path });
}

export type FileAttachment = { path: string; name: string };
export function importAttachmentBytes(
  sessionId: string,
  file: File,
): Promise<{ image?: ImageAsset; path?: string; name?: string }> {
  return file.arrayBuffer().then((buffer) =>
    invoke("import_attachment_bytes", {
      sessionId,
      name: file.name,
      bytes: Array.from(new Uint8Array(buffer)),
      image: file.type.startsWith("image/"),
    }),
  );
}

export function exportImageAsset(assetId: string, path: string): Promise<void> {
  return invoke("export_image_asset", { assetId, path });
}

/** A `data:<mime>;base64,...` URL for rendering a stored image asset. */
export function imageAssetDataUrl(assetId: string): Promise<string> {
  return invoke<string>("image_asset_data_url", { assetId });
}

/** Preview content for a published artifact, read from the workspace. */
export function readArtifact(path: string): Promise<ArtifactPreview> {
  return invoke<ArtifactPreview>("read_artifact", { path });
}

/** Absolute path of a published workspace file; the shell reveals it. */
export function artifactAbsolutePath(path: string): Promise<string> {
  return invoke<string>("artifact_absolute_path", { path });
}

export function approve(
  approvalId: string,
  approved: boolean,
  note: string | null = null,
): Promise<void> {
  return invoke<void>("approve", { approvalId, approved, note });
}

export function cancelRun(runId: string): Promise<boolean> {
  return invoke<boolean>("cancel_run", { runId });
}

// ─────────────────────────── providers (settings) ───────────────────────────

/**
 * Independent provider stores: the chat gateway also serves auxiliary roles,
 * while image generation and decisions bind to their own gateways.
 */
export type Gateway = "main" | "image" | "decision";

export function listProviders(gateway: Gateway): Promise<ProviderView[]> {
  return invoke<ProviderView[]>("list_providers", { gateway });
}

export function saveProvider(gateway: Gateway, input: ProviderInput): Promise<ProviderView> {
  return invoke<ProviderView>("save_provider", { input, gateway });
}

export function removeProvider(gateway: Gateway, providerId: string): Promise<boolean> {
  return invoke<boolean>("remove_provider", { providerId, gateway });
}

export function setActiveProvider(gateway: Gateway, providerId: string): Promise<void> {
  return invoke<void>("set_active_provider", { providerId, gateway });
}

export function testProvider(gateway: Gateway, providerId: string): Promise<ProviderTestView> {
  return invoke<ProviderTestView>("test_provider", { providerId, gateway });
}

/** Live model ids from a saved provider, without persisting anything. */
export function previewModels(gateway: Gateway, providerId: string): Promise<string[]> {
  return invoke<string[]>("preview_models", { providerId, gateway });
}

/** Catalogue suggestions for the given model ids. */
export function describeModels(modelIds: string[]): Promise<ModelSpec[]> {
  return invoke<ModelSpec[]>("describe_models", { modelIds });
}

// ─────────────────────────── optional model surfaces ────────────────────────

export function getImageStatus(): Promise<ImageStatus | null> {
  return invoke<ImageStatus | null>("get_image_status");
}

export function configureImage(input: ImageConfigInput): Promise<ImageStatus> {
  return invoke<ImageStatus>("configure_image", { input });
}

export function getDecisionStatus(): Promise<DecisionStatus | null> {
  return invoke<DecisionStatus | null>("get_decision_status");
}

export function configureDecision(input: DecisionConfigInput): Promise<DecisionStatus> {
  return invoke<DecisionStatus>("configure_decision", { input });
}

/** Probe the decision endpoint with a fixed yes/no question. */
export function testDecision(sample: string): Promise<DecisionResponse> {
  return invoke<DecisionResponse>("test_decision", { sample });
}

export function listAuxiliaryRoles(): Promise<AuxiliaryRoleView[]> {
  return invoke<AuxiliaryRoleView[]>("list_auxiliary_roles");
}

export function setAuxiliaryRole(
  role: string,
  input: AuxiliaryRoleInput,
): Promise<AuxiliaryRoleView> {
  return invoke<AuxiliaryRoleView>("set_auxiliary_role", { role, input });
}

export function clearAuxiliaryRole(role: string): Promise<boolean> {
  return invoke<boolean>("clear_auxiliary_role", { role });
}

/** Post-turn auxiliary work: titles and due memory maintenance. */
export function settleAuxiliary(sessionId: string): Promise<void> {
  return invoke<void>("settle_auxiliary", { sessionId });
}

// ─────────────────────────── memory (settings) ──────────────────────────────

export type AddMemoryScope = "user" | "project";

export function listMemories(text: string | null = null): Promise<MemoryRecord[]> {
  return invoke<MemoryRecord[]>("list_memories", { text });
}

export function searchMemories(query: string, limit?: number): Promise<MemoryHit[]> {
  return invoke<MemoryHit[]>("search_memories", { query, limit });
}

export function getMemoryStats(): Promise<MemoryStats> {
  return invoke<MemoryStats>("get_memory_stats");
}

export function addMemory(fact: string, scope: AddMemoryScope): Promise<MemoryAddOutcome> {
  return invoke<MemoryAddOutcome>("add_memory", { fact, scope });
}

export function forgetMemories(ids: string[]): Promise<ForgetReport> {
  return invoke<ForgetReport>("forget_memories", { ids });
}

// ─────────────────────────── events ─────────────────────────────────────────

export const PHI_EVENT = "phi://event";
export const MODEL_STREAM_EVENT = "phi://model-stream";

/** The durable domain event, narrowed to the fields the UI reads. */
export type PhiEventPayload = {
  type?: string;
  runId?: string;
  callId?: string;
  messageId?: string;
  role?: string;
  threadId?: string | null;
  agentId?: string | null;
  /** Session id, copied from the record's aggregate id. */
  sessionId?: string;
};

/** A durable event notification; the shell reacts by pulling a read model. */
export function onPhiEvent(
  handler: (payload: PhiEventPayload | undefined) => void,
): Promise<UnlistenFn> {
  return listen<{ payload?: PhiEventPayload; aggregateId?: string }>(PHI_EVENT, (event) => {
    const payload = event.payload?.payload;
    if (!payload) {
      handler(undefined);
      return;
    }
    handler({ ...payload, sessionId: event.payload?.aggregateId });
  });
}

/** A transient model delta for live rendering; never journaled. */
export function onModelStream(handler: (event: ModelStreamEvent) => void): Promise<UnlistenFn> {
  return listen<ModelStreamEvent>(MODEL_STREAM_EVENT, (event) => {
    handler(event.payload);
  });
}

// ─────────────────────────── plugins ────────────────────────────────────────

export function pluginCatalog(): Promise<PluginSummaryView[]> {
  return invoke<PluginSummaryView[]>("plugin_catalog");
}

export function pluginDetail(pluginId: string): Promise<PluginDetailView | null> {
  return invoke<PluginDetailView | null>("plugin_detail", { pluginId });
}

export function pluginInstall(path: string): Promise<PluginSummaryView> {
  return invoke<PluginSummaryView>("plugin_install", { path });
}

export function pluginUninstall(pluginId: string): Promise<boolean> {
  return invoke<boolean>("plugin_uninstall", { pluginId });
}

export function pluginSetEnabled(pluginId: string, enabled: boolean): Promise<PluginSummaryView> {
  return invoke<PluginSummaryView>("plugin_set_enabled", { pluginId, enabled });
}

export function pluginSetTrusted(pluginId: string, trusted: boolean): Promise<PluginSummaryView> {
  return invoke<PluginSummaryView>("plugin_set_trusted", { pluginId, trusted });
}

export function pluginSetConfig(
  pluginId: string,
  values: Record<string, unknown>,
): Promise<PluginSummaryView> {
  return invoke<PluginSummaryView>("plugin_set_config", { pluginId, values });
}

/** A UTF-8 asset from an installed plugin package (`ui.css`, `ui.html`). */
export function pluginAssetText(pluginId: string, path: string): Promise<string> {
  return invoke<string>("plugin_asset_text", { pluginId, path });
}

// ─────────────────────────── connectors ─────────────────────────────────────

export function connectorList(): Promise<ConnectorView[]> {
  return invoke<ConnectorView[]>("connector_list");
}

export function connectorBegin(
  pluginId: string,
  connectorId: string,
  label: string | null = null,
): Promise<ConnectorConnectView> {
  return invoke<ConnectorConnectView>("connector_begin", {
    pluginId,
    connectorId,
    label,
  });
}

export function connectorComplete(input: ConnectorCompleteInput): Promise<void> {
  return invoke<void>("connector_complete", { input });
}

export function connectorStatus(attemptId: string): Promise<string> {
  return invoke<string>("connector_status", { attemptId });
}

export function connectorDisconnect(pluginId: string, connectionId: string): Promise<boolean> {
  return invoke<boolean>("connector_disconnect", { pluginId, connectionId });
}

export function connectorTest(
  pluginId: string,
  connectorId: string,
  connectionId: string,
): Promise<string | null> {
  return invoke<string | null>("connector_test", { pluginId, connectorId, connectionId });
}
