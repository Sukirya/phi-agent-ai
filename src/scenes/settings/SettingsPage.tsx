import { Button } from "@rya-ui/solid";
import { errorText } from "../../errors";
import { Show, type JSX } from "solid-js";
import { env } from "../../app/env";
import { nav } from "../../app/nav";
import { IconChevronLeft, IconChevronRight } from "../../components/Icons";
import { CaptionButtons } from "../../frames/WindowChrome";
import { t } from "../../i18n";

export interface SettingsPageProps {
  title: string;
  busy?: boolean;
  error?: unknown;
  retry?: () => void;
  description?: string;

  parentTitle?: string;

  action?: JSX.Element;
  children: JSX.Element;
}

export function SettingsPage(props: SettingsPageProps) {
  return (
    <div class="settings-page">
      <Show
        when={env.frame() === "stack"}
        fallback={
          <div class="settings-split-bar" data-tauri-drag-region="">
            <Show when={props.parentTitle}>
              <nav class="settings-breadcrumb" aria-label={t("settings.breadcrumb")}>
                <button type="button" class="breadcrumb-link" onClick={() => nav.back()}>
                  {props.parentTitle}
                </button>
                <span class="breadcrumb-sep" aria-hidden="true">
                  <IconChevronRight />
                </span>
                <span class="breadcrumb-current">{props.title}</span>
              </nav>
            </Show>
            <CaptionButtons />
          </div>
        }
      >
        <header class="settings-stack-bar">
          <button
            type="button"
            class="stack-back-btn"
            data-stack-back=""
            onClick={() => nav.back()}
          >
            <IconChevronLeft />
            <span>{props.parentTitle ?? t("settings.title")}</span>
          </button>
          <h1 class="settings-stack-title">{props.title}</h1>
          <div class="settings-stack-trail">{props.action}</div>
        </header>
      </Show>

      <div class="settings-scroll">
        <div class="settings-column">
          <Show when={env.frame() === "split"}>
            <header class="settings-head">
              <div class="settings-head-copy">
                <h1 class="settings-title">{props.title}</h1>
                <Show when={props.description}>
                  <p class="settings-desc">{props.description}</p>
                </Show>
              </div>
              <Show when={props.action}>
                <div class="settings-head-action">{props.action}</div>
              </Show>
            </header>
          </Show>

          <Show
            when={!props.error}
            fallback={
              <div class="settings-empty" role="alert">
                <p>{errorText(props.error)}</p>
                <Button onClick={props.retry}>{t("common.retry")}</Button>
              </div>
            }
          >
            <fieldset class="settings-groups" disabled={props.busy}>
              {props.children}
            </fieldset>
          </Show>
        </div>
      </div>
    </div>
  );
}
