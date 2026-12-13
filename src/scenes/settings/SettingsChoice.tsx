import { ChoiceRow, RyaProvider, useRya } from "@rya-ui/solid";
import type { ComponentProps } from "solid-js";

export function SettingsChoice<T extends string>(props: ComponentProps<typeof ChoiceRow<T>>) {
  const rya = useRya();
  return (
    <RyaProvider
      isSheet={() => false}
      reducedMotion={rya.reducedMotion}
      pushLayer={rya.pushLayer}
      cancelLabel={rya.cancelLabel}
      confirmLabel={rya.confirmLabel}
    >
      <ChoiceRow {...props} />
    </RyaProvider>
  );
}
