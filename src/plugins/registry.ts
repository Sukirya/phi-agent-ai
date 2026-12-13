// Plugin UI contribution registry.
//
// Enabled plugins contribute message renderers, message/composer actions,
// panels and status items. The registry resolves a fenced block to the plugin
// that claims it and exposes the remaining contributions to the shell. It is a
// pure projection of the bootstrap snapshot, so disabling a plugin and
// refreshing removes every contribution without remounting the app.

import type {
  ComposerActionManifest,
  MessageActionManifest,
  MessageRendererManifest,
  PanelManifest,
  PluginUiContribution,
  StatusItemManifest,
} from "../types";

export interface RendererRef {
  pluginId: string;
  pluginName: string;
  renderer: MessageRendererManifest;
}

export interface ActionRef<T> {
  pluginId: string;
  pluginName: string;
  action: T;
}

export interface PanelRef {
  pluginId: string;
  pluginName: string;
  panel: PanelManifest;
}

export interface PluginRegistry {
  /** Fenced-code tag -> renderer that claims it. First plugin wins. */
  fences: Map<string, RendererRef>;
  /** Renderer that also claims top-level raw HTML blocks. */
  rawHtml?: RendererRef;
  messageActions: ActionRef<MessageActionManifest>[];
  composerActions: ActionRef<ComposerActionManifest>[];
  panels: PanelRef[];
  statusItems: ActionRef<StatusItemManifest>[];
}

export function buildPluginRegistry(
  contributions: readonly PluginUiContribution[] | undefined | null,
): PluginRegistry {
  const fences = new Map<string, RendererRef>();
  let rawHtml: RendererRef | undefined;
  const messageActions: ActionRef<MessageActionManifest>[] = [];
  const composerActions: ActionRef<ComposerActionManifest>[] = [];
  const panels: PanelRef[] = [];
  const statusItems: ActionRef<StatusItemManifest>[] = [];

  for (const contribution of contributions ?? []) {
    for (const renderer of contribution.renderers ?? []) {
      const ref = {
        pluginId: contribution.pluginId,
        pluginName: contribution.pluginName,
        renderer,
      };
      if (renderer.fence && !fences.has(renderer.fence)) {
        fences.set(renderer.fence, ref);
      }
      if (renderer.rawHtml && !rawHtml) rawHtml = ref;
    }
    for (const action of contribution.messageActions ?? []) {
      messageActions.push({
        pluginId: contribution.pluginId,
        pluginName: contribution.pluginName,
        action,
      });
    }
    for (const action of contribution.composerActions ?? []) {
      composerActions.push({
        pluginId: contribution.pluginId,
        pluginName: contribution.pluginName,
        action,
      });
    }
    for (const panel of contribution.panels ?? []) {
      panels.push({
        pluginId: contribution.pluginId,
        pluginName: contribution.pluginName,
        panel,
      });
    }
    for (const item of contribution.statusItems ?? []) {
      statusItems.push({
        pluginId: contribution.pluginId,
        pluginName: contribution.pluginName,
        action: item,
      });
    }
  }

  return { fences, rawHtml, messageActions, composerActions, panels, statusItems };
}

export function splitterOptions(registry: PluginRegistry): {
  fences: ReadonlySet<string>;
  rawHtml: boolean;
} {
  return { fences: new Set(registry.fences.keys()), rawHtml: Boolean(registry.rawHtml) };
}

export function rendererForSegment(
  registry: PluginRegistry,
  fence: string,
): RendererRef | undefined {
  return fence ? registry.fences.get(fence) : registry.rawHtml;
}
