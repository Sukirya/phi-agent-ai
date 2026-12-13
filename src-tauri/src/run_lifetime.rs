#[cfg(any(target_os = "android", test))]
#[derive(Default)]
pub struct BackgroundWork {
    pending: usize,
    runs: Vec<String>,
}

#[cfg(any(target_os = "android", test))]
impl BackgroundWork {
    pub const fn new() -> Self {
        Self {
            pending: 0,
            runs: Vec::new(),
        }
    }

    pub fn reserve(&mut self) {
        self.pending += 1;
    }

    pub fn release(&mut self) {
        self.pending = self.pending.saturating_sub(1);
    }

    pub fn update(&mut self, id: &str, active: bool) -> bool {
        if self.pending == 0 && self.runs.is_empty() {
            return false;
        }
        if active {
            if !self.runs.iter().any(|run| run == id) {
                self.runs.push(id.to_string());
            }
            true
        } else if let Some(index) = self.runs.iter().position(|run| run == id) {
            self.runs.swap_remove(index);
            true
        } else {
            false
        }
    }

    pub fn ids(&self) -> Vec<String> {
        self.runs.clone()
    }
}
pub fn transition(payload: &serde_json::Value) -> Option<(&str, bool)> {
    let active = match payload.get("type")?.as_str()? {
        "RunScheduled" => true,
        "RunSucceeded"
        | "RunFailed"
        | "RunAborted"
        | "RunAwaitingReconciliation"
        | "RunInterrupted" => false,
        _ => return None,
    };
    Some((payload.get("runId")?.as_str()?, active))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn background_work_is_opt_in_and_drains_after_disable() {
        let mut work = BackgroundWork::new();
        assert!(!work.update("foreground", true));
        assert!(!work.update("foreground", false));
        assert!(work.ids().is_empty());
        work.reserve();
        assert!(work.update("parent", true));
        work.release();
        assert!(work.update("child", true));
        assert!(work.update("parent", false));
        assert_eq!(work.ids(), vec!["child"]);
        assert!(work.update("child", false));
        assert!(!work.update("next-foreground", true));
    }

    #[test]
    fn failed_and_fast_sends_balance_reservations() {
        let mut work = BackgroundWork::new();
        work.reserve();
        work.release();
        assert!(!work.update("after-failure", true));
        work.reserve();
        work.reserve();
        assert!(work.update("fast", true));
        assert!(work.update("fast", false));
        work.release();
        assert!(work.update("other", true));
        work.release();
        assert!(work.update("other", false));
        assert!(!work.update("idle", true));
    }

    #[test]
    fn all_terminal_events_release_work_but_waiting_does_not() {
        assert_eq!(
            transition(&json!({"type": "RunScheduled", "runId": "a"})),
            Some(("a", true))
        );
        for kind in [
            "RunSucceeded",
            "RunFailed",
            "RunAborted",
            "RunAwaitingReconciliation",
            "RunInterrupted",
        ] {
            assert_eq!(
                transition(&json!({"type": kind, "runId": "a"})),
                Some(("a", false))
            );
        }
        for kind in ["RunWaitingApproval", "ModelCallReturned", "MessageAppended"] {
            assert_eq!(transition(&json!({"type": kind, "runId": "a"})), None);
        }
        assert_eq!(transition(&json!({"type": "RunScheduled"})), None);
    }
}
