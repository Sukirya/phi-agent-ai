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
  sidekick?: import("./types").ModelSelection;
};

export function sendMessage(input: SendMessageInput): Promise<SendResult> {
  return invoke<SendResult>("send_message", input);
}

export function activePlugins(): Promise<string[]> {
  return invoke("active_plugins");
}

export function addImageAttachment(sessionId: string | null, path: string): Promise<ImageAsset> {
  return invoke<ImageAsset>("add_image_attachment", { sessionId, path });
}

export type FileAttachment = { path: string; name: string };
export function importAttachmentBytes(
  sessionId: string,
  file: File,
  selection: import("./types").ModelSelection | null,
): Promise<{ image?: ImageAsset; media?: ImageAsset; path?: string; name?: string }> {
  return file.arrayBuffer().then((buffer) =>
    invoke("import_attachment_bytes", {
      sessionId,
      providerId: selection?.providerId,
      model: selection?.modelId,
      media: /\.(mp3|wav|mp4)$/i.test(file.name),
      name: file.name,
      bytes: Array.from(new Uint8Array(buffer)),
      image: file.type.startsWith("image/"),
    }),
  );
}

export function exportImageAsset(assetId: string, path: string): Promise<void> {
  return invoke("export_image_asset", { assetId, path });
}

export function shareImageAsset(assetId: string, shareMime: string): Promise<void> {
  return invoke("export_image_asset", { assetId, path: "", shareMime });
}

export function imageAssetDataUrl(assetId: string): Promise<string> {
  return invoke<string>("image_asset_data_url", { assetId });
}

export function readArtifact(path: string): Promise<ArtifactPreview> {
  return invoke<ArtifactPreview>("read_artifact", { path });
}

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

export function previewModels(gateway: Gateway, providerId: string): Promise<string[]> {
  return invoke<string[]>("preview_models", { providerId, gateway });
}

export function describeModels(modelIds: string[]): Promise<ModelSpec[]> {
  return invoke<ModelSpec[]>("describe_models", { modelIds });
}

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

export function settleAuxiliary(sessionId: string): Promise<void> {
  return invoke<void>("settle_auxiliary", { sessionId });
}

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

export const PHI_EVENT = "phi://event";
export const MODEL_STREAM_EVENT = "phi://model-stream";

export type PhiEventPayload = {
  type?: string;
  runId?: string;
  callId?: string;
  messageId?: string;
  role?: string;
  threadId?: string | null;
  agentId?: string | null;

  sessionId?: string;
};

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

export function onModelStream(handler: (event: ModelStreamEvent) => void): Promise<UnlistenFn> {
  return listen<ModelStreamEvent>(MODEL_STREAM_EVENT, (event) => {
    handler(event.payload);
  });
}
