// Main chat scene: top bar + transcript (or empty greeting) + composer.
// In split mode, an empty chat centers the greeting and composer together;
// in stack mode, the composer stays anchored at the bottom for thumb reach.

import { Button, Spinner } from "@rya-ui/solid";
import { For, Show, createSignal } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { IconPhi } from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import { errorText } from "../../errors";
import { t, type MessageKey } from "../../i18n";
import { ChatTopBar } from "./ChatTopBar";
import { Composer } from "./Composer";
import { Transcript } from "./Transcript";

const STARTER_PROMPTS = [
  {
    title: "chat.starter.reviewTitle",
    body: "chat.starter.reviewBody",
  },
  {
    title: "chat.starter.architectureTitle",
    body: "chat.starter.architectureBody",
  },
] as const satisfies readonly { title: MessageKey; body: MessageKey }[];

export interface ChatSceneProps {
  sidebarCollapsed?: boolean;
  onExpandSidebar?: () => void;
  onOpenDrawer?: () => void;
}

export function ChatScene(props: ChatSceneProps) {
  const chat = useChat();
  const [scrolled, setScrolled] = createSignal(false);

  const isEmpty = () => {
    const detail = chat.detail();
    if (!detail) return false;
    return (
      detail.session.messages.length === 0 &&
      !chat.streamText() &&
      detail.pendingApprovals.length === 0 &&
      !chat.isRunning()
    );
  };

  const centerComposer = () => isEmpty() && env.frame() === "split";
  const hasProvider = () => (chat.boot()?.providers.length ?? 0) > 0;

  function applyStarter(prompt: string) {
    chat.setInput(prompt);
    if (!chat.composerDisabled()) chat.send();
  }

  return (
    <section class="chat-scene" data-empty={isEmpty() || undefined}>
      <ChatTopBar
        scrolled={!isEmpty() && scrolled()}
        sidebarCollapsed={props.sidebarCollapsed}
        onExpandSidebar={props.onExpandSidebar}
        onOpenDrawer={props.onOpenDrawer}
      />

      <Show
        when={chat.detail()}
        fallback={
          <div class="chat-loading" role="status">
            <Show when={chat.loadError()} fallback={<Spinner label={t("common.loading")} />}>
              <span role="alert">{errorText(chat.loadError())}</span>
              <Button onClick={() => void chat.refresh().catch(chat.notifyError)}>
                {t("common.retry")}
              </Button>
            </Show>
          </div>
        }
      >
        <Show
          when={!isEmpty()}
          fallback={
            <div class="empty-chat" data-centered={centerComposer() || undefined}>
              <div class="empty-chat-inner">
                <div class="empty-mark" aria-hidden="true">
                  <IconPhi />
                </div>
                <h2 class="empty-heading">{t("chat.emptyTitle")}</h2>

                <Show when={centerComposer()}>
                  <div class="empty-composer-slot">
                    <Composer />
                  </div>
                </Show>

                <Show when={chat.boot() && !hasProvider()}>
                  <div class="empty-setup-note">
                    <span>{t("chat.noProvider")}</span>
                    <Button
                      size="sm"
                      variant="secondary"
                      onClick={() => nav.showSection("providers")}
                    >
                      {t("providers.addProvider")}
                    </Button>
                  </div>
                </Show>

                <div class="starter-grid">
                  <For each={STARTER_PROMPTS}>
                    {(item) => (
                      <button
                        type="button"
                        class="starter-card"
                        onClick={() => applyStarter(t(item.body))}
                      >
                        <span class="starter-title">{t(item.title)}</span>
                        <span class="starter-body">{t(item.body)}</span>
                      </button>
                    )}
                  </For>
                </div>
              </div>
            </div>
          }
        >
          <Transcript onScrolledChange={setScrolled} />
        </Show>
      </Show>

      <Show when={!centerComposer()}>
        <Composer />
      </Show>
    </section>
  );
}
