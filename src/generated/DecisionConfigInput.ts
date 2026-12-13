export type DecisionConfigInput = { enabled: boolean,

providerId: string | null, model: string, timeoutMs: number, triageEnabled: boolean, triageThreshold: number, triageTools: Array<string>, compactionEnabled: boolean, compactionThreshold: number, compactionMinChars: number, egressGranted: boolean, };
