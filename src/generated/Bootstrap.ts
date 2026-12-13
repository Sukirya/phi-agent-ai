import type { ModelStatus } from "./ModelStatus";
import type { ProviderView } from "./ProviderView";
import type { SessionSummary } from "./SessionSummary";
import type { UiPreferences } from "./UiPreferences";

export type Bootstrap = { nodeId: string, mode: string, modeReason: string, model: ModelStatus, workspace: string | null, sessions: Array<SessionSummary>, lastSessionId: string | null, providers: Array<ProviderView>, activeProviderId: string | null, language: string, preferences: UiPreferences,

dataDir: string,

version: string,

platform: string, };
