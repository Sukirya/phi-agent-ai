import type { RunState } from "./RunState";

export type SessionSummary = { id: string, title: string, createdAt: string, updatedAt: string, messageCount: number, lastRunState: RunState | null, };
