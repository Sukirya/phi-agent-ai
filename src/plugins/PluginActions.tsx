// Declarative plugin actions and status items.
//
// Actions only touch the composer draft; they never send automatically. That
// keeps a third-party plugin from turning one click into an unintended turn.

import { For, Show } from "solid-js";
import { useChat } from "../core/chat/ChatProvider";
import { nav } from "../app/nav";
import type { PluginRegistry } from "./registry";

const MAX_EXPANDED = 4_000;

function expand(template: string, text: string): string {
  return template.replaceAll("{text}", text.slice(0, MAX_EXPANDED));
}

export function MessageActions(props: { text: string; registry: PluginRegistry }) {
  const chat = useChat();
  return (
    <Show when={props.registry.messageActions.length > 0}>
      <div class="plugin-message-actions">
        <For each={props.registry.messageActions}>
          {(ref) => (
            <button
              type="button"
              class="plugin-action"
              title={ref.pluginName}
              onClick={() => chat.setInput(expand(ref.action.prompt, props.text))}
            >
              {ref.action.label}
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}

export function ComposerActions(props: {
  registry: PluginRegistry;
  onInsert: (text: string) => void;
}) {
  return (
    <Show when={props.registry.composerActions.length > 0}>
      <div class="plugin-composer-actions">
        <For each={props.registry.composerActions}>
          {(ref) => (
            <button
              type="button"
              class="plugin-action"
              title={ref.pluginName}
              onClick={() => props.onInsert(ref.action.insert)}
            >
              {ref.action.label}
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}

export function StatusItems(props: { registry: PluginRegistry }) {
  return (
    <Show when={props.registry.statusItems.length > 0}>
      <div class="plugin-status-items">
        <For each={props.registry.statusItems}>
          {(ref) => (
            <button
              type="button"
              class="plugin-status-item"
              title={ref.pluginName}
              disabled={!ref.action.panel}
              onClick={() => {
                if (ref.action.panel) {
                  nav.push({
                    kind: "panel",
                    pluginId: ref.pluginId,
                    panelId: ref.action.panel,
                  });
                }
              }}
            >
              {ref.action.label}
            </button>
          )}
        </For>
      </div>
    </Show>
  );
}
