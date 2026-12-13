import type { AdmissionRejection } from "./AdmissionRejection";

export type MemoryAddOutcome = { "status": "admitted", recordId: string, redacted: boolean, } | { "status": "duplicate", recordId: string, } | { "status": "rejected", candidateId: string, reason: AdmissionRejection, message: string, };
