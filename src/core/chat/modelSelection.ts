import { createEffect, createSignal, type Accessor } from "solid-js";
import {
  isThinkingLevel,
  type Bootstrap,
  type ModelSelection,
  type ProviderView,
  type ThinkingLevel,
} from "../../types";

const STORAGE_KEY = "phi.model.selection";

export function activeProviderOf(bootstrap: Bootstrap): ProviderView | null {
  return (
    bootstrap.providers.find((provider) => provider.id === bootstrap.activeProviderId) ??
    bootstrap.providers.find((provider) => provider.active) ??
    bootstrap.providers[0] ??
    null
  );
}

function readStoredSelection(): ModelSelection | null {
  try {
    const raw = window.localStorage.getItem(STORAGE_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as {
      providerId?: unknown;
      modelId?: unknown;
      thinking?: unknown;
    };
    if (
      typeof parsed.providerId !== "string" ||
      !parsed.providerId ||
      typeof parsed.modelId !== "string" ||
      !parsed.modelId
    ) {
      return null;
    }
    const thinking: ThinkingLevel =
      isThinkingLevel(parsed.thinking) && parsed.thinking !== "off" ? parsed.thinking : "high";
    return { providerId: parsed.providerId, modelId: parsed.modelId, thinking };
  } catch {
    return null;
  }
}

function writeStoredSelection(selection: ModelSelection) {
  try {
    window.localStorage.setItem(STORAGE_KEY, JSON.stringify(selection));
  } catch {
    // Best-effort persistence.
  }
}

function findEnabledModel(providers: readonly ProviderView[], providerId: string, modelId: string) {
  const provider = providers.find((candidate) => candidate.id === providerId);
  if (!provider) return null;
  const enabled = provider.models.filter((model) => model.enabled);
  if (enabled.some((model) => model.id === modelId)) return { provider, modelId };
  return null;
}

export function deriveSelection(
  bootstrap: Bootstrap,
  current: ModelSelection | null,
): ModelSelection | null {
  const providers = bootstrap.providers;
  if (providers.length === 0) return null;

  if (current && findEnabledModel(providers, current.providerId, current.modelId)) {
    return current;
  }

  const stored = readStoredSelection();
  if (stored && findEnabledModel(providers, stored.providerId, stored.modelId)) {
    return stored;
  }

  const active = activeProviderOf(bootstrap);
  const candidates = active
    ? [active, ...providers.filter((provider) => provider.id !== active.id)]
    : providers;

  for (const provider of candidates) {
    const enabled = provider.models.filter((model) => model.enabled);
    if (enabled.length > 0) {
      const primary = enabled.find((model) => model.id === provider.model) ?? enabled[0];
      return {
        providerId: provider.id,
        modelId: primary.id,
        thinking: current?.thinking ?? stored?.thinking ?? "high",
      };
    }
  }

  return null;
}

export function useModelSelection(boot: Accessor<Bootstrap | null>) {
  const [selection, setSelection] = createSignal<ModelSelection | null>(null);

  createEffect(() => {
    const bootstrap = boot();
    if (!bootstrap) return;
    setSelection(deriveSelection(bootstrap, selection()));
  });

  function updateSelection(next: ModelSelection) {
    setSelection(next);
    writeStoredSelection(next);
  }

  return { selection, updateSelection };
}
