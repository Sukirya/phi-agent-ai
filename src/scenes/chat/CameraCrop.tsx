import { Button, toast } from "@rya-ui/solid";
import { createSignal, onCleanup, untrack } from "solid-js";
import { ImageDialog } from "../../components/ImageDialog";
import { t } from "../../i18n";

export function CameraCrop(props: {
  file: File;
  close: () => void;
  confirm: (file: File) => void;
}) {
  const src = URL.createObjectURL(untrack(() => props.file));
  let image!: HTMLImageElement;
  let start: { x: number; y: number } | undefined;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
    URL.revokeObjectURL(src);
  });
  const [saving, setSaving] = createSignal(false);
  const [crop, setCrop] = createSignal<{ x: number; y: number; w: number; h: number }>();
  function point(event: PointerEvent) {
    const bounds = image.getBoundingClientRect();
    const clamp = (n: number) => Math.max(0, Math.min(1, n));
    return {
      x: clamp((event.clientX - bounds.left) / bounds.width),
      y: clamp((event.clientY - bounds.top) / bounds.height),
    };
  }
  function confirm() {
    const box = crop();
    if (!box) return props.confirm(props.file);
    const canvas = document.createElement("canvas");
    const width = image.naturalWidth;
    const height = image.naturalHeight;
    canvas.width = Math.round(box.w * width);
    canvas.height = Math.round(box.h * height);
    const ctx = canvas.getContext("2d");
    if (!ctx) return toast(t("image.unavailable"), "danger");
    ctx.drawImage(
      image,
      box.x * width,
      box.y * height,
      box.w * width,
      box.h * height,
      0,
      0,
      canvas.width,
      canvas.height,
    );
    setSaving(true);
    const submit = props.confirm;
    canvas.toBlob(
      (blob) => {
        if (disposed) return;
        setSaving(false);
        if (!blob) return toast(t("image.unavailable"), "danger");
        submit(new File([blob], "crop.jpg", { type: blob.type }));
      },
      "image/jpeg",
      0.95,
    );
  }
  return (
    <ImageDialog label={t("image.crop")} close={props.close}>
      <p>{t("image.cropHint")}</p>
      <div
        class="crop-area"
        onPointerDown={(event) => {
          if (!event.isPrimary || saving() || !image.naturalWidth) return;
          event.currentTarget.setPointerCapture(event.pointerId);
          start = point(event);
          setCrop(undefined);
        }}
        onPointerMove={(event) => {
          if (!start || !event.currentTarget.hasPointerCapture(event.pointerId)) return;
          const { x, y } = point(event);
          const w = Math.abs(x - start.x);
          const h = Math.abs(y - start.y);
          setCrop(
            w * image.width < 5 || h * image.height < 5
              ? undefined
              : { x: Math.min(x, start.x), y: Math.min(y, start.y), w, h },
          );
        }}
        onLostPointerCapture={() => {
          start = undefined;
        }}
      >
        <img ref={image} class="image-full" src={src} alt={t("image.crop")} draggable={false} />
        <div
          class="crop-selection"
          style={{
            left: `${(crop()?.x ?? 0) * 100}%`,
            top: `${(crop()?.y ?? 0) * 100}%`,
            width: `${(crop()?.w ?? 1) * 100}%`,
            height: `${(crop()?.h ?? 1) * 100}%`,
          }}
        />
      </div>
      <div class="image-actions">
        <Button variant="secondary" onClick={props.close}>
          {t("common.cancel")}
        </Button>
        <Button loading={saving()} onClick={confirm}>
          {t("image.confirm")}
        </Button>
      </div>
    </ImageDialog>
  );
}
