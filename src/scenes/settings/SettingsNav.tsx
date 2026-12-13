// Split sidebar navigation when Settings takes over the window.

import { For } from "solid-js";
import { nav, type SectionId } from "../../app/nav";
import {
  IconChevronLeft,
  IconCpu,
  IconDatabase,
  IconLayers,
  IconPlug,
  IconServer,
  IconSettings,
} from "../../components/Icons";
import { SETTINGS_GROUPS, SETTINGS_SECTIONS } from "../../core/settings/schema";
import { TrafficLightInset } from "../../frames/WindowChrome";
import { t } from "../../i18n";

function sectionIcon(id: SectionId) {
  switch (id) {
    case "general":
      return <IconSettings />;
    case "providers":
      return <IconServer />;
    case "roles":
      return <IconCpu />;
    case "memory":
      return <IconDatabase />;
    case "plugins":
      return <IconLayers />;
    case "connectors":
      return <IconPlug />;
  }
}

export function SettingsNav(props: { activeSection: SectionId }) {
  return (
    <aside class="sidebar settings-sidebar" aria-label={t("settings.navigation")}>
      <div class="sidebar-head settings-nav-head" data-tauri-drag-region="">
        <TrafficLightInset />
        <button type="button" class="settings-back-btn" onClick={() => nav.closeSettings()}>
          <IconChevronLeft />
          <span>{t("settings.title")}</span>
        </button>
      </div>

      <nav class="sidebar-list settings-nav-list">
        <For each={SETTINGS_GROUPS}>
          {(group) => (
            <div class="session-group">
              <div class="session-group-label">{t(group.label)}</div>
              <For each={SETTINGS_SECTIONS.filter((section) => section.group === group.id)}>
                {(section) => {
                  const active = () => props.activeSection === section.id;
                  return (
                    <button
                      type="button"
                      class="settings-nav-item"
                      data-selected={active() || undefined}
                      aria-current={active() ? "page" : undefined}
                      onClick={() => nav.showSection(section.id)}
                    >
                      <span class="settings-nav-icon" aria-hidden="true">
                        {sectionIcon(section.id)}
                      </span>
                      <span class="settings-nav-label">{t(section.title)}</span>
                    </button>
                  );
                }}
              </For>
            </div>
          )}
        </For>
      </nav>
    </aside>
  );
}
