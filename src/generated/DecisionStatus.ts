export type DecisionStatus = { configured: boolean, enabled: boolean, ready: boolean,

providerId: string | null,

providerName: string,

endpoint: string, model: string, timeoutMs: number, triageEnabled: boolean, triageThreshold: number, triageTools: Array<string>, compactionEnabled: boolean, compactionThreshold: number, compactionMinChars: number, egressGranted: boolean, reason: string | null, };
