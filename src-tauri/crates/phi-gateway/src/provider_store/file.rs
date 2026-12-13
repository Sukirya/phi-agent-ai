use std::fs;
use std::path::{Path, PathBuf};

use phi_contracts::provider::ProviderFile;

use phi_i18n as i18n;
use phi_kernel::fs_atomic::write_atomic;
use phi_kernel::ports::LogPort;

pub(super) fn load_provider_file(path: &Path, log: &dyn LogPort) -> ProviderFile {
    let backup = backup_path(path);
    let mut file = match read_provider_file(path) {
        Some(file) => file,
        None => match read_provider_file(&backup) {
            Some(file) => {
                log.warn(&format!(
                    "providers: primary file {} is unreadable; using backup {}",
                    path.display(),
                    backup.display()
                ));
                file
            }
            None => {
                if path.exists() || backup.exists() {
                    log.error(&format!(
                        "providers: both {} and its backup are unreadable; starting with no providers",
                        path.display()
                    ));
                }
                ProviderFile::default()
            }
        },
    };
    if file.version == 0 {
        file.version = 1;
    }
    repair_active_id(&mut file);
    file
}

pub(super) fn save_provider_file(path: &Path, file: &ProviderFile) -> Result<(), String> {
    let raw = serde_json::to_string_pretty(file).map_err(|error| error.to_string())?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| {
            i18n::t_args(
                "Failed to create config directory: {error}",
                &[("error", error.to_string())],
            )
        })?;
    }
    let backup = backup_path(path);
    if path.exists() {
        let _ = fs::copy(path, &backup);
    }
    write_atomic(path, raw.as_bytes()).map_err(|error| {
        i18n::t_args(
            "Failed to replace provider config: {error}",
            &[("error", error)],
        )
    })?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

pub(super) fn repair_active_id(file: &mut ProviderFile) {
    let active_valid = file
        .active_id
        .as_deref()
        .and_then(|id| file.providers.iter().find(|provider| provider.id == id))
        .is_some_and(|provider| provider.enabled && !provider.model.trim().is_empty());
    if !active_valid {
        file.active_id = file
            .providers
            .iter()
            .find(|provider| provider.enabled && !provider.model.trim().is_empty())
            .map(|provider| provider.id.clone());
    }
}

pub(super) fn backup_path(path: &Path) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(".bak");
    path.with_file_name(name)
}

fn read_provider_file(path: &Path) -> Option<ProviderFile> {
    let raw = fs::read_to_string(path).ok()?;
    serde_json::from_str::<ProviderFile>(&raw).ok()
}
