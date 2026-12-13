// Chat header bar adapting cleanly between split and stack frames.
// Hairline separator appears only after the transcript scrolls.

import { IconButton, Menu, Spinner, confirmDialog, createOverlay } from "@rya-ui/solid";
import { Show } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import {
  IconCompose,
  IconDrawer,
  IconEllipsis,
  IconPanelOpen,
  IconSettings,
  IconTrash,
} from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { CaptionButtons, TrafficLightInset } from "../../frames/WindowChrome";
import { t } from "../../i18n";
import { createMemo } from "solid-js";
import { StatusItems } from "../../plugins/PluginActions";
import { buildPluginRegistry } from "../../plugins/registry";

export interface ChatTopBarProps {
  scrolled: boolean;
  sidebarCollapsed?: boolean;
  onExpandSidebar?: () => void;
  onOpenDrawer?: () => void;
}

export function ChatTopBar(props: ChatTopBarProps) {
  const chat = useChat();
  const actionsMenu = createOverlay();
  const pluginRegistry = createMemo(() => buildPluginRegistry(chat.boot()?.pluginUi));

  const currentSummary = () =>
    chat.boot()?.sessions.find((session) => session.id === chat.currentId()) ?? null;
  const title = () => chat.detail()?.session.title || currentSummary()?.title || t("sessions.new");
  const isRunning = () => chat.isRunning();
  const shortcutMod = () => (env.platform() === "macos" ? "⌘" : "Ctrl+");

  async function deleteCurrent() {
    const id = chat.currentId();
    if (!id) return;
    const label = title() || t("sessions.untitled");
    const ok = await confirmDialog({
      title: t("sessions.deleteTitle"),
      message: t("sessions.deleteMessage", { title: label }),
      confirmLabel: t("common.delete"),
      tone: "danger",
    });
    if (!ok) return;
    await chat.deleteSession(id);
  }

  return (
    <header
      class="chat-topbar"
      data-scrolled={props.scrolled || undefined}
      data-tauri-drag-region={env.frame() === "split" ? "" : undefined}
    >
      <Show
        when={env.frame() === "stack"}
        fallback={
          <>
            <Show when={props.sidebarCollapsed}>
              <div class="topbar-leading">
                <TrafficLightInset />
                <IconButton
                  label={t("sessions.showSidebar")}
                  icon={<IconPanelOpen />}
                  size="sm"
                  onClick={() => props.onExpandSidebar?.()}
                />
                <IconButton
                  label={t("sessions.new")}
                  icon={<IconCompose />}
                  size="sm"
                  loading={chat.creatingSession()}
                  onClick={() => void chat.newSession()}
                />
              </div>
            </Show>

            <div class="topbar-title-group" data-tauri-drag-region="">
              <h1 class="topbar-title">{title()}</h1>
              <Show when={isRunning()}>
                <span class="topbar-status">
                  <Spinner class="topbar-spinner" />
                  <span>{t("status.running")}</span>
                </span>
              </Show>
            </div>

            <div class="topbar-trailing">
              <StatusItems registry={pluginRegistry()} />
              <IconButton
                label={t("sessions.options")}
                icon={<IconEllipsis />}
                size="sm"
                {...actionsMenu.trigger}
              />
              <Menu
                overlay={actionsMenu}
                label={t("sessions.options")}
                placement="bottom-end"
                items={[
                  {
                    id: "new",
                    label: t("sessions.new"),
                    icon: <IconCompose />,
                    hint: `${shortcutMod()}N`,
                    onSelect: () => void chat.newSession(),
                  },
                  {
                    id: "settings",
                    label: t("settings.title"),
                    icon: <IconSettings />,
                    hint: `${shortcutMod()},`,
                    onSelect: () => nav.openSettings(),
                  },
                  {
                    id: "delete",
                    label: t("sessions.deleteMenu"),
                    icon: <IconTrash />,
                    tone: "danger",
                    disabled: !chat.currentId() || isRunning(),
                    dividerBefore: true,
                    onSelect: () => void deleteCurrent(),
                  },
                ]}
              />
              <CaptionButtons />
            </div>
          </>
        }
      >
        <IconButton
          label={t("sessions.openDrawer")}
          icon={<IconDrawer />}
          onClick={() => props.onOpenDrawer?.()}
        />
        <h1 class="topbar-title topbar-title-center">{title()}</h1>
        <IconButton
          label={t("sessions.new")}
          icon={<IconCompose />}
          loading={chat.creatingSession()}
          onClick={() => void chat.newSession()}
        />
      </Show>
    </header>
  );
}
