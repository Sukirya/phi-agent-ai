// Chat composer: auto-growing textarea, image attachment thumbnails, adaptive
// model & effort trigger, context meter, and cross-fading send/stop button.

import { Button, IconButton, createOverlay } from "@rya-ui/solid";
import {
  For,
  Show,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  onMount,
  on,
} from "solid-js";
import { nav } from "../../app/nav";
import { keyboardVisible } from "../../app/viewport";
import { Camera, File, Image } from "lucide-solid";
import { env } from "../../app/env";
import { prefs } from "../../app/prefs";
import { IconArrowUp, IconChevronDown, IconPlus, IconSquare, IconX } from "../../components/Icons";
import { MessageImage } from "../../components/MessageImage";
import { useChat } from "../../core/chat/ChatProvider";
import { isSendKey } from "../../core/settings/preferences";
import { t } from "../../i18n";
import { ContextMeter } from "./ContextMeter";
import { platform, type RecentPhoto } from "../../platform";
import { ModelMenu, effortLabel, normalizePickerEffort } from "./ModelMenu";
import { ComposerActions } from "../../plugins/PluginActions";
import { buildPluginRegistry } from "../../plugins/registry";

const fieldSizingSupported =
  typeof CSS !== "undefined" &&
  typeof CSS.supports === "function" &&
  CSS.supports("field-sizing: content");

export function Composer() {
  const chat = useChat();
  let textarea!: HTMLTextAreaElement;
  const modelMenu = createOverlay();
  const [attachmentsOpen, setAttachmentsOpen] = createSignal(false);
  const [photos, setPhotos] = createSignal<RecentPhoto[]>([]);
  const [photosAuthorized, setPhotosAuthorized] = createSignal(false);
  const [photosLoading, setPhotosLoading] = createSignal(false);
  const [selectedPhotos, setSelectedPhotos] = createSignal<Record<string, string>>({});
  const gallerySupported = () => env.platform() === "android";
  const additionsVisible = () => attachmentsOpen() && !keyboardVisible();
  let galleryRequest = 0;
  async function loadPhotos(request = false) {
    if (!gallerySupported() || photosLoading()) return;
    const version = ++galleryRequest;
    setPhotosLoading(true);
    try {
      const result = await platform.recentPhotos(request);
      if (version !== galleryRequest) return;
      setPhotos(result.photos);
      setPhotosAuthorized(result.authorized);
    } catch (error) {
      if (request) chat.notifyError(error);
    } finally {
      if (version === galleryRequest) setPhotosLoading(false);
    }
  }
  onMount(() => {
    const refresh = () => {
      if (attachmentsOpen()) void loadPhotos();
    };
    window.addEventListener("phi-photos", refresh);
    onCleanup(() => {
      galleryRequest++;
      window.removeEventListener("phi-photos", refresh);
    });
  });
  createEffect(
    on(attachmentsOpen, (open) => {
      if (open) void loadPhotos();
    }),
  );
  createEffect(() => {
    const ids = new Set(chat.attachments().map((asset) => asset.assetId));
    setSelectedPhotos((previous) =>
      Object.fromEntries(Object.entries(previous).filter(([, id]) => ids.has(id))),
    );
  });
  async function togglePhoto(photo: RecentPhoto) {
    const existing = selectedPhotos()[photo.uri];
    if (existing) {
      chat.removeAttachment(existing);
      return;
    }
    const session = chat.currentId();
    const id = await chat.attachPhoto(photo.uri);
    if (id && session === chat.currentId())
      setSelectedPhotos((previous) => ({ ...previous, [photo.uri]: id }));
  }
  let filePicker!: HTMLInputElement;
  let photoPicker!: HTMLInputElement;
  let cameraPicker!: HTMLInputElement;
  createEffect(() => {
    if (!attachmentsOpen()) return;
    const release = nav.pushLayer(() => setAttachmentsOpen(false));
    onCleanup(release);
  });
  createEffect(() => {
    chat.currentId();
    setAttachmentsOpen(false);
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

  const registry = createMemo(() => buildPluginRegistry(chat.boot()?.pluginUi));
  const slashMatches = createMemo(() => {
    const text = chat.input();
    if (!text.startsWith("/") || text.includes(" ") || text.includes("\n")) return [];
    const query = text.slice(1).toLowerCase();
    return chat
      .skills()
      .filter((skill) => skill.name.toLowerCase().includes(query))
      .slice(0, 6);
  });
  function chooseSkill(name: string) {
    chat.setInvokedSkill(name);
    chat.setInput(`/${name} `);
    textarea?.focus();
  }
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
    <div class="composer-wrap">
      <Show when={slashMatches().length > 0}>
        <div class="composer-slash-menu" role="listbox" aria-label={t("plugins.skillMenu")}>
          <For each={slashMatches()}>
            {(skill) => (
              <button
                type="button"
                class="composer-slash-item"
                role="option"
                aria-selected="false"
                onClick={() => chooseSkill(skill.name)}
              >
                <span class="composer-slash-name">/{skill.name}</span>
                <span class="composer-slash-desc">{skill.description}</span>
              </button>
            )}
          </For>
        </div>
      </Show>
      <Show when={chat.invokedSkill()}>
        {(skill) => (
          <div class="composer-skill-chip">
            <span>{t("plugins.usingSkill", { name: skill() })}</span>
            <button
              type="button"
              aria-label={t("plugins.clearSkill")}
              title={t("plugins.clearSkill")}
              onClick={() => chat.setInvokedSkill(null)}
            >
              <IconX />
            </button>
          </div>
        )}
      </Show>
      <div class="composer">
        <Show when={chat.attachments().length > 0}>
          <div class="composer-attachments" aria-label={t("composer.attachedImages")}>
            <For each={chat.attachments()}>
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
              <File />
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

        <ComposerActions
          registry={registry()}
          onInsert={(text) => chat.setInput(chat.input() + text)}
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
        onChange={receiveFiles}
      />
      <div
        class="composer-additions-reveal"
        data-open={additionsVisible() || undefined}
        inert={!additionsVisible()}
        aria-hidden={!additionsVisible()}
      >
        <div class="composer-additions-inner">
          <Show when={gallerySupported()}>
            <div class="composer-gallery" role="group" aria-label={t("composer.recentPhotos")}>
              <Show
                when={photosAuthorized()}
                fallback={
                  <Button
                    variant="secondary"
                    loading={photosLoading()}
                    onClick={() => void loadPhotos(true)}
                  >
                    {t("composer.allowPhotos")}
                  </Button>
                }
              >
                <For each={photos()}>
                  {(photo) => (
                    <button
                      type="button"
                      class="gallery-photo"
                      disabled={chat.attaching() || chat.composerDisabled()}
                      aria-label={t("composer.selectPhoto")}
                      aria-pressed={Boolean(selectedPhotos()[photo.uri])}
                      onClick={() => void togglePhoto(photo)}
                    >
                      <img src={photo.thumbnail} alt={t("image.attached")} />
                      <span class="gallery-check" aria-hidden="true">
                        {selectedPhotos()[photo.uri] ? "✓" : ""}
                      </span>
                    </button>
                  )}
                </For>
                <Show when={!photos().length}>
                  <span class="gallery-empty">{t("composer.noRecentPhotos")}</span>
                </Show>
              </Show>
            </div>
          </Show>
          <div class="composer-additions" role="group" aria-label={t("composer.attachImages")}>
            <Button variant="secondary" icon={<Camera />} onClick={() => cameraPicker.click()}>
              {t("composer.camera")}
            </Button>
            <Button variant="secondary" icon={<Image />} onClick={() => photoPicker.click()}>
              {t("composer.photos")}
            </Button>
            <Button variant="secondary" icon={<File />} onClick={() => filePicker.click()}>
              {t("composer.files")}
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
