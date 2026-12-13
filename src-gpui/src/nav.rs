use phi_contracts::artifacts::ArtifactSummary;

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
}

#[derive(Clone, Debug, Default)]
pub struct NavState {
    pub settings: Option<SettingsSection>,
    pub sidebar_collapsed: bool,
    pub active_artifact: Option<ArtifactSummary>,
    pub active_artifact_content: Option<String>,
}

impl NavState {
    pub fn in_settings(&self) -> bool {
        self.settings.is_some()
    }

    pub fn open_settings(&mut self) {
        if self.settings.is_none() {
            self.settings = Some(SettingsSection::General);
        }
    }

    pub fn close_settings(&mut self) {
        self.settings = None;
    }

    pub fn show_section(&mut self, section: SettingsSection) {
        self.settings = Some(section);
    }

    pub fn open_artifact(&mut self, artifact: ArtifactSummary, content: Option<String>) {
        self.active_artifact = Some(artifact);
        self.active_artifact_content = content;
    }

    pub fn close_artifact(&mut self) {
        self.active_artifact = None;
        self.active_artifact_content = None;
    }

    pub fn back(&mut self) -> bool {
        if self.active_artifact.is_some() {
            self.close_artifact();
            return true;
        }
        if self.settings.is_some() {
            self.close_settings();
            return true;
        }
        false
    }
}
