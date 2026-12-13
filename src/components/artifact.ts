import { t } from "../i18n";
import type { ArtifactKind, ArtifactSummary } from "../types";

export type ToolResultInfo = {
  content: string;
  isError: boolean;
};

export const ARTIFACT_TOOL_ID = "ArtifactPublish";

export type ArtifactResultState =
  | { status: "pending" }
  | { status: "ready"; summary: ArtifactSummary }
  | { status: "error"; message: string };

const KINDS: readonly ArtifactKind[] = ["text", "markdown", "html", "other"];

export function parseArtifactSummary(content: string): ArtifactSummary | null {
  let value: unknown;
  try {
    value = JSON.parse(content);
  } catch {
    return null;
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) return null;
  const record = value as Record<string, unknown>;
  const kind = record.kind;
  if (
    typeof record.title !== "string" ||
    typeof record.path !== "string" ||
    typeof record.name !== "string" ||
    typeof record.mime !== "string" ||
    typeof record.bytes !== "number" ||
    typeof kind !== "string" ||
    !KINDS.includes(kind as ArtifactKind)
  ) {
    return null;
  }
  const description = typeof record.description === "string" ? record.description : undefined;
  return {
    title: record.title,
    path: record.path,
    name: record.name,
    mime: record.mime,
    kind: kind as ArtifactKind,
    bytes: record.bytes,
    ...(description ? { description } : {}),
  };
}

export function artifactState(
  result: ToolResultInfo | undefined,
  runActive: boolean,
): ArtifactResultState {
  if (!result) {
    return runActive
      ? { status: "pending" }
      : { status: "error", message: t("common.noResultRecorded") };
  }
  if (result.isError) {
    return {
      status: "error",
      message: result.content.trim() || t("artifact.publishFailed"),
    };
  }
  const summary = parseArtifactSummary(result.content);
  if (!summary) {
    return { status: "error", message: t("artifact.unreadable") };
  }
  return { status: "ready", summary };
}

export function isPreviewable(summary: ArtifactSummary): boolean {
  return summary.kind !== "other";
}

export function artifactKindLabel(kind: ArtifactKind): string {
  switch (kind) {
    case "text":
      return t("artifact.kindText");
    case "markdown":
      return t("artifact.kindMarkdown");
    case "html":
      return t("artifact.kindHtml");
    case "other":
      return t("artifact.kindFile");
  }
}

export function artifactNameFromPath(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

export function formatFileSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes < 0) return "";
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb < 10 ? kb.toFixed(1) : Math.round(kb)} KB`;
  const mb = kb / 1024;
  return `${mb < 10 ? mb.toFixed(1) : Math.round(mb)} MB`;
}
