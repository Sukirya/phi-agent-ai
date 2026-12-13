use std::io::Write;
use std::path::Path;

use phi_domain::contracts::artifacts::ArtifactPreview;
use phi_domain::contracts::auxiliary::{
    ImageAsset, ImageConfigInput, ImageRequest, ImageResponse, ImageStatus,
};
use phi_i18n as i18n;
use phi_plugins::tools::artifact;

use crate::node::Node;

impl Node {
    pub fn image_status(&self) -> Option<ImageStatus> {
        self.image.as_ref().map(|image| image.status())
    }

    pub fn configure_image(&self, input: ImageConfigInput) -> Result<ImageStatus, String> {
        self.require_writable()?;
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image generation is not available"))?
            .configure(input)
    }

    pub async fn generate_images(
        &self,
        session_id: Option<&str>,
        request: ImageRequest,
    ) -> Result<ImageResponse, String> {
        self.require_writable()?;
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image generation is not available"))?
            .generate(
                request,
                session_id.map(str::to_string),
                tokio_util::sync::CancellationToken::new(),
            )
            .await
    }

    pub fn image_assets(&self, session_id: Option<&str>) -> Vec<ImageAsset> {
        self.image
            .as_ref()
            .map(|image| image.list(session_id))
            .unwrap_or_default()
    }

    pub fn image_asset_bytes(&self, asset_id: &str) -> Result<Vec<u8>, String> {
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image generation is not available"))?
            .bytes(asset_id)
    }

    pub fn add_image_attachment(
        &self,
        source: &Path,
        session_id: Option<&str>,
    ) -> Result<ImageAsset, String> {
        self.require_writable()?;
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image attachments are not available"))?
            .store_upload(source, session_id)
    }

    pub fn add_image_attachment_bytes(
        &self,
        bytes: Vec<u8>,
        name: &str,
        session_id: Option<&str>,
    ) -> Result<ImageAsset, String> {
        self.require_writable()?;
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image attachments are not available"))?
            .store_upload_bytes(bytes, name, session_id)
    }

    pub fn add_file_attachment_bytes(&self, bytes: Vec<u8>, name: &str) -> Result<String, String> {
        self.require_writable()?;
        if bytes.len() > 20 * 1024 * 1024 {
            return Err(i18n::t("Attachment exceeds 20 MB"));
        }
        let workspace = self.current_workspace()?;
        let directory = format!("attachment-{}", uuid::Uuid::new_v4());
        let folder = self.sandbox.resolve_path(&workspace, &directory)?;
        std::fs::create_dir(&folder).map_err(|e| {
            i18n::t_args(
                "Failed to import attachment: {error}",
                &[("error", e.to_string())],
            )
        })?;
        let safe_name: String = name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, '.' | '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .take(120)
            .collect();
        let safe_name = if safe_name.is_empty() || safe_name == "." || safe_name == ".." {
            "file"
        } else {
            &safe_name
        };
        let relative = format!("{directory}/{safe_name}");
        let result = (|| {
            let path = self.sandbox.resolve_path(&workspace, &relative)?;
            let mut file = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&path)
                .map_err(|e| e.to_string())?;
            file.write_all(&bytes).map_err(|e| e.to_string())?;
            Ok(relative)
        })();
        if result.is_err() {
            let _ = std::fs::remove_dir_all(folder);
        }
        result.map_err(|error: String| {
            i18n::t_args("Failed to import attachment: {error}", &[("error", error)])
        })
    }

    pub fn image_asset_data_url(&self, asset_id: &str) -> Result<String, String> {
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image attachments are not available"))?
            .data_url(asset_id)
    }

    pub fn delete_image_asset(&self, asset_id: &str) -> Result<bool, String> {
        self.require_writable()?;
        self.image
            .as_ref()
            .ok_or_else(|| i18n::t("Image generation is not available"))?
            .delete(asset_id)
    }

    pub fn artifact_read(&self, path: &str) -> Result<ArtifactPreview, String> {
        let workspace = self.current_workspace()?;
        let resolved = artifact::resolve(self.sandbox.as_ref(), &workspace, path)?;
        if !resolved.kind.is_previewable() {
            return Err(i18n::t(
                "This file type cannot be previewed; open its folder instead",
            ));
        }
        let preview = artifact::read_preview(&resolved.absolute)?;
        Ok(ArtifactPreview {
            path: path.trim().to_string(),
            absolute_path: resolved.absolute.to_string_lossy().to_string(),
            name: resolved.name,
            mime: resolved.mime,
            kind: resolved.kind,
            bytes: resolved.bytes,
            content: preview.content,
            truncated: preview.truncated,
        })
    }

    pub fn artifact_absolute_path(&self, path: &str) -> Result<String, String> {
        let workspace = self.current_workspace()?;
        let resolved = artifact::resolve(self.sandbox.as_ref(), &workspace, path)?;
        Ok(resolved.absolute.to_string_lossy().to_string())
    }
}
