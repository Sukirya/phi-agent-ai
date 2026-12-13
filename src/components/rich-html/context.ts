import type { UiValues } from "../uiExpression";

export type RenderContext = {
  onOpenUrl?: (url: string) => void;
  onSend?: (text: string) => void;
  /** Plugin-supplied declarative renderer options. */
  chartClass: string;
  richAttribute: string;
  state: UiValues;
  locals: UiValues;
  assign: (name: string, value: unknown) => void;
  depth: number;
  budget: { nodes: number };
};
