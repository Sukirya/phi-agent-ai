import { toast } from "@rya-ui/solid";
import { createSignal, onMount } from "solid-js";
import { errorText } from "../../errors";

export function useRoleEditor<T>(read: () => Promise<T>, apply: (value: T) => void) {
  const [loading, setLoading] = createSignal(true);
  const [error, setError] = createSignal<unknown>();
  const [busy, setBusy] = createSignal(false);

  async function reload() {
    setLoading(true);
    setError(undefined);
    try {
      apply(await read());
    } catch (cause) {
      setError(cause);
    } finally {
      setLoading(false);
    }
  }

  onMount(() => void reload());

  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
    } catch (cause) {
      toast(errorText(cause), "danger");
    } finally {
      setBusy(false);
    }
  }

  return { loading, error, busy, reload, run };
}
