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
    }
}
