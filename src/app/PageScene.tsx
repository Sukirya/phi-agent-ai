import type { Page } from "./nav";
import { ArtifactView } from "../scenes/chat/ArtifactView";
import { GeneralSection } from "../scenes/settings/GeneralSection";
import { MemorySection } from "../scenes/settings/MemorySection";
import { ProviderEditor } from "../scenes/settings/ProviderEditor";
import { ProvidersSection } from "../scenes/settings/ProvidersSection";
import { PluginsSection } from "../scenes/settings/PluginsSection";
import { PluginDetailPage } from "../scenes/settings/PluginDetailPage";
import { ConnectorsSection } from "../scenes/settings/ConnectorsSection";
import { PluginPanelPage } from "../scenes/chat/PluginPanelPage";
import { RoleDetail } from "../scenes/settings/RoleDetail";
import { RolesSection } from "../scenes/settings/RolesSection";

// Navigation pages are immutable; each entry owns one scene instance.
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
    case "plugin":
      return <PluginDetailPage pluginId={page.pluginId} />;
    case "panel":
      return <PluginPanelPage pluginId={page.pluginId} panelId={page.panelId} />;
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
        case "plugins":
          return <PluginsSection />;
        case "connectors":
          return <ConnectorsSection />;
      }
  }
}
