use crate::bootstrap::SelectedLivePkg;
use crate::config::BootLoomConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootLoomProfile {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub iso_ids: Vec<String>,
    #[serde(default)]
    pub persistence_mb: Option<u64>,
    #[serde(default)]
    pub app_ids: Vec<String>,
    #[serde(default)]
    pub live_pkgs: Vec<SelectedLivePkg>,
    #[serde(default = "default_linux_pm")]
    pub linux_pm: String,
    #[serde(default)]
    pub config: BootLoomConfig,
}

fn default_version() -> String {
    "1.0".to_string()
}

fn default_linux_pm() -> String {
    "auto".to_string()
}

impl BootLoomProfile {
    pub fn save_json(&self, path: &Path) -> Result<(), String> {
        let json = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, json).map_err(|e| e.to_string())
    }

    pub fn load_json(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    /// Export profile in clean human-editable YAML (`bootloom.yaml`).
    pub fn to_yaml(&self) -> String {
        let mut y = format!(
            "name: \"{}\"\nversion: \"{}\"\nlinux_pm: \"{}\"\n",
            self.name.replace('"', "\\\""),
            self.version,
            self.linux_pm
        );
        if let Some(p) = self.persistence_mb {
            y.push_str(&format!("persistence_mb: {p}\n"));
        }
        y.push_str("iso_ids:\n");
        for id in &self.iso_ids {
            y.push_str(&format!("  - {id}\n"));
        }
        y.push_str("app_ids:\n");
        for id in &self.app_ids {
            y.push_str(&format!("  - {id}\n"));
        }
        y.push_str("live_pkgs:\n");
        for pkg in &self.live_pkgs {
            y.push_str(&format!("  - {}: {}\n", pkg.source, pkg.id));
        }
        y
    }

    pub fn save_yaml(&self, path: &Path) -> Result<(), String> {
        std::fs::write(path, self.to_yaml()).map_err(|e| e.to_string())
    }

    pub fn from_yaml(yaml: &str) -> Result<Self, String> {
        let mut prof = Self {
            name: "BootLoom Profile".into(),
            version: default_version(),
            iso_ids: Vec::new(),
            persistence_mb: None,
            app_ids: Vec::new(),
            live_pkgs: Vec::new(),
            linux_pm: default_linux_pm(),
            config: BootLoomConfig::default(),
        };
        let mut section = "";
        for raw in yaml.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(item) = line.strip_prefix("- ") {
                let val = item.trim().trim_matches('"').to_string();
                match section {
                    "iso_ids" => prof.iso_ids.push(val),
                    "app_ids" => prof.app_ids.push(val),
                    "live_pkgs" => {
                        if let Some((src, id)) = val.split_once(':') {
                            prof.live_pkgs.push(SelectedLivePkg {
                                source: src.trim().to_string(),
                                id: id.trim().to_string(),
                            });
                        }
                    }
                    _ => {}
                }
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                let key = k.trim();
                let val = v.trim().trim_matches('"');
                if val.is_empty() {
                    section = key;
                } else {
                    section = "";
                    match key {
                        "name" => prof.name = val.to_string(),
                        "version" => prof.version = val.to_string(),
                        "linux_pm" => prof.linux_pm = val.to_string(),
                        "persistence_mb" => prof.persistence_mb = val.parse().ok(),
                        _ => {}
                    }
                }
            }
        }
        Ok(prof)
    }

    /// Load `bootloom-profile.json` if present, falling back to `bootloom.yaml`.
    pub fn load_any(usb_root: &Path) -> Result<Self, String> {
        let json_p = usb_root.join("bootloom-profile.json");
        if json_p.is_file() {
            return Self::load_json(&json_p);
        }
        let yaml_p = usb_root.join("bootloom.yaml");
        if yaml_p.is_file() {
            let txt = std::fs::read_to_string(&yaml_p).map_err(|e| e.to_string())?;
            return Self::from_yaml(&txt);
        }
        Err(format!(
            "No bootloom-profile.json or bootloom.yaml found on {}",
            usb_root.display()
        ))
    }
}

/// Export a BootLoom profile blueprint (`bootloom-profile.json` + `bootloom.yaml`), resolving present ISOs to catalog IDs.
pub fn export_profile_to_usb(usb_root: &Path, mut profile: BootLoomProfile) -> Result<String, String> {
    let catalog = crate::catalog::curated_catalog_effective();
    let mut resolved_ids = Vec::new();
    if let Ok(entries) = std::fs::read_dir(usb_root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = fname.to_lowercase();
                    if (lower.ends_with(".iso") || lower.ends_with(".img"))
                        && !lower.ends_with("-cidata.iso")
                        && lower != "bootloom-vault.img"
                        && lower != "bootloom-diag.iso"
                    {
                        if let Some(cat) = catalog.iter().find(|c| {
                            c.filename == fname
                                || crate::catalog::effective_iso_filename(&c.filename) == fname
                        }) {
                            resolved_ids.push(cat.id.clone());
                        } else {
                            resolved_ids.push(fname.to_string());
                        }
                    }
                }
            }
        }
    }
    if !resolved_ids.is_empty() {
        profile.iso_ids = resolved_ids;
    }
    profile.save_json(&usb_root.join("bootloom-profile.json"))?;
    profile.save_yaml(&usb_root.join("bootloom.yaml"))?;
    Ok(format!(
        "Exported profile JSON + bootloom.yaml ({} ISOs, {} apps) to {}",
        profile.iso_ids.len(),
        profile.app_ids.len() + profile.live_pkgs.len(),
        usb_root.display()
    ))
}

/// Provision an entire USB drive from its saved `bootloom-profile.json` / `bootloom.yaml` blueprint.
pub async fn provision_profile_on_usb<FStatus, FProg>(
    usb_root: &Path,
    mut on_status: FStatus,
    mut on_iso_progress: FProg,
) -> Result<(BootLoomProfile, String), String>
where
    FStatus: FnMut(u8, &str),
    FProg: FnMut(crate::downloader::DownloadProgress),
{
    let profile = BootLoomProfile::load_any(usb_root)?;
    on_status(5, "Restoring BootLoom config & post-install scripts...");
    let _ = profile.config.save_to_drive(usb_root);

    if !profile.app_ids.is_empty() || !profile.live_pkgs.is_empty() {
        let ps1 = crate::bootstrap::generate_windows_bootstrap_targeted(
            &profile.app_ids,
            &profile.live_pkgs,
            "",
        );
        let sh = crate::bootstrap::generate_linux_bootstrap_targeted(
            &profile.app_ids,
            &profile.live_pkgs,
            &profile.linux_pm,
            "",
        );
        let _ = crate::bootstrap::write_post_install_scripts_to_usb(usb_root, &ps1, &sh);
    }

    let catalog = crate::catalog::curated_catalog_effective();
    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut unresolved = 0usize;

    for (idx, iso_ref) in profile.iso_ids.iter().enumerate() {
        let clean = iso_ref.trim_start_matches('/');
        if let Some(entry) = catalog.iter().find(|c| c.id == clean || c.filename == clean) {
            if crate::catalog::is_catalog_image_present(usb_root, entry) {
                skipped += 1;
                continue;
            }
            on_status(
                10,
                &format!(
                    "Provisioning ISO {}/{}: {}...",
                    idx + 1,
                    profile.iso_ids.len(),
                    entry.name
                ),
            );
            crate::downloader::download_catalog_iso_verified(
                &entry.id,
                usb_root,
                None,
                None,
                &mut on_iso_progress,
            )
            .await
            .map_err(|e| e.to_string())?;
            downloaded += 1;
        } else if usb_root.join(clean).exists() {
            skipped += 1;
        } else {
            unresolved += 1;
        }
    }

    on_status(100, "Blueprint provisioned");
    let summary = format!(
        "Provisioned \"{}\": {} ISO(s) downloaded, {} already on USB, {} custom skipped, {} app(s) restored",
        profile.name,
        downloaded,
        skipped,
        unresolved,
        profile.app_ids.len() + profile.live_pkgs.len()
    );
    Ok((profile, summary))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_yaml_roundtrip() {
        let p = BootLoomProfile {
            name: "Workstation Kit".into(),
            version: "1.0".into(),
            iso_ids: vec!["gparted-live".into(), "arch-linux".into()],
            persistence_mb: Some(2048),
            app_ids: vec!["git".into(), "vscode".into()],
            live_pkgs: vec![SelectedLivePkg {
                source: "pacman".into(),
                id: "neovim".into(),
            }],
            linux_pm: "pacman".into(),
            config: BootLoomConfig::default(),
        };
        let yaml = p.to_yaml();
        let parsed = BootLoomProfile::from_yaml(&yaml).unwrap();
        assert_eq!(parsed.name, "Workstation Kit");
        assert_eq!(parsed.iso_ids, vec!["gparted-live", "arch-linux"]);
        assert_eq!(parsed.linux_pm, "pacman");
        assert_eq!(parsed.live_pkgs.len(), 1);

        let dir = std::env::temp_dir().join(format!("bootloom_prof_vault_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("bootloom-vault.img"), b"luks").unwrap();
        std::fs::write(dir.join("bootloom-diag.iso"), b"iso").unwrap();
        std::fs::write(dir.join("custom-linux.iso"), b"iso").unwrap();
        let _ = export_profile_to_usb(&dir, parsed).unwrap();
        let reloaded = BootLoomProfile::load_any(&dir).unwrap();
        assert_eq!(reloaded.iso_ids, vec!["custom-linux.iso"]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
