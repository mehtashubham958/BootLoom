use crate::drives::capture_verified_device_binding;
#[cfg(target_os = "linux")]
use crate::drives::VerifiedDeviceBinding;
use serde::{Deserialize, Serialize};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FormatFs {
    Fat32,
    Exfat,
    Ntfs,
    Refs,
    Udf,
    Ext2,
    Ext3,
    Ext4,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartitionScheme {
    Mbr,
    Gpt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UefiMediaCheckReport {
    pub passed: bool,
    pub fstype: String,
    pub efi_binaries: Vec<String>,
    pub secure_boot_mok_present: bool,
    pub ventoy_json_valid: bool,
    pub iso_checked_count: usize,
    pub warnings: Vec<String>,
    pub summary: String,
}

/// Sanitize and length-cap a USB filesystem volume label safely across all target filesystems.
pub fn sanitize_volume_label(label: &str, fs: FormatFs) -> Result<String, String> {
    let cleaned: String = label
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_' || *c == ' ')
        .collect();
    let max_len = match fs {
        FormatFs::Fat32 => 11,
        FormatFs::Exfat | FormatFs::Udf => 15,
        FormatFs::Ext2 | FormatFs::Ext3 | FormatFs::Ext4 => 16,
        FormatFs::Ntfs | FormatFs::Refs => 32,
    };
    let final_lbl: String = if cleaned.is_empty() {
        "BootLoom".chars().take(max_len).collect()
    } else {
        cleaned.chars().take(max_len).collect()
    };
    Ok(final_lbl)
}

/// Reject formatting targets that do not match the safe removable USB drive list.
pub fn validate_safe_removable_target(device_id: &str, safe_ids: &[String]) -> Result<(), String> {
    let trimmed = device_id.trim();
    if trimmed.is_empty() {
        return Err("Select a target removable USB drive first.".to_string());
    }
    if !safe_ids.iter().any(|id| id == trimmed) {
        return Err(format!(
            "Safety guardrail blocked format of {trimmed}: not in safe removable USB drive list."
        ));
    }
    Ok(())
}

/// Format a removable USB drive as a single clean partition (Rufus-style standalone formatter).
/// Always captures verified hardware identity (`major:minor`, `by-id`, size, serial, WWN) and revalidates inside `pkexec`/UAC before formatting.
pub fn format_usb_single_partition(
    device_id: &str,
    fs: FormatFs,
    scheme: PartitionScheme,
    label: &str,
) -> Result<String, String> {
    let binding = capture_verified_device_binding(device_id)?;
    let safe_label = sanitize_volume_label(label, fs)?;

    #[cfg(target_os = "linux")]
    {
        let mkfs_bin = match fs {
            FormatFs::Fat32 => "mkfs.vfat",
            FormatFs::Exfat => "mkfs.exfat",
            FormatFs::Ntfs => "mkfs.ntfs",
            FormatFs::Refs => {
                return Err("ReFS formatting requires Windows native storage stack.".to_string());
            }
            FormatFs::Udf => {
                if Path::new("/usr/bin/mkudffs").exists()
                    || Path::new("/sbin/mkudffs").exists()
                    || Path::new("/usr/sbin/mkudffs").exists()
                {
                    "mkudffs"
                } else {
                    "mkfs.udf"
                }
            }
            FormatFs::Ext2 => "mkfs.ext2",
            FormatFs::Ext3 => "mkfs.ext3",
            FormatFs::Ext4 => "mkfs.ext4",
        };
        let path_ok = std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .any(|dir| Path::new(dir).join(mkfs_bin).is_file())
            || Path::new(&format!("/usr/sbin/{mkfs_bin}")).is_file()
            || Path::new(&format!("/sbin/{mkfs_bin}")).is_file();
        if !path_ok {
            return Err(format!(
                "Filesystem formatter '{mkfs_bin}' is not installed on this system."
            ));
        }

        let sfdisk_spec = match (scheme, fs) {
            (PartitionScheme::Mbr, FormatFs::Fat32) => "label: dos\ntype=0c\n",
            (PartitionScheme::Mbr, FormatFs::Exfat | FormatFs::Ntfs | FormatFs::Udf) => {
                "label: dos\ntype=07\n"
            }
            (PartitionScheme::Mbr, _) => "label: dos\ntype=83\n",
            (PartitionScheme::Gpt, FormatFs::Fat32 | FormatFs::Exfat | FormatFs::Ntfs | FormatFs::Udf) => {
                "label: gpt\ntype=EBD0A0A2-B9E5-4433-87C0-68B6B72699C7\n"
            }
            (PartitionScheme::Gpt, _) => "label: gpt\ntype=0FC63DAF-8483-4772-8E79-3D69D8477DE4\n",
        };

        let fs_tag = match fs {
            FormatFs::Fat32 => "vfat",
            FormatFs::Exfat => "exfat",
            FormatFs::Ntfs => "ntfs",
            FormatFs::Refs => unreachable!(),
            FormatFs::Udf => "udf",
            FormatFs::Ext2 => "ext2",
            FormatFs::Ext3 => "ext3",
            FormatFs::Ext4 => "ext4",
        };

        let reval = VerifiedDeviceBinding::linux_revalidation_preamble();
        let script = format!(
            "set -e\nDISK=\"$1\"\nFS=\"$2\"\nLBL=\"$3\"\nSFDISK_SPEC=\"$4\"\n{reval}\n\
for P in $(lsblk -ln -o PATH \"$REAL_DISK\" | tail -n +2); do\n\
  umount -f \"$P\" 2>/dev/null || true\n\
done\n\
wipefs -a \"$REAL_DISK\" >/dev/null 2>&1 || true\n\
printf \"%s\" \"$SFDISK_SPEC\" | sfdisk --force \"$REAL_DISK\" >/dev/null\n\
partprobe \"$REAL_DISK\" 2>/dev/null || true\n\
udevadm settle 2>/dev/null || true\n\
sleep 2\n\
case \"$REAL_DISK\" in\n\
  *[0-9]) PART=\"${{REAL_DISK}}p1\" ;;\n\
  *)      PART=\"${{REAL_DISK}}1\" ;;\n\
esac\n\
[ -b \"$PART\" ] || {{ sleep 2; partprobe \"$REAL_DISK\" 2>/dev/null || true; }}\n\
[ -b \"$PART\" ] || {{ echo \"Partition node $PART did not appear\" >&2; exit 1; }}\n\
case \"$FS\" in\n\
  vfat)  mkfs.vfat -F 32 -n \"$LBL\" \"$PART\" ;;\n\
  exfat) mkfs.exfat -L \"$LBL\" \"$PART\" ;;\n\
  ntfs)  mkfs.ntfs -f -Q -L \"$LBL\" \"$PART\" ;;\n\
  udf)\n\
    if command -v mkudffs >/dev/null 2>&1; then\n\
      mkudffs -l \"$LBL\" \"$PART\"\n\
    else\n\
      mkfs.udf -l \"$LBL\" \"$PART\"\n\
    fi\n\
    ;;\n\
  ext2)  mkfs.ext2 -F -L \"$LBL\" \"$PART\" ;;\n\
  ext3)  mkfs.ext3 -F -L \"$LBL\" \"$PART\" ;;\n\
  ext4)  mkfs.ext4 -F -L \"$LBL\" \"$PART\" ;;\n\
esac\n\
sync\n"
        );

        let mut args = vec!["env".to_string()];
        args.extend(binding.pkexec_env_args());
        args.extend([
            "sh".to_string(),
            "-c".to_string(),
            script,
            "bootloom-fmt".to_string(),
            binding.device_id.clone(),
            fs_tag.to_string(),
            safe_label.clone(),
            sfdisk_spec.to_string(),
        ]);

        let out = Command::new("pkexec")
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to invoke pkexec formatter: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!(
            "Formatted {} ({scheme:?} + {fs:?}, label '{safe_label}')",
            binding.device_id
        ))
    }

    #[cfg(target_os = "windows")]
    {
        let phy_num = binding
            .device_id
            .strip_prefix("\\\\.\\PhysicalDrive")
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("Invalid Windows target device: {}", binding.device_id))?;
        let win_fs = match fs {
            FormatFs::Fat32 => "FAT32",
            FormatFs::Exfat => "exFAT",
            FormatFs::Ntfs => "NTFS",
            FormatFs::Refs => "ReFS",
            _ => return Err(format!("{fs:?} formatting requires Linux host tools.")),
        };
        let style = match scheme {
            PartitionScheme::Gpt => "GPT",
            PartitionScheme::Mbr => "MBR",
        };
        let mbr_type = if matches!((scheme, fs), (PartitionScheme::Mbr, FormatFs::Fat32)) {
            " -MbrType FAT32"
        } else {
            ""
        };
        let guard = binding.windows_revalidation_ps(phy_num);
        let ps = format!(
            "$ErrorActionPreference = 'Stop'; \
{guard} \
Clear-Disk -Number {phy_num} -RemoveData -RemoveOEM -Confirm:$false -ErrorAction SilentlyContinue; \
Start-Sleep -Milliseconds 500; \
Initialize-Disk -Number {phy_num} -PartitionStyle {style} -Confirm:$false; \
Start-Sleep -Milliseconds 500; \
Update-Disk -Number {phy_num} -ErrorAction SilentlyContinue; \
$p = New-Partition -DiskNumber {phy_num} -UseMaximumSize -AssignDriveLetter{mbr_type}; \
Start-Sleep -Milliseconds 500; \
if (-not $p.DriveLetter) {{ $p | Add-PartitionAccessPath -AssignDriveLetter -ErrorAction SilentlyContinue; $p = Get-Partition -DiskNumber {phy_num} -PartitionNumber $p.PartitionNumber }}; \
Format-Volume -Partition $p -FileSystem {win_fs} -NewFileSystemLabel '{}' -Force -Confirm:$false",
            safe_label.replace('\'', "''")
        );
        crate::drives::run_elevated_powershell(&ps, None)
            .map_err(|e| format!("Elevated Windows format failed: {e}"))?;
        Ok(format!(
            "Formatted {} ({style} + {win_fs}, label '{safe_label}')",
            binding.device_id
        ))
    }

    #[cfg(target_os = "macos")]
    {
        let mac_fs = match fs {
            FormatFs::Fat32 => "FAT32",
            FormatFs::Exfat => "ExFAT",
            _ => {
                return Err(format!(
                    "{fs:?} formatting requires Linux or Windows; macOS supports FAT32 and exFAT."
                ))
            }
        };
        let mac_scheme = match scheme {
            PartitionScheme::Mbr => "MBRFormat",
            PartitionScheme::Gpt => "GPTFormat",
        };
        let lbl_q = safe_label.replace('\'', "'\\''");
        let reval = binding.macos_revalidation_shell();
        let shell_cmd = format!(
            "{reval} && diskutil eraseDisk '{mac_fs}' '{lbl_q}' '{mac_scheme}' '{disk}'",
            disk = binding.device_id.replace('\'', "'\\''")
        );
        let apple_script = format!(
            "do shell script \"{}\" with administrator privileges",
            shell_cmd.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &apple_script])
            .output()
            .map_err(|e| format!("macOS format failed: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(format!(
            "Formatted {} ({mac_scheme} + {mac_fs}, label '{safe_label}')",
            binding.device_id
        ))
    }
}

fn check_pe_mz_magic(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    let mut magic = [0u8; 2];
    f.read_exact(&mut magic).is_ok() && magic == [0x4D, 0x5A]
}

fn check_iso9660_pvd(path: &Path) -> bool {
    let Ok(mut f) = std::fs::File::open(path) else {
        return false;
    };
    if f.seek(SeekFrom::Start(16 * 2048)).is_err() {
        return false;
    }
    let mut hdr = [0u8; 6];
    f.read_exact(&mut hdr).is_ok() && &hdr == b"\x01CD001"
}

fn detect_mount_fstype(mount_path: &Path) -> String {
    #[cfg(target_os = "linux")]
    {
        if let Ok(mounts) = std::fs::read_to_string("/proc/mounts") {
            let needle = mount_path.to_string_lossy();
            let mut best: (String, String) = (String::new(), String::new());
            for line in mounts.lines() {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if parts.len() >= 3 {
                    let mp = parts[1].replace("\\040", " ");
                    let matches_boundary = needle == mp.as_str()
                        || mp == "/"
                        || needle.starts_with(&format!("{mp}/"));
                    if matches_boundary && mp.len() >= best.0.len() {
                        best = (mp, parts[2].to_string());
                    }
                }
            }
            if !best.1.is_empty() {
                return best.1;
            }
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        if let Some(fs) = query_mount_fstype(mount_path) {
            return fs;
        }
    }
    "unknown".to_string()
}

/// Validate runtime UEFI boot assets, MOK certificate, `ventoy.json`, and ISO integrity on USB media.
pub fn validate_uefi_boot_media(usb_root: &Path, efi_mount: Option<&Path>) -> UefiMediaCheckReport {
    let mut efi_binaries = Vec::new();
    let mut warnings = Vec::new();

    let mut search_roots = vec![usb_root.to_path_buf()];
    if let Some(em) = efi_mount {
        if em != usb_root {
            search_roots.push(em.to_path_buf());
        }
    }

    let mut secure_boot_mok_present = false;
    let efi_rel_paths = [
        "EFI/BOOT/BOOTX64.EFI",
        "EFI/BOOT/bootx64.efi",
        "EFI/BOOT/BOOTIA32.EFI",
        "EFI/BOOT/BOOTAA64.EFI",
        "EFI/BOOT/grubx64.efi",
        "EFI/BOOT/MokManager.efi",
    ];

    for root in &search_roots {
        for rel in efi_rel_paths {
            let cand = root.join(rel);
            if cand.is_file() {
                let label = format!("{} ({})", cand.display(), if check_pe_mz_magic(&cand) { "PE OK" } else { "INVALID HEADER" });
                if !check_pe_mz_magic(&cand) {
                    warnings.push(format!("EFI binary has invalid MZ header: {}", cand.display()));
                }
                if !efi_binaries.contains(&label) {
                    efi_binaries.push(label);
                }
            }
        }
        if root.join("ENROLL_THIS_KEY_IN_MOKMANAGER.cer").is_file()
            || root.join("EFI/BOOT/ENROLL_THIS_KEY_IN_MOKMANAGER.cer").is_file()
        {
            secure_boot_mok_present = true;
        }
    }

    if efi_binaries.is_empty() {
        warnings.push("No UEFI boot binaries (EFI/BOOT/BOOTX64.EFI) found in mounted USB root or ESP.".to_string());
    }

    let ventoy_json = usb_root.join("ventoy").join("ventoy.json");
    let ventoy_json_valid = if ventoy_json.is_file() {
        match std::fs::read_to_string(&ventoy_json)
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
        {
            Some(_) => true,
            None => {
                warnings.push("ventoy/ventoy.json exists but failed JSON syntax validation.".to_string());
                false
            }
        }
    } else {
        true // optional unless present
    };

    let fstype = detect_mount_fstype(usb_root);
    let mut iso_checked_count = 0usize;
    if let Ok(entries) = std::fs::read_dir(usb_root) {
        for e in entries.flatten() {
            let p = e.path();
            if p.is_file()
                && p.extension()
                    .and_then(|s| s.to_str())
                    .map(|ext| ext.eq_ignore_ascii_case("iso"))
                    .unwrap_or(false)
            {
                iso_checked_count += 1;
                let size = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
                if size < 36_864 || !check_iso9660_pvd(&p) {
                    warnings.push(format!(
                        "ISO missing ISO-9660 CD001 header or truncated: {}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
                if fstype.eq_ignore_ascii_case("vfat") && size >= 4 * 1024 * 1024 * 1024 {
                    warnings.push(format!(
                        "ISO >=4GB on FAT32 filesystem (needs exFAT): {}",
                        p.file_name().unwrap_or_default().to_string_lossy()
                    ));
                }
            }
        }
    }

    let passed = !efi_binaries.is_empty() && ventoy_json_valid && warnings.is_empty();
    let summary = if passed {
        format!(
            "UEFI media valid ({} EFI binary check(s), {} ISO header(s) verified, MOK={})",
            efi_binaries.len(),
            iso_checked_count,
            if secure_boot_mok_present { "yes" } else { "no" }
        )
    } else {
        format!("UEFI media check found {} issue(s)", warnings.len())
    };

    UefiMediaCheckReport {
        passed,
        fstype,
        efi_binaries,
        secure_boot_mok_present,
        ventoy_json_valid,
        iso_checked_count,
        warnings,
        summary,
    }
}

/// Build a Microsoft Connectix VHD fixed-disk 512-byte footer for a raw payload size.
pub fn build_fixed_vhd_footer(payload_size_bytes: u64) -> [u8; 512] {
    let mut f = [0u8; 512];
    f[0..8].copy_from_slice(b"conectix");
    f[8..12].copy_from_slice(&2u32.to_be_bytes()); // Features: reserved
    f[12..16].copy_from_slice(&0x0001_0000u32.to_be_bytes()); // File format version 1.0
    f[16..24].copy_from_slice(&u64::MAX.to_be_bytes()); // Data Offset (fixed = 0xFFFFFFFFFFFFFFFF)
    f[28..32].copy_from_slice(b"btlm"); // Creator App: BootLoom
    f[32..36].copy_from_slice(&0x0001_0000u32.to_be_bytes()); // Creator Version
    f[36..40].copy_from_slice(b"Wi2k"); // Creator Host OS
    f[40..48].copy_from_slice(&payload_size_bytes.to_be_bytes()); // Original Size
    f[48..56].copy_from_slice(&payload_size_bytes.to_be_bytes()); // Current Size

    // Compute VHD CHS geometry per Microsoft VHD spec
    let total_sectors = (payload_size_bytes / 512).clamp(1, 65535 * 16 * 255) as u32;
    let (sectors_per_track, heads, cylinders) = if total_sectors >= 65535 * 16 * 63 {
        let spt = 255u32;
        let h = 16u32;
        let c = (total_sectors / (h * spt)).min(65535);
        (spt, h, c)
    } else {
        let spt = 17u32;
        let mut cth = total_sectors / spt;
        let mut h = cth.div_ceil(1024);
        if h < 4 {
            h = 4;
        }
        if cth >= h * 1024 || h > 16 {
            let spt2 = 31u32;
            let h2 = 16u32;
            cth = total_sectors / spt2;
            let c2 = cth / h2;
            (spt2, h2, c2)
        } else {
            (spt, h, (cth / h).max(1))
        }
    };
    f[56..58].copy_from_slice(&(cylinders as u16).to_be_bytes());
    f[58] = heads as u8;
    f[59] = sectors_per_track as u8;
    f[60..64].copy_from_slice(&2u32.to_be_bytes()); // Disk Type = 2 (Fixed hard disk)

    // One's-complement checksum over bytes 0..512 (with checksum bytes zeroed)
    let sum: u32 = f.iter().map(|&b| b as u32).sum();
    let checksum = !sum;
    f[64..68].copy_from_slice(&checksum.to_be_bytes());
    f
}

/// Back up a file or raw device to a raw `.img` or Connectix Fixed `.vhd` disk image.
pub fn backup_source_to_image<F>(
    source_path: &Path,
    dest_image: &Path,
    as_vhd: bool,
    mut on_progress: F,
) -> Result<u64, String>
where
    F: FnMut(u8),
{
    let mut reader = match std::fs::File::open(source_path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            #[cfg(target_os = "linux")]
            if source_path.to_string_lossy().starts_with("/dev/") {
                let dev_str = source_path.to_string_lossy();
                let binding = capture_verified_device_binding(&dev_str)?;
                if let Some(parent) = dest_image.parent() {
                    std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
                }
                let uid = Command::new("id").arg("-u").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|| "1000".into());
                let gid = Command::new("id").arg("-g").output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_else(|| "1000".into());
                let reval = VerifiedDeviceBinding::linux_revalidation_preamble();
                let script = format!(
                    "set -e\nDISK=\"$1\"\nOUT=\"$2\"\nOUID=\"$3\"\nOGID=\"$4\"\n{reval}\n\
dd if=\"$REAL_DISK\" of=\"$OUT\" bs=4M status=none && chown \"$OUID:$OGID\" \"$OUT\" && sync\n"
                );
                on_progress(1);
                let mut args = vec!["env".to_string()];
                args.extend(binding.pkexec_env_args());
                args.extend([
                    "sh".to_string(),
                    "-c".to_string(),
                    script,
                    "bootloom-bk".to_string(),
                    binding.device_id.clone(),
                    dest_image.to_string_lossy().into_owned(),
                    uid,
                    gid,
                ]);
                let mut child = Command::new("pkexec")
                    .args(&args)
                    .stdout(std::process::Stdio::piped())
                    .stderr(std::process::Stdio::piped())
                    .spawn()
                    .map_err(|err| format!("Failed pkexec raw backup: {err}"))?;

                let total_expected = binding.expected_size_bytes;
                let mut last_pct = 0u8;
                loop {
                    match child.try_wait() {
                        Ok(Some(status)) => {
                            if !status.success() {
                                let mut err_txt = String::new();
                                if let Some(mut se) = child.stderr.take() {
                                    let _ = se.read_to_string(&mut err_txt);
                                }
                                let trimmed = err_txt.trim();
                                return Err(if trimmed.is_empty() {
                                    "Elevated raw drive backup failed or was cancelled.".to_string()
                                } else {
                                    trimmed.to_string()
                                });
                            }
                            break;
                        }
                        Ok(None) => {
                            if let Ok(meta) = std::fs::metadata(dest_image) {
                                if let Some(pct_u64) = (meta.len() * 99).checked_div(total_expected) {
                                    let pct = pct_u64.clamp(1, 99) as u8;
                                    if pct != last_pct {
                                        last_pct = pct;
                                        on_progress(pct);
                                    }
                                }
                            }
                            std::thread::sleep(std::time::Duration::from_millis(250));
                        }
                        Err(err) => return Err(format!("Backup process wait error: {err}")),
                    }
                }
                let mut total = std::fs::metadata(dest_image).map(|m| m.len()).map_err(|err| err.to_string())?;
                if as_vhd {
                    let mut f = std::fs::OpenOptions::new().append(true).open(dest_image).map_err(|err| err.to_string())?;
                    let rem = (total % 512) as usize;
                    if rem != 0 {
                        let pad = vec![0u8; 512 - rem];
                        f.write_all(&pad).map_err(|err| err.to_string())?;
                        total += pad.len() as u64;
                    }
                    let footer = build_fixed_vhd_footer(total);
                    f.write_all(&footer).map_err(|err| err.to_string())?;
                    let _ = f.sync_all();
                    total += 512;
                }
                on_progress(100);
                return Ok(total);
            }
            return Err(format!("Cannot open source {}: {e}", source_path.display()));
        }
        Err(e) => return Err(format!("Cannot open source {}: {e}", source_path.display())),
    };
    let total_size = reader
        .seek(SeekFrom::End(0))
        .map_err(|e| format!("Cannot determine source size: {e}"))?;
    reader
        .seek(SeekFrom::Start(0))
        .map_err(|e| format!("Cannot seek source start: {e}"))?;

    if let Some(parent) = dest_image.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let mut writer = std::io::BufWriter::with_capacity(
        4 * 1024 * 1024,
        std::fs::File::create(dest_image)
            .map_err(|e| format!("Cannot create backup image {}: {e}", dest_image.display()))?,
    );

    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let mut written = 0u64;
    let mut last_pct = 0u8;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        written += n as u64;
        if let Some(pct_u64) = (written * 100).checked_div(total_size) {
            let pct = pct_u64.min(99) as u8;
            if pct != last_pct {
                on_progress(pct);
                last_pct = pct;
            }
        }
    }

    if as_vhd {
        let rem = (written % 512) as usize;
        if rem != 0 {
            let pad = vec![0u8; 512 - rem];
            writer.write_all(&pad).map_err(|e| e.to_string())?;
            written += pad.len() as u64;
        }
        let footer = build_fixed_vhd_footer(written);
        writer.write_all(&footer).map_err(|e| e.to_string())?;
        written += 512;
    }

    writer.flush().map_err(|e| e.to_string())?;
    let _ = writer.into_inner().map(|f| f.sync_all());
    on_progress(100);
    Ok(written)
}

/// Deploy a Windows To Go (portable Windows USB installation) onto `device_id` using DISM + bcdboot on Windows hosts.
pub fn deploy_windows_to_go(
    device_id: &str,
    iso_or_wim: &Path,
    image_index: u32,
    label: &str,
) -> Result<String, String> {
    let binding = capture_verified_device_binding(device_id)?;
    if !iso_or_wim.is_file() {
        return Err(format!("Source ISO/WIM/ESD not found: {}", iso_or_wim.display()));
    }
    let idx = image_index.max(1);
    let safe_lbl = sanitize_volume_label(label, FormatFs::Ntfs)?;

    #[cfg(target_os = "windows")]
    {
        let phy_num = binding
            .device_id
            .strip_prefix("\\\\.\\PhysicalDrive")
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or_else(|| format!("Invalid Windows target device: {}", binding.device_id))?;
        let guard = binding.windows_revalidation_ps(phy_num);
        let src_q = iso_or_wim.display().to_string().replace('\'', "''");
        let lbl_q = safe_lbl.replace('\'', "''");
        let ps = format!(
            "{guard} \
$ErrorActionPreference='Stop'; \
$src = '{src_q}'; \
$mountedIso = $null; \
try {{ \
  $wim = $src; \
  if ($src.ToLower().EndsWith('.iso')) {{ \
    $mountedIso = Mount-DiskImage -ImagePath $src -PassThru; \
    $dl = ($mountedIso | Get-Volume | Where-Object {{ $_.DriveLetter }} | Select-Object -First 1).DriveLetter; \
    if (-not $dl) {{ throw 'Mounted ISO drive letter not found' }}; \
    $candWim = \"$($dl):\\sources\\install.wim\"; \
    $candEsd = \"$($dl):\\sources\\install.esd\"; \
    if (Test-Path $candWim) {{ $wim = $candWim }} elseif (Test-Path $candEsd) {{ $wim = $candEsd }} else {{ throw 'No sources\\install.wim or install.esd in ISO' }}; \
  }}; \
  Clear-Disk -Number {phy_num} -RemoveData -RemoveOEM -Confirm:$false -ErrorAction SilentlyContinue; \
  Initialize-Disk -Number {phy_num} -PartitionStyle GPT -Confirm:$false; \
  $efi = New-Partition -DiskNumber {phy_num} -Size 260MB -GptType '{{c12a7328-f81f-11d2-ba4b-00a0c93ec93b}}' -AssignDriveLetter; \
  Format-Volume -Partition $efi -FileSystem FAT32 -NewFileSystemLabel 'SYSTEM' -Confirm:$false | Out-Null; \
  $os = New-Partition -DiskNumber {phy_num} -UseMaximumSize -AssignDriveLetter; \
  Format-Volume -Partition $os -FileSystem NTFS -NewFileSystemLabel '{lbl_q}' -Confirm:$false | Out-Null; \
  $eDrv = \"$($efi.DriveLetter):\"; \
  $oDrv = \"$($os.DriveLetter):\"; \
  & dism.exe /Apply-Image /ImageFile:\"$wim\" /Index:{idx} /ApplyDir:\"$oDrv\\\" | Out-Null; \
  if ($LASTEXITCODE -ne 0) {{ throw \"DISM Apply-Image failed with exit $LASTEXITCODE\" }}; \
  & bcdboot.exe \"$oDrv\\Windows\" /s $eDrv /f ALL | Out-Null; \
  if ($LASTEXITCODE -ne 0) {{ throw \"bcdboot failed with exit $LASTEXITCODE\" }}; \
}} finally {{ \
  if ($mountedIso) {{ Dismount-DiskImage -ImagePath $src -ErrorAction SilentlyContinue }}; \
}}"
        );
        crate::drives::run_elevated_powershell(&ps, None)
            .map_err(|e| format!("Windows To Go deployment failed: {e}"))?;
        Ok(format!(
            "Deployed Windows To Go (Index {idx}, NTFS+EFI GPT) onto {}",
            binding.device_id
        ))
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (binding, idx, safe_lbl);
        Err("Windows To Go (DISM /Apply-Image + bcdboot) requires a Windows host.".to_string())
    }
}

/// Inspect filesystem type (`vfat`, `exfat`, `ntfs`, `ext4`, etc.) for a mounted path.
pub fn query_mount_fstype(mount_path: &Path) -> Option<String> {
    if !mount_path.exists() {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        let out = Command::new("df")
            .args(["-T", "-P"])
            .arg(mount_path)
            .output()
            .ok()?;
        if out.status.success() {
            let txt = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = txt.lines().nth(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 2 {
                    return Some(cols[1].to_ascii_lowercase());
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let q = mount_path.display().to_string().replace('\'', "''");
        let ps = format!(
            "$r = [System.IO.Path]::GetPathRoot('{q}').TrimEnd('\\'); if ($r.EndsWith(':')) {{ $r = $r.TrimEnd(':') }}; (Get-Volume -DriveLetter $r -ErrorAction SilentlyContinue).FileSystem"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
            .ok()?;
        let s = String::from_utf8_lossy(&out.stdout).trim().to_ascii_lowercase();
        if s.is_empty() { None } else { Some(s) }
    }
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("diskutil")
            .arg("info")
            .arg(mount_path)
            .output()
            .ok()?;
        let txt = String::from_utf8_lossy(&out.stdout);
        for line in txt.lines() {
            if let Some(rest) = line.split("Type (Bundle):").nth(1).or_else(|| line.split("File System Personality:").nth(1)) {
                let v = rest.trim().to_ascii_lowercase();
                if !v.is_empty() {
                    return Some(v);
                }
            }
        }
        None
    }
}

pub const FAT32_MAX_FILE_BYTES: u64 = 4 * 1024 * 1024 * 1024 - 1;

fn existing_probe_path(path: &Path) -> Option<&Path> {
    let mut cur = Some(path);
    while let Some(p) = cur {
        if p.exists() {
            return Some(p);
        }
        cur = p.parent();
    }
    None
}

/// Inspect available free bytes on the filesystem containing `mount` (or its nearest existing ancestor).
pub fn available_space_bytes(mount: &Path) -> Option<u64> {
    let probe = existing_probe_path(mount)?;
    #[cfg(not(target_os = "windows"))]
    {
        let out = Command::new("df")
            .args(["-kP"])
            .arg(probe)
            .output()
            .ok()?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = text.lines().nth(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    return cols[3].parse::<u64>().ok().map(|kb| kb.saturating_mul(1024));
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let q = probe.display().to_string().replace('\'', "''");
        let ps = format!(
            "$p = [System.IO.Path]::GetPathRoot('{q}'); [System.IO.DriveInfo]::new($p).AvailableFreeSpace"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()
    }
}

/// Preflight-check that `target_dir` supports a single file of `planned_bytes` (FAT32 <4 GiB limit + free space).
pub fn preflight_usb_file_write(
    target_dir: &Path,
    planned_bytes: u64,
    item_label: &str,
) -> Result<(), String> {
    let Some(probe) = existing_probe_path(target_dir) else {
        return Ok(());
    };
    if planned_bytes > FAT32_MAX_FILE_BYTES {
        if let Some(fs) = query_mount_fstype(probe) {
            if fs.contains("vfat") || fs.contains("fat32") || fs.contains("msdos") {
                let gb = planned_bytes as f64 / (1024.0 * 1024.0 * 1024.0);
                return Err(format!(
                    "Target filesystem at {} is FAT32 ({fs}), which cannot store '{item_label}' ({gb:.2} GiB >= 4 GiB limit). Format the USB drive as exFAT, NTFS, or ext4.",
                    probe.display()
                ));
            }
        }
    }
    if planned_bytes > 0 {
        if let Some(avail) = available_space_bytes(probe) {
            if avail < planned_bytes {
                return Err(format!(
                    "Insufficient free space on {} for '{item_label}': {:.1} MB free, {:.1} MB required.",
                    probe.display(),
                    avail as f64 / (1024.0 * 1024.0),
                    planned_bytes as f64 / (1024.0 * 1024.0)
                ));
            }
        }
    }
    Ok(())
}

/// Enumerate Windows editions `(index, name)` inside a Windows ISO (`sources\install.wim|esd`) or WIM/ESD file.
pub fn inspect_wim_editions(iso_or_wim: &Path) -> Result<Vec<(u32, String)>, String> {
    if !iso_or_wim.is_file() {
        return Err(format!("Image not found: {}", iso_or_wim.display()));
    }
    #[cfg(target_os = "windows")]
    {
        let src_q = iso_or_wim.display().to_string().replace('\'', "''");
        let ps = format!(
            "$ErrorActionPreference='Stop'; $src='{src_q}'; $m=$null; \
try {{ \
  $w=$src; \
  if ($src.ToLower().EndsWith('.iso')) {{ \
    $m=Mount-DiskImage -ImagePath $src -PassThru; \
    $dl=($m|Get-Volume).DriveLetter; \
    if (Test-Path \"$($dl):\\sources\\install.wim\") {{ $w=\"$($dl):\\sources\\install.wim\" }} \
    elseif (Test-Path \"$($dl):\\sources\\install.esd\") {{ $w=\"$($dl):\\sources\\install.esd\" }} \
    else {{ throw 'No sources\\install.wim or install.esd in ISO' }}; \
  }}; \
  & dism.exe /Get-WimInfo /WimFile:\"$w\" \
}} finally {{ \
  if ($m) {{ Dismount-DiskImage -ImagePath $src -ErrorAction SilentlyContinue }} \
}}"
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
            .map_err(|e| format!("Failed running dism /Get-WimInfo: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        let txt = String::from_utf8_lossy(&out.stdout);
        let mut editions = Vec::new();
        let mut cur_idx: Option<u32> = None;
        for line in txt.lines() {
            let t = line.trim();
            if let Some(rest) = t.strip_prefix("Index :") {
                cur_idx = rest.trim().parse::<u32>().ok();
            } else if let Some(rest) = t.strip_prefix("Name :") {
                if let Some(idx) = cur_idx.take() {
                    editions.push((idx, rest.trim().to_string()));
                }
            }
        }
        Ok(editions)
    }
    #[cfg(not(target_os = "windows"))]
    {
        if let Ok(out) = Command::new("wimlib-imagex").arg("info").arg(iso_or_wim).output() {
            if out.status.success() {
                let txt = String::from_utf8_lossy(&out.stdout);
                let mut editions = Vec::new();
                let mut cur_idx: Option<u32> = None;
                for line in txt.lines() {
                    let t = line.trim();
                    if let Some(rest) = t.strip_prefix("Index:") {
                        cur_idx = rest.trim().parse::<u32>().ok();
                    } else if let Some(rest) = t.strip_prefix("Name:") {
                        if let Some(idx) = cur_idx.take() {
                            editions.push((idx, rest.trim().to_string()));
                        }
                    }
                }
                if !editions.is_empty() {
                    return Ok(editions);
                }
            }
        }
        Err("Inspecting WIM editions requires Windows (`dism /Get-WimInfo`) or `wimlib-imagex` on Unix.".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("bootloom_fmt_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn test_volume_label_sanitization_and_device_guardrails() {
        assert_eq!(sanitize_volume_label("Boot Loom;rm -rf/", FormatFs::Fat32).unwrap(), "Boot Loomrm");
        assert_eq!(sanitize_volume_label("   ", FormatFs::Exfat).unwrap(), "BootLoom");
        assert_eq!(sanitize_volume_label("VeryLongWindowsNTFSLabel1234567890", FormatFs::Ntfs).unwrap().len(), 32);

        let safe = vec!["/dev/sdb".to_string(), "/dev/sdc".to_string()];
        assert!(validate_safe_removable_target("/dev/sdb", &safe).is_ok());
        assert!(validate_safe_removable_target("/dev/nvme0n1", &safe).is_err());
        assert!(validate_safe_removable_target("", &safe).is_err());

        let tmp = std::env::temp_dir();
        assert!(preflight_usb_file_write(&tmp, 1024, "tiny.iso").is_ok());
        assert!(preflight_usb_file_write(&tmp, u64::MAX / 2, "huge.iso").is_err());
    }

    #[test]
    fn test_validate_uefi_media_healthy_usb() {
        let dir = temp_dir("healthy");
        let usb = dir.join("usb");
        let efi = dir.join("efi");
        std::fs::create_dir_all(usb.join("ventoy")).unwrap();
        std::fs::create_dir_all(efi.join("EFI/BOOT")).unwrap();

        std::fs::write(efi.join("EFI/BOOT/BOOTX64.EFI"), b"MZ\x90\x00dummy-efi").unwrap();
        std::fs::write(efi.join("ENROLL_THIS_KEY_IN_MOKMANAGER.cer"), vec![0x30, 0x82]).unwrap();
        std::fs::write(usb.join("ventoy/ventoy.json"), r#"{"menu_alias":[]}"#).unwrap();

        // Build minimal ISO file with valid CD001 primary volume descriptor at sector 16
        let mut fake_iso = vec![0u8; 18 * 2048];
        fake_iso[16 * 2048..16 * 2048 + 6].copy_from_slice(b"\x01CD001");
        std::fs::write(usb.join("rescue.iso"), fake_iso).unwrap();

        let rep = validate_uefi_boot_media(&usb, Some(&efi));
        assert!(rep.passed, "unexpected warnings: {:?}", rep.warnings);
        assert!(rep.secure_boot_mok_present);
        assert!(rep.ventoy_json_valid);
        assert_eq!(rep.iso_checked_count, 1);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_validate_uefi_media_detects_missing_efi_and_bad_json() {
        let dir = temp_dir("broken");
        std::fs::create_dir_all(dir.join("ventoy")).unwrap();
        std::fs::write(dir.join("ventoy/ventoy.json"), "{broken json").unwrap();
        std::fs::write(dir.join("corrupt.iso"), b"not-an-iso").unwrap();

        let rep = validate_uefi_boot_media(&dir, None);
        assert!(!rep.passed);
        assert!(!rep.ventoy_json_valid);
        assert!(rep.warnings.len() >= 3);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_build_fixed_vhd_footer_and_backup_roundtrip() {
        let dir = temp_dir("vhd");
        let src = dir.join("usb_raw.bin");
        let payload = vec![0xABu8; 64 * 1024];
        std::fs::write(&src, &payload).unwrap();

        let vhd = dir.join("usb_backup.vhd");
        let mut pcts = Vec::new();
        let written = backup_source_to_image(&src, &vhd, true, |p| pcts.push(p)).unwrap();
        assert_eq!(written, (payload.len() + 512) as u64);
        assert_eq!(pcts.last().copied(), Some(100));

        let data = std::fs::read(&vhd).unwrap();
        assert_eq!(&data[..payload.len()], &payload[..]);
        let footer = &data[payload.len()..];
        assert_eq!(&footer[0..8], b"conectix");
        assert_eq!(u32::from_be_bytes([footer[60], footer[61], footer[62], footer[63]]), 2);

        // Verify VHD footer one's-complement checksum (sum of all bytes w/ checksum field equals 0xFFFFFFFF)
        let mut check_copy = footer.to_vec();
        let recorded = u32::from_be_bytes([footer[64], footer[65], footer[66], footer[67]]);
        check_copy[64..68].fill(0);
        let computed = !(check_copy.iter().map(|&b| b as u32).sum::<u32>());
        assert_eq!(recorded, computed);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
