import { ListGroup, NavRow, Spinner } from "@rya-ui/solid";
import { For, Show, createResource } from "solid-js";
import { nav, type RoleId } from "../../app/nav";
import { getDecisionStatus, getImageStatus, listAuxiliaryRoles } from "../../bridge";
import { IconDatabase, IconGavel, IconImage, IconText, IconType } from "../../components/Icons";
import { ROLE_SPECS } from "../../core/settings/schema";
import { t } from "../../i18n";
import { SettingsPage } from "./SettingsPage";

function roleIcon(id: RoleId) {
  switch (id) {
    case "image":
      return <IconImage />;
    case "decision":
      return <IconGavel />;
    case "session_title":
      return <IconType />;
    case "memory_maintenance":
      return <IconDatabase />;
    case "summarizer":
      return <IconText />;
  }
}

export function RolesSection() {
  const [roles, { refetch }] = createResource(
    () => {
      const top = nav.top();
      return top?.kind === "section" && top.section === "roles";
    },
    () => Promise.all([getImageStatus(), getDecisionStatus(), listAuxiliaryRoles()]),
  );
  const image = () => (roles.error ? null : roles()?.[0]);
  const decision = () => (roles.error ? null : roles()?.[1]);
  const auxiliary = () => (roles.error ? [] : (roles()?.[2] ?? []));

  function statusFor(id: RoleId): {
    tone: "default" | "success" | "warning";
    label: string;
    model?: string;
  } {
    if (id === "image" || id === "decision") {
      const surface = id === "image" ? image() : decision();
      if (!surface) return { tone: "default", label: t("roles.statusUnavailable") };
      if (surface.ready)
        return {
          tone: "success",
          label: t("roles.statusReady"),
          model: surface.model || undefined,
        };
      if (surface.enabled)
        return {
          tone: "warning",
          label: t("roles.statusNeedsSetup"),
          model: surface.model || undefined,
        };
      return { tone: "default", label: t("roles.statusOff") };
    }
    const aux = auxiliary().find((entry) => entry.role === id);
    if (!aux) return { tone: "default", label: t("roles.statusOff") };
    if (aux.ready)
      return { tone: "success", label: t("roles.statusReady"), model: aux.model || undefined };
    if (aux.configured) {
      return { tone: "warning", label: t("roles.statusNeedsSetup"), model: aux.model || undefined };
    }
    return { tone: "default", label: t("roles.statusOff") };
  }

  return (
    <SettingsPage
      error={roles.error}
      retry={() => void refetch()}
      title={t("roles.title")}
      description={t("roles.description")}
    >
      <ListGroup title={t("roles.assigned")} footer={t("roles.footnote")}>
        <Show
          when={!roles.loading}
          fallback={
            <div class="settings-empty" role="status">
              <Spinner />
              <span>{t("common.loading")}</span>
            </div>
          }
        >
          <For each={ROLE_SPECS}>
            {(spec) => {
              const status = () => statusFor(spec.id);
              return (
                <NavRow
                  icon={roleIcon(spec.id)}
                  title={t(spec.title)}
                  description={t(spec.description)}
                  value={status().model}
                  badge={
                    <span class="pill" data-tone={status().tone}>
                      {status().label}
                    </span>
                  }
                  onClick={() => nav.push({ kind: "role", role: spec.id })}
                />
              );
            }}
          </For>
        </Show>
      </ListGroup>
    </SettingsPage>
  );
}
