import type { JsonValue } from "./serde_json/JsonValue";

export type PendingApprovalView = { id: string, sessionId: string, runId: string, invocationId: string, toolId: string, argsPreview: JsonValue, actionDigest: string,

risk: string,

riskLevel: string, requestedAt: string, expiresAt: string, };
