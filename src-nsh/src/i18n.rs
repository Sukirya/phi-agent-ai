//! Bilingual translation helpers and display formatters backed by the shared
//! `src/i18n/catalog.ts` table generated in `build.rs`.

use chrono::{DateTime, Local, Utc};
use nsh_core::prelude::Signal;
use phi_contracts::artifacts::ArtifactKind;
use phi_domain::view::RunState;

#[allow(dead_code)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/resources.rs"));
}

pub use generated::icon_paths;

/// Returns the static English or Chinese string for a catalog key.
pub fn t_raw(locale: usize, key: &str) -> &'static str {
    generated::translations(key)[locale.min(1)]
}

/// Translates `key` into an owned `String` for the current `locale` (`0` = en, `1` = zh).
pub fn t(locale: usize, key: &str) -> String {
    t_raw(locale, key).to_owned()
}

/// Translates `key` and substitutes `{name}` placeholders.
pub fn t_args(locale: usize, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = t(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Translates a plural catalog entry (`0` = en, `1` = zh) with `{n}` and extra args.
pub fn t_plural(locale: usize, key: &str, count: usize, extra: &[(&str, &str)]) -> String {
    let forms = generated::plural_translations(key);
    let template = if locale >= 1 {
        forms[2]
    } else if count == 1 {
        forms[0]
    } else {
        forms[1]
    };
    let count_str = count.to_string();
    let mut text = template.replace("{n}", &count_str);
    for (name, value) in extra {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

/// Reactive translation closure for NSH text/placeholder bindings.
pub fn tx(locale: Signal<usize>, key: &'static str) -> impl Fn() -> String + 'static {
    move || t(locale.get(), key)
}

/// Formats token counts compactly (`842`, `12.6k`, `1.2M`).
pub fn format_compact_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

/// Formats byte lengths (`512 B`, `4.2 KB`, `1.5 MB`).
pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

/// Formats a millisecond duration (`450ms`, `6s`, `1m 12s`).
pub fn format_duration_ms(ms: u64) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else if ms < 60_000 {
        format!("{}s", (ms as f64 / 1_000.0).round() as u64)
    } else {
        let total_secs = ms / 1_000;
        let mins = total_secs / 60;
        let secs = total_secs % 60;
        if secs == 0 {
            format!("{mins}m")
        } else {
            format!("{mins}m {secs}s")
        }
    }
}

/// Localized thinking summary label ("Thought for 6s" or "Thought for a while").
pub fn thought_title(locale: usize, duration_ms: u64) -> String {
    if duration_ms >= 1_000 {
        let dur = format_duration_ms(duration_ms);
        t_args(locale, "format.thoughtFor", &[("duration", &dur)])
    } else {
        t(locale, "format.thoughtAWhile")
    }
}

/// Formats remaining time until `expires_at_iso` relative to `now_ms`.
/// Returns `None` if expired or unparseable.
pub fn format_countdown(expires_at_iso: &str, now_ms: i64) -> Option<String> {
    let dt = DateTime::parse_from_rfc3339(expires_at_iso).ok()?;
    let remaining_ms = dt.timestamp_millis() - now_ms;
    if remaining_ms <= 0 {
        return None;
    }
    let total_secs = (remaining_ms + 999) / 1_000;
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    if mins > 0 {
        Some(format!("{mins}:{secs:02}"))
    } else {
        Some(format!("{secs}s"))
    }
}

/// Session time-bucket classification matching the UI v2 specification.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionBucket {
    Today,
    Yesterday,
    Previous7,
    Previous30,
    Older,
}

impl SessionBucket {
    pub const ORDER: [Self; 5] = [
        Self::Today,
        Self::Yesterday,
        Self::Previous7,
        Self::Previous30,
        Self::Older,
    ];

    pub fn label_key(self) -> &'static str {
        match self {
            Self::Today => "common.today",
            Self::Yesterday => "common.yesterday",
            Self::Previous7 => "sessions.bucket.previous7",
            Self::Previous30 => "sessions.bucket.previous30",
            Self::Older => "sessions.bucket.older",
        }
    }
}

pub fn session_bucket(updated_at_iso: &str) -> SessionBucket {
    let Ok(parsed) = DateTime::parse_from_rfc3339(updated_at_iso) else {
        return SessionBucket::Older;
    };
    let local_dt = parsed.with_timezone(&Local);
    let today = Local::now().date_naive();
    let days = (today - local_dt.date_naive()).num_days();
    if days <= 0 {
        SessionBucket::Today
    } else if days == 1 {
        SessionBucket::Yesterday
    } else if days <= 7 {
        SessionBucket::Previous7
    } else if days <= 30 {
        SessionBucket::Previous30
    } else {
        SessionBucket::Older
    }
}

pub fn format_age(locale: usize, iso: &str) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(iso) else {
        return iso.to_owned();
    };
    let local_dt = parsed.with_timezone(&Local);
    let days = (Local::now().date_naive() - local_dt.date_naive()).num_days();
    if days <= 0 {
        t(locale, "common.today")
    } else if days == 1 {
        t(locale, "common.yesterday")
    } else {
        local_dt.format("%Y-%m-%d").to_string()
    }
}

pub fn now_epoch_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn protocol_label(locale: usize, protocol: &str) -> String {
    match protocol {
        "anthropic_messages" => t(locale, "providers.protocolAnthropic"),
        "openai_responses" => t(locale, "providers.protocolOpenaiResponses"),
        _ => t(locale, "providers.protocolOpenaiChat"),
    }
}

pub fn risk_tag_label(locale: usize, level: &str) -> String {
    match level {
        "high" => t(locale, "approval.riskHigh"),
        "medium" => t(locale, "approval.riskMedium"),
        _ => t(locale, "approval.riskLow"),
    }
}

pub fn artifact_kind_label(locale: usize, kind: ArtifactKind) -> String {
    match kind {
        ArtifactKind::Markdown => t(locale, "artifact.kindMarkdown"),
        ArtifactKind::Html => t(locale, "artifact.kindHtml"),
        ArtifactKind::Text => t(locale, "artifact.kindText"),
        ArtifactKind::Other => t(locale, "artifact.kindFile"),
    }
}

pub fn run_state_label(locale: usize, state: RunState) -> String {
    match state {
        RunState::Scheduled => t(locale, "status.scheduled"),
        RunState::Running => t(locale, "status.running"),
        RunState::WaitingApproval => t(locale, "status.waitingApproval"),
        RunState::Succeeded => t(locale, "status.succeeded"),
        RunState::Failed => t(locale, "status.failed"),
        RunState::Aborted => t(locale, "status.aborted"),
        RunState::AwaitingReconciliation => t(locale, "status.needsReview"),
    }
}

pub fn effort_label(locale: usize, effort: &str) -> String {
    match effort {
        "off" => t(locale, "common.effortOff"),
        "low" => t(locale, "model.effort.low"),
        "medium" => t(locale, "model.effort.medium"),
        "high" => t(locale, "model.effort.high"),
        "xhigh" => t(locale, "model.effort.xhigh"),
        "max" => t(locale, "model.effort.max"),
        other => other.to_owned(),
    }
}

pub fn platform_label(locale: usize, platform: &str) -> String {
    match platform {
        "windows" => t(locale, "settings.platform.windows"),
        "macos" => t(locale, "settings.platform.macos"),
        "linux" => t(locale, "settings.platform.linux"),
        "android" => t(locale, "settings.platform.android"),
        "ios" => t(locale, "settings.platform.ios"),
        other => other.to_owned(),
    }
}

pub fn capability_label(locale: usize, cap: &str) -> String {
    match cap {
        "prompt" => t(locale, "plugins.capability.prompt"),
        "skills" => t(locale, "plugins.capability.skills"),
        "tools" => t(locale, "plugins.capability.tools"),
        "hooks" => t(locale, "plugins.capability.hooks"),
        "connectors" => t(locale, "plugins.capability.connectors"),
        "ui" => t(locale, "plugins.capability.ui"),
        other => other.to_owned(),
    }
}
