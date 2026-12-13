use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use phi_contracts::auxiliary::{
    AUX_MEMORY_MAINTENANCE, MaintenanceProposalView, MaintenanceReport,
};
use phi_contracts::memory::{MemoryAddRequest, MemoryListFilter, MemoryPort, Principal};
use phi_domain::memory::{MemoryRecord, MemoryScope, MemoryState};
use phi_i18n as i18n;

use super::AuxiliaryPlugin;

const MAINTENANCE_FACT_THRESHOLD: u64 = 20;
const MAX_MAINTENANCE_FACTS: usize = 200;
const MAX_MAINTENANCE_CHARS: usize = 60_000;
const MAX_FACT_CHARS: usize = 2_000;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub(super) struct MaintenanceState {
    pub(super) last_fact_count: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_run_at: Option<String>,
}

impl AuxiliaryPlugin {
    pub(super) fn principal(&self, project_id: Option<&str>) -> Option<Principal> {
        let session = self.deps.session.clone();
        Some(Principal {
            user_id: session.node_id(),
            project_id: project_id.map(str::to_string),
            agent_id: Some("maintenance".to_string()),
            run_id: None,
        })
    }

    pub(super) fn active_facts(
        &self,
        project_id: Option<&str>,
    ) -> Result<(Principal, Vec<MemoryRecord>, u64), String> {
        let memory: Arc<dyn MemoryPort> = self
            .deps
            .memory
            .clone()
            .ok_or_else(|| i18n::t("Memory store is not available"))?;
        let principal = self
            .principal(project_id)
            .ok_or_else(|| i18n::t("Session store is not available"))?;
        let stats = memory.stats(&principal)?;
        let mut records = memory.list(
            &principal,
            &MemoryListFilter {
                user_id: principal.user_id.clone(),
                text: None,
                scopes: Vec::new(),
                states: vec![MemoryState::Active],
                project_id: project_id.map(str::to_string),
                run_id: None,
                limit: MAX_MAINTENANCE_FACTS,
                offset: 0,
            },
        )?;
        let user_facts = memory.list(
            &principal,
            &MemoryListFilter {
                user_id: principal.user_id.clone(),
                text: None,
                scopes: vec![MemoryScope::User],
                states: vec![MemoryState::Active],
                project_id: None,
                run_id: None,
                limit: MAX_MAINTENANCE_FACTS,
                offset: 0,
            },
        )?;
        for record in user_facts {
            if !records.iter().any(|existing| existing.id == record.id) {
                records.push(record);
            }
        }
        Ok((principal, records, stats.active))
    }

    pub(super) fn is_maintenance_due(&self, project_id: Option<&str>) -> bool {
        if !self.role_ready(AUX_MEMORY_MAINTENANCE) {
            return false;
        }
        let Ok((_, _, active)) = self.active_facts(project_id) else {
            return false;
        };
        let last = self.maintenance.snapshot().last_fact_count;
        active >= last.saturating_add(MAINTENANCE_FACT_THRESHOLD)
    }

    pub(super) async fn run_maintenance(
        &self,
        project_id: Option<String>,
        dry_run: bool,
        trigger: &str,
        cancel: CancellationToken,
    ) -> Result<MaintenanceReport, String> {
        if !self.role_ready(AUX_MEMORY_MAINTENANCE) {
            return Err(i18n::t("The memory maintenance role is not ready"));
        }
        let memory: Arc<dyn MemoryPort> = self
            .deps
            .memory
            .clone()
            .ok_or_else(|| i18n::t("Memory store is not available"))?;
        let (principal, records, active) = self.active_facts(project_id.as_deref())?;
        let _ = self.bus.publish(
            "node",
            "plugin-auxiliary",
            &phi_domain::events::DomainEvent::MemoryMaintenanceStarted {
                trigger: trigger.to_string(),
                batch_size: records.len() as u64,
                dry_run,
            },
        );
        if records.is_empty() {
            let report = MaintenanceReport {
                trigger: trigger.to_string(),
                dry_run,
                skipped: vec![i18n::t("No active facts to maintain")],
                ..Default::default()
            };
            if !dry_run {
                self.mark_maintained(active)?;
            }
            return Ok(report);
        }
        let mut budget = MAX_MAINTENANCE_CHARS;
        let mut payload = Vec::new();
        let mut included = Vec::new();
        for record in &records {
            let fact: String = record.fact.chars().take(MAX_FACT_CHARS).collect();
            let line = json!({
                "id": record.id,
                "scope": record.scope.as_str(),
                "trust": record.source_trust.as_str(),
                "confidence": record.confidence,
                "fact": fact,
            });
            let size = line.to_string().chars().count();
            if size > budget && !payload.is_empty() {
                break;
            }
            budget = budget.saturating_sub(size);
            payload.push(line);
            included.push(record.clone());
        }
        let system = "You maintain an agent's long-term memory. Given active facts as JSON, return ONLY a JSON object: \
            {\"operations\":[{\"op\":\"merge\",\"ids\":[\"id\",\"id\"],\"fact\":\"merged fact\",\"reason\":\"...\"}, \
            {\"op\":\"supersede\",\"oldId\":\"id\",\"fact\":\"new fact\",\"reason\":\"...\"}, \
            {\"op\":\"correct\",\"id\":\"id\",\"fact\":\"corrected fact\",\"reason\":\"...\"}, \
            {\"op\":\"invalidate\",\"id\":\"id\",\"reason\":\"...\"}]}. \
            Never emit forget. Only merge clear duplicates; only supersede when a fact is clearly outdated. \
            Keep facts short and self-contained. Do not invent ids.";
        let user = format!(
            "Active facts:\n{}",
            serde_json::to_string(&payload).unwrap_or_else(|_| "[]".to_string())
        );
        let response = self
            .call_role(
                AUX_MEMORY_MAINTENANCE,
                "memory_maintenance",
                system,
                &user,
                4_096,
                Duration::from_secs(120),
                None,
                cancel,
            )
            .await?;
        let operations = parse_operations(&response)?;
        let kinds: Vec<String> = {
            let mut kinds: Vec<String> = operations
                .iter()
                .filter_map(|operation| operation.get("op").and_then(Value::as_str))
                .map(str::to_string)
                .collect();
            kinds.sort();
            kinds.dedup();
            kinds
        };
        let _ = self.bus.publish(
            "node",
            "plugin-auxiliary",
            &phi_domain::events::DomainEvent::MemoryMaintenanceProposed {
                proposal_count: operations.len() as u64,
                kinds,
            },
        );

        let by_id: BTreeMap<&str, &MemoryRecord> = included
            .iter()
            .map(|record| (record.id.as_str(), record))
            .collect();
        let mut report = MaintenanceReport {
            trigger: trigger.to_string(),
            dry_run,
            proposals: operations.len() as u64,
            ..Default::default()
        };
        for operation in operations {
            apply_operation(
                &memory,
                &principal,
                &by_id,
                &operation,
                dry_run,
                &mut report,
            );
        }
        let _ = self.bus.publish(
            "node",
            "plugin-auxiliary",
            &phi_domain::events::DomainEvent::MemoryMaintenanceApplied {
                applied: report.applied,
                pending: report.pending.len() as u64,
                reason: if dry_run {
                    "dry run".to_string()
                } else {
                    trigger.to_string()
                },
            },
        );
        if !dry_run {
            self.mark_maintained(active)?;
        }
        self.log.info(&format!(
            "memory maintenance: {} proposals, {} applied, {} pending",
            report.proposals,
            report.applied,
            report.pending.len()
        ));
        Ok(report)
    }
}

fn apply_operation(
    memory: &Arc<dyn MemoryPort>,
    principal: &Principal,
    by_id: &BTreeMap<&str, &MemoryRecord>,
    operation: &Value,
    dry_run: bool,
    report: &mut MaintenanceReport,
) {
    let Some(op) = operation.get("op").and_then(Value::as_str) else {
        report.skipped.push(i18n::t("Operation has no op field"));
        return;
    };
    let reason = operation
        .get("reason")
        .and_then(Value::as_str)
        .unwrap_or("maintenance")
        .to_string();
    match op {
        "merge" => {
            let ids: Vec<String> = operation
                .get("ids")
                .and_then(Value::as_array)
                .map(|values| {
                    values
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default();
            let fact = operation
                .get("fact")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            if ids.len() < 2 || fact.is_empty() {
                report.skipped.push(i18n::t("Invalid merge operation"));
                return;
            }
            let mut selected = Vec::new();
            let mut missing = false;
            for id in &ids {
                match by_id.get(id.as_str()) {
                    Some(record) => selected.push((*record).clone()),
                    None => missing = true,
                }
            }
            if missing || fact.chars().count() > MAX_FACT_CHARS {
                report
                    .skipped
                    .push(i18n::t("Merge references an unknown or oversized fact"));
                return;
            }
            if selected
                .iter()
                .any(|record| record.scope == MemoryScope::User)
            {
                report.pending.push(MaintenanceProposalView {
                    op: op.to_string(),
                    ids,
                    reason,
                });
                return;
            }
            if dry_run {
                report.pending.push(MaintenanceProposalView {
                    op: op.to_string(),
                    ids,
                    reason,
                });
                return;
            }
            let first = &selected[0];
            let request = MemoryAddRequest {
                fact: fact.clone(),
                scope: first.scope,
                source_trust: first.source_trust,
                confidence: Some(first.confidence),
                valid_from: first.valid_from.clone(),
                valid_to: first.valid_to.clone(),
                episode: None,
                reason: Some(reason.clone()),
            };
            match memory.supersede(principal, &first.id, request, &reason) {
                Ok(_) => {
                    for record in selected.iter().skip(1) {
                        let _ = memory.invalidate(principal, &record.id, &reason);
                    }
                    report.applied += 1;
                }
                Err(error) => {
                    report.skipped.push(error);
                }
            }
        }
        "supersede" => {
            let old_id = operation
                .get("oldId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let fact = operation
                .get("fact")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .trim()
                .to_string();
            let Some(old) = by_id.get(old_id) else {
                report
                    .skipped
                    .push(i18n::t("Supersede references an unknown fact"));
                return;
            };
            if fact.is_empty() || fact.chars().count() > MAX_FACT_CHARS {
                report.skipped.push(i18n::t("Invalid supersede operation"));
                return;
            }
            if old.scope == MemoryScope::User {
                report.pending.push(MaintenanceProposalView {
                    op: op.to_string(),
                    ids: vec![old_id.to_string()],
                    reason,
                });
                return;
            }
            if dry_run {
                report.pending.push(MaintenanceProposalView {
                    op: op.to_string(),
                    ids: vec![old_id.to_string()],
                    reason,
                });
                return;
            }
            let request = MemoryAddRequest {
                fact,
                scope: old.scope,
                source_trust: old.source_trust,
                confidence: Some(old.confidence),
                valid_from: old.valid_from.clone(),
                valid_to: old.valid_to.clone(),
                episode: None,
                reason: Some(reason.clone()),
            };
            match memory.supersede(principal, old_id, request, &reason) {
                Ok(_) => report.applied += 1,
                Err(error) => report.skipped.push(error),
            }
        }
        "correct" | "invalidate" => {
            let id = operation
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default();
            report.pending.push(MaintenanceProposalView {
                op: op.to_string(),
                ids: if id.is_empty() {
                    Vec::new()
                } else {
                    vec![id.to_string()]
                },
                reason,
            });
        }
        "forget" => {
            report
                .skipped
                .push(i18n::t("Forget is never performed automatically"));
        }
        other => {
            report.skipped.push(i18n::t_args(
                "Unknown maintenance operation: {op}",
                &[("op", other.to_string())],
            ));
        }
    }
}

fn parse_operations(text: &str) -> Result<Vec<Value>, String> {
    let start = text
        .find('{')
        .ok_or_else(|| i18n::t("The memory maintenance model returned no JSON object"))?;
    let end = text
        .rfind('}')
        .ok_or_else(|| i18n::t("The memory maintenance model returned incomplete JSON"))?;
    let value: Value = serde_json::from_str(&text[start..=end]).map_err(|error| {
        i18n::t_args(
            "The memory maintenance response is not valid JSON: {error}",
            &[("error", error.to_string())],
        )
    })?;
    value
        .get("operations")
        .and_then(Value::as_array)
        .cloned()
        .ok_or_else(|| i18n::t("The memory maintenance response has no operations array"))
}
