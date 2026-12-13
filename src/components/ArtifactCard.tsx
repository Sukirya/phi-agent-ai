import { Spinner } from "@rya-ui/solid";
import { Show, createMemo } from "solid-js";
import { t } from "../i18n";
import type { ArtifactSummary } from "../types";
import {
  artifactKindLabel,
  artifactNameFromPath,
  artifactState,
  formatFileSize,
  isPreviewable,
  type ToolResultInfo,
} from "./artifact";
import { IconAlert, IconChevronRight, IconFile, IconFileText, IconFolderOpen } from "./Icons";

type ArtifactRow = { toolUseId: string; input: unknown };

function inputPath(input: unknown): string {
  if (!input || typeof input !== "object") return "";
  const path = (input as Record<string, unknown>).path;
  return typeof path === "string" ? path.trim() : "";
}

export function ArtifactCard(props: {
  row: ArtifactRow;
  result: () => ToolResultInfo | undefined;
  runActive: () => boolean;
  isOpen?: boolean;
  onOpen?: (summary: ArtifactSummary) => void;
  onReveal?: (path: string) => void;
}) {
  const state = createMemo(() => artifactState(props.result(), props.runActive()));
  const summary = createMemo(() => {
    const value = state();
    return value.status === "ready" ? value.summary : null;
  });
  const pendingName = () => {
    const path = inputPath(props.row.input);
    return path ? artifactNameFromPath(path) : t("artifact.label");
  };
  const previewable = () => {
    const value = summary();
    return value ? isPreviewable(value) : false;
  };
  const title = () => {
    const value = summary();
    if (value) return value.title;
    if (state().status === "error") return t("artifact.publishFailed");
    return pendingName();
  };
  const meta = () => {
    const value = summary();
    if (value) {
      return `${artifactKindLabel(value.kind)} · ${formatFileSize(value.bytes)}`;
    }
    if (state().status === "pending") return t("artifact.publishing");
    const path = inputPath(props.row.input);
    return path || t("artifact.label");
  };
  const errorMessage = () => {
    const value = state();
    return value.status === "error" ? value.message : "";
  };

  function act() {
    const value = summary();
    if (!value) return;
    if (isPreviewable(value)) props.onOpen?.(value);
    else props.onReveal?.(value.path);
  }

  return (
    <Show
      when={summary()}
      fallback={
        <div
          class="artifact-card artifact-card--static"
          data-error={state().status === "error" || undefined}
          role="group"
          aria-label={t("artifact.label")}
        >
          <span class="artifact-tile" aria-hidden="true">
            <Show when={state().status === "pending"} fallback={<IconAlert />}>
              <Spinner />
            </Show>
          </span>
          <span class="artifact-copy">
            <span class="artifact-title" title={title()}>
              {title()}
            </span>
            <span class="artifact-meta" title={meta()}>
              {meta()}
            </span>
            <Show when={state().status === "error"}>
              <span class="artifact-error">{errorMessage()}</span>
            </Show>
          </span>
        </div>
      }
    >
      {(item) => (
        <button
          type="button"
          class="artifact-card"
          data-open={props.isOpen || undefined}
          onClick={act}
        >
          <span class="artifact-tile" aria-hidden="true">
            <Show when={previewable()} fallback={<IconFile />}>
              <IconFileText />
            </Show>
          </span>
          <span class="artifact-copy">
            <span class="artifact-title" title={item().title}>
              {item().title}
            </span>
            <span class="artifact-meta" title={item().path}>
              {meta()}
            </span>
            <Show when={item().description}>
              <span class="artifact-desc">{item().description}</span>
            </Show>
          </span>
          <span class="artifact-open">
            <Show when={previewable()} fallback={<IconFolderOpen />}>
              <span>{t("common.open")}</span>
              <IconChevronRight />
            </Show>
            <Show when={!previewable()}>
              <span>{t("common.openFolder")}</span>
            </Show>
          </span>
        </button>
      )}
    </Show>
  );
}
