import type { MemoryScope } from "./MemoryScope";
import type { MemoryState } from "./MemoryState";
import type { SourceTrust } from "./SourceTrust";


export type MemoryRecord = { id: string, fact: string, scope: MemoryScope,

userId: string, projectId: string | null, agentId: string | null, runId: string | null, sourceTrust: SourceTrust, confidence: number,

validFrom: string | null,

validTo: string | null,

recordedAt: string,

invalidatedAt: string | null, supersededBy: string | null,

reason: string | null, state: MemoryState, episodeId: string | null,

redacted: boolean, };
