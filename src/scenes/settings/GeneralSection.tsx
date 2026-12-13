// General settings section: appearance, language, motion, send key (pointer
// only), workspace path, and node/data-directory information.

import {
  Button,
  ChoiceRow,
  FieldRow,
  InfoRow,
  ListGroup,
  NavRow,
  SwitchRow,
  TextField,
  confirmDialog,
  toast,
} from "@rya-ui/solid";
import { Show, createEffect, createSignal, on } from "solid-js";
import { nav, type Page } from "../../app/nav";
import { useEditGuard } from "../../core/settings/editGuard";
import { env } from "../../app/env";
import { prefs, setPref, type Prefs, type MotionPref } from "../../app/prefs";
import {
  setAndroidBackgroundEnabled,
  setApprovalMode as setNodeApprovalMode,
  setLanguage as setNodeLanguage,
  setSendKey as setNodeSendKey,
  setTheme as setNodeTheme,
  setWorkspace as setNodeWorkspace,
} from "../../bridge";
import {
  IconAppearance,
  IconEnter,
  IconFolder,
  IconFolderOpen,
  IconHardDrive,
  IconInfo,
  IconLanguages,
  IconLayers,
  IconMotion,
  IconShieldAlert,
} from "../../components/Icons";
import { useChat } from "../../core/chat/ChatProvider";
import {
  normalizeApprovalMode,
  type ApprovalModePreference,
  type SendKeyPreference,
  type ThemePreference,
} from "../../core/settings/preferences";
import { errorText } from "../../errors";
import { t, type Lang } from "../../i18n";
import { platform } from "../../platform";
import { SettingsPage } from "./SettingsPage";

function platformLabel(value: string): string {
  switch (value) {
    case "windows":
      return t("settings.platform.windows");
    case "macos":
      return t("settings.platform.macos");
    case "linux":
      return t("settings.platform.linux");
    case "android":
      return t("settings.platform.android");
    case "ios":
      return t("settings.platform.ios");
    default:
      return value;
  }
}

export function GeneralSection(props: { page: Page; index?: boolean }) {
  const chat = useChat();
  const [workspace, setWorkspace] = createSignal(chat.boot()?.workspace ?? "");
  const [savingWorkspace, setSavingWorkspace] = createSignal(false);

  const [workspaceBase, setWorkspaceBase] = createSignal(workspace());
  createEffect(
    on(
      () => chat.boot()?.workspace,
      (value) => {
        if (value == null) return;
        if (workspace() === workspaceBase()) setWorkspace(value);
        setWorkspaceBase(value);
      },
    ),
  );
  useEditGuard(props.page, () => workspace().trim() !== workspaceBase());

  const themeOptions = () =>
    [
      { value: "system", label: t("settings.appearanceSystem") },
      { value: "light", label: t("settings.appearanceLight") },
      { value: "dark", label: t("settings.appearanceDark") },
    ] as const satisfies readonly { value: ThemePreference; label: string }[];

  const langOptions = () =>
    [
      { value: "zh-CN", label: t("settings.languageChinese") },
      { value: "en", label: "English" },
    ] as const satisfies readonly { value: Lang; label: string }[];

  const motionOptions = () =>
    [
      { value: "auto", label: t("settings.motionAuto") },
      { value: "full", label: t("settings.motionFull") },
      { value: "reduced", label: t("settings.motionReduced") },
    ] as const satisfies readonly { value: MotionPref; label: string }[];

  const sendKeyOptions = () =>
    [
      { value: "enter", label: "Enter" },
      { value: "mod_enter", label: env.platform() === "macos" ? "⌘ + Enter" : "Ctrl + Enter" },
    ] as const satisfies readonly { value: SendKeyPreference; label: string }[];

  const [savingPreference, setSavingPreference] = createSignal(false);
  const [pendingBackground, setPendingBackground] = createSignal<boolean | null>(null);
  const backgroundEnabled = () =>
    pendingBackground() ?? chat.boot()?.preferences.androidBackgroundEnabled ?? false;

  async function chooseBackground(enabled: boolean) {
    if (savingPreference()) return;
    const previous = backgroundEnabled();
    setSavingPreference(true);
    setPendingBackground(enabled);
    try {
      const saved = await setAndroidBackgroundEnabled(enabled);
      setPendingBackground(saved.androidBackgroundEnabled);
    } catch (error) {
      setPendingBackground(previous);
      toast(errorText(error), "danger");
    } finally {
      setSavingPreference(false);
    }
    await chat.refresh().catch(() => undefined);
  }

  const approvalMode = () => normalizeApprovalMode(chat.boot()?.preferences.approvalMode);
  const [pendingApprovalMode, setPendingApprovalMode] = createSignal<ApprovalModePreference | null>(
    null,
  );
  const currentApprovalMode = () => pendingApprovalMode() ?? approvalMode();

  const approvalOptions = () =>
    [
      { value: "standard", label: t("settings.approvalStandard") },
      { value: "full_access", label: t("settings.approvalFullAccess") },
    ] as const satisfies readonly { value: ApprovalModePreference; label: string }[];

  async function chooseApprovalMode(next: ApprovalModePreference) {
    if (next === currentApprovalMode()) return;
    if (next === "full_access") {
      const ok = await confirmDialog({
        title: t("settings.approvalConfirmTitle"),
        message: t("settings.approvalConfirmMessage"),
        confirmLabel: t("settings.approvalConfirmAction"),
        tone: "danger",
      });
      if (!ok) return;
    }
    const previous = currentApprovalMode();
    setSavingPreference(true);
    setPendingApprovalMode(next);
    try {
      await setNodeApprovalMode(next);
      await chat.refresh();
      setPendingApprovalMode(null);
    } catch (error) {
      setPendingApprovalMode(previous);
      toast(errorText(error), "danger");
    } finally {
      setSavingPreference(false);
    }
  }

  async function choosePref<K extends keyof Prefs>(
    key: K,
    next: Prefs[K],
    persist: () => Promise<unknown>,
  ) {
    const previous = prefs()[key];
    setSavingPreference(true);
    setPref(key, next);
    try {
      await persist();
      await chat.refresh();
    } catch (error) {
      setPref(key, previous);
      toast(errorText(error), "danger");
    } finally {
      setSavingPreference(false);
    }
  }

  async function pickFolder() {
    try {
      const picked = await platform.openDirectory(workspace() || undefined);
      if (picked) {
        setWorkspace(picked);
        await saveWorkspace(picked);
      }
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  async function saveWorkspace(override?: string) {
    const target = (override ?? workspace()).trim();
    if (!target || savingWorkspace()) return;
    setSavingWorkspace(true);
    try {
      const savedPath = await setNodeWorkspace(target);
      setWorkspace(savedPath);
      setWorkspaceBase(savedPath);
      await chat.refresh().catch(() => undefined);
      toast(t("settings.workspaceUpdated"), "success");
    } catch (error) {
      toast(errorText(error), "danger");
    } finally {
      setSavingWorkspace(false);
    }
  }

  async function openDataDir() {
    const dir = chat.boot()?.dataDir;
    if (!dir) return;
    try {
      await platform.revealInFolder(dir);
    } catch (error) {
      toast(errorText(error), "danger");
    }
  }

  const workspaceDirty = () => workspace().trim() !== (chat.boot()?.workspace ?? "");

  return (
    <SettingsPage
      busy={savingPreference() || savingWorkspace()}
      title={
        props.index && env.frame() === "stack" ? t("settings.title") : t("settings.generalTitle")
      }
      description={t("settings.generalDescription")}
    >
      <Show when={props.index && env.frame() === "stack"}>
        <ListGroup title={t("settings.group.models")}>
          <NavRow title={t("providers.title")} onClick={() => nav.showSection("providers")} />
          <NavRow title={t("roles.title")} onClick={() => nav.showSection("roles")} />
          <NavRow title={t("memory.title")} onClick={() => nav.showSection("memory")} />
        </ListGroup>
        <ListGroup title={t("settings.group.extensions")}>
          <NavRow title={t("plugins.title")} onClick={() => nav.showSection("plugins")} />
          <NavRow title={t("connectors.title")} onClick={() => nav.showSection("connectors")} />
        </ListGroup>
      </Show>
      <ListGroup title={t("settings.interface")}>
        <ChoiceRow
          icon={<IconAppearance />}
          title={t("settings.appearance")}
          description={t("settings.appearanceDescription")}
          value={prefs().theme}
          options={themeOptions()}
          onChange={(value) => void choosePref("theme", value, () => setNodeTheme(value))}
        />
        <ChoiceRow
          icon={<IconLanguages />}
          title={t("settings.language")}
          description={t("settings.languageDescription")}
          value={prefs().lang}
          options={langOptions()}
          onChange={(value) => void choosePref("lang", value, () => setNodeLanguage(value))}
        />
        <ChoiceRow
          icon={<IconMotion />}
          title={t("settings.motion")}
          description={t("settings.motionDescription")}
          value={prefs().motion}
          options={motionOptions()}
          onChange={(value) => setPref("motion", value)}
        />
        <Show when={env.input() === "pointer"}>
          <ChoiceRow
            icon={<IconEnter />}
            title={t("settings.sendWith")}
            description={t("settings.sendWithDescription")}
            value={prefs().sendKey}
            options={sendKeyOptions()}
            onChange={(value) => void choosePref("sendKey", value, () => setNodeSendKey(value))}
          />
        </Show>
      </ListGroup>

      <Show when={env.platform() === "android"}>
        <ListGroup title={t("settings.androidBackgroundGroup")}>
          <SwitchRow
            title={t("settings.androidBackground")}
            description={t("settings.androidBackgroundHint")}
            checked={backgroundEnabled()}
            disabled={savingPreference()}
            onChange={(value) => void chooseBackground(value)}
          />
        </ListGroup>
      </Show>

      <ListGroup
        title={t("settings.approvals")}
        footer={
          currentApprovalMode() === "full_access"
            ? t("settings.approvalFullAccessNote")
            : t("settings.approvalStandardNote")
        }
      >
        <ChoiceRow
          icon={<IconShieldAlert />}
          title={t("settings.approvalMode")}
          description={t("settings.approvalDescription")}
          value={currentApprovalMode()}
          options={approvalOptions()}
          onChange={(value) => void chooseApprovalMode(value)}
        />
      </ListGroup>

      <ListGroup title={t("settings.workspace")} footer={t("settings.workspaceDescription")}>
        <FieldRow icon={<IconFolder />} title={t("settings.projectFolder")} stacked>
          <fieldset class="workspace-field-row" disabled={savingWorkspace()}>
            <TextField
              value={workspace()}
              onInput={setWorkspace}
              mono
              aria-label={t("settings.workspacePath")}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  void saveWorkspace();
                }
              }}
            />
            <Show when={env.capabilities().revealInFolder}>
              <Button
                variant="secondary"
                icon={<IconFolderOpen />}
                onClick={() => void pickFolder()}
              >
                {t("settings.choose")}
              </Button>
            </Show>
            <Button
              variant="primary"
              loading={savingWorkspace()}
              disabled={!workspace().trim() || !workspaceDirty()}
              onClick={() => void saveWorkspace()}
            >
              {t("common.save")}
            </Button>
          </fieldset>
        </FieldRow>
      </ListGroup>

      <ListGroup title={t("settings.about")}>
        <InfoRow
          icon={<IconInfo />}
          title={t("settings.version")}
          value={chat.boot()?.version || "—"}
          mono
        />
        <InfoRow
          icon={<IconLayers />}
          title={t("settings.node")}
          value={chat.boot()?.nodeId || "—"}
          mono
        />
        <Show when={chat.boot()?.platform}>
          {(p) => <InfoRow title={t("settings.platform")} value={platformLabel(p())} />}
        </Show>
        <InfoRow
          icon={<IconHardDrive />}
          title={t("settings.dataDirectory")}
          value={chat.boot()?.dataDir || "—"}
          mono
          trailing={
            <Show when={env.capabilities().revealInFolder && chat.boot()?.dataDir}>
              <Button
                size="sm"
                variant="secondary"
                icon={<IconFolderOpen />}
                onClick={() => void openDataDir()}
              >
                {t("common.openFolder")}
              </Button>
            </Show>
          }
        />
      </ListGroup>
    </SettingsPage>
  );
}
