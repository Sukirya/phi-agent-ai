// Settings -> Extensions -> Connectors.
//
// Installing a plugin and authorizing an external account are separate user
// actions. This page lists declared connectors, their granted scopes and every
// connection instance, and drives API-key, OAuth2 (PKCE + loopback callback)
// and plugin-defined authorization flows.

import {
  Button,
  FieldRow,
  InfoRow,
  ListGroup,
  TextField,
  confirmDialog,
  toast,
} from "@rya-ui/solid";
import { For, Show, createEffect, createSignal, onCleanup } from "solid-js";
import { createStore } from "solid-js/store";
import {
  connectorBegin,
  connectorComplete,
  connectorDisconnect,
  connectorStatus,
  connectorTest,
} from "../../bridge";
import { errorText } from "../../errors";
import { useChat } from "../../core/chat/ChatProvider";
import { t } from "../../i18n";
import { platform } from "../../platform";
import type {
  ConnectorConnectView,
  ConnectorView,
  ConnectionView,
  PluginSummaryView,
} from "../../types";
import { SettingsPage } from "./SettingsPage";

type ActiveFlow = {
  connector: ConnectorView;
  view: ConnectorConnectView;
};

function pluginOf(plugins: PluginSummaryView[], id: string): PluginSummaryView | undefined {
  return plugins.find((plugin) => plugin.id === id);
}

export function ConnectorsSection() {
  const chat = useChat();
  const connectors = () => chat.boot()?.connectors ?? [];
  const [active, setActive] = createSignal<ActiveFlow | null>(null);
  const [fields, setFields] = createStore<Record<string, string>>({});
  const [code, setCode] = createSignal("");
  const [label, setLabel] = createSignal("");
  const [busy, setBusy] = createSignal(false);
  const [flowError, setFlowError] = createSignal("");
  const [polling, setPolling] = createSignal(false);

  createEffect(() => {
    const flow = active();
    if (!flow || flow.connector.authKind !== "oauth2") return;
    let cancelled = false;
    setPolling(true);
    const timer = window.setInterval(async () => {
      try {
        const status = await connectorStatus(flow.view.attemptId);
        if (cancelled) return;
        if (status === "connected") {
          finishFlow(t("connectors.connectedToast"));
        } else if (status.startsWith("error:")) {
          setFlowError(status.slice("error:".length));
          setPolling(false);
        } else if (status === "expired") {
          setFlowError(t("connectors.attemptExpired"));
          setPolling(false);
        }
      } catch {
        /* Keep polling; the node may be busy. */
      }
    }, 1_500);
    onCleanup(() => {
      cancelled = true;
      window.clearInterval(timer);
      setPolling(false);
    });
  });

  async function finishFlow(message: string) {
    setActive(null);
    setFlowError("");
    setCode("");
    setLabel("");
    setFields({});
    await chat.refresh();
    toast(message, "success");
  }

  async function begin(connector: ConnectorView) {
    if (busy()) return;
    setBusy(true);
    setFlowError("");
    try {
      const view = await connectorBegin(connector.pluginId, connector.id, null);
      setFields(Object.fromEntries(view.fields.map((field) => [field.key, ""])));
      setActive({ connector, view });
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function submit() {
    const flow = active();
    if (!flow || busy()) return;
    setBusy(true);
    try {
      await connectorComplete({
        pluginId: flow.connector.pluginId,
        connectorId: flow.connector.id,
        attemptId: flow.view.attemptId,
        label: label().trim() || null,
        code: code().trim() || null,
        fields: { ...fields },
      });
      await finishFlow(t("connectors.connectedToast"));
    } catch (error) {
      setFlowError(errorText(error));
    } finally {
      setBusy(false);
    }
  }

  async function test(connector: ConnectorView, connection: ConnectionView) {
    setBusy(true);
    try {
      const message = await connectorTest(connector.pluginId, connector.id, connection.id);
      toast(message || t("connectors.testOk"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function disconnect(connector: ConnectorView, connection: ConnectionView) {
    const ok = await confirmDialog({
      title: t("connectors.disconnectTitle"),
      message: t("connectors.disconnectMessage", {
        name: connector.name,
        label: connection.label,
      }),
      confirmLabel: t("connectors.disconnect"),
      tone: "danger",
    });
    if (!ok) return;
    setBusy(true);
    try {
      await connectorDisconnect(connector.pluginId, connection.id);
      await chat.refresh();
      toast(t("connectors.disconnected"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setBusy(false);
    }
  }

  async function copyUrl(url: string) {
    try {
      await navigator.clipboard.writeText(url);
      toast(t("common.copied"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  return (
    <SettingsPage
      title={t("connectors.title")}
      description={t("connectors.description")}
      parentTitle={t("settings.title")}
      busy={busy()}
    >
      <Show
        when={connectors().length > 0}
        fallback={
          <ListGroup title={t("connectors.title")}>
            <div class="settings-empty">{t("connectors.empty")}</div>
          </ListGroup>
        }
      >
        <For each={connectors()}>
          {(connector) => (
            <ListGroup
              title={connector.name}
              footer={connector.description}
              action={
                <Button
                  size="sm"
                  variant="secondary"
                  loading={busy()}
                  onClick={() => void begin(connector)}
                >
                  {t("connectors.add")}
                </Button>
              }
            >
              <InfoRow title={t("connectors.plugin")} value={connector.pluginName} />
              <InfoRow
                title={t("connectors.auth")}
                value={authLabel(
                  connector.authKind,
                  pluginOf(chat.boot()?.plugins ?? [], connector.pluginId),
                )}
              />
              <Show when={connector.scopes.length > 0}>
                <div class="plugin-capabilities">
                  <For each={connector.scopes}>
                    {(scope) => <span class="plugin-chip">{scope}</span>}
                  </For>
                </div>
              </Show>
              <Show
                when={connector.connections.length > 0}
                fallback={<div class="settings-empty">{t("connectors.notConnected")}</div>}
              >
                <For each={connector.connections}>
                  {(connection) => (
                    <div class="connector-connection">
                      <InfoRow
                        title={connection.label}
                        value={
                          connection.status === "connected"
                            ? connection.account
                            : connectionStatusLabel(connection.status)
                        }
                        mono
                      />
                      <div class="plugin-row-actions">
                        <Button
                          size="sm"
                          variant="secondary"
                          onClick={() => void test(connector, connection)}
                        >
                          {t("common.test")}
                        </Button>
                        <Button
                          size="sm"
                          variant="danger"
                          onClick={() => void disconnect(connector, connection)}
                        >
                          {t("connectors.disconnect")}
                        </Button>
                      </div>
                      <Show when={connection.error}>
                        {(error) => <p class="plugin-error">{error()}</p>}
                      </Show>
                    </div>
                  )}
                </For>
              </Show>
            </ListGroup>
          )}
        </For>
      </Show>

      <Show when={active()}>
        {(flow) => (
          <ListGroup title={t("connectors.connectTitle", { name: flow().connector.name })}>
            <Show when={flow().view.instructions}>
              {(instructions) => <p class="connector-instructions">{instructions()}</p>}
            </Show>
            <Show when={flow().view.url}>
              {(url) => (
                <>
                  <FieldRow title={t("connectors.authUrl")} stacked>
                    <TextField
                      value={url()}
                      mono
                      readOnly
                      aria-label={t("connectors.authUrl")}
                      onInput={() => undefined}
                    />
                  </FieldRow>
                  <div class="plugin-row-actions">
                    <Button size="sm" variant="secondary" onClick={() => void copyUrl(url())}>
                      {t("common.copy")}
                    </Button>
                    <Button
                      size="sm"
                      variant="primary"
                      onClick={() =>
                        void platform
                          .openExternal(url())
                          .catch((error) => toast(errorText(error), "danger"))
                      }
                    >
                      {t("connectors.openAuth")}
                    </Button>
                  </div>
                </>
              )}
            </Show>
            <FieldRow title={t("connectors.label")} description={t("connectors.labelHint")}>
              <TextField
                value={label()}
                placeholder={t("connectors.labelPlaceholder")}
                aria-label={t("connectors.label")}
                onInput={setLabel}
              />
            </FieldRow>
            <For each={flow().view.fields}>
              {(field) => (
                <FieldRow title={field.label}>
                  <TextField
                    value={fields[field.key] ?? ""}
                    type={field.secret ? "password" : "text"}
                    placeholder={field.placeholder}
                    aria-label={field.label}
                    onInput={(value) => setFields(field.key, value)}
                  />
                </FieldRow>
              )}
            </For>
            <Show when={flow().connector.authKind === "oauth2"}>
              <FieldRow
                title={t("connectors.pasteCode")}
                description={t("connectors.pasteCodeHint")}
              >
                <TextField
                  value={code()}
                  mono
                  placeholder="http://127.0.0.1:…/callback?code=…"
                  aria-label={t("connectors.pasteCode")}
                  onInput={setCode}
                />
              </FieldRow>
            </Show>
            <Show when={flowError()}>{(error) => <p class="plugin-error">{error()}</p>}</Show>
            <div class="plugin-row-actions">
              <Button variant="primary" loading={busy()} onClick={() => void submit()}>
                {flow().connector.authKind === "oauth2"
                  ? t("connectors.finishConnect")
                  : t("connectors.connect")}
              </Button>
              <Button variant="ghost" onClick={() => setActive(null)}>
                {t("common.cancel")}
              </Button>
              <Show when={polling()}>
                <span class="plugin-muted">{t("connectors.waiting")}</span>
              </Show>
            </div>
          </ListGroup>
        )}
      </Show>
    </SettingsPage>
  );
}

function connectionStatusLabel(status: string): string {
  switch (status) {
    case "expired":
      return t("connectors.statusExpired");
    case "error":
      return t("connectors.statusError");
    default:
      return status;
  }
}

function authLabel(kind: string, plugin: PluginSummaryView | undefined): string {
  const suffix = plugin ? ` · ${plugin.name}` : "";
  switch (kind) {
    case "api_key":
      return `${t("connectors.authApiKey")}${suffix}`;
    case "oauth2":
      return `${t("connectors.authOAuth")}${suffix}`;
    default:
      return `${t("connectors.authCustom")}${suffix}`;
  }
}
