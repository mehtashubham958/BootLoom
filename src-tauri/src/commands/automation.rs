use crate::commands::{emit_indeterminate, emit_progress, resolve_resources_dir};
use bootloom_core::{
    apply_bootloom_theme_bundle, curated_app_catalog, export_profile_to_usb,
    generate_autounattend_xml, generate_kickstart_cfg, generate_linux_bootstrap_targeted,
    generate_ubuntu_autoinstall, generate_windows_bootstrap_targeted, pack_host_drivers,
    provision_profile_on_usb, search_live_packages, write_post_install_scripts_to_usb,
    write_unattended_to_usb, AppCatalogEntry, BootLoomConfig, BootLoomProfile, GrubThemeConfig,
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
    write_post_install_scripts_to_usb(&PathBuf::from(&usb_root), &ps1, &sh)
}

#[tauri::command]
pub fn save_unattended_to_usb(
    usb_root: String,
    kind: String,
    content: String,
    iso_rel_path: Option<String>,
) -> Result<String, String> {
    write_unattended_to_usb(
        &PathBuf::from(&usb_root),
        &kind,
        &content,
        iso_rel_path.as_deref(),
    )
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
pub fn export_usb_profile(usb_root: String, profile: BootLoomProfile) -> Result<String, String> {
    export_profile_to_usb(&PathBuf::from(&usb_root), profile)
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
    let res = provision_profile_on_usb(
        &root,
        |pct, msg| emit_progress(&app, pct, msg),
        |prog| {
            let _ = app.emit("iso-progress", prog);
        },
    )
    .await;
    if res.is_ok() {
        emit_progress(&app, 100, "Blueprint provisioned");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}
