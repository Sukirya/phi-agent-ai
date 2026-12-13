import type { DecisionAnswer } from "./DecisionAnswer";

export type DecisionResponse = { callId: string, answers: { [key in string]: DecisionAnswer }, inputTokens: number, outputTokens: number, };
