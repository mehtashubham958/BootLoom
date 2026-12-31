use crate::drives::capture_verified_device_binding;
#[cfg(target_os = "linux")]
use crate::drives::VerifiedDeviceBinding;
use std::path::Path;
use std::process::Command;

#[cfg(target_os = "windows")]
const TRUEFLASH_GPT_TYPE: &str = "{9d2b74b4-6f3a-4e8b-b001-b00710000001}";

/// Write a raw `.iso` / `.img` using True Flash mode:
/// - If `raw_full_disk` is false, appends a `BootLoomTrueFlash` GPT partition into unallocated tail space (when available).
/// - If `raw_full_disk` is true, unmounts and raw-writes (`dd`/disk stream) directly to the removable USB block device.
///
/// Always binds device identity and revalidates after elevation immediately before writing.
pub fn true_flash_write(
    device_id: &str,
    image_path: &Path,
    raw_full_disk: bool,
) -> Result<String, String> {
    let binding = capture_verified_device_binding(device_id)?;
    if !image_path.is_file() {
        return Err(format!("Image does not exist: {}", image_path.display()));
    }

    #[cfg(target_os = "linux")]
    {
        let img = image_path.to_string_lossy().into_owned();
        let reval = VerifiedDeviceBinding::linux_revalidation_preamble();
        if raw_full_disk {
            let script = format!(
                "set -e\nDISK=\"$1\"\nIMG=\"$2\"\n{reval}\n\
for P in $(lsblk -ln -o PATH \"$REAL_DISK\" | tail -n +2); do\n\
  umount -f \"$P\" 2>/dev/null || true\n\
done\n\
dd if=\"$IMG\" of=\"$REAL_DISK\" bs=4M conv=fsync status=none\n\
partprobe \"$REAL_DISK\" 2>/dev/null || true\n\
sync\n"
            );
            let mut args = vec!["env".to_string()];
            args.extend(binding.pkexec_env_args());
            args.extend([
                "sh".to_string(),
                "-c".to_string(),
                script,
                "bootloom-trueflash".to_string(),
                binding.device_id.clone(),
                img,
            ]);
            let out = Command::new("pkexec")
                .args(&args)
                .output()
                .map_err(|e| format!("Failed to launch pkexec true flash: {e}"))?;
            if !out.status.success() {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
                return Err(if !err.is_empty() { err } else { msg });
            }
            return Ok(format!(
                "True Flash complete: raw-wrote {} to {}",
                image_path.file_name().unwrap_or_default().to_string_lossy(),
                binding.device_id
            ));
        }

        let meta = std::fs::metadata(image_path).map_err(|e| e.to_string())?;
        let need_mb = meta.len().div_ceil(1_048_576).max(16) + 8;
        let script = format!(
            "set -e\nDISK=\"$1\"\nIMG=\"$2\"\nNEED_MB=\"$3\"\n{reval}\n\
FREE_LINE=$(parted -m -s \"$REAL_DISK\" unit MiB print free 2>/dev/null | grep ':free;' | tail -n 1 || true)\n\
[ -n \"$FREE_LINE\" ] || {{ echo \"No unallocated tail space available on $REAL_DISK (use Full-Disk Raw Write or reserve tail space).\" >&2; exit 1; }}\n\
START_MB=$(echo \"$FREE_LINE\" | cut -d: -f2 | sed 's/MiB//')\n\
END_MB=$(echo \"$FREE_LINE\" | cut -d: -f3 | sed 's/MiB//')\n\
SIZE_MB=$(echo \"$FREE_LINE\" | cut -d: -f4 | sed 's/MiB//')\n\
AVAIL=$(awk \"BEGIN {{printf \\\"%d\\\", $SIZE_MB}}\")\n\
if [ \"$AVAIL\" -lt \"$NEED_MB\" ]; then\n\
  echo \"Need ${{NEED_MB}} MiB free unallocated space at end of USB, found ${{AVAIL}} MiB (use Full-Disk Raw Write for stubborn full-drive ISOs).\" >&2\n\
  exit 1\n\
fi\n\
parted -s \"$REAL_DISK\" mkpart BootLoomTrueFlash \"${{START_MB}}MiB\" \"${{END_MB}}MiB\"\n\
partprobe \"$REAL_DISK\" 2>/dev/null || true\n\
sleep 2\n\
PART=$(lsblk -lnpo NAME,PARTLABEL \"$REAL_DISK\" | awk '$2==\"BootLoomTrueFlash\" {{print $1}}' | head -n 1)\n\
[ -b \"$PART\" ] || {{ echo \"Scratch partition created but kernel node not visible yet.\" >&2; exit 1; }}\n\
dd if=\"$IMG\" of=\"$PART\" bs=4M conv=fsync status=none\n\
sync\n"
        );
        let mut args = vec!["env".to_string()];
        args.extend(binding.pkexec_env_args());
        args.extend([
            "sh".to_string(),
            "-c".to_string(),
            script,
            "bootloom-trueflash-part".to_string(),
            binding.device_id.clone(),
            img,
            need_mb.to_string(),
        ]);
        let out = Command::new("pkexec")
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to launch pkexec true flash: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!(
            "True Flash scratch partition written on {} ({need_mb} MB)",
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
        let meta = std::fs::metadata(image_path).map_err(|e| e.to_string())?;
        let img_len = meta.len();
        let aligned_bytes = img_len.div_ceil(1_048_576).max(16) * 1_048_576 + 4_194_304;
        let img_q = image_path.display().to_string().replace('\'', "''");
        let guard = binding.windows_revalidation_ps(phy_num);

        let ps_body = if raw_full_disk {
            format!(
                "{guard} \
Clear-Disk -Number {phy_num} -RemoveData -RemoveOEM -Confirm:$false -ErrorAction SilentlyContinue; \
Update-Disk -Number {phy_num}; \
Start-Sleep -Seconds 1; \
$src = [System.IO.File]::OpenRead('{img_q}'); \
$dst = [System.IO.File]::Open('\\\\.\\PhysicalDrive{phy_num}', [System.IO.FileMode]::Open, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite); \
try {{ \
  $buf = New-Object byte[] 4194304; \
  $totalLen = $src.Length; \
  $pos = [int64]0; \
  while ($pos -lt $totalLen) {{ \
    $filled = 0; \
    while ($filled -lt $buf.Length -and ($pos + $filled) -lt $totalLen) {{ \
      $n = $src.Read($buf, $filled, $buf.Length - $filled); \
      if ($n -le 0) {{ break }}; \
      $filled += $n; \
    }}; \
    if ($filled -le 0) {{ break }}; \
    $pos += $filled; \
    $writeLen = $filled; \
    $rem = $writeLen % 4096; \
    if ($rem -ne 0) {{ \
      $pad = 4096 - $rem; \
      [Array]::Clear($buf, $writeLen, $pad); \
      $writeLen += $pad; \
    }}; \
    $dst.Write($buf, 0, $writeLen); \
  }}; \
  $dst.Flush(); \
}} finally {{ $src.Dispose(); $dst.Dispose() }}; \
Update-Disk -Number {phy_num}"
            )
        } else {
            format!(
                "{guard} \
if ($d.PartitionStyle -ne 'GPT') {{ throw 'Scratch tail mode requires GPT USB disk (or enable Raw Full-Disk Write).' }}; \
if ($d.LargestFreeExtent -lt {aligned_bytes}) {{ throw \"Need {aligned_bytes} bytes free unallocated tail space, found $($d.LargestFreeExtent). Enable Raw Full-Disk Write or shrink last partition.\" }}; \
$part = New-Partition -DiskNumber {phy_num} -Size {aligned_bytes} -GptType '{TRUEFLASH_GPT_TYPE}'; \
$off = [int64]$part.Offset; \
Start-Sleep -Seconds 1; \
$src = [System.IO.File]::OpenRead('{img_q}'); \
$dst = [System.IO.File]::Open('\\\\.\\PhysicalDrive{phy_num}', [System.IO.FileMode]::Open, [System.IO.FileAccess]::Write, [System.IO.FileShare]::ReadWrite); \
try {{ \
  [void]$dst.Seek($off, [System.IO.SeekOrigin]::Begin); \
  $buf = New-Object byte[] 4194304; \
  $totalLen = $src.Length; \
  $pos = [int64]0; \
  while ($pos -lt $totalLen) {{ \
    $filled = 0; \
    while ($filled -lt $buf.Length -and ($pos + $filled) -lt $totalLen) {{ \
      $n = $src.Read($buf, $filled, $buf.Length - $filled); \
      if ($n -le 0) {{ break }}; \
      $filled += $n; \
    }}; \
    if ($filled -le 0) {{ break }}; \
    $pos += $filled; \
    $writeLen = $filled; \
    $rem = $writeLen % 4096; \
    if ($rem -ne 0) {{ \
      $pad = 4096 - $rem; \
      [Array]::Clear($buf, $writeLen, $pad); \
      $writeLen += $pad; \
    }}; \
    $dst.Write($buf, 0, $writeLen); \
  }}; \
  $dst.Flush(); \
}} finally {{ $src.Dispose(); $dst.Dispose() }}; \
Update-Disk -Number {phy_num}"
            )
        };

        crate::drives::run_elevated_powershell(&ps_body, None)
            .map_err(|e| format!("Windows True Flash failed: {e}"))?;
        Ok(if raw_full_disk {
            format!(
                "True Flash complete: raw-wrote {} to {}",
                image_path.file_name().unwrap_or_default().to_string_lossy(),
                binding.device_id
            )
        } else {
            format!(
                "True Flash GPT scratch partition written on {} ({} MB)",
                binding.device_id,
                aligned_bytes / 1_048_576
            )
        })
    }

    #[cfg(target_os = "macos")]
    {
        if !raw_full_disk {
            return Err("On macOS, enable 'Raw Full-Disk Write' for True Flash (`dd` to /dev/rdiskN).".to_string());
        }
        let img_q = image_path.to_string_lossy().replace('\'', "'\\''");
        let rdisk = binding.device_id.replace("/dev/disk", "/dev/rdisk").replace('\'', "'\\''");
        let reval = binding.macos_revalidation_shell();
        let shell_cmd = format!(
            "{reval} && diskutil unmountDisk '{disk}' && dd if='{img_q}' of='{rdisk}' bs=4194304 && sync",
            disk = binding.device_id.replace('\'', "'\\''")
        );
        let apple_script = format!(
            "do shell script \"{}\" with administrator privileges",
            shell_cmd.replace('\\', "\\\\").replace('"', "\\\"")
        );
        let out = Command::new("osascript")
            .args(["-e", &apple_script])
            .output()
            .map_err(|e| format!("Failed to invoke macOS administrator True Flash: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(format!(
            "True Flash complete: raw-wrote {} to {}",
            image_path.file_name().unwrap_or_default().to_string_lossy(),
            binding.device_id
        ))
    }
}

/// Remove any `BootLoomTrueFlash` scratch partition on `device_id` to reclaim tail space.
pub fn reclaim_true_flash(device_id: &str) -> Result<String, String> {
    let binding = capture_verified_device_binding(device_id)?;

    #[cfg(target_os = "linux")]
    {
        let reval = VerifiedDeviceBinding::linux_revalidation_preamble();
        let script = format!(
            "set -e\nDISK=\"$1\"\n{reval}\n\
NUM=$(parted -m -s \"$REAL_DISK\" print 2>/dev/null | grep ':BootLoomTrueFlash:' | cut -d: -f1 | head -n 1 || true)\n\
[ -n \"$NUM\" ] || {{ echo \"No BootLoomTrueFlash scratch partition found on $REAL_DISK.\" >&2; exit 1; }}\n\
PART=$(lsblk -lnpo NAME,PARTLABEL \"$REAL_DISK\" | awk '$2==\"BootLoomTrueFlash\" {{print $1}}' | head -n 1)\n\
[ -n \"$PART\" ] && umount -f \"$PART\" 2>/dev/null || true\n\
parted -s \"$REAL_DISK\" rm \"$NUM\"\n\
partprobe \"$REAL_DISK\" 2>/dev/null || true\n\
sync\n"
        );
        let mut args = vec!["env".to_string()];
        args.extend(binding.pkexec_env_args());
        args.extend([
            "sh".to_string(),
            "-c".to_string(),
            script,
            "bootloom-reclaim".to_string(),
            binding.device_id.clone(),
        ]);
        let out = Command::new("pkexec")
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to reclaim scratch space: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!(
            "Reclaimed BootLoomTrueFlash scratch partition on {}",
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
        let guard = binding.windows_revalidation_ps(phy_num);
        let ps = format!(
            "{guard} \
$p = Get-Partition -DiskNumber {phy_num} | Where-Object {{ $_.GptType -eq '{TRUEFLASH_GPT_TYPE}' }}; \
if (-not $p) {{ throw 'No BootLoomTrueFlash scratch partition found on this drive.' }}; \
$p | Remove-Partition -Confirm:$false; \
Update-Disk -Number {phy_num}"
        );
        let runner = format!(
            "$p = Start-Process -FilePath 'powershell' -ArgumentList '-NoProfile', '-Command', '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps.replace('\'', "''")
        );
        let out = crate::drives::hidden_command("powershell")
            .args(["-NoProfile", "-Command", &runner])
            .output()
            .map_err(|e| format!("Failed to reclaim Windows scratch space: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err.is_empty() { err } else { msg };
            return Err(if detail.is_empty() {
                format!("Windows scratch reclaim failed with status {}", out.status)
            } else {
                detail
            });
        }
        Ok(format!(
            "Reclaimed BootLoomTrueFlash GPT scratch partition on {}",
            binding.device_id
        ))
    }

    #[cfg(target_os = "macos")]
    {
        let _ = binding;
        Err("Tail GPT scratch reclaim applies to partitioned Linux/Windows drives.".to_string())
    }
}

/// Create a BootLoom/Ventoy Virtual Link (`.vlnk.<ext>`) on `usb_root` pointing to a large local image
/// on an internal HDD/SSD so BootLoom can boot it directly without copying the full ISO to USB.
pub fn create_vlnk_shortcut(
    vlnk_script: &Path,
    local_image: &Path,
    usb_root: &Path,
) -> Result<String, String> {
    if !local_image.is_file() {
        return Err(format!("Source image does not exist: {}", local_image.display()));
    }
    if !usb_root.is_dir() {
        return Err(format!("Target USB mount folder does not exist: {}", usb_root.display()));
    }
    let ext = local_image
        .extension()
        .and_then(|s| s.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    if !matches!(
        ext.as_str(),
        "iso" | "img" | "wim" | "vhd" | "vhdx" | "efi" | "vtoy" | "dat"
    ) {
        return Err(format!(
            "Unsupported image extension '.{ext}' for Virtual Link (use .iso/.img/.wim/.vhd)."
        ));
    }

    let stem = local_image
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("linked");
    let out_base = usb_root.join(stem);
    let expected_vlnk = usb_root.join(format!("{stem}.vlnk.{ext}"));

    #[cfg(target_os = "linux")]
    {
        if !vlnk_script.is_file() {
            return Err(format!("VentoyVlnk.sh missing at {}", vlnk_script.display()));
        }
        let img_abs = std::fs::canonicalize(local_image).map_err(|e| e.to_string())?;
        let inst_root = vlnk_script
            .parent()
            .ok_or_else(|| "Invalid VentoyVlnk.sh directory".to_string())?;
        let stage_wrapper = r#"
set -e
INST_DIR="$1"
shift
STAGE=$(mktemp -d /tmp/bootloom_vlnk_XXXXXX)
mkdir -p "$STAGE/tool"
chmod 700 "$STAGE"
trap 'rm -rf "$STAGE"' EXIT
cp -a "$INST_DIR/VentoyVlnk.sh" "$STAGE/"
cp -a "$INST_DIR/tool/." "$STAGE/tool/"
chmod -R u+rwX "$STAGE" 2>/dev/null || true
cd "$STAGE"
sh "$STAGE/VentoyVlnk.sh" "$@"
"#;
        let args = [
            "sh".to_string(),
            "-c".to_string(),
            stage_wrapper.to_string(),
            "bootloom-vlnk".to_string(),
            inst_root.to_string_lossy().into_owned(),
            "-c".to_string(),
            img_abs.to_string_lossy().into_owned(),
            "-o".to_string(),
            out_base.to_string_lossy().into_owned(),
        ];
        let out = Command::new("pkexec")
            .args(&args)
            .output()
            .map_err(|e| format!("Failed to invoke pkexec VentoyVlnk.sh: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!(
            "Created Virtual Link {} -> {}",
            expected_vlnk.display(),
            local_image.display()
        ))
    }

    #[cfg(not(target_os = "linux"))]
    {
        let _ = (vlnk_script, out_base, expected_vlnk);
        Err("Virtual Link (.vlnk) creation via VentoyVlnk.sh is currently implemented on Linux hosts (or use Copy ISO for portable USB sticks).".to_string())
    }
}
