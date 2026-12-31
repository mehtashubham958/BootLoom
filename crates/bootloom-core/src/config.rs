use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MenuAlias {
    pub image: String,
    pub alias: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PersistenceEntry {
    pub image: String,
    pub backend: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AutoInstallEntry {
    pub image: String,
    pub template: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MenuTipEntry {
    pub image: String,
    pub tip: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MenuTipConfig {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub left: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub top: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub color: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub tips: Vec<MenuTipEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MenuClassEntry {
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub key: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub dir: Option<String>,
    pub class: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct InjectionEntry {
    pub image: String,
    pub archive: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfReplaceEntry {
    pub iso: String,
    pub org: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DudEntry {
    pub image: String,
    pub dud: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct BootLoomConfig {
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub menu_alias: Vec<MenuAlias>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub persistence: Vec<PersistenceEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub auto_install: Vec<AutoInstallEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub menu_class: Vec<MenuClassEntry>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub menu_tip: Option<MenuTipConfig>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub injection: Vec<InjectionEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub conf_replace: Vec<ConfReplaceEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub dud: Vec<DudEntry>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub image_list: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty", default)]
    pub image_blacklist: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub theme: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub password: Option<serde_json::Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control: Option<serde_json::Value>,
    /// Preserves any additional custom/unknown Ventoy keys verbatim across round-trips.
    #[serde(flatten, default)]
    pub extra: serde_json::Map<String, serde_json::Value>,
}

impl BootLoomConfig {
    pub fn to_json_pretty(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    pub fn try_load_from_drive(mount_root: &Path) -> Result<Self, String> {
        let p = mount_root.join("ventoy").join("ventoy.json");
        if !p.exists() {
            return Ok(Self::default());
        }
        let txt = std::fs::read_to_string(&p)
            .map_err(|e| format!("Failed to read {}: {e}", p.display()))?;
        serde_json::from_str::<Self>(&txt)
            .map_err(|e| format!("Invalid JSON in {} (refusing to overwrite): {e}", p.display()))
    }

    pub fn load_from_drive(mount_root: &Path) -> Self {
        Self::try_load_from_drive(mount_root).unwrap_or_default()
    }

    pub fn save_to_drive(&self, mount_root: &Path) -> std::io::Result<()> {
        let dir = mount_root.join("ventoy");
        std::fs::create_dir_all(&dir)?;
        let json = self
            .to_json_pretty()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let dest = dir.join("ventoy.json");
        let tmp = dir.join(format!(".ventoy.json.tmp.{}", std::process::id()));
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, &dest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_bootloom_config_save_and_load_roundtrip() {
        let root = std::env::temp_dir().join(format!("bootloom_cfg_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let cfg = BootLoomConfig {
            menu_alias: vec![MenuAlias {
                image: "/ubuntu.iso".into(),
                alias: "Ubuntu LTS".into(),
            }],
            persistence: vec![PersistenceEntry {
                image: "/ubuntu.iso".into(),
                backend: vec!["/persistence.dat".into()],
            }],
            auto_install: vec![AutoInstallEntry {
                image: "/win11.iso".into(),
                template: vec!["/ventoy/autounattend.xml".into()],
            }],
            menu_class: vec![MenuClassEntry {
                key: Some("ubuntu".into()),
                dir: None,
                class: "ubuntu".into(),
            }],
            menu_tip: Some(MenuTipConfig {
                left: Some("5%".into()),
                top: Some("90%".into()),
                color: None,
                tips: vec![MenuTipEntry {
                    image: "/ubuntu.iso".into(),
                    tip: "Ubuntu Live".into(),
                }],
            }),
            injection: vec![InjectionEntry {
                image: "/ubuntu.iso".into(),
                archive: "/ventoy/inj.tar.gz".into(),
            }],
            conf_replace: vec![ConfReplaceEntry {
                iso: "/ubuntu.iso".into(),
                org: "/boot/grub/grub.cfg".into(),
                new: "/ventoy/grub.cfg".into(),
            }],
            dud: vec![DudEntry {
                image: "/rocky.iso".into(),
                dud: vec!["/ventoy/nvme.iso".into()],
            }],
            image_list: vec!["/ubuntu.iso".into()],
            image_blacklist: Vec::new(),
            theme: Some(serde_json::json!({ "file": "/ventoy/theme/theme.txt" })),
            password: Some(serde_json::json!({ "bootpwd": "1234" })),
            control: Some(serde_json::json!([{ "VTOY_DEFAULT_MENU_MODE": "1" }])),
            extra: serde_json::Map::new(),
        };
        cfg.save_to_drive(&root).unwrap();
        let loaded = BootLoomConfig::load_from_drive(&root);
        assert_eq!(loaded.menu_alias.len(), 1);
        assert_eq!(loaded.injection[0].archive, "/ventoy/inj.tar.gz");
        assert_eq!(loaded.menu_tip.as_ref().unwrap().tips[0].tip, "Ubuntu Live");
        assert_eq!(loaded.conf_replace[0].new, "/ventoy/grub.cfg");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn test_bootloom_config_preserves_unknown_ventoy_plugins() {
        let root = std::env::temp_dir().join(format!("bootloom_cfg_extra_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("ventoy")).unwrap();
        std::fs::write(
            root.join("ventoy/ventoy.json"),
            r#"{
  "menu_alias": [{ "image": "/arch.iso", "alias": "Arch Linux" }],
  "custom_vendor_flag": { "enabled": true }
}"#,
        )
        .unwrap();

        let mut loaded = BootLoomConfig::load_from_drive(&root);
        loaded.password = Some(serde_json::json!({ "bootpwd": "9999" }));
        loaded.save_to_drive(&root).unwrap();

        let raw = std::fs::read_to_string(root.join("ventoy/ventoy.json")).unwrap();
        let val: serde_json::Value = serde_json::from_str(&raw).unwrap();
        assert_eq!(val["custom_vendor_flag"]["enabled"], true);
        assert_eq!(val["password"]["bootpwd"], "9999");

        let _ = std::fs::remove_dir_all(&root);
    }
}
