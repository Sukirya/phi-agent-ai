import type { AgentView } from "./AgentView";
import type { ContextUsageView } from "./ContextUsageView";
import type { MessageView } from "./MessageView";
import type { RunView } from "./RunView";

export type SessionView = { id: string, ownerNodeId: string, title: string, createdAt: string, updatedAt: string, messages: Array<MessageView>, runs: Array<RunView>, agents: Array<AgentView>,

contextUsage?: ContextUsageView | null, };
