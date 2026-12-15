import type { Page } from "./nav";
import { ArtifactView } from "../scenes/chat/ArtifactView";
import { ExtensionSection } from "../scenes/settings/ExtensionSection";
import { GeneralSection } from "../scenes/settings/GeneralSection";
import { MemorySection } from "../scenes/settings/MemorySection";
import { ProviderEditor } from "../scenes/settings/ProviderEditor";
import { ProvidersSection } from "../scenes/settings/ProvidersSection";
import { RoleDetail } from "../scenes/settings/RoleDetail";
import { RolesSection } from "../scenes/settings/RolesSection";

export function createPageScene(page: Page) {
  switch (page.kind) {
    case "settings":
      return <GeneralSection page={page} index />;
    case "provider":
      return <ProviderEditor page={page} pool={page.pool} providerId={page.providerId} />;
    case "role":
      return <RoleDetail page={page} roleId={page.role} />;
    case "artifact":
      return <ArtifactView artifact={page.artifact} />;
    case "section":
      switch (page.section) {
        case "general":
          return <GeneralSection page={page} />;
        case "providers":
          return <ProvidersSection />;
        case "roles":
          return <RolesSection />;
        case "memory":
          return <MemorySection />;
        default:
          return <ExtensionSection section={page.section} />;
      }
  }
}
