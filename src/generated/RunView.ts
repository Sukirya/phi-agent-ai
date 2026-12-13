import type { RunState } from "./RunState";

export type RunView = { id: string, turnId: string, state: RunState, steps: number, inputTokens: number, outputTokens: number, cacheReadTokens: number, cacheWriteTokens: number, pendingApprovalId: string | null, retryAt?: string | null, retryAttempt?: number | null, retryError?: string | null, error: string | null, stopConfirmation: string | null, startedAt: string | null, updatedAt: string, agentId?: string | null, threadId?: string | null, parentRunId?: string | null, };
