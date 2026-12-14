import { Button, Spinner, toast } from "@rya-ui/solid";
import { Download, Share2 } from "lucide-solid";
import { ImageDialog } from "./ImageDialog";
import { env } from "../app/env";
import { Show, createResource, createSignal, onMount, onCleanup } from "solid-js";
import { exportImageAsset, imageAssetDataUrl, shareImageAsset } from "../bridge";
import { platform } from "../platform";
import { errorText } from "../errors";
import { t } from "../i18n";
import { IconImageOff } from "./Icons";

const cache = new Map<string, string>();
const MAX_CACHE_CHARS = 8 * 1024 * 1024;
let cacheChars = 0;
const pending = new Map<string, Promise<string>>();

function loadDataUrl(assetId: string): Promise<string> {
  const cached = cache.get(assetId);
  if (cached) return Promise.resolve(cached);
  const inFlight = pending.get(assetId);
  if (inFlight) return inFlight;
  const request = imageAssetDataUrl(assetId)
    .then((url) => {
      if (url.length <= MAX_CACHE_CHARS) {
        while (cacheChars + url.length > MAX_CACHE_CHARS) {
          const key = cache.keys().next().value!;
          cacheChars -= cache.get(key)!.length;
          cache.delete(key);
        }
        cache.set(assetId, url);
        cacheChars += url.length;
      }
      return url;
    })
    .finally(() => pending.delete(assetId));
  pending.set(assetId, request);
  return request;
}

export function MessageImage(props: {
  assetId: string;
  alt: string;
  variant?: "thumbnail" | "inline";
  class?: string;
}) {
  const [failed, setFailed] = createSignal(false);
  let element!: HTMLSpanElement;
  const [visible, setVisible] = createSignal(false);
  const [preview, setPreview] = createSignal(false);
  const [saving, setSaving] = createSignal(false);
  const [data, { refetch }] = createResource(() => visible() && props.assetId, loadDataUrl);
  const src = () => (failed() || data.error ? undefined : data());
  onMount(() => {
    const observer = new IntersectionObserver(
      ([entry]) => {
        if (!entry.isIntersecting) return;
        setVisible(true);
        observer.disconnect();
      },
      { rootMargin: "240px" },
    );
    observer.observe(element);
    onCleanup(() => observer.disconnect());
  });
  const unavailable = () => failed() || Boolean(data.error);

  async function share() {
    const url = src();
    if (!url) return;
    const type = url.slice(5, url.indexOf(";"));
    try {
      if (env.platform() === "android") return await shareImageAsset(props.assetId, type);
      if (!navigator.share) return toast(t("image.noShare"), "danger");
      const bytes = Uint8Array.from(atob(url.slice(url.indexOf(",") + 1)), (c) => c.charCodeAt(0));
      const file = new File([bytes], `${props.assetId}.${type.split("/")[1]}`, { type });
      if (navigator.canShare && !navigator.canShare({ files: [file] }))
        return toast(t("image.noShare"), "danger");
      await navigator.share({ files: [file] });
    } catch (error) {
      if (!(error instanceof DOMException && error.name === "AbortError"))
        toast(errorText(error), "danger");
    }
  }

  async function save() {
    const url = src();
    if (!url) return;
    const extension = url.slice(5, url.indexOf(";")).split("/")[1].replace("svg+xml", "svg");
    setSaving(true);
    try {
      const path = await platform.saveFile(props.assetId + "." + extension);
      if (path) {
        await exportImageAsset(props.assetId, path);
        toast(t("image.saved"), "success");
      }
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setSaving(false);
    }
  }
  return (
    <>
      <span
        ref={element}
        class={props.class}
        classList={{
          "message-image": true,
          [`message-image--${props.variant ?? "inline"}`]: true,
        }}
      >
        <Show
          when={src()}
          fallback={
            <span
              class="message-image-placeholder"
              role="img"
              aria-label={unavailable() ? t("image.unavailable") : t("common.loading")}
            >
              <Show when={unavailable()} fallback={<Spinner />}>
                <IconImageOff />
                <Button
                  size="sm"
                  onClick={() => {
                    setFailed(false);
                    void refetch();
                  }}
                >
                  {t("common.retry")}
                </Button>
              </Show>
            </span>
          }
        >
          {(url) => (
            <button
              type="button"
              class="image-open"
              aria-label={t("image.view")}
              onClick={() => setPreview(true)}
            >
              <img
                src={url()}
                alt={props.alt}
                loading="lazy"
                decoding="async"
                onError={() => setFailed(true)}
              />
            </button>
          )}
        </Show>
      </span>
      <Show when={preview()}>
        <ImageDialog label={t("image.view")} close={() => setPreview(false)}>
          <Show when={src()}>
            {(url) => <img class="image-full" src={url()} alt={props.alt} />}
          </Show>
          <div class="image-actions">
            <Button loading={saving()} onClick={() => void save()}>
              <Download aria-hidden="true" /> {t("common.save")}
            </Button>
            <Button variant="secondary" onClick={() => void share()}>
              <Share2 aria-hidden="true" /> {t("image.share")}
            </Button>
          </div>
        </ImageDialog>
      </Show>
    </>
  );
}
