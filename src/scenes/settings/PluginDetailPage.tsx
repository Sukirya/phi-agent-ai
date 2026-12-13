// Plugin detail: state, capabilities, trust, settings and removal.

import {
  Button,
  ChoiceRow,
  FieldRow,
  InfoRow,
  ListGroup,
  NavRow,
  SwitchRow,
  TextField,
  Textarea,
  confirmDialog,
  toast,
} from "@rya-ui/solid";
import { For, Show, createEffect, createResource, createSignal } from "solid-js";
import { createStore } from "solid-js/store";
import { nav } from "../../app/nav";
import {
  pluginDetail,
  pluginSetConfig,
  pluginSetEnabled,
  pluginSetTrusted,
  pluginUninstall,
} from "../../bridge";
import { errorText } from "../../errors";
import { useChat } from "../../core/chat/ChatProvider";
import { t } from "../../i18n";
import { SettingsPage } from "./SettingsPage";

export function PluginDetailPage(props: { pluginId: string }) {
  const chat = useChat();
  const [detail, { refetch }] = createResource(
    () => props.pluginId,
    (id) => pluginDetail(id),
  );
  const [busy, setBusy] = createSignal(false);
  const [values, setValues] = createStore<Record<string, unknown>>({});
  const [dirty, setDirty] = createSignal(false);

  createEffect(() => {
    const current = detail();
    if (!current || dirty()) return;
    setValues({ ...current.configValues });
  });

  const set = (key: string, value: unknown) => {
    setValues(key, value);
    setDirty(true);
  };

  async function saveConfig() {
    const current = detail();
    if (!current || busy()) return;
    setBusy(true);
    try {
      await pluginSetConfig(current.id, { ...values });
      setDirty(false);
      await refetch();
      await chat.refresh();
      toast(t("plugins.configSaved"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function toggleEnabled(enabled: boolean) {
    if (busy()) return;
    setBusy(true);
    try {
      await pluginSetEnabled(props.pluginId, enabled);
      await refetch();
      await chat.refresh();
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function toggleTrusted(trusted: boolean) {
    if (busy()) return;
    if (trusted) {
      const ok = await confirmDialog({
        title: t("plugins.trustTitle"),
        message: t("plugins.trustMessage", { name: detail()?.name ?? props.pluginId }),
        confirmLabel: t("plugins.trustConfirm"),
        tone: "danger",
      });
      if (!ok) return;
    }
    setBusy(true);
    try {
      await pluginSetTrusted(props.pluginId, trusted);
      await refetch();
      await chat.refresh();
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function uninstall() {
    const current = detail();
    if (!current || busy()) return;
    const ok = await confirmDialog({
      title: t("plugins.uninstallTitle"),
      message: t("plugins.uninstallMessage", { name: current.name }),
      confirmLabel: t("plugins.uninstall"),
      tone: "danger",
    });
    if (!ok) return;
    setBusy(true);
    try {
      await pluginUninstall(current.id);
      nav.back();
      await chat.refresh();
      toast(t("plugins.uninstalled", { name: current.name }), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  return (
    <SettingsPage
      title={detail()?.name ?? props.pluginId}
      description={detail()?.description}
      parentTitle={t("plugins.title")}
      busy={busy()}
      error={detail.error}
      retry={() => void refetch()}
    >
      <Show when={detail()}>
        {(plugin) => (
          <>
            <ListGroup title={t("plugins.about")}>
              <InfoRow title={t("plugins.version")} value={plugin().version || "—"} mono />
              <InfoRow title={t("plugins.apiVersion")} value={String(plugin().apiVersion)} mono />
              <Show when={plugin().author}>
                {(author) => <InfoRow title={t("plugins.author")} value={author()} />}
              </Show>
              <Show when={plugin().homepage}>
                {(homepage) => <InfoRow title={t("plugins.homepage")} value={homepage()} mono />}
              </Show>
              <InfoRow
                title={t("plugins.source")}
                value={plugin().builtin ? t("plugins.builtin") : t("plugins.thirdParty")}
              />
              <Show when={plugin().installDir}>
                {(dir) => <InfoRow title={t("plugins.installDir")} value={dir()} mono />}
              </Show>
              <InfoRow
                title={t("plugins.status")}
                value={plugin().status === "running" ? t("plugins.statusRunning") : plugin().status}
              />
              <Show when={plugin().error}>{(error) => <p class="plugin-error">{error()}</p>}</Show>
            </ListGroup>

            <ListGroup
              title={t("plugins.control")}
              footer={plugin().trusted ? t("plugins.trustedHint") : t("plugins.untrustedHint")}
            >
              <SwitchRow
                title={t("plugins.enabled")}
                description={
                  plugin().hasCode ? t("plugins.enabledCodeHint") : t("plugins.enabledHint")
                }
                checked={plugin().enabled}
                onChange={(value) => void toggleEnabled(value)}
              />
              <Show when={plugin().hasCode || plugin().hooks.length > 0}>
                <SwitchRow
                  title={t("plugins.trust")}
                  description={t("plugins.trustDescription")}
                  checked={plugin().trusted}
                  onChange={(value) => void toggleTrusted(value)}
                />
              </Show>
            </ListGroup>

            <Show when={plugin().permissions.length > 0}>
              <ListGroup title={t("plugins.permissions")}>
                <div class="plugin-capabilities">
                  <For each={plugin().permissions}>
                    {(permission) => <span class="plugin-chip">{permission}</span>}
                  </For>
                </div>
              </ListGroup>
            </Show>

            <Show when={plugin().config.length > 0}>
              <ListGroup
                title={t("plugins.settings")}
                action={
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={!dirty()}
                    loading={busy()}
                    onClick={() => void saveConfig()}
                  >
                    {t("common.save")}
                  </Button>
                }
              >
                <For each={plugin().config}>
                  {(field) => (
                    <Show
                      when={field.fieldType === "boolean"}
                      fallback={
                        <Show
                          when={field.fieldType === "select"}
                          fallback={
                            <Show
                              when={field.fieldType === "text"}
                              fallback={
                                <FieldRow title={field.label} description={field.description}>
                                  <TextField
                                    value={String(values[field.key] ?? "")}
                                    mono={field.fieldType === "secret"}
                                    type={
                                      field.fieldType === "secret"
                                        ? "password"
                                        : field.fieldType === "number"
                                          ? "number"
                                          : "text"
                                    }
                                    placeholder={field.placeholder}
                                    aria-label={field.label}
                                    onInput={(value) =>
                                      set(
                                        field.key,
                                        field.fieldType === "number" ? Number(value) : value,
                                      )
                                    }
                                  />
                                </FieldRow>
                              }
                            >
                              <FieldRow title={field.label} description={field.description}>
                                <Textarea
                                  value={String(values[field.key] ?? "")}
                                  placeholder={field.placeholder}
                                  aria-label={field.label}
                                  onInput={(value) => set(field.key, value)}
                                />
                              </FieldRow>
                            </Show>
                          }
                        >
                          <ChoiceRow
                            title={field.label}
                            description={field.description}
                            value={String(values[field.key] ?? "")}
                            options={field.options.map((option) => ({
                              value: option.value,
                              label: option.label,
                            }))}
                            onChange={(value) => set(field.key, value)}
                          />
                        </Show>
                      }
                    >
                      <SwitchRow
                        title={field.label}
                        description={field.description}
                        checked={Boolean(values[field.key])}
                        onChange={(value) => set(field.key, value)}
                      />
                    </Show>
                  )}
                </For>
              </ListGroup>
            </Show>

            <Show when={plugin().skills.length > 0}>
              <ListGroup title={t("plugins.skills")}>
                <For each={plugin().skills}>
                  {(skill) => (
                    <InfoRow
                      title={skill.name}
                      value={
                        skill.invocation === "user" ? t("plugins.userInvoked") : skill.description
                      }
                      mono={false}
                    />
                  )}
                </For>
              </ListGroup>
            </Show>

            <Show when={plugin().tools.length > 0}>
              <ListGroup title={t("plugins.tools")}>
                <For each={plugin().tools}>
                  {(tool) => (
                    <InfoRow
                      title={tool.name}
                      value={tool.deferred ? t("plugins.deferred") : tool.description}
                      mono
                    />
                  )}
                </For>
              </ListGroup>
            </Show>

            <Show when={plugin().hooks.length > 0}>
              <ListGroup title={t("plugins.hooks")}>
                <div class="plugin-capabilities">
                  <For each={plugin().hooks}>
                    {(hook) => <span class="plugin-chip">{hook}</span>}
                  </For>
                </div>
              </ListGroup>
            </Show>

            <Show when={plugin().connectors.length > 0}>
              <ListGroup title={t("connectors.title")}>
                <For each={plugin().connectors}>
                  {(connector) => (
                    <NavRow
                      title={connector.name}
                      description={
                        connector.connections.length > 0
                          ? t("connectors.connectedCount", {
                              count: connector.connections.filter(
                                (connection) => connection.status === "connected",
                              ).length,
                            })
                          : t("connectors.notConnected")
                      }
                      onClick={() => nav.showSection("connectors")}
                    />
                  )}
                </For>
              </ListGroup>
            </Show>

            <Show when={!plugin().builtin}>
              <ListGroup title={t("plugins.dangerZone")}>
                <div class="plugin-row-actions">
                  <Button variant="danger" onClick={() => void uninstall()}>
                    {t("plugins.uninstall")}
                  </Button>
                </div>
              </ListGroup>
            </Show>
          </>
        )}
      </Show>
    </SettingsPage>
  );
}
