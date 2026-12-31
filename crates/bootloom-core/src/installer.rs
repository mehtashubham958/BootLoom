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

/// Install or non-destructively upgrade BootLoom's bootloader, theme, `ipxe.krn`, and diagnostics ISO.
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
        let win_dir = if bundled_win.join("Ventoy2Disk_X64.exe").exists() {
            bundled_win
        } else {
            cache_base
        };

        if !win_dir.join("Ventoy2Disk_X64.exe").exists() {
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

            let zp = zip_path.display().to_string().replace('\'', "''");
            let wd = win_dir.display().to_string().replace('\'', "''");
            let ps_extract = format!(
                "$ErrorActionPreference='Stop'; \
Expand-Archive -Path '{zp}' -DestinationPath '{wd}' -Force; \
$sub = Get-ChildItem -Path '{wd}' -Directory -Filter 'ventoy-*' | Select-Object -First 1; \
if ($sub) {{ Copy-Item -Path \"$($sub.FullName)\\*\" -Destination '{wd}' -Recurse -Force }}"
            );
            let ex_out = std::process::Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_extract])
                .output()
                .map_err(|e| format!("Failed to extract Windows bootloader assets: {e}"))?;
            let _ = std::fs::remove_file(&zip_path);
            if !ex_out.status.success() || !win_dir.join("Ventoy2Disk_X64.exe").exists() {
                return Err(format!(
                    "Failed to unpack verified Windows installer assets: {}",
                    String::from_utf8_lossy(&ex_out.stderr).trim()
                ));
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

            let installer_dir = opts.resources_dir.join("installer");
            let theme_dir = opts.resources_dir.join("theme");
            let provision_script = opts.resources_dir.join("install_and_provision.sh");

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
            use std::process::Command;

            on_progress(35, "Running elevated Ventoy2Disk_X64 installer...");
            let phy_num = binding
                .device_id
                .strip_prefix("\\\\.\\PhysicalDrive")
                .and_then(|s| s.parse::<u32>().ok())
                .ok_or_else(|| format!("Invalid Windows target device: {}", binding.device_id))?;

            let win_dir = prepared_win_dir;
            let exe = win_dir.join("Ventoy2Disk_X64.exe");
            let cli_args = build_windows_installer_args(
                phy_num,
                opts.non_destructive,
                opts.use_gpt,
                opts.secure_boot,
            );
            let guard = binding.windows_revalidation_ps(phy_num);
            let exe_q = exe.display().to_string().replace('\'', "''");
            let wd_q = win_dir.display().to_string().replace('\'', "''");
            let inner_ps = format!("{guard} & '{exe_q}' {}", cli_args.join(" "));
            let ps_run = format!(
                "$p = Start-Process -FilePath 'powershell' -WorkingDirectory '{wd_q}' -ArgumentList '-NoProfile', '-Command', '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
                inner_ps.replace('\'', "''")
            );
            let out = Command::new("powershell")
                .args(["-NoProfile", "-Command", &ps_run])
                .output()
                .map_err(|e| format!("Failed to launch Windows installer: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                let detail = if !err.is_empty() { err } else { msg };
                return Err(format!(
                    "Windows installer failed (exit {}): {detail}",
                    out.status
                ));
            }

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
