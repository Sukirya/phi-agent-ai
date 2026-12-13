// Chat workspace state: bootstrap, selected session, live streaming, and
// shared actions. All Tauri communication flows through `bridge` and `platform`.

import { toast } from "@rya-ui/solid";
import {
  createContext,
  createEffect,
  createResource,
  createSignal,
  onCleanup,
  onMount,
  on,
  untrack,
  useContext,
  type Accessor,
  type JSX,
  type Setter,
} from "solid-js";
import { createStore } from "solid-js/store";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { syncPrefsFromBootstrap } from "../../app/prefs";
import {
  addImageAttachment,
  importAttachmentBytes,
  type FileAttachment,
  approve as approveCommand,
  artifactAbsolutePath,
  cancelRun as cancelRunCommand,
  createSession as createSessionCommand,
  deleteSession as deleteSessionCommand,
  getBootstrap,
  getSession,
  renameSession as renameSessionCommand,
  sendMessage,
  settleAuxiliary,
} from "../../bridge";
import { errorText } from "../../errors";
import { t } from "../../i18n";
import { platform } from "../../platform";
import { isActiveState } from "../../status";
import type {
  ArtifactSummary,
  Bootstrap,
  ImageAsset,
  ModelSelection,
  Run,
  SessionDetail,
  UiPreferences,
} from "../../types";
import { activeProviderOf, useModelSelection } from "./modelSelection";
import { prunePendingCalls, reuseMessages } from "./sessionStream";
import { usePhiStream } from "./usePhiStream";

export interface ChatStore {
  boot: Accessor<Bootstrap | null>;
  preferences: Accessor<UiPreferences | null>;
  detail: Accessor<SessionDetail | null>;
  loadError: Accessor<unknown>;
  currentId: Accessor<string | null>;
  now: Accessor<number>;
  input: Accessor<string>;
  setInput: Setter<string>;
  /** Skill explicitly chosen in the composer, injected once for the next run. */
  invokedSkill: Accessor<string | null>;
  setInvokedSkill: (name: string | null) => void;
  skills: Accessor<Bootstrap["skills"]>;
  attachments: Accessor<ImageAsset[]>;
  files: Accessor<FileAttachment[]>;
  attachFiles: (files: File[]) => Promise<void>;
  removeFile: (path: string) => void;
  attaching: Accessor<boolean>;
  attachImages: () => Promise<void>;
  removeAttachment: (assetId: string) => void;
  creatingSession: Accessor<boolean>;
  deletingSession: Accessor<string | null>;
  selection: Accessor<ModelSelection | null>;
  fusion: Accessor<boolean>;
  setFusion: (enabled: boolean) => void;
  updateSelection: (selection: ModelSelection) => void;
  attachPhoto: (path: string) => Promise<string | null>;
  currentRun: Accessor<Run | null>;
  isRunning: Accessor<boolean>;
  modeOk: Accessor<boolean>;
  composerDisabled: Accessor<boolean>;
  composerDisabledHint: Accessor<string>;
  streamText: Accessor<string>;
  streamEnded: Accessor<boolean>;
  refresh: () => Promise<void>;
  newSession: () => Promise<void>;
  selectSession: (id: string) => Promise<void>;
  deleteSession: (id: string) => Promise<void>;
  renameSession: (id: string, title: string) => Promise<void>;
  send: () => void;
  handleInlineSend: (text: string) => Promise<void>;
  resolveApproval: (approvalId: string, approved: boolean) => Promise<void>;
  cancelRun: (runId: string) => Promise<void>;
  stopCurrentRun: () => void;
  openArtifact: (artifact: ArtifactSummary) => void;
  revealArtifact: (path: string) => Promise<void>;
  openUrl: (url: string) => void;
  notifyError: (error: unknown) => void;
}

const ChatContext = createContext<ChatStore>();

export function ChatProvider(props: { children: JSX.Element }) {
  const [currentId, setCurrentId] = createSignal<string | null>(null);
  const [bootstrap, { refetch: reloadBootstrap }] = createResource(getBootstrap);
  const boot = () => (bootstrap.error ? null : (bootstrap() ?? null));
  const [session, { refetch: reloadSession }] = createResource<SessionDetail, string>(
    currentId,
    async (id, info) => reuseMessages(info.value ?? null, await getSession(id)),
  );
  const detail = () => {
    const value = session.error ? null : session();
    return value?.session.id === currentId() ? value : null;
  };
  const loadError = () => bootstrap.error || session.error;
  type Draft = {
    text: string;
    attachments: ImageAsset[];
    files: FileAttachment[];
    sending: boolean;
  };
  const [drafts, setDrafts] = createStore<Record<string, Draft>>({});
  const input = () => drafts[currentId() ?? ""]?.text ?? "";
  const attachments = () => drafts[currentId() ?? ""]?.attachments ?? [];
  const files = () => drafts[currentId() ?? ""]?.files ?? [];
  const setInput: Setter<string> = (value) => {
    const next = typeof value === "function" ? value(input()) : value;
    const id = currentId();
    if (id) setDrafts(id, { text: next });
    return next;
  };
  createEffect(() => {
    const id = currentId();
    if (id && !drafts[id]) setDrafts(id, { text: "", attachments: [], files: [], sending: false });
  });
  const [invokedSkill, setInvokedSkillSignal] = createSignal<string | null>(null);
  const setInvokedSkill = (name: string | null) => setInvokedSkillSignal(name);
  const skills = () => boot()?.skills ?? [];
  const [attaching, setAttaching] = createSignal(false);
  const [creatingSession, setCreatingSession] = createSignal(false);
  const [deletingSession, setDeletingSession] = createSignal<string | null>(null);
  const [now, setNow] = createSignal(Date.now());

  const notifyError = (error: unknown) => {
    toast(errorText(error), "danger");
  };

  const stream = usePhiStream({
    currentId,
    currentRun: () => currentRun(),
    refresh: (includeSession) => refresh(includeSession),
    notifyError,
    onRunSucceeded: scheduleSettle,
  });
  const { selection, updateSelection } = useModelSelection(boot);
  const [fusion, updateFusion] = createSignal(
    (() => {
      try {
        return localStorage.getItem("phi.fusion") !== "false";
      } catch {
        return true;
      }
    })(),
  );
  const setFusion = (enabled: boolean) => {
    updateFusion(enabled);
    try {
      localStorage.setItem("phi.fusion", String(enabled));
    } catch {
      /* Best effort. */
    }
  };

  createEffect(
    on(boot, (value) => {
      if (!value) return;
      syncPrefsFromBootstrap(value);
      env.setHostPlatform(value.platform);
      if (!untrack(currentId)) setCurrentId(value.lastSessionId);
    }),
  );
  createEffect(() => {
    const value = detail();
    if (value) stream.setPendingCalls((calls) => prunePendingCalls(calls, value));
  });

  async function refresh(includeSession = true) {
    await Promise.all([reloadBootstrap(), includeSession && reloadSession()]);
  }

  function currentRun(): Run | null {
    const runs = detail()?.session.runs ?? [];
    for (let i = runs.length - 1; i >= 0; i--) {
      if (runs[i].threadId === "main") return runs[i];
    }
    return null;
  }

  const isRunning = () => isActiveState(currentRun()?.state);
  const modeOk = () => (boot() ? boot()!.mode === "Normal" : true);
  const provider = () => {
    const bootstrap = boot();
    if (!bootstrap) return null;
    const pick = selection();
    if (pick) {
      const found = bootstrap.providers.find((candidate) => candidate.id === pick.providerId);
      if (found) return found;
    }
    return activeProviderOf(bootstrap);
  };

  const composerDisabled = () =>
    !detail() ||
    !modeOk() ||
    isRunning() ||
    !!drafts[currentId() ?? ""]?.sending ||
    !provider() ||
    !selection();
  const composerDisabledHint = () => {
    if (!modeOk()) {
      return boot()?.modeReason || t("chat.nodeNotNormal");
    }
    if (!detail()) return t("common.loading");
    if (!provider()) return t("composer.noProviderConfigured");
    return t("composer.chooseModelFirst");
  };

  async function attachPhoto(path: string): Promise<string | null> {
    const id = currentId();
    if (!id || attaching() || composerDisabled()) return null;
    setAttaching(true);
    try {
      const asset = await addImageAttachment(id, path);
      if (!drafts[id]) return null;
      setDrafts(id, "attachments", (prev) =>
        prev.some((item) => item.assetId === asset.assetId) ? prev : [...prev, asset],
      );
      return asset.assetId;
    } catch (error) {
      notifyError(error);
      return null;
    } finally {
      setAttaching(false);
    }
  }

  async function attachImages() {
    if (attaching()) return;
    const id = currentId();
    if (!id) {
      toast(t("composer.attachmentsNeedSession"), "warning");
      return;
    }

    let paths: string[];
    try {
      paths = await platform.openImages(t("composer.imagesPicker"));
    } catch (error) {
      notifyError(error);
      return;
    }
    if (paths.length === 0) return;

    setAttaching(true);
    const added: ImageAsset[] = [];
    try {
      for (const path of paths) {
        if (!drafts[id]) break;
        try {
          added.push(await addImageAttachment(id, path));
        } catch (error) {
          notifyError(error);
        }
      }
      if (added.length > 0 && drafts[id]) {
        setDrafts(id, "attachments", (prev) => {
          const seen = new Set(prev.map((asset) => asset.assetId));
          return [...prev, ...added.filter((asset) => !seen.has(asset.assetId))];
        });
      }
    } finally {
      setAttaching(false);
    }
  }

  async function attachFiles(selected: File[]) {
    const id = currentId();
    if (!id || attaching() || isRunning()) return;
    setAttaching(true);
    try {
      for (const file of selected) {
        if (file.size > 20 * 1024 * 1024) {
          notifyError(t("composer.fileTooLarge"));
          continue;
        }
        try {
          const imported = await importAttachmentBytes(id, file);
          if (!drafts[id]) continue;
          if (imported.image) setDrafts(id, "attachments", (prev) => [...prev, imported.image!]);
          else if (imported.path)
            setDrafts(id, "files", (prev) => [
              ...prev,
              { path: imported.path!, name: imported.name ?? file.name },
            ]);
        } catch (error) {
          notifyError(error);
        }
      }
    } finally {
      setAttaching(false);
    }
  }

  function removeFile(path: string) {
    const id = currentId();
    if (id) setDrafts(id, "files", (prev) => prev.filter((file) => file.path !== path));
  }

  function removeAttachment(assetId: string) {
    const id = currentId();
    if (id)
      setDrafts(id, "attachments", (prev) => prev.filter((asset) => asset.assetId !== assetId));
  }

  async function sendText(text: string, fromComposer: boolean, skill: string | null = null) {
    const id = currentId();
    const outgoing = fromComposer ? attachments() : [];
    const attachmentIds = outgoing.map((asset) => asset.assetId);
    const outgoingFiles = fromComposer ? files() : [];
    if (outgoingFiles.length)
      text = [
        text,
        ...outgoingFiles.map((file) =>
          t("composer.fileReference", { path: JSON.stringify(file.path) }),
        ),
      ]
        .filter(Boolean)
        .join("\n\n");
    if (!id || composerDisabled() || (!text && attachmentIds.length === 0)) return;
    const submitted = input();
    setDrafts(id, "sending", true);
    stream.resetStream();
    const pick = selection();
    try {
      const result = await sendMessage({
        sessionId: id,
        fusion: fusion(),
        text,
        ...(pick
          ? { providerId: pick.providerId, model: pick.modelId, thinking: pick.thinking }
          : {}),
        ...(attachmentIds.length > 0 ? { attachmentIds } : {}),
        ...(skill ? { skill } : {}),
      });
      setInvokedSkill(null);
      if (currentId() === id) stream.setStreamRunId(result.runId);
      if (fromComposer) {
        if (drafts[id].text === submitted) setDrafts(id, "text", "");
        setDrafts(id, "files", (items) =>
          items.filter((file) => !outgoingFiles.some((sent) => sent.path === file.path)),
        );
        setDrafts(id, "attachments", (items) =>
          items.filter((asset) => !attachmentIds.includes(asset.assetId)),
        );
      }
    } catch (error) {
      notifyError(error);
    } finally {
      setDrafts(id, "sending", false);
    }
    stream.scheduleRefresh();
  }

  function send() {
    if (attaching()) return;
    let text = input().trim();
    let skill = invokedSkill();
    // `/skill-name rest` is a deterministic explicit invocation; the slash
    // token leaves the visible message so the transcript reads naturally.
    const match = text.match(/^\/([A-Za-z0-9_-]{1,64})(?:\s+([\s\S]*))?$/);
    if (match) {
      const named = skills().find((entry) => entry.name === match[1]);
      if (named) {
        skill = named.name;
        setInvokedSkill(named.name);
        text = (match[2] ?? "").trim() || named.name;
        setInput(text);
      }
    }
    if (!text && attachments().length === 0 && files().length === 0) return;
    void sendText(text, true, skill);
  }

  async function handleInlineSend(text: string) {
    const value = text.trim();
    if (!value) return;
    if (isRunning()) {
      toast(t("composer.runActive"), "warning");
      return;
    }
    await sendText(value, false, null);
  }

  async function resolveApproval(approvalId: string, approved: boolean) {
    try {
      await approveCommand(approvalId, approved, null);
    } catch (error) {
      notifyError(error);
    }
    stream.scheduleRefresh();
  }

  async function cancelRun(runId: string) {
    try {
      await cancelRunCommand(runId);
    } catch (error) {
      notifyError(error);
    }
    stream.scheduleRefresh();
  }

  async function newSession() {
    if (creatingSession()) return;
    setCreatingSession(true);
    const previous = currentId();
    try {
      const summary = await createSessionCommand(null);
      if (currentId() === previous) await selectSession(summary.id);
      await refresh();
    } catch (error) {
      notifyError(error);
    } finally {
      setCreatingSession(false);
    }
  }

  async function deleteSession(id: string) {
    if (deletingSession()) return;
    const target = boot()?.sessions.find((session) => session.id === id);
    if (drafts[id]?.sending || isActiveState(target?.lastRunState)) {
      toast(t("composer.cancelActiveRun"), "warning");
      return;
    }
    setDeletingSession(id);
    try {
      await deleteSessionCommand(id);
      if (currentId() === id) {
        stream.resetStream();
        setCurrentId(null);
        nav.closeArtifact();
      }
      setDrafts(id, undefined!);
      await refresh();
      toast(t("sessions.deleted"), "success");
    } catch (error) {
      notifyError(error);
    } finally {
      setDeletingSession(null);
    }
  }

  async function renameSession(id: string, title: string) {
    const next = title.trim();
    const existing = boot()?.sessions.find((session) => session.id === id);
    if (!next || existing?.title === next) return;
    try {
      await renameSessionCommand(id, next);
      await refresh();
      toast(t("sessions.renamed"));
    } catch (error) {
      notifyError(error);
    }
  }

  function stopCurrentRun() {
    const run = currentRun();
    if (run) void cancelRun(run.id);
  }

  async function selectSession(id: string) {
    if (currentId() === id) {
      await reloadSession();
    } else {
      stream.resetStream();
      setCurrentId(id);
      nav.closeArtifact();
    }
  }

  function openArtifact(artifact: ArtifactSummary) {
    nav.openArtifact(artifact);
  }

  async function revealArtifact(path: string) {
    if (!env.capabilities().revealInFolder) {
      toast(t("artifact.revealUnsupported"), "warning");
      return;
    }
    try {
      const fullPath = await artifactAbsolutePath(path);
      await platform.revealInFolder(fullPath);
    } catch (error) {
      notifyError(error);
    }
  }

  function openUrl(url: string) {
    void platform.openExternal(url).catch(() => undefined);
  }

  const settleTimers = new Map<string, number>();

  function scheduleSettle(sessionId: string) {
    const existing = settleTimers.get(sessionId);
    if (existing !== undefined) window.clearTimeout(existing);
    settleTimers.set(
      sessionId,
      window.setTimeout(() => {
        settleTimers.delete(sessionId);
        void settleAuxiliary(sessionId).catch(() => undefined);
      }, 800),
    );
  }

  onMount(() => {
    const ticker = window.setInterval(() => setNow(Date.now()), 1000);
    const stopStream = stream.start();
    const resume = () => {
      if (document.visibilityState !== "hidden") stream.scheduleRefresh();
    };
    document.addEventListener("visibilitychange", resume);
    window.addEventListener("pageshow", resume);
    window.addEventListener("focus", resume);
    // Register listeners before reconciling: a terminal event may have arrived
    // before the webview subscribed, including after an Activity recreation.
    stream.scheduleRefresh();
    onCleanup(() => {
      document.removeEventListener("visibilitychange", resume);
      window.removeEventListener("pageshow", resume);
      window.removeEventListener("focus", resume);
      window.clearInterval(ticker);
      for (const timer of settleTimers.values()) window.clearTimeout(timer);
      settleTimers.clear();
      stopStream();
    });
  });

  const preferences = () => boot()?.preferences ?? null;

  const store: ChatStore = {
    boot,
    preferences,
    detail,
    loadError,
    currentId,
    now,
    input,
    setInput,
    invokedSkill,
    setInvokedSkill,
    skills,
    attachments,
    files,
    attachFiles,
    removeFile,
    attaching,
    attachImages,
    attachPhoto,
    removeAttachment,
    creatingSession,
    deletingSession,
    selection,
    fusion,
    setFusion,
    updateSelection,
    currentRun,
    isRunning,
    modeOk,
    composerDisabled,
    composerDisabledHint,
    streamText: stream.streamText,
    streamEnded: stream.streamEnded,
    refresh,
    newSession,
    selectSession,
    deleteSession,
    renameSession,
    send,
    handleInlineSend,
    resolveApproval,
    cancelRun,
    stopCurrentRun,
    openArtifact,
    revealArtifact,
    openUrl,
    notifyError,
  };

  return <ChatContext.Provider value={store}>{props.children}</ChatContext.Provider>;
}

export function useChat(): ChatStore {
  const store = useContext(ChatContext);
  if (!store) throw new Error("useChat must be used inside a ChatProvider");
  return store;
}
