// A plugin page/panel. The entry runs in an isolated iframe and can only talk
// to the host through the plugin UI bridge.

import { Show } from "solid-js";
import { useChat } from "../../core/chat/ChatProvider";
import { t } from "../../i18n";
import { PluginPanel } from "../../plugins/PluginBlock";
import type { PanelRef } from "../../plugins/registry";
import { SettingsPage } from "../settings/SettingsPage";

export function PluginPanelPage(props: { pluginId: string; panelId: string }) {
  const chat = useChat();
  const find = (): PanelRef | null => {
    const contribution = (chat.boot()?.pluginUi ?? []).find(
      (item) => item.pluginId === props.pluginId,
    );
    const panel = contribution?.panels.find((item) => item.id === props.panelId);
    return contribution && panel
      ? {
          pluginId: contribution.pluginId,
          pluginName: contribution.pluginName,
          panel,
        }
      : null;
  };

  return (
    <SettingsPage title={find()?.panel.title ?? props.pluginId} parentTitle={t("plugins.title")}>
      <Show
        when={find()}
        fallback={<div class="settings-empty">{t("plugins.panelUnavailable")}</div>}
      >
        {(panel) => (
          <div class="plugin-panel">
            <PluginPanel panel={panel()} />
          </div>
        )}
      </Show>
    </SettingsPage>
  );
}
