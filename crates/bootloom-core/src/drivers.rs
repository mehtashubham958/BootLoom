use std::fs;
use std::path::Path;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::Command;

#[cfg(target_os = "linux")]
fn copy_dir_recursive(src: &Path, dst: &Path, files_copied: &mut u64, bytes_copied: &mut u64) {
    let Ok(entries) = fs::read_dir(src) else {
        return;
    };
    let _ = fs::create_dir_all(dst);
    for entry in entries.flatten() {
        let p = entry.path();
        let Ok(sym_meta) = fs::symlink_metadata(&p) else {
            continue;
        };
        if sym_meta.file_type().is_symlink() {
            continue;
        }
        let target = dst.join(entry.file_name());
        if sym_meta.is_dir() {
            copy_dir_recursive(&p, &target, files_copied, bytes_copied);
        } else if sym_meta.is_file() {
            if let Ok(n) = fs::copy(&p, &target) {
                *files_copied += 1;
                *bytes_copied += n;
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn is_network_or_storage_firmware(name: &str) -> bool {
    let lower = name.to_lowercase();
    const PREFIXES: &[&str] = &[
        "iwlwifi",
        "ath",
        "rtw",
        "rtl_nic",
        "rtlwifi",
        "mediatek",
        "mt7",
        "brcm",
        "bnx2",
        "cypress",
        "r816",
    ];
    PREFIXES.iter().any(|p| lower.starts_with(p))
}

#[cfg(target_os = "linux")]
fn collect_sysfs_module_links(dir: &Path, suffix_sub: &str, modules: &mut std::collections::HashSet<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let mod_link = if suffix_sub.is_empty() {
            entry.path().join("module")
        } else {
            entry.path().join(suffix_sub)
        };
        if let Ok(target) = fs::read_link(&mod_link) {
            if let Some(name) = target.file_name().and_then(|s| s.to_str()) {
                if !name.is_empty() {
                    modules.insert(name.to_string());
                }
            }
        }
    }
}

#[cfg(target_os = "linux")]
fn collect_detected_host_firmware(fw_root: &Path, fw_dest: &Path, files_copied: &mut u64, bytes_copied: &mut u64) {
    let mut modules = std::collections::HashSet::new();
    if let Ok(lspci) = Command::new("lspci").args(["-k"]).output() {
        for line in String::from_utf8_lossy(&lspci.stdout).lines() {
            let trimmed = line.trim();
            if let Some(rest) = trimmed
                .strip_prefix("Kernel driver in use:")
                .or_else(|| trimmed.strip_prefix("Kernel modules:"))
            {
                for tok in rest.split(',') {
                    let m = tok.trim();
                    if !m.is_empty() {
                        modules.insert(m.to_string());
                    }
                }
            }
        }
    }
    collect_sysfs_module_links(Path::new("/sys/class/net"), "device/driver/module", &mut modules);
    collect_sysfs_module_links(Path::new("/sys/bus/usb/drivers"), "", &mut modules);
    let mut seen_rel = std::collections::HashSet::new();
    for module in modules {
        let Ok(info) = Command::new("modinfo").args(["-F", "firmware", &module]).output() else {
            continue;
        };
        if !info.status.success() {
            continue;
        }
        for line in String::from_utf8_lossy(&info.stdout).lines() {
            let rel = line.trim().trim_start_matches('/');
            if rel.is_empty() || rel.contains("..") || !is_network_or_storage_firmware(rel) || !seen_rel.insert(rel.to_string()) {
                continue;
            }
            for suffix in ["", ".zst", ".xz"] {
                let cand = fw_root.join(format!("{rel}{suffix}"));
                if cand.is_file() {
                    let dst = fw_dest.join(format!("{rel}{suffix}"));
                    if let Some(p) = dst.parent() {
                        let _ = fs::create_dir_all(p);
                    }
                    if let Ok(n) = fs::copy(&cand, &dst) {
                        *files_copied += 1;
                        *bytes_copied += n;
                    }
                    break;
                }
            }
        }
    }
}

/// Export host network/Wi-Fi/storage drivers into `<usb_root>/BootLoom-Drivers`.
pub fn pack_host_drivers(usb_root: &Path) -> Result<String, String> {
    let dest = usb_root.join("BootLoom-Drivers");
    fs::create_dir_all(&dest).map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;

    #[cfg(target_os = "windows")]
    {
        let dest_q = dest.display().to_string().replace('\'', "''");
        let ps = format!(
            "& pnputil.exe /export-driver '*' '{dest_q}'; if ($LASTEXITCODE -ne 0) {{ throw \"pnputil exited with code $LASTEXITCODE\" }}"
        );
        crate::drives::run_elevated_powershell(&ps, None)
            .map_err(|e| format!("pnputil driver export failed: {e}"))?;
        Ok(format!("Exported Windows host drivers to {}", dest.display()))
    }

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::PermissionsExt;

        let fw_dest = dest.join("firmware");
        fs::create_dir_all(&fw_dest).map_err(|e| e.to_string())?;

        // Save hardware & loaded driver inventory
        let mut inventory = String::new();
        if let Ok(lspci) = Command::new("lspci").args(["-nnk"]).output() {
            inventory.push_str("=== PCI Devices & Kernel Drivers ===\n");
            inventory.push_str(&String::from_utf8_lossy(&lspci.stdout));
        }
        if let Ok(lsusb) = Command::new("lsusb").output() {
            inventory.push_str("\n=== USB Devices ===\n");
            inventory.push_str(&String::from_utf8_lossy(&lsusb.stdout));
        }
        if !inventory.is_empty() {
            let _ = fs::write(dest.join("hardware_inventory.txt"), inventory);
        }

        // Write executable restore helper script (relative to script location)
        let restore_script = "#!/usr/bin/env bash\nset -e\ncd \"$(dirname \"$0\")\"\nsudo cp -rn ./firmware/* /lib/firmware/\nsudo depmod -a || true\necho \"Restored BootLoom firmware files. Reboot or reload kernel modules.\"\n";
        let restore_path = dest.join("install_drivers.sh");
        let _ = fs::write(&restore_path, restore_script);
        let _ = fs::set_permissions(&restore_path, fs::Permissions::from_mode(0o755));

        let fw_candidates = [Path::new("/lib/firmware"), Path::new("/usr/lib/firmware")];
        let fw_src = fw_candidates.iter().find(|p| p.is_dir()).copied();

        let mut files_copied: u64 = 0;
        let mut bytes_copied: u64 = 0;

        if let Some(src_root) = fw_src {
            // Priority 1: pack exact firmware blobs required by detected host PCI/USB/network drivers
            collect_detected_host_firmware(src_root, &fw_dest, &mut files_copied, &mut bytes_copied);

            // Fallback: common Wi-Fi/Ethernet firmware sets if modinfo yielded none
            if files_copied == 0 {
                if let Ok(entries) = fs::read_dir(src_root) {
                    for entry in entries.flatten() {
                        let name = entry.file_name().to_string_lossy().into_owned();
                        if !is_network_or_storage_firmware(&name) {
                            continue;
                        }
                        let src_path = entry.path();
                        let dst_path = fw_dest.join(&name);
                        if src_path.is_dir() {
                            copy_dir_recursive(&src_path, &dst_path, &mut files_copied, &mut bytes_copied);
                        } else if src_path.is_file() {
                            if let Ok(n) = fs::copy(&src_path, &dst_path) {
                                files_copied += 1;
                                bytes_copied += n;
                            }
                        }
                    }
                }
            }
        }

        if files_copied == 0 {
            return Err("No matching host network/storage firmware files found.".to_string());
        }

        let mb = bytes_copied as f64 / (1024.0 * 1024.0);
        Ok(format!(
            "Packed {files_copied} host-matched firmware files ({mb:.1} MB) + install_drivers.sh to {}",
            dest.display()
        ))
    }

    #[cfg(target_os = "macos")]
    {
        let mut profile = String::new();
        if let Ok(out) = Command::new("system_profiler")
            .args(["SPNetworkDataType", "SPUSBDataType"])
            .output()
        {
            profile.push_str(&String::from_utf8_lossy(&out.stdout));
        }
        if let Ok(out) = Command::new("kextstat").args(["-l"]).output() {
            profile.push_str("\n=== Loaded Kernel Extensions ===\n");
            profile.push_str(&String::from_utf8_lossy(&out.stdout));
        }
        let out_file = dest.join("macos_hardware_profile.txt");
        fs::write(&out_file, &profile).map_err(|e| e.to_string())?;
        Ok(format!(
            "Exported macOS network/USB/driver inventory ({} KB) to {}",
            profile.len() / 1024,
            out_file.display()
        ))
    }
}
