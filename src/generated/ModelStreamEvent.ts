import type { StreamKind } from "./StreamKind";

export type ModelStreamEvent = { runId: string, callId: string,

index: number, kind: StreamKind, text?: string, toolUseId?: string | null, toolName?: string | null, };
