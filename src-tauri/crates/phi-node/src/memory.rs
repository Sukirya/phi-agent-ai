use std::path::PathBuf;
use std::sync::Arc;

use phi_domain::contracts::memory::{
    ForgetReport, ForgetSelector, MemoryAddOutcome, MemoryAddRequest, MemoryHit, MemoryListFilter,
    MemoryQuery, MemoryStats, Principal,
};
use phi_domain::memory::{Episode, MemoryRecord};
use phi_i18n as i18n;

use crate::compose::memory_database_path;
use crate::node::Node;

impl Node {
    fn principal(&self) -> Principal {
        let project = self
            .explicit_workspace
            .clone()
            .or_else(|| self.config.snapshot().workspace.map(PathBuf::from))
            .unwrap_or_else(|| self.workspace.clone());
        Principal {
            user_id: self.node_id.clone(),
            project_id: Some(project.to_string_lossy().to_string()),
            agent_id: Some("main".to_string()),
            run_id: None,
        }
    }

    fn memory_port(&self) -> Result<Arc<phi_plugins::memory::MemoryPlugin>, String> {
        self.memory
            .clone()
            .ok_or_else(|| i18n::t("Memory is not available"))
    }

    fn memory_read_port(&self) -> Result<Option<Arc<phi_plugins::memory::MemoryPlugin>>, String> {
        if let Some(port) = self.memory.clone() {
            return Ok(Some(port));
        }
        if !self.writable && !memory_database_path(&self.data_dir).exists() {
            return Ok(None);
        }
        Err(i18n::t("Memory is not available"))
    }

    pub fn memory_add(&self, request: MemoryAddRequest) -> Result<MemoryAddOutcome, String> {
        self.require_writable()?;
        self.memory_port()?.add(&self.principal(), request)
    }

    pub fn memory_search(&self, query: MemoryQuery) -> Result<Vec<MemoryHit>, String> {
        match self.memory_read_port()? {
            Some(port) => port.search(&self.principal(), &query),
            None => Ok(Vec::new()),
        }
    }

    pub fn memory_list(&self, filter: MemoryListFilter) -> Result<Vec<MemoryRecord>, String> {
        match self.memory_read_port()? {
            Some(port) => port.list(&self.principal(), &filter),
            None => Ok(Vec::new()),
        }
    }

    pub fn memory_get(&self, id: &str) -> Result<Option<MemoryRecord>, String> {
        match self.memory_read_port()? {
            Some(port) => port.get(&self.principal(), id),
            None => Ok(None),
        }
    }

    pub fn memory_episode(&self, id: &str) -> Result<Option<Episode>, String> {
        match self.memory_read_port()? {
            Some(port) => port.episode(&self.principal(), id),
            None => Ok(None),
        }
    }

    pub fn memory_invalidate(&self, id: &str, reason: &str) -> Result<(), String> {
        self.require_writable()?;
        self.memory_port()?
            .invalidate(&self.principal(), id, reason)
    }

    pub fn memory_supersede(
        &self,
        old_id: &str,
        request: MemoryAddRequest,
        reason: &str,
    ) -> Result<MemoryAddOutcome, String> {
        self.require_writable()?;
        self.memory_port()?
            .supersede(&self.principal(), old_id, request, reason)
    }

    pub fn memory_correct(
        &self,
        id: &str,
        corrected_fact: &str,
        reason: &str,
    ) -> Result<MemoryAddOutcome, String> {
        self.require_writable()?;
        self.memory_port()?
            .correct(&self.principal(), id, corrected_fact, reason)
    }

    pub fn memory_forget(
        &self,
        selector: ForgetSelector,
        reason: &str,
    ) -> Result<ForgetReport, String> {
        self.require_writable()?;
        let report = self
            .memory_port()?
            .forget(&self.principal(), selector, reason)?;
        if report.records > 0 || report.episodes > 0 {
            let dreams = self.data_dir.join("memory").join("dreams");
            match std::fs::remove_dir_all(&dreams) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => {
                    return Err(i18n::t_args(
                        "Memory was forgotten, but the dream store could not be removed: {error}",
                        &[("error", error.to_string())],
                    ));
                }
            }
        }
        Ok(report)
    }

    pub fn memory_stats(&self) -> Result<MemoryStats, String> {
        match self.memory_read_port()? {
            Some(port) => port.stats(&self.principal()),
            None => Ok(MemoryStats::default()),
        }
    }
}
