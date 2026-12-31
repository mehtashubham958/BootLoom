use crate::commands::emit_progress;
use bootloom_core::{
    compute_file_hashes, curated_catalog_effective, download_catalog_iso_verified,
    find_outdated_iso_pairs, preflight_usb_file_write, refresh_catalog_from_feed,
    validate_safe_filename, FileHashes, IsoEntry, IsoUpdateCandidate, VerificationOutcome,
};
use std::path::PathBuf;
use tauri::{AppHandle, Emitter};

#[tauri::command]
pub fn get_iso_catalog() -> Vec<IsoEntry> {
    curated_catalog_effective()
}

#[tauri::command]
pub async fn refresh_catalog_cmd(feed_url: String) -> Result<Vec<IsoEntry>, String> {
    refresh_catalog_from_feed(&feed_url).await
}

#[tauri::command]
pub async fn download_iso(
    app: AppHandle,
    id: String,
    url: String,
    filename: String,
    dest_dir: Option<String>,
) -> Result<String, String> {
    let base = dest_dir
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("BootLoom-ISOs"));
    emit_progress(
        &app,
        1,
        &format!("Validating catalog entry & verifying checksum for {id}..."),
    );

    match download_catalog_iso_verified(
        &id,
        &base,
        Some(url.as_str()).filter(|s| !s.is_empty()),
        Some(filename.as_str()).filter(|s| !s.is_empty()),
        |prog| {
            let _ = app.emit("iso-progress", prog);
        },
    )
    .await
    {
        Ok(res) => {
            emit_progress(&app, 100, &res.summary);
            Ok(res.dest_path.to_string_lossy().into_owned())
        }
        Err(e) => {
            emit_progress(&app, 0, "");
            Err(e.to_string())
        }
    }
}

#[tauri::command]
pub fn list_usb_isos(usb_root: String) -> Vec<String> {
    let mut isos = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&usb_root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = name.to_ascii_lowercase();
                    if lower.ends_with(".iso")
                        || lower.ends_with(".img")
                        || lower.ends_with(".wim")
                        || lower.ends_with(".vhd")
                        || lower.ends_with(".vhdx")
                    {
                        isos.push(format!("/{name}"));
                    }
                }
            }
        }
    }
    isos.sort();
    isos
}

#[tauri::command]
pub async fn pick_iso_file(mode: Option<String>) -> Result<Option<(String, u64)>, String> {
    let is_dat = mode
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("dat") || m.eq_ignore_ascii_case("persistence"));
    tauri::async_runtime::spawn_blocking(move || {
        let picked: Option<String> = {
            #[cfg(target_os = "linux")]
            {
                let (title, zen_filter, kd_filter) = if is_dat {
                    (
                        "Select Persistence Image (.dat)",
                        "Persistence Images | *.dat *.img",
                        "*.dat *.img|Persistence Images",
                    )
                } else {
                    (
                        "Select Bootable Image",
                        "Disk Images | *.iso *.img *.wim *.vhd *.vhdx",
                        "*.iso *.img *.wim *.vhd *.vhdx|Disk Images",
                    )
                };
                if let Ok(out) = std::process::Command::new("zenity")
                    .args([
                        "--file-selection",
                        &format!("--title={title}"),
                        &format!("--file-filter={zen_filter}"),
                        "--file-filter=All Files | *",
                    ])
                    .output()
                {
                    if out.status.success() {
                        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if !s.is_empty() { Some(s) } else { None }
                    } else {
                        None
                    }
                } else if let Ok(out) = std::process::Command::new("kdialog")
                    .args(["--getopenfilename", ".", kd_filter])
                    .output()
                {
                    if out.status.success() {
                        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                        if !s.is_empty() { Some(s) } else { None }
                    } else {
                        None
                    }
                } else {
                    return Err("No file picker (zenity or kdialog) found".to_string());
                }
            }
            #[cfg(target_os = "windows")]
            {
                let ps = if is_dat {
                    "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Persistence Images|*.dat;*.img|All Files|*.*'; if ($f.ShowDialog() -eq 'OK') { $f.FileName }"
                } else {
                    "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.OpenFileDialog; $f.Filter = 'Disk Images|*.iso;*.img;*.wim;*.vhd;*.vhdx|All Files|*.*'; if ($f.ShowDialog() -eq 'OK') { $f.FileName }"
                };
                let out = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-Command", ps])
                    .output()
                    .map_err(|e| e.to_string())?;
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.is_empty() { None } else { Some(s) }
            }
            #[cfg(target_os = "macos")]
            {
                let prompt = if is_dat {
                    "POSIX path of (choose file with prompt \"Select Persistence .dat File\")"
                } else {
                    "POSIX path of (choose file with prompt \"Select Bootable Image\")"
                };
                let out = std::process::Command::new("osascript")
                    .args(["-e", prompt])
                    .output()
                    .map_err(|e| e.to_string())?;
                let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                if s.is_empty() { None } else { Some(s) }
            }
        };

        if let Some(p) = picked {
            let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            Ok(Some((p, size)))
        } else {
            Ok(None)
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn pick_directory(initial_dir: Option<String>) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let _start = initial_dir.unwrap_or_else(|| "/".to_string());
        #[cfg(target_os = "linux")]
        {
            if let Ok(out) = std::process::Command::new("zenity")
                .args(["--file-selection", "--directory", "--title=Select ISO Directory for Netboot", "--filename", &format!("{_start}/")])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    return Ok(if s.is_empty() { None } else { Some(s) });
                }
                if out.status.code() == Some(1) {
                    return Ok(None);
                }
            }
            if let Ok(out) = std::process::Command::new("kdialog")
                .args(["--getexistingdirectory", &_start])
                .output()
            {
                if out.status.success() {
                    let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
                    return Ok(if s.is_empty() { None } else { Some(s) });
                }
                return Ok(None);
            }
            Err("No directory picker (zenity or kdialog) found".to_string())
        }
        #[cfg(target_os = "windows")]
        {
            let ps = "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.FolderBrowserDialog; if ($f.ShowDialog() -eq 'OK') { $f.SelectedPath }";
            let out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", ps])
                .output()
                .map_err(|e| e.to_string())?;
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if s.is_empty() { None } else { Some(s) })
        }
        #[cfg(target_os = "macos")]
        {
            let out = std::process::Command::new("osascript")
                .args(["-e", "POSIX path of (choose folder with prompt \"Select ISO Directory\")"])
                .output()
                .map_err(|e| e.to_string())?;
            let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
            Ok(if s.is_empty() { None } else { Some(s) })
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[tauri::command]
pub async fn copy_local_iso(app: AppHandle, src_path: String, dest_dir: String) -> Result<String, String> {
    let src = PathBuf::from(&src_path);
    let fname = src
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| "Invalid source file path".to_string())?;
    let safe_name = validate_safe_filename(fname).map_err(|e| e.to_string())?;
    let dest_dir_pb = PathBuf::from(&dest_dir);
    let dest = dest_dir_pb.join(&safe_name);
    emit_progress(&app, 1, "Checking USB capacity & opening ISO file...");
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        use std::io::{Read, Write};
        use std::time::{Duration, Instant};

        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Dir error: {e}"))?;
        }
        let mut reader =
            std::fs::File::open(&src).map_err(|e| format!("Failed to open source ISO: {e}"))?;
        let total_bytes = reader.metadata().map(|m| m.len()).unwrap_or(0);
        preflight_usb_file_write(&dest_dir_pb, total_bytes, &safe_name)?;
        let part = dest
            .parent()
            .unwrap()
            .join(format!(".{safe_name}.bootloom.part.{}", std::process::id()));
        let mut writer = std::io::BufWriter::with_capacity(
            4 * 1024 * 1024,
            std::fs::File::create(&part).map_err(|e| format!("Failed to create USB file: {e}"))?,
        );

        let mut buf = vec![0u8; 4 * 1024 * 1024];
        let mut copied: u64 = 0;
        let start = Instant::now();
        let mut last_emit: Option<Instant> = None;

        loop {
            let n = match reader.read(&mut buf) {
                Ok(n) => n,
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    return Err(format!("Read error: {e}"));
                }
            };
            if n == 0 {
                break;
            }
            if let Err(e) = writer.write_all(&buf[..n]) {
                let _ = std::fs::remove_file(&part);
                return Err(format!("USB write error: {e}"));
            }
            copied += n as u64;

            let now = Instant::now();
            if last_emit
                .map(|t| now.duration_since(t) >= Duration::from_millis(120))
                .unwrap_or(true)
            {
                let elapsed = start.elapsed().as_secs_f64().max(0.001);
                let speed = (copied as f64 / (1024.0 * 1024.0)) / elapsed;
                let pct = (copied * 95)
                    .checked_div(total_bytes)
                    .map(|v| v.clamp(1, 95) as u8)
                    .unwrap_or(50);
                let label = if total_bytes > 0 {
                    format!(
                        "Copying ISO to USB: {:.1} / {:.1} MB ({:.1} MB/s)...",
                        copied as f64 / (1024.0 * 1024.0),
                        total_bytes as f64 / (1024.0 * 1024.0),
                        speed
                    )
                } else {
                    format!(
                        "Copying ISO to USB: {:.1} MB ({:.1} MB/s)...",
                        copied as f64 / (1024.0 * 1024.0),
                        speed
                    )
                };
                emit_progress(&app_bg, pct, &label);
                last_emit = Some(now);
            }
        }

        emit_progress(&app_bg, 97, "Syncing ISO to USB flash...");
        writer.flush().map_err(|e| format!("Flush error: {e}"))?;
        let raw = writer.into_inner().map_err(|e| e.to_string())?;
        raw.sync_all().map_err(|e| format!("Sync error: {e}"))?;
        std::fs::rename(&part, &dest).map_err(|e| format!("Atomic rename error: {e}"))?;
        Ok(dest.to_string_lossy().into_owned())
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;

    if res.is_ok() {
        emit_progress(&app, 100, "ISO copied to USB");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}

#[tauri::command]
pub fn check_outdated_iso_pairs(usb_root: String) -> Vec<IsoUpdateCandidate> {
    let mut local = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&usb_root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file() {
                if let Some(name) = p.file_name().and_then(|n| n.to_str()) {
                    let lower = name.to_lowercase();
                    if lower.ends_with(".iso") || lower.ends_with(".img") {
                        local.push(name.to_string());
                    }
                }
            }
        }
    }
    find_outdated_iso_pairs(&local)
}

#[tauri::command]
pub async fn update_usb_iso(
    app: AppHandle,
    usb_root: String,
    old_filename: String,
    entry: IsoEntry,
) -> Result<String, String> {
    let root = PathBuf::from(&usb_root);
    let safe_old = validate_safe_filename(&old_filename).map_err(|e| e.to_string())?;
    emit_progress(&app, 1, &format!("Updating {} -> {}...", safe_old, entry.version));

    match download_catalog_iso_verified(&entry.id, &root, None, None, |prog| {
        let _ = app.emit("iso-progress", prog);
    })
    .await
    {
        Ok(res) => {
            let old_path = root.join(&safe_old);
            let old_canon = std::fs::canonicalize(&old_path).unwrap_or_else(|_| old_path.clone());
            let new_canon = std::fs::canonicalize(&res.dest_path).unwrap_or_else(|_| res.dest_path.clone());
            if old_canon != new_canon && old_path.is_file() {
                let _ = std::fs::remove_file(&old_path);
            }
            let badge = match res.verification {
                VerificationOutcome::GpgAndChecksumVerified => " [GPG + SHA-256 verified]",
                VerificationOutcome::ChecksumOnlyUnsigned => " [SHA-256 verified, UNSIGNED]",
                VerificationOutcome::Unverified => " [UNVERIFIED]",
            };
            emit_progress(&app, 100, &res.summary);
            Ok(format!(
                "Updated to {}{badge} (removed old {safe_old})",
                res.dest_path.display()
            ))
        }
        Err(e) => {
            emit_progress(&app, 0, "");
            Err(e.to_string())
        }
    }
}

#[tauri::command]
pub async fn compute_hashes_cmd(app: AppHandle, file_path: String) -> Result<FileHashes, String> {
    emit_progress(&app, 2, "Computing MD5 / SHA-1 / SHA-256 / SHA-512...");
    let app_bg = app.clone();
    let res = tauri::async_runtime::spawn_blocking(move || {
        compute_file_hashes(&PathBuf::from(file_path), |pct| {
            emit_progress(&app_bg, pct, &format!("Hashing image... ({pct}%)"));
        })
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?;
    if res.is_ok() {
        emit_progress(&app, 100, "Hashes computed");
    } else {
        emit_progress(&app, 0, "");
    }
    res
}
