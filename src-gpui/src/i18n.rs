use chrono::{DateTime, Local, Utc};
use phi_contracts::artifacts::ArtifactKind;
use phi_domain::view::RunState;

#[allow(dead_code)]
mod generated {
    include!(concat!(env!("OUT_DIR"), "/resources.rs"));
}

pub fn t_raw(locale: usize, key: &str) -> &'static str {
    generated::translations(key)[locale.min(1)]
}

pub fn t(locale: usize, key: &str) -> String {
    t_raw(locale, key).to_owned()
}

pub fn t_args(locale: usize, key: &str, args: &[(&str, &str)]) -> String {
    let mut text = t(locale, key);
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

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

pub fn locale_index(language: &str) -> usize {
    if language.to_ascii_lowercase().starts_with("zh") {
        1
    } else {
        0
    }
}

pub fn now_epoch_ms() -> i64 {
    Utc::now().timestamp_millis()
}

pub fn format_compact_tokens(tokens: u64) -> String {
    if tokens >= 1_000_000 {
        format!("{:.1}M", tokens as f64 / 1_000_000.0)
    } else if tokens >= 1_000 {
        format!("{:.1}k", tokens as f64 / 1_000.0)
    } else {
        tokens.to_string()
    }
}

pub fn format_file_size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.1} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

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

pub fn thought_title(locale: usize, duration_ms: u64) -> String {
    if duration_ms >= 1_000 {
        let dur = format_duration_ms(duration_ms);
        t_args(locale, "chat.thoughtFor", &[("duration", &dur)])
    } else {
        t(locale, "chat.thought")
    }
}

pub fn format_relative_time(locale: usize, timestamp: &str, now_ms: i64) -> String {
    let Ok(parsed) = DateTime::parse_from_rfc3339(timestamp) else {
        return String::new();
    };
    let diff_secs = ((now_ms - parsed.timestamp_millis()) / 1_000).max(0);
    if diff_secs < 60 {
        return if locale >= 1 {
            "刚刚".to_owned()
        } else {
            "just now".to_owned()
        };
    }
    if diff_secs < 3_600 {
        let m = diff_secs / 60;
        return if locale >= 1 {
            format!("{m} 分钟前")
        } else {
            format!("{m}m ago")
        };
    }
    if diff_secs < 86_400 {
        let h = diff_secs / 3_600;
        return if locale >= 1 {
            format!("{h} 小时前")
        } else {
            format!("{h}h ago")
        };
    }
    let local = parsed.with_timezone(&Local);
    local.format("%m-%d").to_string()
}

pub fn run_state_label(locale: usize, state: RunState) -> String {
    match state {
        RunState::Running => t(locale, "chat.statusRunning"),
        RunState::WaitingApproval => t(locale, "chat.statusWaitingApproval"),
        RunState::Completed => t(locale, "chat.statusCompleted"),
        RunState::Failed => t(locale, "chat.statusFailed"),
        RunState::Cancelled => t(locale, "chat.statusCancelled"),
    }
}

pub fn artifact_kind_label(locale: usize, kind: &ArtifactKind) -> String {
    match kind {
        ArtifactKind::Markdown => t(locale, "artifact.kindMarkdown"),
        ArtifactKind::Code => t(locale, "artifact.kindCode"),
        ArtifactKind::Text => t(locale, "artifact.kindText"),
        ArtifactKind::Html => t(locale, "artifact.kindHtml"),
        ArtifactKind::Image => t(locale, "artifact.kindImage"),
        ArtifactKind::File => t(locale, "artifact.kindFile"),
    }
}
