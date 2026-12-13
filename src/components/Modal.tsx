import { onCleanup, createEffect, type JSX } from "solid-js";
import { Button, useRya } from "@rya-ui/solid";
import { t } from "../i18n";

export function Modal(props: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: JSX.Element;
}) {
  const rya = useRya();
  let dialog!: HTMLDialogElement;
  createEffect(() => {
    if (!props.open) {
      if (dialog.open) dialog.close();
      return;
    }
    if (typeof dialog.showModal === "function") dialog.showModal();
    else dialog.setAttribute("open", "");
    const release = rya.pushLayer(props.onClose);
    onCleanup(() => {
      release();
      if (dialog.open) dialog.close();
    });
  });
  return (
    <dialog
      ref={dialog}
      class="modal-dialog"
      aria-label={props.title}
      onCancel={(event) => {
        event.preventDefault();
        props.onClose();
      }}
    >
      <div class="modal-card model-fetch-dialog">
        <h2 class="modal-title">{props.title}</h2>
        {props.children}
        <Button variant="secondary" onClick={props.onClose}>
          {t("common.cancel")}
        </Button>
      </div>
    </dialog>
  );
}
