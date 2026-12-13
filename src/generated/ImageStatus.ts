export type ImageStatus = { configured: boolean, enabled: boolean, ready: boolean,

providerId: string | null,

providerName: string, model: string, size: string | null, quality: string | null, format: string, maxPerTurn: number, maxBytes: number, egressGranted: boolean,

reason: string | null, };
