use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CachedArtifact {
    pub name: String,
    pub size_bytes: u64,
}

/// Index all offline installers and firmware packages in `<usb_root>/BootLoom-Vault`.
pub fn index_offline_vault(usb_root: &Path) -> Result<Vec<CachedArtifact>, String> {
    let vault = usb_root.join("BootLoom-Vault");
    if !vault.exists() {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for entry in std::fs::read_dir(&vault).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if meta.is_file() {
            items.push(CachedArtifact {
                name: entry.file_name().to_string_lossy().into_owned(),
                size_bytes: meta.len(),
            });
        }
    }
    Ok(items)
}

/// Copy an offline installer/firmware artifact safely into `<usb_root>/BootLoom-Vault`.
pub fn add_artifact_to_offline_vault(src_path: &Path, usb_root: &Path) -> Result<String, String> {
    if !src_path.is_file() {
        return Err(format!("Source artifact does not exist: {}", src_path.display()));
    }
    let fname = src_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid artifact filename".to_string())?;
    let safe_name = crate::downloader::validate_safe_filename(fname).map_err(|e| e.to_string())?;
    let src_len = std::fs::metadata(src_path).map(|m| m.len()).unwrap_or(0);
    let dir = usb_root.join("BootLoom-Vault");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    crate::formatter::preflight_usb_file_write(&dir, src_len, &safe_name)?;
    let dest = dir.join(&safe_name);
    let tmp = dir.join(format!(".{safe_name}.bootloom.part.{}", std::process::id()));
    if let Err(e) = std::fs::copy(src_path, &tmp) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    if let Err(e) = std::fs::rename(&tmp, &dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.to_string());
    }
    Ok(format!("Cached {safe_name} in {}", dir.display()))
}
