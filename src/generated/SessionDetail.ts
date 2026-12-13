import type { PendingApprovalView } from "./PendingApprovalView";
import type { SessionView } from "./SessionView";

export type SessionDetail = { session: SessionView, pendingApprovals: Array<PendingApprovalView>, };
