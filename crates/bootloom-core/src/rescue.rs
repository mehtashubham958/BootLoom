/// Build a command string to unlock a BitLocker volume using dislocker.
pub fn dislocker_unlock_cmd(device: &str, recovery_key: &str, mount_dir: &str) -> String {
    format!(
        "sudo dislocker -V {device} -p{recovery_key} -- {mount_dir} && sudo mount -o loop {mount_dir}/dislocker-file {mount_dir}"
    )
}

/// Build a command string to unlock an encrypted LUKS container using cryptsetup.
pub fn luks_unlock_cmd(device: &str, mapper_name: &str) -> String {
    format!("sudo cryptsetup luksOpen {device} {mapper_name}")
}

/// Build a command string to reset a local Windows SAM password using chntpw.
pub fn chntpw_reset_cmd(sam_path: &str, username: &str) -> String {
    format!("chntpw -u {username} {sam_path}")
}

/// Unlock & mount a BitLocker volume natively on Linux via `pkexec dislocker`.
pub fn unlock_bitlocker_linux(
    device: &str,
    recovery_key: &str,
    mount_dir: &str,
) -> Result<String, String> {
    if device.trim().is_empty() || recovery_key.trim().is_empty() {
        return Err("Provide both encrypted BitLocker partition and 48-digit recovery key.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        use std::process::Command;
        let has_dislocker = Command::new("sh")
            .args(["-c", "command -v dislocker >/dev/null 2>&1"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !has_dislocker {
            return Err("`dislocker` is not installed. Install it (`sudo pacman -S dislocker` or `sudo apt install dislocker`) first.".to_string());
        }

        let dev = device.trim();
        let key = recovery_key.trim();
        let mnt = if mount_dir.trim().is_empty() {
            "/mnt/bootloom-bitlocker"
        } else {
            mount_dir.trim()
        };
        let raw_dir = "/mnt/bootloom-bitlocker-raw";
        let script = r#"
set -e
DEV="$1"
KEY="$2"
RAW="$3"
MNT="$4"
mkdir -p "$RAW" "$MNT"
dislocker -V "$DEV" -p"$KEY" -- "$RAW"
mount -o loop,ro "$RAW/dislocker-file" "$MNT" || mount -o loop "$RAW/dislocker-file" "$MNT"
"#;
        let out = Command::new("pkexec")
            .args(["sh", "-c", script, "bootloom-bitlocker", dev, key, raw_dir, mnt])
            .output()
            .map_err(|e| format!("Failed to run pkexec dislocker: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!("Unlocked BitLocker partition {dev} cleanly at {mnt}"))
    }
    #[cfg(target_os = "windows")]
    {
        use std::process::Command;
        let _ = mount_dir;
        let drv = device.trim().trim_end_matches(['\\', '/', ':']);
        if drv.len() != 1 || !drv.chars().all(|c| c.is_ascii_alphabetic()) {
            return Err("On Windows, pass the locked BitLocker drive letter (e.g. `D:` or `E:`).".to_string());
        }
        let key = recovery_key.trim();
        if !key.chars().all(|c| c.is_ascii_digit() || c == '-') || key.len() < 16 {
            return Err("Recovery key must be the 48-digit BitLocker numerical recovery password.".to_string());
        }
        let ps = format!("manage-bde -unlock {drv}: -RecoveryPassword '{key}'");
        let runner = format!(
            "$p = Start-Process -FilePath 'powershell' -ArgumentList '-NoProfile', '-Command', '{}' -Verb RunAs -Wait -PassThru; exit $p.ExitCode",
            ps.replace('\'', "''")
        );
        let out = Command::new("powershell")
            .args(["-NoProfile", "-Command", &runner])
            .output()
            .map_err(|e| format!("Failed to invoke manage-bde: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err.is_empty() { err } else { msg };
            return Err(if detail.is_empty() {
                format!("manage-bde unlock failed with status {}", out.status)
            } else {
                detail
            });
        }
        Ok(format!("Unlocked BitLocker drive {drv}: on Windows"))
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (device, recovery_key, mount_dir);
        Err("BitLocker unlocking is available natively on Linux (`dislocker`) and Windows (`manage-bde`).".to_string())
    }
}

/// Unlock & mount a LUKS / LUKS2 encrypted partition or `.img` container via `pkexec cryptsetup`.
pub fn unlock_luks_linux(
    device: &str,
    mapper_name: &str,
    mount_dir: &str,
    passphrase: &str,
) -> Result<String, String> {
    if device.trim().is_empty() || passphrase.is_empty() {
        return Err("Provide both device/image path and passphrase.".to_string());
    }
    let clean_mapper = if mapper_name.trim().is_empty() {
        "bootloom_rescue"
    } else {
        mapper_name.trim()
    };
    let clean_mnt = if mount_dir.trim().is_empty() {
        "/mnt/bootloom-rescue"
    } else {
        mount_dir.trim()
    };
    let dev = device.trim();

    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let script = r#"
set -e
DEV="$1"
MAPPER="$2"
MNT="$3"
PASS="$(cat)"
printf "%s" "$PASS" | cryptsetup luksOpen "$DEV" "$MAPPER" -
mkdir -p "$MNT"
mount "/dev/mapper/$MAPPER" "$MNT"
"#;
        let mut child = Command::new("pkexec")
            .args(["sh", "-c", script, "bootloom-unlock", dev, clean_mapper, clean_mnt])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to run pkexec cryptsetup: {e}"))?;
        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(passphrase.as_bytes()).map_err(|e| e.to_string())?;
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!(
            "Unlocked {dev} as /dev/mapper/{clean_mapper} and mounted at {clean_mnt}"
        ))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (dev, clean_mapper, clean_mnt, passphrase);
        Err("Direct LUKS mount helper is supported on Linux hosts.".to_string())
    }
}

/// Clear/unlock a local Windows SAM user password on Linux via `pkexec chntpw`.
pub fn reset_windows_password_linux(sam_path: &str, username: &str) -> Result<String, String> {
    if sam_path.trim().is_empty() || username.trim().is_empty() {
        return Err("Provide both the mounted Windows SAM path and local username.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let has_chntpw = Command::new("sh")
            .args(["-c", "command -v chntpw >/dev/null 2>&1"])
            .status()
            .map(|s| s.success())
            .unwrap_or(false);
        if !has_chntpw {
            return Err("`chntpw` is not installed. Install it (`sudo pacman -S chntpw` or `sudo apt install chntpw`) first.".to_string());
        }
        let sam = sam_path.trim();
        let user = username.trim();
        let mut child = Command::new("pkexec")
            .args(["chntpw", "-u", user, sam])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| format!("Failed to run pkexec chntpw: {e}"))?;

        if let Some(mut stdin) = child.stdin.take() {
            // Option 1: Clear user password, Option 2: Unlock account, q: Quit menu, y: Save hive
            let _ = stdin.write_all(b"1\n2\nq\ny\n");
        }
        let out = child.wait_with_output().map_err(|e| e.to_string())?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok(format!("Cleared password & unlocked Windows account '{user}' in {sam}"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (sam_path, username);
        Err("Direct Windows SAM reset via chntpw runs on Linux hosts.".to_string())
    }
}
