export function RippleDots(props: { class?: string }) {
  return (
    <span class={`ripple-dots ${props.class ?? ""}`.trim()} aria-hidden="true">
      <span />
      <span />
      <span />
    </span>
  );
}
