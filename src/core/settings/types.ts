import type {
  ModelSpec,
  Protocol as GeneratedProtocol,
  ProviderInput as GeneratedProviderInput,
  ProviderTestView,
  ProviderView,
} from "../../generated";

export type { ModelSpec, ProviderTestView, ProviderView };

export type {
  AuxiliaryRoleInput,
  AuxiliaryRoleView,
  DecisionAnswer,
  DecisionConfigInput,
  DecisionResponse,
  DecisionStatus,
  ImageConfigInput,
  ImageStatus,
} from "../../generated";

export type Protocol = GeneratedProtocol;

export type ProviderInput = Partial<{
  [K in keyof GeneratedProviderInput]: Exclude<GeneratedProviderInput[K], null>;
}>;

export function normalizeModelId(id: string): string {
  return id.trim().toLowerCase();
}

export function modelFromId(id: string): ModelSpec {
  return {
    id,
    name: id,
    description: "",
    tags: [],
    contextWindow: null,
    maxOutputTokens: null,
    temperature: null,
    scale: 3,
    enabled: true,
    source: "manual",
  };
}

export function cloneModel(model: ModelSpec): ModelSpec {
  return {
    ...model,
    tags: [...model.tags],
  };
}

export function mergeSuggestion(current: ModelSpec, suggested: ModelSpec): ModelSpec {
  const suggestedName =
    suggested.name && suggested.name !== suggested.id ? suggested.name : current.name;
  return {
    ...current,
    name: current.name && current.name !== current.id ? current.name : suggestedName,
    description: current.description || suggested.description,
    tags: current.tags.length > 0 ? current.tags : [...suggested.tags],
    contextWindow: current.contextWindow ?? suggested.contextWindow ?? null,
    maxOutputTokens: current.maxOutputTokens ?? suggested.maxOutputTokens ?? null,
    temperature: current.temperature ?? suggested.temperature ?? null,
    scale: current.scale !== 3 ? current.scale : (suggested.scale ?? 3),
    source:
      suggested.source === "catalog" &&
      (!current.description || current.tags.length === 0 || current.source === "manual")
        ? "catalog"
        : current.source,
  };
}
