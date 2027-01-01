use crate::drives::capture_verified_device_binding;
#[cfg(target_os = "windows")]
use crate::drives::list_removable_drives;
#[cfg(target_os = "windows")]
use crate::theme::{apply_bootloom_theme_bundle, GrubThemeConfig};
use std::path::PathBuf;

pub const VENTOY_WIN_ZIP_URL: &str =
    "https://github.com/ventoy/Ventoy/releases/download/v1.1.19/ventoy-1.1.19-windows.zip";
pub const VENTOY_WIN_ZIP_SHA256: &str =
    "08c5b2ffabcb81da89eb24fc3607842cb58ada3ee67579f16682208aef685b00";

#[derive(Debug, Clone)]
pub struct InstallBootLoomOptions {
    pub device_id: String,
    pub non_destructive: bool,
    pub use_gpt: bool,
    pub secure_boot: bool,
    pub resources_dir: PathBuf,
}

/// Locate the BootLoom `resources` directory across installed bundles and workspace builds.
pub fn find_core_resources_dir() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources"));
            candidates.push(dir.join("_up_").join("resources"));
            if let Some(up1) = dir.parent() {
                candidates.push(up1.join("resources"));
                if let Some(up2) = up1.parent() {
                    candidates.push(up2.join("resources"));
                }
            }
        }
    }
    candidates.push(PathBuf::from("resources"));
    candidates.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../resources"
    )));

    candidates.into_iter().find(|p| {
        p.join("installer").join("Ventoy2Disk.sh").is_file()
            || p.join("bootloom-diag.iso").is_file()
            || p.join("theme").is_dir()
    })
}

/// Build the Windows `Ventoy2Disk_X64.exe` CLI argument list.
pub fn build_windows_installer_args(
    phy_num: u32,
    non_destructive: bool,
    use_gpt: bool,
    secure_boot: bool,
) -> Vec<String> {
    let mut cli_args = vec![
        "VTOYCLI".to_string(),
        if non_destructive { "/U" } else { "/I" }.to_string(),
        format!("/PhyDrive:{phy_num}"),
    ];
    if !non_destructive {
        if use_gpt {
            cli_args.push("/GPT".to_string());
        }
        if !secure_boot {
            cli_args.push("/NoSB".to_string());
        }
    }
    cli_args
}

/// Install or non-destructively upgrade BootLoom's bootloader, GRUB2 theme, and Netboot (`ipxe.krn`/`ipxe.efi`/`wimboot`) assets.
pub async fn install_bootloom_bootloader<F>(
    opts: InstallBootLoomOptions,
    mut on_progress: F,
) -> Result<String, String>
where
    F: FnMut(u8, &str) + Send + 'static,
{
    on_progress(10, "Binding verified USB device identity...");

    #[cfg(target_os = "windows")]
    let prepared_win_dir = {
        let bundled_win = opts.resources_dir.join("installer-win");
        let cache_base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir())
            .join("BootLoom")
            .join("installer-win");
        let win_dir = if bundled_win.join("Ventoy2Disk.exe").exists()
            || bundled_win.join("Ventoy2Disk_X64.exe").exists()
        {
            bundled_win
        } else {
            cache_base
        };

        if !win_dir.join("Ventoy2Disk.exe").exists()
            && !win_dir.join("Ventoy2Disk_X64.exe").exists()
        {
            on_progress(
                15,
                "Downloading & SHA-256 verifying Windows bootloader assets (v1.1.19)...",
            );
            std::fs::create_dir_all(&win_dir).map_err(|e| e.to_string())?;
            let zip_path = win_dir.join("ventoy-win.zip");
            crate::downloader::download_and_verify(
                "ventoy-win",
                VENTOY_WIN_ZIP_URL,
                &zip_path,
                Some(VENTOY_WIN_ZIP_SHA256),
                |_| {},
            )
            .await
            .map_err(|e| format!("Windows bootloader verification failed: {e}"))?;

            // Extract using Rust's `zip` crate (avoids flaky PowerShell Expand-Archive)
            let zp_clone = zip_path.clone();
            let wd_clone = win_dir.clone();
            tokio::task::spawn_blocking(move || -> Result<(), String> {
                let file = std::fs::File::open(&zp_clone)
                    .map_err(|e| format!("Failed to open downloaded Ventoy zip: {e}"))?;
                let mut archive = zip::ZipArchive::new(file)
                    .map_err(|e| format!("Invalid Ventoy zip archive: {e}"))?;
                for i in 0..archive.len() {
                    let mut entry = archive
                        .by_index(i)
                        .map_err(|e| format!("Zip entry read error: {e}"))?;
                    let Some(enclosed) = entry.enclosed_name() else {
                        continue;
                    };
                    // Strip leading `ventoy-*/` directory so Ventoy2Disk_X64.exe sits in win_dir
                    let mut comps = enclosed.components();
                    let first = comps.next();
                    let rel = match first {
                        Some(std::path::Component::Normal(s))
                            if s.to_string_lossy().starts_with("ventoy-") =>
                        {
                            comps.as_path().to_path_buf()
                        }
                        _ => enclosed.to_path_buf(),
                    };
                    if rel.as_os_str().is_empty() {
                        continue;
                    }
                    let out_path = wd_clone.join(&rel);
                    if entry.is_dir() {
                        std::fs::create_dir_all(&out_path)
                            .map_err(|e| format!("Failed to create dir {}: {e}", out_path.display()))?;
                    } else {
                        if let Some(parent) = out_path.parent() {
                            std::fs::create_dir_all(parent)
                                .map_err(|e| format!("Failed to create parent dir: {e}"))?;
                        }
                        let mut out_file = std::fs::File::create(&out_path)
                            .map_err(|e| format!("Failed to create {}: {e}", out_path.display()))?;
                        std::io::copy(&mut entry, &mut out_file)
                            .map_err(|e| format!("Failed to write {}: {e}", out_path.display()))?;
                    }
                }
                Ok(())
            })
            .await
            .map_err(|e| format!("Unpack task join error: {e}"))??;
            let _ = std::fs::remove_file(&zip_path);
            if !win_dir.join("Ventoy2Disk.exe").exists()
            && !win_dir.join("Ventoy2Disk_X64.exe").exists()
        {
                return Err("Failed to unpack verified Windows installer assets: Ventoy2Disk_X64.exe missing after extraction.".to_string());
            }
        }
        win_dir
    };

    on_progress(15, "Verifying target removable drive & launching installer...");

    tokio::task::spawn_blocking(move || {
        let binding = capture_verified_device_binding(&opts.device_id)?;

        #[cfg(target_os = "linux")]
        {
            use std::io::{BufRead, BufReader, Read};
            use std::process::{Command, Stdio};

            // Stage resources outside the AppImage FUSE mount (/tmp/.mount_*) so root (pkexec) can read them
            let stage_root = if opts.resources_dir.to_string_lossy().starts_with("/tmp/.mount_") {
                let dst = std::env::temp_dir().join(format!("bootloom_res_{}", std::process::id()));
                let _ = std::fs::remove_dir_all(&dst);
                let cp_out = Command::new("cp")
                    .args(["-a", &opts.resources_dir.to_string_lossy(), &dst.to_string_lossy()])
                    .output()
                    .map_err(|e| format!("Failed to stage AppImage resources: {e}"))?;
                if !cp_out.status.success() {
                    return Err(format!(
                        "Failed to stage AppImage resources: {}",
                        String::from_utf8_lossy(&cp_out.stderr).trim()
                    ));
                }
                Some(dst)
            } else {
                None
            };
            let effective_res = stage_root.as_deref().unwrap_or(&opts.resources_dir);
            let installer_dir = effective_res.join("installer");
            let theme_dir = effective_res.join("theme");
            let provision_script = effective_res.join("install_and_provision.sh");

            if !installer_dir.join("Ventoy2Disk.sh").exists() {
                return Err(format!(
                    "Installer script missing at {}",
                    installer_dir.join("Ventoy2Disk.sh").display()
                ));
            }
            if !installer_dir.join("boot/boot.img").exists() {
                return Err(
                    "Bootloader assets (boot/boot.img) are not present in resources/installer."
                        .to_string(),
                );
            }

            let flag = if opts.non_destructive { "-u" } else { "-I" };
            let mut extra_opts: Vec<&str> = Vec::new();
            if !opts.non_destructive {
                if opts.use_gpt {
                    extra_opts.push("-g");
                }
                extra_opts.push(if opts.secure_boot { "-s" } else { "-S" });
                extra_opts.push("-L");
                extra_opts.push("BootLoom");
            }
            let extra_str = extra_opts.join(" ");

            let mut pk_args = vec!["env".to_string()];
            pk_args.extend(binding.pkexec_env_args());
            pk_args.extend([
                "sh".to_string(),
                provision_script.to_string_lossy().into_owned(),
                installer_dir.to_string_lossy().into_owned(),
                theme_dir.to_string_lossy().into_owned(),
                flag.to_string(),
                binding.device_id.clone(),
                extra_str,
            ]);

            on_progress(22, "Waiting for privilege authorization...");
            let mut child = Command::new("pkexec")
                .args(&pk_args)
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| format!("Failed to launch installer: {e}"))?;

            let mut stderr_pipe = child.stderr.take();
            let err_handle = std::thread::spawn(move || {
                let mut buf = String::new();
                if let Some(ref mut se) = stderr_pipe {
                    let _ = se.read_to_string(&mut buf);
                }
                buf
            });

            let mut last_lines: Vec<String> = Vec::new();
            if let Some(stdout) = child.stdout.take() {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("BOOTLOOM_STAGE:") {
                        if let Some((pct_s, msg)) = rest.split_once(':') {
                            if let Ok(pct) = pct_s.trim().parse::<u8>() {
                                on_progress(pct, msg.trim());
                            }
                        }
                    } else if !trimmed.is_empty() {
                        if last_lines.len() >= 12 {
                            last_lines.remove(0);
                        }
                        last_lines.push(trimmed.to_string());
                    }
                }
            }

            let status = child.wait().map_err(|e| format!("Installer wait failed: {e}"))?;
            let stderr = err_handle.join().unwrap_or_default().trim().to_string();

            if !status.success() {
                let stdout_tail = last_lines.join(" | ");
                let detail = if !stderr.is_empty() { stderr } else { stdout_tail };
                return Err(if detail.is_empty() {
                    format!("Installer exited with status {status}")
                } else {
                    detail
                });
            }

            on_progress(100, "Install complete");
            Ok(if opts.non_destructive {
                format!(
                    "BootLoom upgraded cleanly on {} with BootLoom theme & Netboot menu",
                    binding.device_id
                )
            } else {
                format!(
                    "BootLoom installed on {} with BootLoom logo theme & Netboot menu",
                    binding.device_id
                )
            })
        }

        #[cfg(target_os = "windows")]
        {
            on_progress(35, "Running elevated Ventoy2Disk_X64 installer...");
            let phy_num = binding
                .device_id
                .strip_prefix("\\\\.\\PhysicalDrive")
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| format!("Invalid Windows target device: {}", binding.device_id))?;

            let win_dir = prepared_win_dir;
            let exe = if win_dir.join("Ventoy2Disk.exe").exists() {
                win_dir.join("Ventoy2Disk.exe")
            } else {
                win_dir.join("Ventoy2Disk_X64.exe")
            };
            let cli_args = build_windows_installer_args(
                phy_num,
                opts.non_destructive,
                opts.use_gpt,
                opts.secure_boot,
            );
            let guard = binding.windows_revalidation_ps(phy_num);
            let exe_q = exe.display().to_string().replace('\'', "''");
            let arg_list = cli_args
                .iter()
                .map(|a| format!("'{}'", a.replace('\'', "''")))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = std::fs::remove_file(win_dir.join("cli_done.txt"));
            let _ = std::fs::remove_file(win_dir.join("cli_log.txt"));
            let inner_ps = format!(
                "{guard} $p = Start-Process -FilePath '{exe_q}' -ArgumentList @({arg_list}) -WorkingDirectory '{}' -Wait -PassThru; if ($null -eq $p) {{ throw 'Ventoy2Disk_X64 failed to start' }}; if ($p.ExitCode -ne 0) {{ throw \"Ventoy2Disk_X64 exited with code $($p.ExitCode)\" }}",
                win_dir.display().to_string().replace('\'', "''")
            );
            crate::drives::run_elevated_powershell(&inner_ps, Some(&win_dir))
                .map_err(|e| format!("Windows installer failed: {e}"))?;
            crate::win_disk::read_ventoy_cli_result(&win_dir)
                .map_err(|e| format!("Windows installer did not complete: {e}"))?;

            on_progress(85, "Applying BootLoom theme & iPXE Netboot menu...");
            std::thread::sleep(std::time::Duration::from_secs(2));
            if let Ok(drives) = list_removable_drives() {
                if let Some(d) = drives.into_iter().find(|d| d.id == binding.device_id) {
                    if let Some(mnt) = d.mountpoints.first() {
                        let mnt_pb = PathBuf::from(mnt);
                        let _ = apply_bootloom_theme_bundle(
                            &opts.resources_dir,
                            &mnt_pb,
                            GrubThemeConfig::default(),
                        );
                    }
                }
            }
            on_progress(100, "Install complete");
            Ok(if opts.non_destructive {
                format!(
                    "BootLoom upgraded on {} with BootLoom theme & Netboot menu",
                    binding.device_id
                )
            } else {
                format!(
                    "BootLoom installed on {} with BootLoom logo theme & Netboot menu",
                    binding.device_id
                )
            })
        }

        #[cfg(target_os = "macos")]
        {
            let _ = binding;
            Err("Direct BootLoom/Ventoy bootloader partition creation is currently supported on Linux and Windows hosts; macOS supports FAT32/exFAT USB formatting, ISO management, validation, diagnostics, and Netboot.".to_string())
        }
    })
    .await
    .map_err(|e| format!("Task join error: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_installer_arg_builder() {
        assert_eq!(
            build_windows_installer_args(2, false, true, true),
            vec!["VTOYCLI", "/I", "/PhyDrive:2", "/GPT"]
        );
        assert_eq!(
            build_windows_installer_args(3, false, false, false),
            vec!["VTOYCLI", "/I", "/PhyDrive:3", "/NoSB"]
        );
        assert_eq!(
            build_windows_installer_args(1, true, true, false),
            vec!["VTOYCLI", "/U", "/PhyDrive:1"]
        );
    }
}
