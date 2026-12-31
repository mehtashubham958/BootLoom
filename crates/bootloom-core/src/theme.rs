use crate::config::BootLoomConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrubThemeConfig {
    pub title_text: String,
    pub desktop_color: String,
    pub item_color: String,
    pub selected_item_color: String,
}

impl Default for GrubThemeConfig {
    fn default() -> Self {
        Self {
            title_text: "BootLoom Multi-Boot".into(),
            desktop_color: "#0b0f17".into(),
            item_color: "#94a3b8".into(),
            selected_item_color: "#10b981".into(),
        }
    }
}

impl GrubThemeConfig {
    pub fn render_theme_txt(&self) -> String {
        format!(
            r#"desktop-color: "{bg}"
title-text: "{title}"
title-color: "{sel}"
+ boot_menu {{
  left = 15%
  top = 20%
  width = 70%
  height = 60%
  item_color = "{item}"
  selected_item_color = "{sel}"
  item_height = 32
  item_spacing = 8
}}
"#,
            bg = self.desktop_color,
            title = self.title_text,
            sel = self.selected_item_color,
            item = self.item_color
        )
    }

    pub fn export_to_usb(&self, usb_root: &Path) -> std::io::Result<()> {
        let dir = usb_root.join("ventoy").join("theme");
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("theme.txt"), self.render_theme_txt())
    }
}

/// Apply the full BootLoom GRUB2 theme assets, `ventoy_grub.cfg` F6 menu, `ipxe.krn`, and `version` to a mounted USB drive.
pub fn apply_bootloom_theme_bundle(
    res_dir: &Path,
    usb_root: &Path,
    config: GrubThemeConfig,
) -> Result<String, String> {
    let ventoy_dir = usb_root.join("ventoy");
    let dest_theme_dir = ventoy_dir.join("theme");
    std::fs::create_dir_all(&dest_theme_dir).map_err(|e| e.to_string())?;

    let src_theme_dir = res_dir.join("theme");
    if let Ok(entries) = std::fs::read_dir(&src_theme_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let name = p.file_name().unwrap_or_default().to_string_lossy();
                if name.ends_with(".png") {
                    let _ = std::fs::copy(&p, dest_theme_dir.join(name.as_ref()));
                } else if name == "ventoy_grub.cfg" {
                    let _ = std::fs::copy(&p, ventoy_dir.join("ventoy_grub.cfg"));
                }
            }
        }
    }

    for asset in ["version", "ipxe.krn", "ipxe.efi", "wimboot"] {
        let src = res_dir.join("installer").join("ventoy").join(asset);
        if src.is_file() {
            let _ = std::fs::copy(&src, ventoy_dir.join(asset));
        }
    }

    let mut theme_txt = config.render_theme_txt();
    if dest_theme_dir.join("background.png").exists() {
        theme_txt = format!("desktop-image: \"background.png\"\n{theme_txt}");
    }
    std::fs::write(dest_theme_dir.join("theme.txt"), theme_txt).map_err(|e| e.to_string())?;

    let mut current = BootLoomConfig::try_load_from_drive(usb_root)?;
    if current.theme.is_none() {
        current.theme = Some(serde_json::json!({
            "file": "/ventoy/theme/theme.txt",
            "display_mode": "GUI",
            "gfxmode": "1024x768"
        }));
        current.save_to_drive(usb_root).map_err(|e| e.to_string())?;
    }

    Ok(format!(
        "Exported BootLoom theme & embedded boot menu to {}/ventoy/",
        usb_root.display()
    ))
}
