use crate::models::WorkspaceData;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

const APP_DIR_NAME: &str = "smeagol";
const WORKSPACE_FILE_NAME: &str = "workspace.json";

pub fn default_data_dir() -> PathBuf {
    dirs::data_local_dir()
        .or_else(dirs::config_dir)
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_DIR_NAME)
}

pub fn workspace_file_path() -> PathBuf {
    default_data_dir().join(WORKSPACE_FILE_NAME)
}

pub fn load_workspace() -> WorkspaceData {
    let path = workspace_file_path();
    load_workspace_from(&path).unwrap_or_default()
}

pub fn load_workspace_from(path: &Path) -> Result<WorkspaceData, String> {
    let raw =
        fs::read_to_string(path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("Failed to parse workspace JSON: {e}"))
}

pub fn save_workspace(data: &WorkspaceData) -> Result<PathBuf, String> {
    let path = workspace_file_path();
    save_workspace_to(data, &path)?;
    Ok(path)
}

pub fn save_workspace_to(data: &WorkspaceData, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create directory {}: {e}", parent.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Failed to serialize workspace: {e}"))?;

    // Atomic write with strict 0600 permissions on Unix (workspace may store tokens/cookies/secrets)
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(WORKSPACE_FILE_NAME);
    let tmp_name = format!(".{file_name}.{}.tmp", std::process::id());
    let tmp_path = path.with_file_name(tmp_name);

    let write_res = (|| -> std::io::Result<()> {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp_path)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = file.set_permissions(fs::Permissions::from_mode(0o600));
        }
        file.write_all(json.as_bytes())?;
        file.sync_all()?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Failed to write temporary workspace file: {e}"));
    }

    if let Err(e) = fs::rename(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Failed to save workspace to {}: {e}",
            path.display()
        ));
    }
    Ok(())
}
