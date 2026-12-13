export type ModelSpec = { id: string, name: string, description: string, tags: Array<string>, contextWindow?: number | null, maxOutputTokens?: number | null,

scale: number, temperature?: number | null, enabled: boolean,

source: string, };
