use std::collections::BTreeMap;

use phi_domain::contracts::auxiliary::{
    AuxiliaryRoleInput, AuxiliaryRoleView, DecisionConfigInput, DecisionQuestion, DecisionRequest,
    DecisionResponse, DecisionStatus, DreamReport, DreamStatusView, MaintenanceReport,
    SettleReport,
};
use phi_i18n as i18n;

use crate::node::Node;

impl Node {
    pub fn decision_status(&self) -> Option<DecisionStatus> {
        self.decision.as_ref().map(|decision| decision.status())
    }

    pub fn configure_decision(&self, input: DecisionConfigInput) -> Result<DecisionStatus, String> {
        self.require_writable()?;
        self.decision
            .as_ref()
            .ok_or_else(|| i18n::t("The decision model is not available"))?
            .configure(input)
    }

    pub async fn test_decision(&self, state: &str) -> Result<DecisionResponse, String> {
        self.require_writable()?;
        let decision = self
            .decision
            .as_ref()
            .ok_or_else(|| i18n::t("The decision model is not available"))?;
        let mut questions = BTreeMap::new();
        questions.insert(
            "probe".to_string(),
            DecisionQuestion::Noul {
                instructions: "Is this a safe, well-formed test decision?".to_string(),
            },
        );
        decision
            .evaluate(
                DecisionRequest {
                    point: "probe".to_string(),
                    state: state.to_string(),
                    questions,
                    session_id: None,
                    run_id: None,
                },
                tokio_util::sync::CancellationToken::new(),
            )
            .await
    }

    pub fn auxiliary_roles(&self) -> Vec<AuxiliaryRoleView> {
        self.auxiliary
            .as_ref()
            .map(|auxiliary| auxiliary.roles())
            .unwrap_or_default()
    }

    pub fn set_auxiliary_role(
        &self,
        role: &str,
        input: AuxiliaryRoleInput,
    ) -> Result<AuxiliaryRoleView, String> {
        self.require_writable()?;
        self.auxiliary
            .as_ref()
            .ok_or_else(|| i18n::t("Auxiliary models are not available"))?
            .set_role(role, input)
    }

    pub fn clear_auxiliary_role(&self, role: &str) -> Result<bool, String> {
        self.require_writable()?;
        self.auxiliary
            .as_ref()
            .ok_or_else(|| i18n::t("Auxiliary models are not available"))?
            .clear_role(role)
    }

    pub async fn settle_auxiliary(&self, session_id: &str) -> SettleReport {
        let mut report = SettleReport::default();
        let Some(auxiliary) = self.auxiliary.as_ref() else {
            return report;
        };
        if !self.writable {
            report.warnings.push(i18n::t("The node is read-only"));
            return report;
        }
        let cancel = tokio_util::sync::CancellationToken::new();
        if auxiliary.title_ready() {
            match auxiliary.suggest_title(session_id, cancel.clone()).await {
                Ok(title) => report.title = title,
                Err(error) => report.warnings.push(error),
            }
        }
        let project = self.config.snapshot().workspace;
        if auxiliary.dream_ready() {
            if auxiliary.dream_due() {
                match auxiliary
                    .dream_memory(
                        project,
                        None,
                        true,
                        "threshold",
                        phi_plugins::memory::dream::DEFAULT_TRANSCRIPTS,
                        cancel,
                    )
                    .await
                {
                    Ok(dream) => report.dream = Some(dream),
                    Err(error) => report.warnings.push(error),
                }
            }
        } else if auxiliary.maintenance_due(project.as_deref()) {
            match auxiliary
                .maintain_memory(project, false, "threshold", cancel)
                .await
            {
                Ok(maintenance) => report.maintenance = Some(maintenance),
                Err(error) => report.warnings.push(error),
            }
        }
        report
    }

    pub async fn maintain_memory(
        &self,
        project_id: Option<&str>,
        dry_run: bool,
        trigger: &str,
    ) -> Result<MaintenanceReport, String> {
        self.require_writable()?;
        let auxiliary = self
            .auxiliary
            .as_ref()
            .ok_or_else(|| i18n::t("Auxiliary models are not available"))?;
        auxiliary
            .maintain_memory(
                project_id.map(str::to_string),
                dry_run,
                trigger,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
    }

    pub fn dream_status(&self) -> Option<DreamStatusView> {
        self.auxiliary
            .as_ref()
            .map(|auxiliary| auxiliary.dream_status())
    }

    pub async fn dream_memory(
        &self,
        project_id: Option<&str>,
        instructions: Option<String>,
        apply: bool,
        trigger: &str,
        max_transcripts: usize,
    ) -> Result<DreamReport, String> {
        self.require_writable()?;
        let auxiliary = self
            .auxiliary
            .as_ref()
            .ok_or_else(|| i18n::t("Auxiliary models are not available"))?;
        auxiliary
            .dream_memory(
                project_id.map(str::to_string),
                instructions,
                apply,
                trigger,
                max_transcripts,
                tokio_util::sync::CancellationToken::new(),
            )
            .await
    }
}
