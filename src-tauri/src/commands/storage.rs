use crate::commands::{emit_indeterminate, emit_progress, resolve_resources_dir};
use bootloom_core::{
    batch_copy_to_targets_with_progress, clone_bootloom_usb_dirs,
    create_bootloom_persistence_with_progress, create_luks_vault_with_progress,
    extend_bootloom_persistence, index_offline_vault, reset_windows_password_linux,
    unlock_bitlocker_linux, validate_safe_filename, CachedArtifact,
};
use std::path::PathBuf;
use tauri::AppHandle;

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn create_encrypted_persistence(
    app: AppHandle,
    usb_root: String,
    out_filename: String,
    size_mb: u64,
    label: String,
    fs_type: String,
    passphrase: Option<String>,
    iso_rel_path: Option<String>,
    persistence_conf: Option<String>,
) -> Result<String, String> {
    let safe_out = validate_safe_filename(out_filename.trim().trim_start_matches('/'))
        .map_err(|e| e.to_string())?;
    let script = resolve_resources_dir(&app)
        .join("installer")
        .join("CreatePersistentImg.sh");
    emit_progress(&app, 5, "Allocating & formatting persistence image...");
    let app_prog = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        create_bootloom_persistence_with_progress(
            &PathBuf::from(&usb_root),
            &script,
            &safe_out,
            size_mb,
            &label,
            &fs_type,
            passphrase.as_deref(),
            iso_rel_path.as_deref(),
            persistence_conf.as_deref(),
            |pct, msg| emit_progress(&app_prog, pct, msg),
        )
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Persistence ready");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn resize_persistence_cmd(
    app: AppHandle,
    dat_path: String,
    delta_mb: i64,
) -> Result<String, String> {
    let script = resolve_resources_dir(&app)
        .join("installer")
        .join("ExtendPersistentImg.sh");
    emit_indeterminate(&app, &format!("Resizing persistence image by {delta_mb} MB..."));
    let res = tauri::async_runtime::spawn_blocking(move || {
        extend_bootloom_persistence(&script, &PathBuf::from(&dat_path), delta_mb)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Persistence resized");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn create_vault(
    app: AppHandle,
    dest_path: String,
    size_mb: u64,
    passphrase: String,
) -> Result<String, String> {
    let pb = PathBuf::from(&dest_path);
    if let Some(name) = pb.file_name().and_then(|s| s.to_str()) {
        validate_safe_filename(name).map_err(|e| e.to_string())?;
    }
    emit_progress(&app, 5, "Allocating & encrypting Sysadmin Vault...");
    let app_prog = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        create_luks_vault_with_progress(
            &PathBuf::from(&dest_path),
            size_mb,
            &passphrase,
            |pct, msg| emit_progress(&app_prog, pct, msg),
        )?;
        Ok(format!("Created encrypted Sysadmin Vault ({size_mb} MB) at {dest_path}"))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Vault created");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn unlock_luks_device(
    device: String,
    mapper_name: String,
    mount_dir: String,
    passphrase: String,
) -> Result<String, String> {
    if device.trim().is_empty() || passphrase.is_empty() {
        return Err("Provide both device/image path and passphrase.".to_string());
    }
    let clean_mapper = if mapper_name.trim().is_empty() {
        "bootloom_rescue"
    } else {
        mapper_name.trim()
    }
    .to_string();
    let clean_mnt = if mount_dir.trim().is_empty() {
        "/mnt/bootloom-rescue"
    } else {
        mount_dir.trim()
    }
    .to_string();
    let dev = device.trim().to_string();

    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(target_os = "linux")]
        {
            use std::io::Write;
            use std::process::{Command, Stdio};
            let script = r#"
set -e
DEV="$1"
MAPPER="$2"
MNT="$3"
PASS="$(cat)"
printf "%s" "$PASS" | cryptsetup luksOpen "$DEV" "$MAPPER" -
mkdir -p "$MNT"
mount "/dev/mapper/$MAPPER" "$MNT"
"#;
            let mut child = Command::new("pkexec")
                .args(["sh", "-c", script, "bootloom-unlock", &dev, &clean_mapper, &clean_mnt])
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Failed to run pkexec cryptsetup: {e}"))?;
            if let Some(mut stdin) = child.stdin.take() {
                stdin.write_all(passphrase.as_bytes()).map_err(|e| e.to_string())?;
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Err(if !err.is_empty() { err } else { msg });
            }
            Ok(format!("Unlocked {dev} as /dev/mapper/{clean_mapper} and mounted at {clean_mnt}"))
        }
        #[cfg(not(target_os = "linux"))]
        {
            let _ = (dev, clean_mapper, clean_mnt, passphrase);
            Err("Direct GUI LUKS mount is supported on Linux hosts.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn unlock_bitlocker_device(
    device: String,
    recovery_key: String,
    mount_dir: String,
) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        unlock_bitlocker_linux(&device, &recovery_key, &mount_dir)
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn reset_windows_password(sam_path: String, username: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || reset_windows_password_linux(&sam_path, &username))
        .await
        .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub fn list_offline_vault(usb_root: String) -> Result<Vec<CachedArtifact>, String> {
    index_offline_vault(&PathBuf::from(usb_root))
}

#[tauri::command]
pub async fn add_to_offline_vault(src_path: String, usb_root: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let src = PathBuf::from(&src_path);
        let fname = src
            .file_name()
            .and_then(|s| s.to_str())
            .ok_or_else(|| "Invalid file path".to_string())?;
        let safe_name = validate_safe_filename(fname).map_err(|e| e.to_string())?;
        let dir = PathBuf::from(&usb_root).join("BootLoom-Vault");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let dest = dir.join(&safe_name);
        std::fs::copy(&src, &dest).map_err(|e| e.to_string())?;
        Ok(format!("Cached {safe_name} in {}", dir.display()))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn sync_iso_multi_usb(
    app: AppHandle,
    src_path: String,
    target_mounts: Vec<String>,
) -> Result<Vec<(String, String)>, String> {
    if target_mounts.is_empty() {
        return Err("Select at least one mounted USB drive.".to_string());
    }
    emit_progress(&app, 2, &format!("Copying ISO to {} USB drives...", target_mounts.len()));
    let dirs: Vec<PathBuf> = target_mounts.into_iter().map(PathBuf::from).collect();
    let src = PathBuf::from(src_path);
    let app_prog = app.clone();
    let results = tauri::async_runtime::spawn_blocking(move || {
        batch_copy_to_targets_with_progress(&src, &dirs, |pct, msg| emit_progress(&app_prog, pct, msg))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))??;
    emit_progress(&app, 100, "Multi-USB ISO sync finished");
    Ok(results
        .into_iter()
        .map(|(dir, res)| {
            let status = match res {
                Ok(_) => "Copied OK".to_string(),
                Err(e) => format!("Failed: {e}"),
            };
            (dir.to_string_lossy().into_owned(), status)
        })
        .collect())
}

#[tauri::command]
pub async fn clone_master_usb_cmd(
    app: AppHandle,
    master_root: String,
    target_mounts: Vec<String>,
) -> Result<Vec<(String, String)>, String> {
    emit_progress(&app, 1, "Scanning master USB contents...");
    let app_bg = app.clone();
    let targets: Vec<PathBuf> = target_mounts.into_iter().map(PathBuf::from).collect();
    let res = tauri::async_runtime::spawn_blocking(move || {
        clone_bootloom_usb_dirs(&PathBuf::from(&master_root), &targets, |pct, label| {
            emit_progress(&app_bg, pct, label);
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;

    match res {
        Ok(rep) => {
            emit_progress(
                &app,
                100,
                &format!(
                    "Cloned {} file(s) ({:.1} MB) to {} target USB(s)",
                    rep.files_copied,
                    rep.bytes_copied as f64 / (1024.0 * 1024.0),
                    rep.targets_ok
                ),
            );
            Ok(rep.details)
        }
        Err(e) => {
            emit_progress(&app, 0, "");
            Err(e)
        }
    }
}
