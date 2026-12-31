use crate::commands::{emit_indeterminate, emit_progress, resolve_resources_dir};
use bootloom_core::{
    backup_source_to_image, create_vlnk_shortcut, deploy_windows_to_go,
    format_usb_single_partition, inspect_wim_editions, install_bootloom_bootloader,
    list_disk_partitions, query_mount_fstype, reclaim_true_flash, true_flash_write,
    validate_uefi_boot_media, verify_usb_flash, DiskPartitionInfo, DriveInfo, FlashVerifyReport,
    FormatFs, InstallBootLoomOptions, PartitionScheme, UefiMediaCheckReport,
};
use std::path::PathBuf;
use tauri::AppHandle;

#[tauri::command]
pub fn list_removable_drives() -> Result<Vec<DriveInfo>, String> {
    bootloom_core::list_removable_drives().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_drive_space(mount_path: String) -> (u64, u64) {
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = std::process::Command::new("df")
            .args(["-kP", &mount_path])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                if let Some(line) = text.lines().nth(1) {
                    let cols: Vec<&str> = line.split_whitespace().collect();
                    if cols.len() >= 4 {
                        let total_kb = cols[1].parse::<u64>().unwrap_or(0);
                        let avail_kb = cols[3].parse::<u64>().unwrap_or(0);
                        return (avail_kb / 1024, total_kb / 1024);
                    }
                }
            }
        }
        (0, 0)
    }
    #[cfg(target_os = "windows")]
    {
        let ps = format!(
            "$d=[System.IO.DriveInfo]::new('{}'); Write-Output \"$($d.AvailableFreeSpace) $($d.TotalSize)\"",
            mount_path.replace('\'', "''")
        );
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let cols: Vec<&str> = text.split_whitespace().collect();
                if cols.len() >= 2 {
                    let avail = cols[0].parse::<u64>().unwrap_or(0) / (1024 * 1024);
                    let total = cols[1].parse::<u64>().unwrap_or(0) / (1024 * 1024);
                    return (avail, total);
                }
            }
        }
        (0, 0)
    }
}

#[tauri::command]
pub fn get_mount_fstype(mount_path: String) -> String {
    query_mount_fstype(&PathBuf::from(mount_path)).unwrap_or_default()
}

#[tauri::command]
pub async fn list_wim_editions_cmd(iso_or_wim: String) -> Result<Vec<(u32, String)>, String> {
    tauri::async_runtime::spawn_blocking(move || inspect_wim_editions(&PathBuf::from(iso_or_wim)))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub fn list_partitions() -> Vec<DiskPartitionInfo> {
    list_disk_partitions()
}

#[tauri::command]
pub async fn install_bootloom(
    app: AppHandle,
    device_id: String,
    non_destructive: bool,
    use_gpt: Option<bool>,
    secure_boot: Option<bool>,
) -> Result<String, String> {
    emit_indeterminate(&app, "Binding device identity & installing BootLoom...");
    let app_prog = app.clone();
    let res = install_bootloom_bootloader(
        InstallBootLoomOptions {
            device_id,
            non_destructive,
            use_gpt: use_gpt.unwrap_or(true),
            secure_boot: secure_boot.unwrap_or(true),
            resources_dir: resolve_resources_dir(&app),
        },
        move |pct, label| {
            emit_progress(&app_prog, pct, label);
        },
    )
    .await;

    if res.is_ok() {
        emit_progress(&app, 100, "Install complete");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn verify_usb_drive(
    app: AppHandle,
    usb_root: String,
    size_mb: u64,
) -> Result<FlashVerifyReport, String> {
    emit_progress(&app, 2, &format!("Starting fake-flash verification ({size_mb} MB)..."));
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        verify_usb_flash(&PathBuf::from(usb_root), size_mb, |prog| {
            emit_progress(&app_bg, prog.pct, &prog.phase);
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;

    match &res {
        Ok(report) => emit_progress(&app, 100, &report.summary),
        Err(_) => emit_progress(&app, 0, ""),
    }
    res
}

#[tauri::command]
pub async fn format_usb_rufus(
    app: AppHandle,
    device_id: String,
    fs: FormatFs,
    scheme: PartitionScheme,
    label: String,
) -> Result<String, String> {
    emit_indeterminate(&app, &format!("Formatting {device_id} ({scheme:?} / {fs:?})..."));
    let res = tauri::async_runtime::spawn_blocking(move || {
        format_usb_single_partition(&device_id, fs, scheme, &label)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Format completed");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub fn validate_uefi_media_cmd(usb_root: String, efi_mount: Option<String>) -> UefiMediaCheckReport {
    let efi_pb = efi_mount
        .filter(|s| !s.trim().is_empty())
        .map(PathBuf::from);
    validate_uefi_boot_media(&PathBuf::from(usb_root), efi_pb.as_deref())
}

#[tauri::command]
pub async fn backup_drive_image_cmd(
    app: AppHandle,
    source_path: String,
    dest_image: String,
    as_vhd: bool,
) -> Result<String, String> {
    emit_progress(
        &app,
        1,
        &format!("Creating {} backup...", if as_vhd { "Fixed VHD" } else { "raw IMG" }),
    );
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let bytes = backup_source_to_image(
            &PathBuf::from(&source_path),
            &PathBuf::from(&dest_image),
            as_vhd,
            |pct| emit_progress(&app_bg, pct, &format!("Backing up image... ({pct}%)")),
        )?;
        Ok::<String, String>(format!(
            "Saved {} backup ({:.1} MB) to {dest_image}",
            if as_vhd { "Fixed VHD" } else { "raw IMG" },
            bytes as f64 / (1024.0 * 1024.0)
        ))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Drive backup complete");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn deploy_wtg_cmd(
    app: AppHandle,
    device_id: String,
    iso_or_wim: String,
    image_index: u32,
    label: String,
) -> Result<String, String> {
    emit_indeterminate(&app, &format!("Deploying Windows To Go to {device_id} via DISM..."));
    let res = tauri::async_runtime::spawn_blocking(move || {
        deploy_windows_to_go(&device_id, &PathBuf::from(iso_or_wim), image_index, &label)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Windows To Go ready");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn run_true_flash(
    app: AppHandle,
    device_id: String,
    image_path: String,
    raw_full_disk: bool,
) -> Result<String, String> {
    emit_indeterminate(&app, "Revalidating USB & running True Flash raw image write...");
    let res = tauri::async_runtime::spawn_blocking(move || {
        true_flash_write(&device_id, &PathBuf::from(image_path), raw_full_disk)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "True Flash complete");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn reclaim_true_flash_cmd(device_id: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || reclaim_true_flash(&device_id))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn create_vlnk_cmd(
    app: AppHandle,
    local_image: String,
    usb_root: String,
) -> Result<String, String> {
    let script = resolve_resources_dir(&app)
        .join("installer")
        .join("VentoyVlnk.sh");
    emit_indeterminate(&app, "Creating Virtual Link (.vlnk) on USB...");
    let res = tauri::async_runtime::spawn_blocking(move || {
        create_vlnk_shortcut(&script, &PathBuf::from(local_image), &PathBuf::from(usb_root))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Virtual Link created");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}
