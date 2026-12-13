// Settings -> Extensions -> Plugins.
//
// Lists every installed package (built-in packages included) with its live
// state. Enabling/disabling is immediate; no app restart is required.

import { Button, ListGroup, NavRow, SwitchRow, confirmDialog, toast } from "@rya-ui/solid";
import { For, Show, createSignal } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { pluginInstall, pluginSetEnabled, pluginUninstall } from "../../bridge";
import { errorText } from "../../errors";
import { useChat } from "../../core/chat/ChatProvider";
import { t } from "../../i18n";
import { platform } from "../../platform";
import type { PluginSummaryView } from "../../types";
import { SettingsPage } from "./SettingsPage";

function capabilityLabel(capability: string): string {
  switch (capability) {
    case "prompt":
      return t("plugins.capability.prompt");
    case "skills":
      return t("plugins.capability.skills");
    case "tools":
      return t("plugins.capability.tools");
    case "hooks":
      return t("plugins.capability.hooks");
    case "connectors":
      return t("plugins.capability.connectors");
    case "ui":
      return t("plugins.capability.ui");
    default:
      return capability;
  }
}

export function PluginsSection() {
  const chat = useChat();
  const [busy, setBusy] = createSignal<string | null>(null);
  const plugins = () => chat.boot()?.plugins ?? [];

  async function toggle(plugin: PluginSummaryView, enabled: boolean) {
    if (busy()) return;
    setBusy(plugin.id);
    try {
      await pluginSetEnabled(plugin.id, enabled);
      await chat.refresh();
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(null);
    }
  }

  async function install() {
    if (busy()) return;
    try {
      const path = await platform.openDirectory();
      if (!path) return;
      setBusy("__install__");
      const installed = await pluginInstall(path);
      await chat.refresh();
      toast(t("plugins.installed", { name: installed.name }), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(null);
    }
  }

  async function uninstall(plugin: PluginSummaryView) {
    const ok = await confirmDialog({
      title: t("plugins.uninstallTitle"),
      message: t("plugins.uninstallMessage", { name: plugin.name }),
      confirmLabel: t("plugins.uninstall"),
      tone: "danger",
    });
    if (!ok) return;
    setBusy(plugin.id);
    try {
      await pluginUninstall(plugin.id);
      await chat.refresh();
      toast(t("plugins.uninstalled", { name: plugin.name }), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(null);
    }
  }

  return (
    <SettingsPage
      title={t("plugins.title")}
      description={t("plugins.description")}
      parentTitle={t("settings.title")}
      action={
        <Show when={env.platform() !== "android" && env.platform() !== "ios"}>
          <Button
            size="sm"
            variant="primary"
            loading={busy() === "__install__"}
            onClick={() => void install()}
          >
            {t("plugins.install")}
          </Button>
        </Show>
      }
    >
      <Show
        when={plugins().length > 0}
        fallback={
          <ListGroup title={t("plugins.installedGroup")}>
            <div class="settings-empty">{t("plugins.empty")}</div>
          </ListGroup>
        }
      >
        <ListGroup title={t("plugins.installedGroup")}>
          <For each={plugins()}>
            {(plugin) => (
              <div class="plugin-row" data-invalid={plugin.status === "invalid" || undefined}>
                <NavRow
                  title={plugin.name}
                  onClick={() => nav.push({ kind: "plugin", pluginId: plugin.id })}
                  description={
                    plugin.description ||
                    [plugin.author ? t("plugins.by", { author: plugin.author }) : ""]
                      .filter(Boolean)
                      .join(" ")
                  }
                  badge={
                    <span class="plugin-meta">
                      <span class="plugin-version">{plugin.version || "—"}</span>
                      <Show when={plugin.builtin}>
                        <span class="plugin-badge">{t("plugins.builtin")}</span>
                      </Show>
                    </span>
                  }
                />
                <Show when={plugin.status !== "invalid"}>
                  <SwitchRow
                    title={t("plugins.enabled")}
                    description={
                      plugin.hasCode ? t("plugins.enabledCodeHint") : t("plugins.enabledHint")
                    }
                    checked={plugin.enabled}
                    disabled={busy() === plugin.id}
                    onChange={(value) => void toggle(plugin, value)}
                  />
                </Show>
                <Show when={plugin.capabilities.length > 0}>
                  <div class="plugin-capabilities">
                    <For each={plugin.capabilities}>
                      {(capability) => (
                        <span class="plugin-chip">{capabilityLabel(capability)}</span>
                      )}
                    </For>
                  </div>
                </Show>
                <Show when={plugin.error}>{(error) => <p class="plugin-error">{error()}</p>}</Show>
                <Show when={!plugin.builtin}>
                  <div class="plugin-row-actions">
                    <Button
                      size="sm"
                      variant="danger"
                      loading={busy() === plugin.id}
                      onClick={() => void uninstall(plugin)}
                    >
                      {t("plugins.uninstall")}
                    </Button>
                  </div>
                </Show>
              </div>
            )}
          </For>
        </ListGroup>
      </Show>
    </SettingsPage>
  );
}
