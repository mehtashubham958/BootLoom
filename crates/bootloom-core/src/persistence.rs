use crate::downloader::validate_safe_filename;
use crate::formatter::preflight_usb_file_write;
use serde_json::{json, Value};
#[cfg(target_os = "linux")]
use std::io::Write;
use std::path::Path;
use std::process::Command;
#[cfg(target_os = "linux")]
use std::process::Stdio;

fn validate_fs_type(fs_type: &str) -> Result<&'static str, String> {
    match fs_type.trim().to_ascii_lowercase().as_str() {
        "xfs" => Ok("mkfs.xfs"),
        "ext4" | "" => Ok("mkfs.ext4"),
        other => Err(format!("Unsupported persistence filesystem '{other}' (expected ext4 or xfs).")),
    }
}

/// Create and format a sparse `.dat` persistence overlay file (ext4 or xfs).
pub fn create_persistence_file(
    dest_path: &Path,
    size_mb: u64,
    label: &str,
    fs_type: &str,
) -> Result<(), String> {
    let mkfs = validate_fs_type(fs_type)?;
    let max_lbl = if mkfs == "mkfs.xfs" { 12 } else { 16 };
    let clean_label: String = {
        let s: String = label
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
            .take(max_lbl)
            .collect();
        if s.is_empty() { "casper-rw".to_string() } else { s }
    };

    #[cfg(target_os = "macos")]
    {
        let _ = (dest_path, size_mb, mkfs, clean_label);
        return Err(
            "Creating ext4/xfs persistence images natively is supported on Linux (or Windows with WSL); macOS does not ship mkfs.ext4/mkfs.xfs."
                .to_string(),
        );
    }

    #[cfg(not(target_os = "macos"))]
    {
        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        let file = std::fs::File::create(dest_path).map_err(|e| e.to_string())?;
        file.set_len(size_mb * 1024 * 1024)
            .map_err(|e| e.to_string())?;
        drop(file);

        #[cfg(target_os = "windows")]
        {
            let win_path = dest_path.to_string_lossy().into_owned();
            // 1. Pre-built ext4 persistence template (zero WSL required)
            if fs_type == "ext4" {
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(base) = exe.parent() {
                        let tmpl_dir = base.join("resources").join("persistence-templates");
                        let raw_tmpl = tmpl_dir.join(format!("persistence_ext4_{size_mb}MB.dat"));
                        let xz_tmpl = tmpl_dir.join(format!("persistence_ext4_{size_mb}MB.dat.xz"));
                        let size_label = match size_mb {
                            256 => Some("256MB"),
                            512 => Some("512MB"),
                            1024 => Some("1GB"),
                            2048 => Some("2GB"),
                            4096 => Some("4GB"),
                            _ => None,
                        };
                        if let Some(sz) = size_label {
                            let label_key = if clean_label.eq_ignore_ascii_case("persistence") {
                                "persistence"
                            } else if clean_label.eq_ignore_ascii_case("mx-persist") {
                                "MX-Persist"
                            } else if clean_label.eq_ignore_ascii_case("vtoycow") {
                                "vtoycow"
                            } else {
                                "casper-rw"
                            };
                            let sz_7z = tmpl_dir.join(format!("persistence_ext4_{sz}_{label_key}.dat.7z"));
                            if sz_7z.is_file() {
                                let tmp_dir = std::env::temp_dir().join(format!("bl_p_{}", std::process::id()));
                                let _ = std::fs::remove_dir_all(&tmp_dir);
                                let _ = std::fs::create_dir_all(&tmp_dir);
                                let mut extracted = false;
                                for extractor in ["tar.exe", "7z.exe"] {
                                    let res = if extractor == "tar.exe" {
                                        crate::drives::hidden_command(extractor)
                                            .args(["-xf", &sz_7z.to_string_lossy(), "-C", &tmp_dir.to_string_lossy()])
                                            .output()
                                    } else {
                                        crate::drives::hidden_command(extractor)
                                            .args(["x", "-y", &format!("-o{}", tmp_dir.display()), &sz_7z.to_string_lossy()])
                                            .output()
                                    };
                                    if res.is_ok_and(|o| o.status.success()) {
                                        extracted = true;
                                        break;
                                    }
                                }
                                if extracted {
                                    if let Ok(entries) = std::fs::read_dir(&tmp_dir) {
                                        for e in entries.flatten() {
                                            let p = e.path();
                                            if p.extension().is_some_and(|x| x == "dat") {
                                                let copy_ok = std::fs::copy(&p, dest_path).is_ok();
                                                let _ = std::fs::remove_dir_all(&tmp_dir);
                                                if copy_ok {
                                                    return Ok(());
                                                }
                                            }
                                        }
                                    }
                                }
                                let _ = std::fs::remove_dir_all(&tmp_dir);
                            }
                        }
                        if raw_tmpl.is_file() {
                            std::fs::copy(&raw_tmpl, dest_path)
                                .map_err(|e| format!("Failed to copy persistence template: {e}"))?;
                            return Ok(());
                        }
                        if xz_tmpl.is_file() {
                            if let Ok(f_in) = std::fs::File::open(&xz_tmpl) {
                                let mut reader = std::io::BufReader::new(f_in);
                                if let Ok(mut f_out) = std::fs::File::create(dest_path) {
                                    if lzma_rs::xz_decompress(&mut reader, &mut f_out).is_ok() {
                                        return Ok(());
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // 2. Native mke2fs.exe backup (bundled in resources/tools/ or on PATH)
            if fs_type == "ext4" {
                let mut mke2fs_cands: Vec<std::path::PathBuf> = Vec::new();
                if let Ok(exe) = std::env::current_exe() {
                    if let Some(base) = exe.parent() {
                        mke2fs_cands.push(base.join("resources").join("tools").join("mke2fs.exe"));
                    }
                }
                mke2fs_cands.push(std::path::PathBuf::from("mke2fs.exe"));
                for bin in mke2fs_cands {
                    let out = crate::drives::hidden_command(&bin.to_string_lossy())
                        .args(["-t", "ext4", "-F", "-L", &clean_label, &win_path])
                        .output();
                    if let Ok(res) = out {
                        if res.status.success() {
                            return Ok(());
                        }
                    }
                }
            }

            // 3. WSL fallback (hidden window)
            let path_out = crate::drives::hidden_command("wsl")
                .args(["-e", "wslpath", "-u", &win_path])
                .output()
                .map_err(|e| {
                    let _ = std::fs::remove_file(dest_path);
                    format!("No persistence template or mke2fs.exe found, and WSL is unavailable ({e}). Run `wsl --install` or create persistence on Linux.")
                })?;
            if !path_out.status.success() {
                let _ = std::fs::remove_file(dest_path);
                let err = String::from_utf8_lossy(&path_out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    "WSL `wslpath` failed. Ensure a WSL distro is initialized (`wsl --install`).".to_string()
                } else {
                    err
                });
            }
            let wsl_path = String::from_utf8_lossy(&path_out.stdout).trim().to_string();
            if wsl_path.is_empty() {
                let _ = std::fs::remove_file(dest_path);
                return Err("WSL returned empty Linux path for persistence file.".to_string());
            }
            let out = crate::drives::hidden_command("wsl")
                .args(["-e", mkfs, "-F", "-L", &clean_label, &wsl_path])
                .output()
                .map_err(|e| {
                    let _ = std::fs::remove_file(dest_path);
                    format!("Failed to run WSL {mkfs}: {e}")
                })?;
            if !out.status.success() {
                let _ = std::fs::remove_file(dest_path);
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(if err.is_empty() {
                    format!("WSL {mkfs} failed. Ensure `e2fsprogs`/`xfsprogs` is installed in WSL.")
                } else {
                    err
                });
            }
            Ok(())
        }

        #[cfg(target_os = "linux")]
        {
            let out = Command::new(mkfs)
                .args(["-F", "-L", &clean_label])
                .arg(dest_path)
                .output()
                .map_err(|e| {
                    let _ = std::fs::remove_file(dest_path);
                    format!("Failed to run {mkfs}: {e}")
                })?;

            if !out.status.success() {
                let _ = std::fs::remove_file(dest_path);
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }
            Ok(())
        }
    }
}

fn preflight_resize_dat(dat_path: &Path, delta_mb: i64) -> Result<(), String> {
    let meta = std::fs::metadata(dat_path).map_err(|e| e.to_string())?;
    if delta_mb < 0 {
        let cur_mb = meta.len() / (1024 * 1024);
        let reduce_mb = delta_mb.unsigned_abs();
        if reduce_mb >= cur_mb {
            return Err(format!(
                "Cannot shrink by {reduce_mb} MB: {} is only {cur_mb} MB.",
                dat_path.display()
            ));
        }
        return Ok(());
    }
    if delta_mb == 0 {
        return Ok(());
    }
    let add_bytes = (delta_mb as u64).saturating_mul(1024 * 1024);
    let total_bytes = meta.len().saturating_add(add_bytes);
    if total_bytes > crate::formatter::FAT32_MAX_FILE_BYTES {
        if let Some(fs) = crate::formatter::query_mount_fstype(dat_path) {
            if fs.contains("vfat") || fs.contains("fat32") || fs.contains("msdos") {
                return Err(format!(
                    "Target USB filesystem is FAT32 ({fs}), which cannot grow a file to {} MB (>= 4 GiB limit).",
                    total_bytes / (1024 * 1024)
                ));
            }
        }
    }
    if let Some(avail) = crate::formatter::available_space_bytes(dat_path) {
        if avail < add_bytes {
            return Err(format!(
                "Insufficient free space to extend by {delta_mb} MB ({} MB free).",
                avail / (1024 * 1024)
            ));
        }
    }
    Ok(())
}

/// Create a BootLoom persistence `.dat` file (optionally LUKS2-encrypted on Linux) and link it in `/ventoy/ventoy.json`.
#[allow(clippy::too_many_arguments)]
pub fn create_bootloom_persistence(
    usb_root: &Path,
    installer_script: &Path,
    out_filename: &str,
    size_mb: u64,
    label: &str,
    fs_type: &str,
    passphrase: Option<&str>,
    iso_rel_path: Option<&str>,
    persistence_conf: Option<&str>,
) -> Result<String, String> {
    create_bootloom_persistence_with_progress(
        usb_root,
        installer_script,
        out_filename,
        size_mb,
        label,
        fs_type,
        passphrase,
        iso_rel_path,
        persistence_conf,
        |_, _| {},
    )
}

/// Create a BootLoom persistence `.dat` file with progress callbacks and link it in `/ventoy/ventoy.json`.
#[allow(clippy::too_many_arguments)]
pub fn create_bootloom_persistence_with_progress<F>(
    usb_root: &Path,
    installer_script: &Path,
    out_filename: &str,
    size_mb: u64,
    label: &str,
    fs_type: &str,
    passphrase: Option<&str>,
    iso_rel_path: Option<&str>,
    persistence_conf: Option<&str>,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u8, &str),
{
    if size_mb < 64 {
        return Err("Persistence size must be at least 64 MB.".to_string());
    }
    let clean_name = validate_safe_filename(out_filename.trim().trim_start_matches('/'))
        .map_err(|e| e.to_string())?;
    preflight_usb_file_write(
        usb_root,
        size_mb.saturating_mul(1024 * 1024),
        &clean_name,
    )?;
    let want_encrypted = passphrase.is_some_and(|p| !p.is_empty());
    let dest_path = usb_root.join(&clean_name);
    on_progress(12, &format!("Preparing {clean_name} ({size_mb} MB)..."));

    #[cfg(target_os = "linux")]
    {
        if let Some(pass) = passphrase.filter(|p| !p.is_empty()) {
            if pass.len() < 8 {
                return Err("Encryption passphrase must be at least 8 characters.".to_string());
            }
            if !installer_script.exists() {
                return Err(format!(
                    "Persistence helper script missing at {}",
                    installer_script.display()
                ));
            }
            let _ = validate_fs_type(fs_type)?;
            // Stage CreatePersistentImg.sh outside the AppImage FUSE mount so root (pkexec) can read it
            let staged_script = std::env::temp_dir().join(format!(
                "bootloom_CreatePersistentImg_{}.sh",
                std::process::id()
            ));
            std::fs::copy(&installer_script, &staged_script).map_err(|e| {
                format!(
                    "Failed to stage CreatePersistentImg.sh from {}: {e}",
                    installer_script.display()
                )
            })?;
            let mut args = vec![
                "sh".to_string(),
                "-c".to_string(),
                r#"set -e; SRC="$1"; shift; STG=$(mktemp -d /tmp/bl_pstage_XXXXXX); chmod 700 "$STG"; trap 'rm -rf "$STG"' EXIT; cp "$SRC" "$STG/CreatePersistentImg.sh"; chmod +x "$STG/CreatePersistentImg.sh"; cd "$STG" && bash "$STG/CreatePersistentImg.sh" "$@""#.to_string(),
                "bootloom-persist".to_string(),
                staged_script.to_string_lossy().into_owned(),
                "-s".to_string(),
                size_mb.to_string(),
                "-t".to_string(),
                fs_type.to_string(),
                "-l".to_string(),
                label.to_string(),
                "-o".to_string(),
                dest_path.to_string_lossy().into_owned(),
                "-e".to_string(),
            ];
            if let Some(cfg) = persistence_conf.filter(|c| !c.is_empty()) {
                args.push("-c".to_string());
                args.push(cfg.to_string());
            }

            on_progress(35, "Allocating & encrypting LUKS2 persistence via CreatePersistentImg.sh...");
            let mut child = Command::new("pkexec")
                .args(&args)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Failed to run CreatePersistentImg.sh via pkexec: {e}"))?;

            if let Some(mut stdin) = child.stdin.take() {
                stdin
                    .write_all(pass.as_bytes())
                    .map_err(|e| e.to_string())?;
            }
            let out = child.wait_with_output().map_err(|e| e.to_string())?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Err(if !err.is_empty() { err } else { msg });
            }
            on_progress(88, "Finalizing LUKS2 persistence image...");
        } else {
            on_progress(35, &format!("Allocating & formatting {fs_type} persistence ({size_mb} MB)..."));
            create_persistence_file(&dest_path, size_mb, label, fs_type)?;
            on_progress(88, "Updating ventoy.json persistence links...");
        }
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (installer_script, persistence_conf);
        if want_encrypted {
            return Err(
                "LUKS2 encrypted persistence requires a Linux host (`cryptsetup`); refusing to create an unencrypted persistence image when a passphrase was provided."
                    .to_string(),
            );
        }
        create_persistence_file(&dest_path, size_mb, label, fs_type)?;
    }

    // Link persistence image to the target ISO in /ventoy/ventoy.json if an ISO path was specified
    if let Some(iso) = iso_rel_path.filter(|s| !s.trim().is_empty()) {
        let iso_norm = if iso.starts_with('/') {
            iso.to_string()
        } else {
            format!("/{iso}")
        };
        let backend_norm = format!("/{clean_name}");
        let ventoy_dir = usb_root.join("ventoy");
        std::fs::create_dir_all(&ventoy_dir).map_err(|e| e.to_string())?;
        let vjson_path = ventoy_dir.join("ventoy.json");

        let mut root_val: Value = if vjson_path.exists() {
            let txt = std::fs::read_to_string(&vjson_path)
                .map_err(|e| format!("Failed to read {}: {e}", vjson_path.display()))?;
            serde_json::from_str(&txt)
                .map_err(|e| format!("Invalid JSON in {} (refusing to overwrite): {e}", vjson_path.display()))?
        } else {
            json!({})
        };

        let obj = root_val
            .as_object_mut()
            .ok_or_else(|| "Invalid ventoy.json root".to_string())?;
        let arr = obj
            .entry("persistence")
            .or_insert_with(|| json!([]))
            .as_array_mut()
            .ok_or_else(|| "Invalid persistence array in ventoy.json".to_string())?;

        arr.retain(|entry| entry.get("image").and_then(|v| v.as_str()) != Some(&iso_norm));
        arr.push(json!({
            "image": iso_norm,
            "backend": [backend_norm]
        }));

        let pretty = serde_json::to_string_pretty(&root_val).map_err(|e| e.to_string())?;
        let tmp_json = ventoy_dir.join(format!(".ventoy.json.tmp.{}", std::process::id()));
        std::fs::write(&tmp_json, pretty).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp_json, &vjson_path).map_err(|e| e.to_string())?;
    }

    on_progress(100, "Persistence ready");
    Ok(format!(
        "Created {} persistence ({} MB, {}) at {}",
        if want_encrypted { "LUKS2 encrypted" } else { "standard" },
        size_mb,
        label,
        dest_path.display()
    ))
}

/// Extend (or shrink ext2/3/4) an existing `.dat` persistence file by `delta_mb` megabytes.
pub fn extend_bootloom_persistence(
    extend_script: &Path,
    dat_path: &Path,
    delta_mb: i64,
) -> Result<String, String> {
    extend_bootloom_persistence_with_pass(extend_script, dat_path, delta_mb, None)
}

/// Extend (or shrink unencrypted ext2/3/4) an existing `.dat` persistence file, supporting LUKS2 containers when `passphrase` is provided.
pub fn extend_bootloom_persistence_with_pass(
    extend_script: &Path,
    dat_path: &Path,
    delta_mb: i64,
    passphrase: Option<&str>,
) -> Result<String, String> {
    if delta_mb == 0 {
        return Err("Specify a non-zero resize delta in MB.".to_string());
    }
    if !dat_path.is_file() {
        return Err(format!(
            "Persistence file does not exist: {}",
            dat_path.display()
        ));
    }
    preflight_resize_dat(dat_path, delta_mb)?;

    #[cfg(target_os = "linux")]
    {
        if !extend_script.exists() {
            return Err(format!(
                "ExtendPersistentImg.sh helper missing at {}",
                extend_script.display()
            ));
        }
        // Stage ExtendPersistentImg.sh outside the AppImage FUSE mount so root (pkexec) can read it
        let staged_extend = std::env::temp_dir().join(format!(
            "bootloom_ExtendPersistentImg_{}.sh",
            std::process::id()
        ));
        std::fs::copy(&extend_script, &staged_extend).map_err(|e| {
            format!(
                "Failed to stage ExtendPersistentImg.sh from {}: {e}",
                extend_script.display()
            )
        })?;
        let args = [
            "sh".to_string(),
            "-c".to_string(),
            r#"set -e; SRC="$1"; shift; STG=$(mktemp -d /tmp/bl_estage_XXXXXX); chmod 700 "$STG"; trap 'rm -rf "$STG"' EXIT; cp "$SRC" "$STG/ExtendPersistentImg.sh"; chmod +x "$STG/ExtendPersistentImg.sh"; cd "$STG" && bash "$STG/ExtendPersistentImg.sh" "$@""#.to_string(),
            "bootloom-extend".to_string(),
            staged_extend.to_string_lossy().into_owned(),
            dat_path.to_string_lossy().into_owned(),
            delta_mb.to_string(),
        ];
        let mut child = Command::new("pkexec")
            .args(&args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to invoke pkexec ExtendPersistentImg.sh: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            if let Some(pass) = passphrase.filter(|p| !p.is_empty()) {
                let _ = stdin.write_all(pass.as_bytes());
            }
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        let action = if delta_mb > 0 { "Extended" } else { "Shrunk" };
        Ok(format!(
            "{action} persistence {} by {} MB",
            dat_path.display(),
            delta_mb.abs()
        ))
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (extend_script, delta_mb, passphrase);
        Err("Resizing ext4/xfs persistence `.dat` containers requires a Linux host (`resize2fs`/`xfs_growfs`).".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_persistence_rejects_traversal_and_bad_fs() {
        let dir = std::env::temp_dir().join(format!("bootloom_persist_t_{}", std::process::id()));
        let err = create_bootloom_persistence(
            &dir,
            Path::new("/nonexistent"),
            "../evil.dat",
            128,
            "casper-rw",
            "ext4",
            None,
            None,
            None,
        )
        .unwrap_err();
        assert!(err.contains("unsafe") || err.contains("Rejected"));

        assert!(validate_fs_type("btrfs").is_err());
        assert_eq!(validate_fs_type("ext4").unwrap(), "mkfs.ext4");
        assert_eq!(validate_fs_type("xfs").unwrap(), "mkfs.xfs");
    }
}
