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
        let meta = entry.metadata().map_err(|e| e.to_string())?;
        if meta.is_file() {
            items.push(CachedArtifact {
                name: entry.file_name().to_string_lossy().into_owned(),
                size_bytes: meta.len(),
            });
        }
    }
    Ok(items)
}
