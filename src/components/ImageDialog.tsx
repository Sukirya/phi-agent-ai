import { useRya } from "@rya-ui/solid";
import { onCleanup, onMount, type JSX } from "solid-js";
import { Portal } from "solid-js/web";

export function ModalDialog(props: {
  class: string;
  label: string;
  close: () => void;
  children: JSX.Element;
}) {
  const rya = useRya();
  let dialog!: HTMLDialogElement;
  onMount(() => {
    dialog.showModal();
    const release = rya.pushLayer(props.close);
    onCleanup(() => {
      release();
      dialog.close();
    });
  });
  return (
    <Portal>
      <dialog
        class={props.class}
        ref={dialog}
        aria-label={props.label}
        onCancel={(event) => {
          event.preventDefault();
          props.close();
        }}
        onPointerDown={(event) => {
          if (event.target === dialog) props.close();
        }}
      >
        {props.children}
      </dialog>
    </Portal>
  );
}

export function ImageDialog(props: { label: string; close: () => void; children: JSX.Element }) {
  return <ModalDialog {...props} class="image-dialog" />;
}
