import type { Pool, RoleId, SectionId } from "../../app/nav";
import type { Gateway } from "../../bridge";
import type { MessageKey } from "../../i18n";

export type SettingsGroupId = "preferences" | "models" | "data";

export interface SettingsSectionSpec {
  id: SectionId;
  group: SettingsGroupId;
  title: MessageKey;
  description: MessageKey;
}

export interface SettingsGroupSpec {
  id: SettingsGroupId;
  label: MessageKey;
}

export const SETTINGS_GROUPS: readonly SettingsGroupSpec[] = [
  { id: "preferences", label: "settings.group.preferences" },
  { id: "models", label: "settings.group.models" },
  { id: "data", label: "settings.group.data" },
];

export const SETTINGS_SECTIONS: readonly SettingsSectionSpec[] = [
  {
    id: "general",
    group: "preferences",
    title: "settings.generalTitle",
    description: "settings.generalDescription",
  },
  {
    id: "providers",
    group: "models",
    title: "providers.title",
    description: "providers.description",
  },
  {
    id: "roles",
    group: "models",
    title: "roles.title",
    description: "roles.description",
  },
  {
    id: "memory",
    group: "data",
    title: "memory.title",
    description: "memory.description",
  },
];

export function poolToGateway(pool: Pool): Gateway {
  return pool === "chat" ? "main" : pool;
}

export interface RoleSpec {
  id: RoleId;
  pool: Pool;
  title: MessageKey;
  description: MessageKey;
}

export const ROLE_SPECS: readonly RoleSpec[] = [
  {
    id: "image",
    pool: "image",
    title: "roles.spec.image.title",
    description: "roles.spec.image.description",
  },
  {
    id: "decision",
    pool: "decision",
    title: "roles.spec.decision.title",
    description: "roles.spec.decision.description",
  },
  {
    id: "session_title",
    pool: "chat",
    title: "roles.spec.sessionTitle.title",
    description: "roles.spec.sessionTitle.description",
  },
  {
    id: "memory_maintenance",
    pool: "chat",
    title: "roles.spec.memory.title",
    description: "roles.spec.memory.description",
  },
  {
    id: "summarizer",
    pool: "chat",
    title: "roles.spec.summarizer.title",
    description: "roles.spec.summarizer.description",
  },
];

export function roleSpec(id: RoleId): RoleSpec {
  return ROLE_SPECS.find((spec) => spec.id === id) ?? ROLE_SPECS[0];
}
