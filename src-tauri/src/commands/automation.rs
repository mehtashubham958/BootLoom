use crate::commands::{emit_indeterminate, emit_progress, resolve_resources_dir};
use bootloom_core::{
    apply_bootloom_theme_bundle, curated_app_catalog, curated_catalog_effective,
    download_catalog_iso_verified, generate_autounattend_xml, generate_kickstart_cfg,
    generate_linux_bootstrap_targeted, generate_ubuntu_autoinstall,
    generate_windows_bootstrap_targeted, pack_host_drivers, search_live_packages,
    AppCatalogEntry, AutoInstallEntry, BootLoomConfig, BootLoomProfile, GrubThemeConfig,
    HomelabNodeConfig, LivePackageResult, SelectedLivePkg, UnattendedParams,
};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub fn save_custom_grub_theme(
    app: AppHandle,
    usb_root: String,
    config: GrubThemeConfig,
) -> Result<String, String> {
    let res_dir = resolve_resources_dir(&app);
    apply_bootloom_theme_bundle(&res_dir, &PathBuf::from(&usb_root), config)
}

#[tauri::command]
pub fn save_bootloom_config(mount_root: String, config: BootLoomConfig) -> Result<(), String> {
    config.save_to_drive(&PathBuf::from(mount_root)).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn load_bootloom_config(mount_root: String) -> BootLoomConfig {
    BootLoomConfig::load_from_drive(&PathBuf::from(mount_root))
}

#[tauri::command]
pub fn generate_unattended(kind: String, params: UnattendedParams) -> String {
    match kind.as_str() {
        "windows" => generate_autounattend_xml(&params),
        "ubuntu" => generate_ubuntu_autoinstall(&params),
        _ => generate_kickstart_cfg(&params),
    }
}

#[tauri::command]
pub async fn pack_drivers(app: AppHandle, usb_root: String) -> Result<String, String> {
    emit_indeterminate(&app, "Scanning hardware & packing Wi-Fi/storage firmware...");
    let res = tauri::async_runtime::spawn_blocking(move || {
        pack_host_drivers(&PathBuf::from(usb_root))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Firmware packed");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub fn get_app_catalog() -> Vec<AppCatalogEntry> {
    curated_app_catalog()
}

#[tauri::command]
pub async fn search_packages(query: String, manager: String) -> Result<Vec<LivePackageResult>, String> {
    search_live_packages(&query, &manager).await
}

#[tauri::command]
pub fn generate_post_install_scripts(
    app_ids: Vec<String>,
    live_pkgs: Option<Vec<SelectedLivePkg>>,
    linux_pm: Option<String>,
    extra_cmds: String,
) -> (String, String) {
    let extras = live_pkgs.unwrap_or_default();
    let pm = linux_pm.unwrap_or_else(|| "auto".to_string());
    (
        generate_windows_bootstrap_targeted(&app_ids, &extras, &extra_cmds),
        generate_linux_bootstrap_targeted(&app_ids, &extras, &pm, &extra_cmds),
    )
}

#[tauri::command]
pub fn save_post_install_scripts(usb_root: String, ps1: String, sh: String) -> Result<String, String> {
    let apps_dir = PathBuf::from(&usb_root).join("BootLoom-Apps");
    std::fs::create_dir_all(&apps_dir).map_err(|e| format!("Cannot create BootLoom-Apps: {e}"))?;
    let ps1_path = apps_dir.join("post-install.ps1");
    let sh_path = apps_dir.join("setup.sh");
    std::fs::write(&ps1_path, ps1).map_err(|e| e.to_string())?;
    std::fs::write(&sh_path, sh).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sh_path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(format!("Saved post-install.ps1 & setup.sh to {}", apps_dir.display()))
}

#[tauri::command]
pub fn save_unattended_to_usb(
    usb_root: String,
    kind: String,
    content: String,
    iso_rel_path: Option<String>,
) -> Result<String, String> {
    let root = PathBuf::from(&usb_root);
    let ventoy_dir = root.join("ventoy");
    std::fs::create_dir_all(&ventoy_dir).map_err(|e| e.to_string())?;

    let filename = match kind.as_str() {
        "windows" => "autounattend.xml",
        "ubuntu" => "user-data",
        _ => "ks.cfg",
    };
    let dest = ventoy_dir.join(filename);
    std::fs::write(&dest, content).map_err(|e| e.to_string())?;

    if let Some(iso) = iso_rel_path.filter(|s| !s.trim().is_empty()) {
        let iso_norm = if iso.starts_with('/') { iso } else { format!("/{iso}") };
        let tmpl_norm = format!("/ventoy/{filename}");
        let mut cfg = BootLoomConfig::load_from_drive(&root);
        cfg.auto_install.retain(|e| e.image != iso_norm);
        cfg.auto_install.push(AutoInstallEntry {
            image: iso_norm,
            template: vec![tmpl_norm],
        });
        cfg.save_to_drive(&root).map_err(|e| e.to_string())?;
    }

    Ok(format!("Saved {filename} to {}", ventoy_dir.display()))
}

#[tauri::command]
pub fn save_cloudinit_to_usb(usb_root: String, cfg: HomelabNodeConfig) -> Result<String, String> {
    let host = cfg.hostname();
    let root = PathBuf::from(&usb_root);
    let seed_dir = root.join("BootLoom-CloudInit").join(&host);
    let iso_out = root.join(format!("{host}-cidata.iso"));
    cfg.build_cidata_iso(&seed_dir, &iso_out)?;
    Ok(format!(
        "Exported Cloud-Init seed files & bootable {} to {}",
        iso_out.file_name().unwrap_or_default().to_string_lossy(),
        seed_dir.display()
    ))
}

#[tauri::command]
pub fn export_usb_profile(usb_root: String, mut profile: BootLoomProfile) -> Result<String, String> {
    let root = PathBuf::from(&usb_root);
    let catalog = curated_catalog_effective();
    let mut resolved_ids = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(fname) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = fname.to_lowercase();
                    if (lower.ends_with(".iso") || lower.ends_with(".img")) && !lower.ends_with("-cidata.iso") {
                        if let Some(cat) = catalog.iter().find(|c| c.filename == fname) {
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
    profile.save_json(&root.join("bootloom-profile.json"))?;
    profile.save_yaml(&root.join("bootloom.yaml"))?;
    Ok(format!(
        "Exported profile JSON + bootloom.yaml ({} ISOs, {} apps) to {}",
        profile.iso_ids.len(),
        profile.app_ids.len() + profile.live_pkgs.len(),
        root.display()
    ))
}

#[tauri::command]
pub fn import_usb_profile(usb_root: String) -> Result<BootLoomProfile, String> {
    BootLoomProfile::load_any(&PathBuf::from(&usb_root))
}

#[tauri::command]
pub async fn provision_usb_profile(
    app: AppHandle,
    usb_root: String,
) -> Result<(BootLoomProfile, String), String> {
    let root = PathBuf::from(&usb_root);
    let profile = BootLoomProfile::load_any(&root)?;

    emit_progress(&app, 5, "Restoring BootLoom config & post-install scripts...");
    let _ = profile.config.save_to_drive(&root);

    if !profile.app_ids.is_empty() || !profile.live_pkgs.is_empty() {
        let apps_dir = root.join("BootLoom-Apps");
        let _ = std::fs::create_dir_all(&apps_dir);
        let ps1 = generate_windows_bootstrap_targeted(&profile.app_ids, &profile.live_pkgs, "");
        let sh = generate_linux_bootstrap_targeted(
            &profile.app_ids,
            &profile.live_pkgs,
            &profile.linux_pm,
            "",
        );
        let _ = std::fs::write(apps_dir.join("post-install.ps1"), ps1);
        let _ = std::fs::write(apps_dir.join("setup.sh"), sh);
    }

    let catalog = curated_catalog_effective();
    let mut downloaded = 0usize;
    let mut skipped = 0usize;
    let mut unresolved = 0usize;

    for (idx, iso_ref) in profile.iso_ids.iter().enumerate() {
        let clean = iso_ref.trim_start_matches('/');
        if let Some(entry) = catalog.iter().find(|c| c.id == clean || c.filename == clean) {
            if bootloom_core::is_catalog_image_present(&root, entry) {
                skipped += 1;
                continue;
            }
            emit_progress(
                &app,
                10,
                &format!("Provisioning ISO {}/{}: {}...", idx + 1, profile.iso_ids.len(), entry.name),
            );
            download_catalog_iso_verified(&entry.id, &root, None, None, |prog| {
                let _ = app.emit("iso-progress", prog);
            })
            .await
            .map_err(|e| e.to_string())?;
            downloaded += 1;
        } else if root.join(clean).exists() {
            skipped += 1;
        } else {
            unresolved += 1;
        }
    }

    emit_progress(&app, 100, "Blueprint provisioned");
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
