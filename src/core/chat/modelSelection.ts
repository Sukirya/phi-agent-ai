import { createEffect, createSignal, type Accessor } from "solid-js";
import {
  isThinkingLevel,
  type Bootstrap,
  type ModelSelection,
  type ProviderView,
  type ThinkingLevel,
} from "../../types";

const STORAGE_KEY = "phi.model.selection";
const SIDEKICK_KEY = "phi.model.sidekick";
const FAVORITES_KEY = "phi.model.favorites";

export function useModelFavorites() {
  const read = () => {
    try {
      const saved: unknown = JSON.parse(window.localStorage.getItem(FAVORITES_KEY) ?? "[]");
      if (Array.isArray(saved))
        return new Set<string>(saved.filter((id) => typeof id === "string"));
    } catch {
      // Storage may be unavailable.
    }
    return new Set<string>();
  };
  const [favorites, setFavorites] = createSignal(read());
  const key = (provider: string, model: string) => JSON.stringify([provider, model]);
  function toggle(provider: string, model: string) {
    const id = key(provider, model);
    const next = new Set(favorites());
    if (!next.delete(id)) next.add(id);
    setFavorites(next);
    try {
      window.localStorage.setItem(FAVORITES_KEY, JSON.stringify([...next]));
    } catch {
      // Keep changes in memory.
    }
  }
  return {
    toggle,
    has: (provider: string, model: string) => favorites().has(key(provider, model)),
  };
}

export function activeProviderOf(bootstrap: Bootstrap): ProviderView | null {
  return (
    bootstrap.providers.find((provider) => provider.id === bootstrap.activeProviderId) ??
    bootstrap.providers.find((provider) => provider.active) ??
    bootstrap.providers[0] ??
    null
  );
}

function readStoredSelection(key = STORAGE_KEY): ModelSelection | null {
  try {
    const raw = window.localStorage.getItem(key);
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
  if (!provider || provider.enabled === false) return null;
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
    if (provider.enabled === false) continue;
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

export function pickerGroups(providers: ProviderView[], query: string, maxScale: number) {
  const term = query.trim().toLowerCase();
  return providers
    .filter((p) => p.enabled !== false)
    .map((provider) => ({
      provider,
      models: provider.models.filter(
        (model) =>
          model.enabled &&
          (model.scale ?? 3) <= maxScale &&
          `${provider.name} ${provider.id} ${model.name} ${model.id}`.toLowerCase().includes(term),
      ),
    }))
    .filter((group) => group.models.length);
}

export function selectedModel(providers: ProviderView[], pick: ModelSelection | null) {
  if (!pick) return;
  const provider = providers.find((p) => p.enabled !== false && p.id === pick.providerId);
  return provider?.models.find((m) => m.enabled && m.id === pick.modelId);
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

  const [storedSidekick, setStoredSidekick] = createSignal(readStoredSelection(SIDEKICK_KEY));
  const leadScale = () => selectedModel(boot()?.providers ?? [], selection())?.scale ?? 3;
  const sidekick = () => {
    const pick = storedSidekick();
    const model = selectedModel(boot()?.providers ?? [], pick);
    return model && model.scale <= leadScale() ? pick : null;
  };
  function updateSidekick(pick: ModelSelection | null) {
    setStoredSidekick(pick);
    try {
      if (pick) window.localStorage.setItem(SIDEKICK_KEY, JSON.stringify(pick));
      else window.localStorage.removeItem(SIDEKICK_KEY);
    } catch {
      // Keep changes in memory.
    }
  }
  return { selection, updateSelection, sidekick, updateSidekick, leadScale };
}
