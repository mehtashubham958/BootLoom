use std::fs;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "linux")]
fn copy_dir_recursive(src: &Path, dst: &Path, files_copied: &mut u64, bytes_copied: &mut u64) {
    let Ok(entries) = fs::read_dir(src) else {
        return;
    };
    let _ = fs::create_dir_all(dst);
    for entry in entries.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            copy_dir_recursive(&p, &target, files_copied, bytes_copied);
        } else if p.is_file() {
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

/// Export host network/Wi-Fi/storage drivers into `<usb_root>/BootLoom-Drivers`.
pub fn pack_host_drivers(usb_root: &Path) -> Result<String, String> {
    let dest = usb_root.join("BootLoom-Drivers");
    fs::create_dir_all(&dest).map_err(|e| format!("Cannot create {}: {e}", dest.display()))?;

    #[cfg(target_os = "windows")]
    {
        let out = Command::new("pnputil")
            .args(["/export-driver", "*", dest.to_str().unwrap_or(".")])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        return Ok(format!("Exported Windows host drivers to {}", dest.display()));
    }

    #[cfg(target_os = "linux")]
    {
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

        // Write restore helper script
        let restore_script = "#!/usr/bin/env bash\nset -e\nsudo cp -rn ./firmware/* /lib/firmware/\nsudo depmod -a || true\necho \"Restored BootLoom firmware files. Reboot or reload kernel modules.\"\n";
        let _ = fs::write(dest.join("install_drivers.sh"), restore_script);

        let fw_candidates = [Path::new("/lib/firmware"), Path::new("/usr/lib/firmware")];
        let fw_src = fw_candidates.iter().find(|p| p.is_dir()).copied();

        let mut files_copied: u64 = 0;
        let mut bytes_copied: u64 = 0;

        if let Some(src_root) = fw_src {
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

        if files_copied == 0 {
            return Err("No matching network/Wi-Fi firmware files found in /lib/firmware".to_string());
        }

        let mb = bytes_copied as f64 / (1024.0 * 1024.0);
        Ok(format!(
            "Packed {files_copied} firmware files ({mb:.1} MB) + hardware inventory to {}",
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
