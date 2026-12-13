//! Typed navigation stack shared by `SplitFrame` and `StackFrame`.
//!
//! Chat is always the permanent root (an empty stack). Pushing settings,
//! editors, or an artifact viewer projects naturally into both wide split
//! layouts and narrow stacked layouts, and `back()` is the single unwind path
//! for Escape, back buttons, and Android system back gestures.

use nsh_core::prelude::*;
use phi_contracts::{artifacts::ArtifactSummary, provider::Gateway};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SettingsSection {
    General,
    Providers,
    Roles,
    Plugins,
    Connectors,
    Memory,
}

impl SettingsSection {
    pub const ALL: [Self; 6] = [
        Self::General,
        Self::Providers,
        Self::Roles,
        Self::Plugins,
        Self::Connectors,
        Self::Memory,
    ];

    pub fn title_key(self) -> &'static str {
        match self {
            Self::General => "settings.generalTitle",
            Self::Providers => "providers.title",
            Self::Roles => "roles.title",
            Self::Plugins => "plugins.title",
            Self::Connectors => "connectors.title",
            Self::Memory => "memory.title",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::General => "settings.generalDescription",
            Self::Providers => "providers.description",
            Self::Roles => "roles.description",
            Self::Plugins => "plugins.description",
            Self::Connectors => "connectors.description",
            Self::Memory => "memory.description",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::General => "settings",
            Self::Providers => "server",
            Self::Roles => "cpu",
            Self::Plugins => "blocks",
            Self::Connectors => "plug",
            Self::Memory => "database",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RoleId {
    Image,
    Decision,
    SessionTitle,
    MemoryMaintenance,
    Summarizer,
}

impl RoleId {
    pub const ALL: [Self; 5] = [
        Self::Image,
        Self::Decision,
        Self::SessionTitle,
        Self::MemoryMaintenance,
        Self::Summarizer,
    ];

    pub fn aux_key(self) -> Option<&'static str> {
        match self {
            Self::SessionTitle => Some("session_title"),
            Self::MemoryMaintenance => Some("memory_maintenance"),
            Self::Summarizer => Some("summarizer"),
            Self::Image | Self::Decision => None,
        }
    }

    pub fn title_key(self) -> &'static str {
        match self {
            Self::Image => "roles.spec.image.title",
            Self::Decision => "roles.spec.decision.title",
            Self::SessionTitle => "roles.spec.sessionTitle.title",
            Self::MemoryMaintenance => "roles.spec.memory.title",
            Self::Summarizer => "roles.spec.summarizer.title",
        }
    }

    pub fn description_key(self) -> &'static str {
        match self {
            Self::Image => "roles.spec.image.description",
            Self::Decision => "roles.spec.decision.description",
            Self::SessionTitle => "roles.spec.sessionTitle.description",
            Self::MemoryMaintenance => "roles.spec.memory.description",
            Self::Summarizer => "roles.spec.summarizer.description",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Decision => "gavel",
            Self::SessionTitle => "type",
            Self::MemoryMaintenance => "database",
            Self::Summarizer => "file-text",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Page {
    SettingsIndex,
    SettingsSection(SettingsSection),
    ProviderEditor {
        gateway: Gateway,
        provider_id: Option<String>,
    },
    RoleDetail(RoleId),
    PluginDetail(String),
    Artifact(ArtifactSummary),
}

impl Page {
    pub fn is_settings(&self) -> bool {
        matches!(
            self,
            Self::SettingsIndex
                | Self::SettingsSection(_)
                | Self::ProviderEditor { .. }
                | Self::RoleDetail(_)
                | Self::PluginDetail(_)
        )
    }

    pub fn section(&self) -> Option<SettingsSection> {
        match self {
            Self::SettingsIndex => Some(SettingsSection::General),
            Self::SettingsSection(section) => Some(*section),
            Self::ProviderEditor { .. } => Some(SettingsSection::Providers),
            Self::RoleDetail(_) => Some(SettingsSection::Roles),
            Self::PluginDetail(_) => Some(SettingsSection::Plugins),
            Self::Artifact(_) => None,
        }
    }
}

#[derive(Clone, Copy)]
pub struct NavState {
    pub pages: Signal<Vec<Page>>,
    pub drawer_open: Signal<bool>,
    pub sidebar_collapsed: Signal<bool>,
}

impl NavState {
    pub fn new() -> Self {
        Self {
            pages: signal_with(Vec::new(), SignalEquals::Never),
            drawer_open: signal(false),
            sidebar_collapsed: signal(false),
        }
    }

    pub fn top(&self) -> Option<Page> {
        self.pages.with(|stack| stack.last().cloned())
    }

    pub fn in_settings(&self) -> bool {
        self.pages.with(|stack| stack.iter().any(Page::is_settings))
    }

    pub fn active_section(&self) -> SettingsSection {
        self.pages.with(|stack| {
            stack
                .iter()
                .rev()
                .find_map(Page::section)
                .unwrap_or(SettingsSection::General)
        })
    }

    pub fn active_artifact(&self) -> Option<ArtifactSummary> {
        self.pages.with(|stack| {
            stack.iter().rev().find_map(|page| match page {
                Page::Artifact(summary) => Some(summary.clone()),
                _ => None,
            })
        })
    }

    pub fn open_settings(&self, wide: bool) {
        self.drawer_open.set(false);
        self.pages.set(if wide {
            vec![
                Page::SettingsIndex,
                Page::SettingsSection(SettingsSection::General),
            ]
        } else {
            vec![Page::SettingsIndex]
        });
    }

    pub fn show_section(&self, section: SettingsSection) {
        self.drawer_open.set(false);
        self.pages
            .set(vec![Page::SettingsIndex, Page::SettingsSection(section)]);
    }

    pub fn open_provider(&self, gateway: Gateway, provider_id: Option<String>) {
        self.pages.update(|stack| {
            if !stack
                .iter()
                .any(|p| matches!(p, Page::SettingsSection(SettingsSection::Providers)))
            {
                *stack = vec![
                    Page::SettingsIndex,
                    Page::SettingsSection(SettingsSection::Providers),
                ];
            }
            stack.push(Page::ProviderEditor {
                gateway,
                provider_id,
            });
        });
    }

    pub fn open_role(&self, role: RoleId) {
        self.pages.update(|stack| {
            if !stack
                .iter()
                .any(|p| matches!(p, Page::SettingsSection(SettingsSection::Roles)))
            {
                *stack = vec![
                    Page::SettingsIndex,
                    Page::SettingsSection(SettingsSection::Roles),
                ];
            }
            stack.push(Page::RoleDetail(role));
        });
    }

    pub fn open_plugin(&self, plugin_id: String) {
        self.pages.update(|stack| {
            if !stack
                .iter()
                .any(|p| matches!(p, Page::SettingsSection(SettingsSection::Plugins)))
            {
                *stack = vec![
                    Page::SettingsIndex,
                    Page::SettingsSection(SettingsSection::Plugins),
                ];
            }
            stack.push(Page::PluginDetail(plugin_id));
        });
    }

    pub fn open_artifact(&self, artifact: ArtifactSummary) {
        self.pages.update(|stack| {
            stack.retain(|page| !matches!(page, Page::Artifact(_)));
            stack.push(Page::Artifact(artifact));
        });
    }

    pub fn close_artifact(&self) {
        self.pages.update(|stack| {
            stack.retain(|page| !matches!(page, Page::Artifact(_)));
        });
    }

    pub fn close_settings(&self) {
        self.pages
            .update(|stack| stack.retain(|page| !page.is_settings()));
    }

    /// Unified back path. Returns `true` if navigation consumed the request.
    pub fn back(&self, wide: bool) -> bool {
        if self.drawer_open.get_untracked() {
            self.drawer_open.set(false);
            return true;
        }
        let mut consumed = false;
        self.pages.update(|stack| {
            if stack.pop().is_some() {
                consumed = true;
                // In split mode `SettingsIndex` is transparent because the
                // sidebar already shows the settings navigation.
                if wide && matches!(stack.last(), Some(Page::SettingsIndex)) {
                    stack.pop();
                }
            }
        });
        consumed
    }
}
