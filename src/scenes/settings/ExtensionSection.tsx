import { InfoRow, ListGroup, NavRow, Spinner } from "@rya-ui/solid";
import { For, Show, createResource } from "solid-js";
import { nav, type ExtensionId } from "../../app/nav";
import { activePlugins } from "../../bridge";
import { EXTENSIONS } from "../../core/settings/schema";
import { t } from "../../i18n";
import { SettingsPage } from "./SettingsPage";

export function ExtensionSection(props: { section: ExtensionId }) {
  const spec = () => EXTENSIONS.find((entry) => entry.id === props.section)!;
  const [plugins, { refetch }] = createResource(() => props.section === "plugins", activePlugins);
  return (
    <SettingsPage title={t(spec().title)} error={plugins.error} retry={() => void refetch()}>
      <Show
        when={props.section === "plugins"}
        fallback={
          <ListGroup title={t(spec().description)}>
            <NavRow title={t("extensions.plugins")} onClick={() => nav.showSection("plugins")} />
          </ListGroup>
        }
      >
        <ListGroup title={t(spec().description)}>
          <Show when={!plugins.loading} fallback={<Spinner />}>
            <For each={plugins()} fallback={<p class="settings-empty">{t("extensions.empty")}</p>}>
              {(id) => <InfoRow title={id} value={t("extensions.builtin")} />}
            </For>
          </Show>
        </ListGroup>
      </Show>
    </SettingsPage>
  );
}
