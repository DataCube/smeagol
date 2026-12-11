use crate::models::WorkspaceData;
use std::fs;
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
    let raw = fs::read_to_string(path).map_err(|e| format!("Falha ao ler {}: {e}", path.display()))?;
    serde_json::from_str(&raw).map_err(|e| format!("Falha ao interpretar workspace JSON: {e}"))
}

pub fn save_workspace(data: &WorkspaceData) -> Result<PathBuf, String> {
    let path = workspace_file_path();
    save_workspace_to(data, &path)?;
    Ok(path)
}

pub fn save_workspace_to(data: &WorkspaceData, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Falha ao criar diretório {}: {e}", parent.display()))?;
    }
    let json = serde_json::to_string_pretty(data)
        .map_err(|e| format!("Falha ao serializar workspace: {e}"))?;

    // Atomic write: write to .tmp then rename
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, &json)
        .map_err(|e| format!("Falha ao gravar arquivo temporário: {e}"))?;
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Falha ao salvar workspace em {}: {e}", path.display()))?;
    Ok(())
}
