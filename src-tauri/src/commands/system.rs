use crate::commands::{emit_indeterminate, emit_progress, resolve_resources_dir};
use bootloom_core::{
    bind_netboot_listener, bind_tftp_socket, find_ovmf_firmware, find_qemu_binary,
    install_qemu_native, launch_qemu_with_options, qemu_install_command_preview,
    serve_netboot_with_assets, serve_tftp_with_logs, QemuLaunchOptions,
};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, State};

pub struct NetbootHandle {
    stop_http_tx: tokio::sync::oneshot::Sender<()>,
    stop_tftp_tx: Option<tokio::sync::oneshot::Sender<()>>,
}

pub struct NetbootState(pub Mutex<Option<NetbootHandle>>);

#[tauri::command]
pub async fn launch_netboot(
    app: AppHandle,
    state: State<'_, NetbootState>,
    iso_dir: String,
    port: u16,
    tftp_port: Option<u16>,
) -> Result<String, String> {
    let dir_path = std::fs::canonicalize(&iso_dir)
        .map_err(|_| format!("Directory does not exist or cannot be resolved: {iso_dir}"))?;
    if !dir_path.is_dir() {
        return Err(format!("Path is not a directory: {iso_dir}"));
    }

    {
        let mut guard = state.0.lock().map_err(|_| "State lock poisoned")?;
        if let Some(prev) = guard.take() {
            let _ = prev.stop_http_tx.send(());
            if let Some(tx) = prev.stop_tftp_tx {
                let _ = tx.send(());
            }
        }
    }

    let listener = bind_netboot_listener(port).await?;
    let (log_tx, mut log_rx) = tokio::sync::mpsc::unbounded_channel::<String>();
    let app_log = app.clone();
    tauri::async_runtime::spawn(async move {
        while let Some(line) = log_rx.recv().await {
            let _ = app_log.emit("netboot-log", line);
        }
    });

    let ventoy_assets_dir = resolve_resources_dir(&app).join("installer").join("ventoy");
    let (stop_http_tx, stop_http_rx) = tokio::sync::oneshot::channel::<()>();
    let http_dir = dir_path.clone();
    let http_assets = if ventoy_assets_dir.is_dir() {
        Some(ventoy_assets_dir.clone())
    } else {
        None
    };
    let http_logs = Some(log_tx.clone());
    tauri::async_runtime::spawn(async move {
        serve_netboot_with_assets(listener, http_dir, port, http_assets, http_logs, stop_http_rx).await;
    });

    let mut tftp_info = String::new();
    let mut stop_tftp_tx = None;
    if let Some(tp) = tftp_port.filter(|&p| p > 0) {
        if let Ok(udp) = bind_tftp_socket(tp).await {
            let (tx, rx) = tokio::sync::oneshot::channel::<()>();
            let ipxe_krn = ventoy_assets_dir.join("ipxe.krn");
            let tftp_logs = Some(log_tx);
            tauri::async_runtime::spawn(async move {
                serve_tftp_with_logs(udp, dir_path, port, Some(ipxe_krn), tftp_logs, rx).await;
            });
            stop_tftp_tx = Some(tx);
            tftp_info = format!(" + TFTP UDP :{tp}");
        } else {
            let _ = log_tx.send(format!(
                "[TFTP] Skipped UDP :{tp} (bind permission denied; try port 6969)"
            ));
        }
    }

    {
        let mut guard = state.0.lock().map_err(|_| "State lock poisoned")?;
        *guard = Some(NetbootHandle {
            stop_http_tx,
            stop_tftp_tx,
        });
    }

    Ok(format!(
        "Netboot server running on http://0.0.0.0:{port}/boot.ipxe{tftp_info} (serving {iso_dir})"
    ))
}

#[tauri::command]
pub fn stop_netboot(state: State<'_, NetbootState>) -> Result<String, String> {
    let mut guard = state.0.lock().map_err(|_| "State lock poisoned")?;
    if let Some(handle) = guard.take() {
        let _ = handle.stop_http_tx.send(());
        if let Some(tx) = handle.stop_tftp_tx {
            let _ = tx.send(());
        }
        Ok("LAN Netboot HTTP + TFTP servers stopped".to_string())
    } else {
        Ok("LAN Netboot server is not running".to_string())
    }
}

#[tauri::command]
pub fn check_qemu_status() -> (bool, bool, String) {
    (
        find_qemu_binary().is_some(),
        find_ovmf_firmware().is_some(),
        qemu_install_command_preview(),
    )
}

#[tauri::command]
pub async fn install_qemu(app: AppHandle) -> Result<String, String> {
    emit_indeterminate(&app, "Downloading & installing QEMU + OVMF UEFI...");
    let res = tauri::async_runtime::spawn_blocking(install_qemu_native)
        .await
        .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "QEMU ready");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub async fn test_boot_qemu(
    target: String,
    memory_mb: u32,
    use_kvm: bool,
    use_uefi: Option<bool>,
) -> Result<String, String> {
    let uefi = use_uefi.unwrap_or(true);
    tauri::async_runtime::spawn_blocking(move || {
        launch_qemu_with_options(&QemuLaunchOptions {
            target: target.clone(),
            memory_mb,
            use_accel: use_kvm,
            use_uefi: uefi,
        })?;
        let mode = if uefi && find_ovmf_firmware().is_some() {
            "UEFI"
        } else {
            "Legacy BIOS"
        };
        Ok(format!(
            "Launched QEMU VM ({mode}, {memory_mb} MB RAM, snapshot=on) for {target}"
        ))
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Only http/https external links are allowed.".to_string());
    }
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("xdg-open").arg(&url).spawn();
    #[cfg(target_os = "windows")]
    let _ = std::process::Command::new("cmd").args(["/C", "start", "", &url]).spawn();
    #[cfg(target_os = "macos")]
    let _ = std::process::Command::new("open").arg(&url).spawn();
    Ok(())
}
