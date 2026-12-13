import { Button, IconButton, Spinner, toast } from "@rya-ui/solid";
import { Match, Show, Switch, createMemo, createResource, onCleanup } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { readArtifact } from "../../bridge";
import { artifactKindLabel, formatFileSize } from "../../components/artifact";
import { IconChevronLeft, IconCopy, IconFolderOpen, IconX } from "../../components/Icons";
import { Markdown } from "../../components/Markdown";
import { buildSandboxDocument, sanitizeRichHtml } from "../../components/RichSandbox";
import { useChat } from "../../core/chat/ChatProvider";
import { errorText } from "../../errors";
import { t } from "../../i18n";
import type { ArtifactSummary } from "../../types";

const MAX_ARTIFACT_HTML_CHARS = 4_000_000;

function ArtifactHtml(props: {
  html: string;
  title: string;
  onOpenUrl?: (url: string) => void;
  onEscape: () => void;
}) {
  const source = createMemo(() =>
    buildSandboxDocument(sanitizeRichHtml(props.html, MAX_ARTIFACT_HTML_CHARS), props.title),
  );
  let frame: HTMLIFrameElement | undefined;
  let frameDocument: Document | null = null;

  function onClick(event: MouseEvent) {
    const target = event.target as Element | null;
    const anchor = target?.closest?.("a");
    if (!anchor) return;
    const href = anchor.getAttribute("href") ?? "";
    event.preventDefault();
    if (/^(https?:\/\/|mailto:)/i.test(href)) props.onOpenUrl?.(href);
  }

  function onKeyDown(event: KeyboardEvent) {
    if (event.key === "Escape") {
      event.preventDefault();
      props.onEscape();
    }
  }

  function detach() {
    frameDocument?.removeEventListener("click", onClick, true);
    frameDocument?.removeEventListener("keydown", onKeyDown, true);
    frameDocument = null;
  }

  function attach() {
    detach();
    frameDocument = frame?.contentDocument ?? null;
    frameDocument?.addEventListener("click", onClick, true);
    frameDocument?.addEventListener("keydown", onKeyDown, true);
  }

  onCleanup(detach);

  return (
    <iframe
      ref={(element) => {
        frame = element;
      }}
      class="artifact-html"
      sandbox="allow-same-origin"
      referrerpolicy="no-referrer"
      title={props.title}
      srcdoc={source()}
      onLoad={attach}
    />
  );
}

export function ArtifactView(props: { artifact: ArtifactSummary }) {
  const chat = useChat();
  const [preview, { refetch }] = createResource(() => props.artifact.path, readArtifact);

  async function copyContent() {
    const data = preview();
    if (!data) return;
    try {
      await navigator.clipboard.writeText(data.content);
      toast(t("artifact.copied"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  return (
    <section class="artifact-view" aria-label={t("artifact.viewer")}>
      <header class="artifact-bar">
        <Show when={env.frame() === "stack"}>
          <button
            type="button"
            class="stack-back-btn"
            data-stack-back=""
            onClick={() => nav.back()}
          >
            <IconChevronLeft />
            <span>{t("common.chat")}</span>
          </button>
        </Show>

        <div class="artifact-bar-copy">
          <h2 class="artifact-bar-title" title={props.artifact.title}>
            {props.artifact.title}
          </h2>
          <span class="artifact-bar-meta mono" title={props.artifact.path}>
            {props.artifact.name} · {artifactKindLabel(props.artifact.kind)} ·{" "}
            {formatFileSize(props.artifact.bytes)}
          </span>
        </div>

        <div class="artifact-bar-actions">
          <Show when={!preview.error && preview()}>
            <IconButton
              label={t("common.copyContent")}
              icon={<IconCopy />}
              size="sm"
              onClick={() => void copyContent()}
            />
          </Show>
          <Show when={env.capabilities().revealInFolder}>
            <IconButton
              label={t("artifact.revealInFolder")}
              icon={<IconFolderOpen />}
              size="sm"
              onClick={() => void chat.revealArtifact(props.artifact.path)}
            />
          </Show>
          <Show when={env.frame() === "split"}>
            <IconButton
              label={t("artifact.close")}
              icon={<IconX />}
              size="sm"
              onClick={() => nav.closeArtifact()}
            />
          </Show>
        </div>
      </header>

      <div class="artifact-body">
        <Switch>
          <Match when={preview.loading}>
            <div class="artifact-status" role="status">
              <Spinner />
              <span>{t("common.loading")}</span>
            </div>
          </Match>
          <Match when={preview.error}>
            <div class="artifact-error-banner" role="alert">
              {errorText(preview.error)}
              <Button onClick={() => void refetch()}>{t("common.retry")}</Button>
            </div>
          </Match>
          <Match when={!preview.error && preview()}>
            {(value) => (
              <>
                <Show when={value().truncated}>
                  <div class="artifact-truncated" role="status">
                    <span>{t("artifact.truncated")}</span>
                    <Show when={env.capabilities().revealInFolder}>
                      <Button
                        size="sm"
                        variant="secondary"
                        onClick={() => void chat.revealArtifact(props.artifact.path)}
                      >
                        {t("common.openFolder")}
                      </Button>
                    </Show>
                  </div>
                </Show>

                <Switch>
                  <Match when={value().kind === "markdown"}>
                    <Markdown text={value().content} onOpenUrl={chat.openUrl} />
                  </Match>
                  <Match when={value().kind === "text"}>
                    <pre class="artifact-text mono">{value().content}</pre>
                  </Match>
                  <Match when={value().kind === "html"}>
                    <ArtifactHtml
                      html={value().content}
                      title={props.artifact.title}
                      onOpenUrl={chat.openUrl}
                      onEscape={() => nav.back()}
                    />
                  </Match>
                </Switch>
              </>
            )}
          </Match>
        </Switch>
      </div>
    </section>
  );
}
