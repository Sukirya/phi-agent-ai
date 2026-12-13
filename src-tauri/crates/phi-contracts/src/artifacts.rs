use serde::{Deserialize, Serialize};
use ts_rs::TS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
pub enum ArtifactKind {
    Text,
    Markdown,
    Html,
    Other,
}

impl ArtifactKind {
    pub fn is_previewable(self) -> bool {
        !matches!(self, ArtifactKind::Other)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactSummary {
    pub title: String,
    pub path: String,
    pub name: String,
    pub mime: String,
    pub kind: ArtifactKind,
    pub bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
pub struct ArtifactPreview {
    pub path: String,
    pub absolute_path: String,
    pub name: String,
    pub mime: String,
    pub kind: ArtifactKind,
    pub bytes: u64,
    pub content: String,
    pub truncated: bool,
}
