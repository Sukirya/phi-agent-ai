import { Button, ListGroup, Segmented, Spinner, toast } from "@rya-ui/solid";
import { For, Show, createResource, createSignal } from "solid-js";
import { nav, type Pool } from "../../app/nav";
import { listProviders, testProvider } from "../../bridge";
import { IconChevronRight, IconPlug, IconPlus } from "../../components/Icons";
import { poolToGateway } from "../../core/settings/schema";
import { errorText } from "../../errors";
import { t, tPlural } from "../../i18n";
import { protocolLabel } from "../../core/settings/providerForm";
import type { ProviderView } from "../../core/settings/types";
import { SettingsPage } from "./SettingsPage";

function poolLabel(pool: Pool): string {
  switch (pool) {
    case "chat":
      return t("common.chat");
    case "image":
      return t("providers.poolImage");
    case "decision":
      return t("providers.poolDecision");
  }
}

export function ProvidersSection() {
  const [pool, setPool] = createSignal<Pool>("chat");
  const [list, { refetch }] = createResource(
    () => {
      const top = nav.top();
      return top?.kind === "section" && top.section === "providers" && pool();
    },
    (pool) => listProviders(poolToGateway(pool)),
  );
  const providers = () => (list.error ? [] : (list() ?? []));
  const [testingId, setTestingId] = createSignal<string | null>(null);
  const [health, setHealth] = createSignal<
    Record<string, { ok: boolean; latencyMs?: number; error?: string }>
  >({});

  const poolOptions = () =>
    [
      { value: "chat", label: t("common.chat") },
      { value: "image", label: t("providers.poolImage") },
      { value: "decision", label: t("providers.poolDecision") },
    ] as const satisfies readonly { value: Pool; label: string }[];

  async function testOne(provider: ProviderView, event: MouseEvent) {
    event.stopPropagation();
    setTestingId(provider.id);
    try {
      const result = await testProvider(poolToGateway(pool()), provider.id);
      setHealth((prev) => ({
        ...prev,
        [provider.id]: {
          ok: result.ok,
          latencyMs: result.latencyMs,
          error: result.error ?? undefined,
        },
      }));
      if (result.ok) {
        toast(
          tPlural("providers.connected", result.modelCount, { ms: result.latencyMs }),
          "success",
        );
      } else {
        toast(
          t("providers.connectionFailedWith", {
            error: result.error ?? t("providers.connectionFailed"),
          }),
          "danger",
        );
      }
    } catch (error) {
      setHealth((prev) => ({
        ...prev,
        [provider.id]: { ok: false, error: errorText(error) },
      }));
      toast(t("providers.connectionFailedWith", { error: errorText(error) }), "danger");
    } finally {
      setTestingId(null);
    }
  }

  return (
    <SettingsPage
      error={list.error}
      retry={() => void refetch()}
      title={t("providers.title")}
      description={t("providers.description")}
      action={
        <Button
          size="sm"
          variant="primary"
          icon={<IconPlus />}
          onClick={() => nav.push({ kind: "provider", pool: pool(), providerId: null })}
        >
          {t("common.add")}
        </Button>
      }
    >
      <Segmented
        label={t("providers.pool")}
        value={pool()}
        options={poolOptions()}
        onChange={setPool}
      />

      <Show
        when={!list.loading}
        fallback={
          <ListGroup>
            <div class="settings-empty" role="status">
              <Spinner />
              <span>{t("common.loading")}</span>
            </div>
          </ListGroup>
        }
      >
        <Show
          when={providers().length > 0}
          fallback={
            <ListGroup>
              <div class="settings-empty">
                <p>{t("providers.emptyPool")}</p>
                <Button
                  variant="secondary"
                  icon={<IconPlus />}
                  onClick={() => nav.push({ kind: "provider", pool: pool(), providerId: null })}
                >
                  {t("providers.addProvider")}
                </Button>
              </div>
            </ListGroup>
          }
        >
          <ListGroup
            title={t("providers.listTitle", { pool: poolLabel(pool()) })}
            footer={t("providers.listFooter")}
          >
            <For each={providers()}>
              {(provider) => {
                const enabledCount = () => provider.models.filter((m) => m.enabled).length;
                const status = () => health()[provider.id];
                return (
                  <div class="provider-row">
                    <button
                      type="button"
                      class="provider-row-main"
                      onClick={() =>
                        nav.push({ kind: "provider", pool: pool(), providerId: provider.id })
                      }
                    >
                      <div class="provider-row-head">
                        <span
                          class="status-dot"
                          data-tone={
                            status()?.ok === true
                              ? "success"
                              : status()?.ok === false
                                ? "danger"
                                : undefined
                          }
                          aria-hidden="true"
                        />
                        <span class="provider-name">{provider.name}</span>
                        <Show when={provider.active}>
                          <span class="pill" data-tone="accent">
                            {t("providers.active")}
                          </span>
                        </Show>
                      </div>
                      <div class="provider-meta">
                        <span>{protocolLabel(provider.protocol)}</span>
                        <span>·</span>
                        <span>
                          {t("providers.modelCount", {
                            enabled: enabledCount(),
                            total: provider.models.length,
                          })}
                        </span>
                        <span>·</span>
                        <span>
                          {provider.hasKey ? t("providers.keyConfigured") : t("providers.noKey")}
                        </span>
                        <Show when={status()?.ok && status()?.latencyMs !== undefined}>
                          <span>·</span>
                          <span class="tabular">{status()!.latencyMs} ms</span>
                        </Show>
                      </div>
                    </button>

                    <div class="provider-row-actions">
                      <Button
                        size="sm"
                        variant="ghost"
                        icon={<IconPlug />}
                        loading={testingId() === provider.id}
                        onClick={(event) => void testOne(provider, event)}
                      >
                        {t("common.test")}
                      </Button>
                      <span class="list-row-chevron" aria-hidden="true">
                        <IconChevronRight />
                      </span>
                    </div>
                  </div>
                );
              }}
            </For>
          </ListGroup>
        </Show>
      </Show>
    </SettingsPage>
  );
}
