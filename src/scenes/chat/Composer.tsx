import { IconButton, createOverlay } from "@rya-ui/solid";
import { For, Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { env } from "../../app/env";
import { prefs } from "../../app/prefs";
import {
  IconArrowUp,
  IconChevronDown,
  IconFile,
  IconPlus,
  IconSquare,
  IconX,
} from "../../components/Icons";
import { MessageImage } from "../../components/MessageImage";
import { useChat } from "../../core/chat/ChatProvider";
import { isSendKey } from "../../core/settings/preferences";
import { t } from "../../i18n";
import { AttachmentMenu } from "./AttachmentMenu";
import { CameraCrop } from "./CameraCrop";
import { ContextMeter } from "./ContextMeter";
import { ModelMenu, effortLabel, normalizePickerEffort } from "./ModelMenu";

const fieldSizingSupported =
  typeof CSS !== "undefined" &&
  typeof CSS.supports === "function" &&
  CSS.supports("field-sizing: content");

export function Composer() {
  const chat = useChat();
  let textarea!: HTMLTextAreaElement;
  let filePicker!: HTMLInputElement;
  let photoPicker!: HTMLInputElement;
  let cameraPicker!: HTMLInputElement;
  const modelMenu = createOverlay();
  const [capture, setCapture] = createSignal<File>();
  createEffect(() => {
    chat.currentId();
    setCapture(undefined);
  });
  const [attachmentsOpen, setAttachmentsOpen] = createSignal(false);

  let wrap!: HTMLDivElement;
  onMount(() => {
    const outside = (event: PointerEvent) => {
      if (!event.isPrimary || event.button !== 0 || event.composedPath().includes(wrap)) return;
      if (document.activeElement === textarea) textarea.blur();
      setAttachmentsOpen(false);
    };
    document.addEventListener("pointerdown", outside, true);
    onCleanup(() => document.removeEventListener("pointerdown", outside, true));
  });

  const receiveFiles = (event: Event & { currentTarget: HTMLInputElement }) => {
    const files = Array.from(event.currentTarget.files ?? []);
    event.currentTarget.value = "";
    setAttachmentsOpen(false);
    void chat.attachFiles(files);
  };

  createEffect(() => {
    void chat.input();
    if (fieldSizingSupported || !textarea) return;
    textarea.style.height = "auto";
    textarea.style.height = `${Math.min(textarea.scrollHeight, 196)}px`;
  });

  const hasPayload = () =>
    chat.input().trim().length > 0 || chat.attachments().length > 0 || chat.files().length > 0;
  const canSend = () => hasPayload() && !chat.composerDisabled() && !chat.attaching();

  const selectedModelLabel = () => {
    const pick = chat.selection();
    if (!pick) return t("composer.noModel");
    const provider = chat.boot()?.providers.find((p) => p.id === pick.providerId);
    const spec = provider?.models.find((m) => m.id === pick.modelId);
    return spec?.name && spec.name !== spec.id ? spec.name : pick.modelId;
  };

  function onKeyDown(event: KeyboardEvent) {
    if (event.isComposing) return;
    // Touch keyboards never send on Enter; the Send button is the explicit action.
    if (env.input() === "touch") return;
    if (isSendKey(event, prefs().sendKey)) {
      event.preventDefault();
      if (canSend()) chat.send();
    }
  }

  return (
    <div ref={wrap} class="composer-wrap">
      <div class="composer">
        <For each={chat.attachments().filter((asset) => !asset.mime.startsWith("image/"))}>
          {(asset) => (
            <div class="composer-file">
              <IconFile />
              <span>{asset.promptPreview}</span>
              <IconButton
                size="sm"
                label={t("composer.removeFile")}
                icon={<IconX />}
                onClick={() => chat.removeAttachment(asset.assetId)}
              />
            </div>
          )}
        </For>
        <Show when={chat.attachments().some((asset) => asset.mime.startsWith("image/"))}>
          <div class="composer-attachments" aria-label={t("composer.attachedImages")}>
            <For each={chat.attachments().filter((asset) => asset.mime.startsWith("image/"))}>
              {(asset) => (
                <div class="attach-thumb">
                  <MessageImage
                    assetId={asset.assetId}
                    alt={t("image.attached")}
                    variant="thumbnail"
                  />
                  <button
                    type="button"
                    class="attach-thumb-remove"
                    aria-label={t("composer.removeImage")}
                    title={t("composer.removeImage")}
                    onClick={() => chat.removeAttachment(asset.assetId)}
                  >
                    <IconX />
                  </button>
                </div>
              )}
            </For>
          </div>
        </Show>

        <For each={chat.files()}>
          {(file) => (
            <div class="composer-file">
              <IconFile />
              <span>{file.name}</span>
              <IconButton
                size="sm"
                label={t("composer.removeFile")}
                icon={<IconX />}
                onClick={() => chat.removeFile(file.path)}
              />
            </div>
          )}
        </For>
        <textarea
          ref={textarea}
          onFocus={() => setAttachmentsOpen(false)}
          class="composer-input"
          rows={1}
          value={chat.input()}
          placeholder={t("composer.placeholder")}
          aria-label={t("composer.messageLabel")}
          onInput={(event) => chat.setInput(event.currentTarget.value)}
          onKeyDown={onKeyDown}
        />

        <div class="composer-bar">
          <div class="composer-left">
            <IconButton
              label={chat.attaching() ? t("composer.uploading") : t("composer.attachImages")}
              icon={attachmentsOpen() ? <IconX /> : <IconPlus />}
              size="sm"
              loading={chat.attaching()}
              disabled={chat.isRunning() || !chat.modeOk() || chat.attaching()}
              onPointerDown={(event) => event.preventDefault()}
              onClick={() => {
                textarea.blur();
                setAttachmentsOpen((value) => !value);
              }}
            />

            <button
              type="button"
              class="model-trigger"
              disabled={chat.isRunning()}
              aria-label={t("composer.chooseModel")}
              title={chat.isRunning() ? t("composer.modelLocked") : t("composer.chooseModel")}
              {...modelMenu.trigger}
            >
              <span class="model-trigger-name">{selectedModelLabel()}</span>
              <Show when={chat.selection()}>
                <span class="model-trigger-sep" aria-hidden="true">
                  ·
                </span>
                <span class="model-trigger-effort">
                  {effortLabel(normalizePickerEffort(chat.selection()?.thinking))}
                </span>
              </Show>
              <IconChevronDown />
            </button>
            <ModelMenu overlay={modelMenu} />
          </div>

          <div class="composer-right">
            <ContextMeter />

            <button
              type="button"
              class="send-btn"
              data-state={chat.isRunning() ? "stop" : canSend() ? "ready" : "idle"}
              disabled={!chat.isRunning() && !canSend()}
              aria-label={chat.isRunning() ? t("composer.stop") : t("composer.send")}
              title={
                chat.isRunning()
                  ? t("composer.stop")
                  : canSend()
                    ? t("composer.send")
                    : chat.composerDisabledHint()
              }
              onClick={() => {
                if (chat.isRunning()) chat.stopCurrentRun();
                else if (canSend()) chat.send();
              }}
            >
              <span class="send-icon send-icon-arrow" aria-hidden="true">
                <IconArrowUp />
              </span>
              <span class="send-icon send-icon-stop" aria-hidden="true">
                <IconSquare />
              </span>
            </button>
          </div>
        </div>
      </div>
      <input
        ref={filePicker}
        type="file"
        multiple
        hidden
        aria-label={t("composer.files")}
        onChange={receiveFiles}
      />
      <input
        ref={photoPicker}
        type="file"
        multiple
        accept="image/*"
        hidden
        aria-label={t("composer.photos")}
        onChange={receiveFiles}
      />
      <input
        ref={cameraPicker}
        type="file"
        accept="image/*"
        capture="environment"
        hidden
        aria-label={t("composer.camera")}
        onChange={(event) => {
          setCapture(event.currentTarget.files?.[0]);
          event.currentTarget.value = "";
          setAttachmentsOpen(false);
        }}
      />
      <Show when={capture()} keyed>
        {(file) => (
          <CameraCrop
            file={file}
            close={() => setCapture(undefined)}
            confirm={(photo) => {
              setCapture(undefined);
              void chat.attachFiles([photo]);
            }}
          />
        )}
      </Show>
      <AttachmentMenu
        open={attachmentsOpen()}
        onClose={() => setAttachmentsOpen(false)}
        onPickCamera={() => cameraPicker.click()}
        onPickPhotos={() => photoPicker.click()}
        onPickFiles={() => filePicker.click()}
      />
    </div>
  );
}
