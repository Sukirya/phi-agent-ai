import type { AgentRole } from "./AgentRole";
import type { AgentStatus } from "./AgentStatus";
import type { WorkMode } from "./WorkMode";


export type AgentView = { id: string, sessionId: string, turnId: string, role: AgentRole, parentAgentId: string | null, rootAgentId: string, model: string, thinking: string | null, threadId: string, workMode: WorkMode, status: AgentStatus, reportTo: string | null, spawnedByRunId: string, reportMessageId: string | null, steps: number, inputTokens: number, outputTokens: number, createdAt: string, updatedAt: string, };
