import { Button, Spinner } from "@rya-ui/solid";
import { Camera } from "lucide-solid";
import { For, Show, createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { keyboardVisible } from "../../app/viewport";
import { IconCheck, IconFile, IconImage } from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { t } from "../../i18n";
import { platform, type RecentPhoto } from "../../platform";

export function AttachmentMenu(props: {
  open: boolean;
  onClose: () => void;
  onPickCamera: () => void;
  onPickPhotos: () => void;
  onPickFiles: () => void;
}) {
  const chat = useChat();
  const [photos, setPhotos] = createSignal<RecentPhoto[]>([]);
  const [photosAuthorized, setPhotosAuthorized] = createSignal(false);
  const [photosLoading, setPhotosLoading] = createSignal(false);
  const [selectedPhotos, setSelectedPhotos] = createSignal<Record<string, string>>({});
  const gallerySupported = () => env.platform() === "android";
  const visible = () => props.open && !keyboardVisible();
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
      if (props.open) void loadPhotos();
    };
    window.addEventListener("phi-photos", refresh);
    onCleanup(() => {
      galleryRequest++;
      window.removeEventListener("phi-photos", refresh);
    });
  });

  createEffect(
    on(
      () => props.open,
      (open) => {
        if (!gallerySupported()) return;
        if (open) void loadPhotos();
        else {
          galleryRequest++;
          setPhotosLoading(false);
          setPhotos([]);
        }
      },
    ),
  );

  createEffect(() => {
    if (!props.open) return;
    const release = nav.pushLayer(() => props.onClose());
    onCleanup(release);
  });

  createEffect(() => {
    chat.currentId();
    props.onClose();
  });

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
    if (id && session === chat.currentId()) {
      setSelectedPhotos((previous) => ({ ...previous, [photo.uri]: id }));
    }
  }

  return (
    <div
      class="composer-additions-reveal"
      data-open={visible() || undefined}
      inert={!visible()}
      aria-hidden={!visible()}
    >
      <div class="composer-additions-inner">
        <Show when={gallerySupported()}>
          <div class="composer-gallery" role="group" aria-label={t("composer.recentPhotos")}>
            <Show
              when={photosAuthorized()}
              fallback={
                <div class="gallery-prompt">
                  <Button
                    variant="secondary"
                    loading={photosLoading()}
                    onClick={() => void loadPhotos(true)}
                  >
                    {t("composer.allowPhotos")}
                  </Button>
                </div>
              }
            >
              <Show
                when={!photosLoading() || photos().length > 0}
                fallback={
                  <div class="gallery-prompt">
                    <Spinner />
                  </div>
                }
              >
                <For each={photos()}>
                  {(photo) => {
                    const selected = () => Boolean(selectedPhotos()[photo.uri]);
                    return (
                      <button
                        type="button"
                        class="gallery-photo"
                        disabled={chat.attaching() || chat.composerDisabled()}
                        aria-label={t("composer.selectPhoto")}
                        aria-pressed={selected()}
                        onClick={() => void togglePhoto(photo)}
                      >
                        <img src={photo.thumbnail} alt={t("image.attached")} decoding="async" />
                        <span class="gallery-check" aria-hidden="true">
                          <Show when={selected()}>
                            <IconCheck />
                          </Show>
                        </span>
                      </button>
                    );
                  }}
                </For>
                <Show when={!photos().length}>
                  <span class="gallery-empty">{t("composer.noRecentPhotos")}</span>
                </Show>
              </Show>
            </Show>
          </div>
        </Show>

        <div class="composer-additions" role="group" aria-label={t("composer.attachImages")}>
          <button type="button" class="attach-action" onClick={props.onPickCamera}>
            <span class="attach-action-icon" aria-hidden="true">
              <Camera />
            </span>
            <span class="attach-action-label">{t("composer.camera")}</span>
          </button>
          <button type="button" class="attach-action" onClick={props.onPickPhotos}>
            <span class="attach-action-icon" aria-hidden="true">
              <IconImage />
            </span>
            <span class="attach-action-label">{t("composer.photos")}</span>
          </button>
          <button type="button" class="attach-action" onClick={props.onPickFiles}>
            <span class="attach-action-icon" aria-hidden="true">
              <IconFile />
            </span>
            <span class="attach-action-label">{t("composer.files")}</span>
          </button>
        </div>
      </div>
    </div>
  );
}
