#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::io::Write;
use std::path::Path;
use std::process::Command;
#[cfg(any(target_os = "linux", target_os = "macos"))]
use std::process::Stdio;

/// Create an encrypted Sysadmin Vault container (`LUKS2` on Linux, `BitLocker VHD` on Windows Pro/Enterprise, `AES-256 DMG` on macOS).
/// Note: This is encrypted storage for recovery keys/files (not a bootable OS).
pub fn create_luks_vault(dest_path: &Path, size_mb: u64, passphrase: &str) -> Result<(), String> {
    create_luks_vault_with_progress(dest_path, size_mb, passphrase, |_, _| {})
}

/// Create an encrypted Sysadmin Vault container while reporting live allocation/format percentages.
pub fn create_luks_vault_with_progress<F>(
    dest_path: &Path,
    size_mb: u64,
    passphrase: &str,
    mut on_progress: F,
) -> Result<(), String>
where
    F: FnMut(u8, &str),
{
    if passphrase.len() < 4 {
        return Err("Passphrase must be at least 4 characters.".to_string());
    }
    if size_mb < 16 {
        return Err("Vault size must be at least 16 MB.".to_string());
    }
    if let Some(parent) = dest_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }

    #[cfg(target_os = "linux")]
    {
        use std::fs::OpenOptions;

        let total_bytes = size_mb * 1024 * 1024;
        let preallocated = if let Ok(mut f) = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(dest_path)
        {
            let chunk = vec![0u8; 4 * 1024 * 1024];
            let mut written: u64 = 0;
            let mut write_ok = true;
            while written < total_bytes {
                let todo = ((total_bytes - written) as usize).min(chunk.len());
                if f.write_all(&chunk[..todo]).is_err() {
                    write_ok = false;
                    break;
                }
                written += todo as u64;
                let pct = ((written * 80) / total_bytes).clamp(2, 82) as u8;
                on_progress(
                    pct,
                    &format!("Allocating vault container ({} / {} MB)...", written / (1024 * 1024), size_mb),
                );
            }
            if write_ok && f.sync_all().is_ok() {
                true
            } else {
                let _ = std::fs::remove_file(dest_path);
                false
            }
        } else {
            false
        };

        on_progress(86, "Encrypting LUKS2 header & formatting ext4 vault...");
        let dest_str = dest_path.to_string_lossy().into_owned();
        let mapper_name = format!("bootloom_vault_{}", std::process::id());
        let script = r#"
set -e
DEST="$1"
SIZE_MB="$2"
MAPPER="$3"
SKIP_ALLOC="$4"
PASS="$(cat)"
if [ "$SKIP_ALLOC" != "1" ]; then
  dd if=/dev/zero of="$DEST" bs=1M count="$SIZE_MB" status=none
fi
printf "%s" "$PASS" | cryptsetup -q luksFormat --type luks2 "$DEST" -
printf "%s" "$PASS" | cryptsetup -q luksOpen "$DEST" "$MAPPER" -
trap 'cryptsetup luksClose "$MAPPER" 2>/dev/null || true' EXIT
mkfs.ext4 -q -L BootLoomVault "/dev/mapper/$MAPPER"
sync
"#;
        let skip_flag = if preallocated { "1" } else { "0" };
        let mut child = Command::new("pkexec")
            .args([
                "sh",
                "-c",
                script,
                "bootloom-vault",
                &dest_str,
                &size_mb.to_string(),
                &mapper_name,
                skip_flag,
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to launch pkexec for LUKS2 vault: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(passphrase.as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        on_progress(100, "Vault created");
        Ok(())
    }

    #[cfg(target_os = "windows")]
    {
        on_progress(25, "Creating Windows BitLocker VHD container...");
        let target_vhd = if dest_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("vhd"))
        {
            dest_path.to_path_buf()
        } else {
            dest_path.with_extension("vhd")
        };
        let vhd_q = target_vhd.display().to_string().replace('\'', "''");
        let pass_q = passphrase.replace('\'', "''");
        let ps = format!(
            "$ErrorActionPreference='Stop'; \
if (-not (Get-Command Enable-BitLocker -ErrorAction SilentlyContinue)) {{ \
  throw 'BitLocker cmdlets unavailable on this Windows edition (Pro/Enterprise required for encrypted VHD vaults).' \
}}; \
$dp = @\"\ncreate vdisk file=\"{vhd}\" maximum={size_mb} type=expandable\nselect vdisk file=\"{vhd}\"\nattach vdisk\nconvert gpt\ncreate partition primary\nformat fs=ntfs label=\"BootLoomVault\" quick\nassign\n\"@; \
$dpFile = Join-Path $env:TEMP ('bl_vhd_' + $PID + '.txt'); \
[IO.File]::WriteAllText($dpFile, $dp); \
try {{ \
  $out = diskpart /s $dpFile 2>&1; \
  if ($LASTEXITCODE -ne 0) {{ throw \"diskpart failed: $out\" }}; \
  $vol = Get-Volume -FileSystemLabel 'BootLoomVault' | Where-Object {{ $_.DriveLetter }} | Select-Object -First 1; \
  if (-not $vol) {{ throw 'Mounted VHD volume not found' }}; \
  $sec = ConvertTo-SecureString '{pass_q}' -AsPlainText -Force; \
  Enable-BitLocker -MountPoint \"$($vol.DriveLetter):\" -Password $sec -PasswordProtector -EncryptionMethod XtsAes256 -UsedSpaceOnly -SkipHardwareTest | Out-Null; \
}} finally {{ \
  Remove-Item $dpFile -Force -ErrorAction SilentlyContinue; \
  $det = \"select vdisk file=`\"{vhd}`\"`ndetach vdisk\"; \
  $det | diskpart | Out-Null; \
}}",
            vhd = vhd_q.replace('"', "")
        );
        let runner = format!(
            "$p = Start-Process -FilePath 'powershell' -ArgumentList '-NoProfile', '-Command', '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &runner])
            .output()
            .map_err(|e| format!("Failed to create Windows encrypted VHD vault: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err.is_empty() { err } else { msg };
            return Err(if detail.is_empty() {
                "Windows BitLocker VHD creation requires Windows Pro/Enterprise or UAC elevation."
                    .to_string()
            } else {
                detail
            });
        }
        on_progress(100, "Vault created");
        Ok(())
    }

    #[cfg(target_os = "macos")]
    {
        on_progress(25, "Creating encrypted AES-256 DMG container...");
        let dmg_path = if dest_path
            .extension()
            .and_then(|s| s.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("dmg"))
        {
            dest_path.to_path_buf()
        } else {
            dest_path.with_extension("dmg")
        };
        let mut child = Command::new("hdiutil")
            .args([
                "create",
                "-size",
                &format!("{size_mb}m"),
                "-fs",
                "APFS",
                "-encryption",
                "AES-256",
                "-stdinpass",
                "-volname",
                "BootLoomVault",
                "-ov",
            ])
            .arg(&dmg_path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to run hdiutil: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin
                .write_all(format!("{passphrase}\n").as_bytes())
                .map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        on_progress(100, "Vault created");
        Ok(())
    }
}
