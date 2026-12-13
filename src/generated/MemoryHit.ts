import type { MemoryRecord } from "./MemoryRecord";

export type MemoryHit = { record: MemoryRecord, score: number, matchedTerms: Array<string>, };
