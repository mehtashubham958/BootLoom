use serde::{Deserialize, Serialize};
use std::process::Command;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum DriveError {
    #[error("Failed to execute drive discovery command: {0}")]
    CommandFailed(#[from] std::io::Error),
    #[error("Failed to parse drive discovery output: {0}")]
    ParseFailed(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DriveInfo {
    pub id: String,
    pub name: String,
    pub model: String,
    pub size_bytes: u64,
    pub transport: String,
    pub mountpoints: Vec<String>,
    pub is_removable: bool,
    #[serde(default)]
    pub serial: Option<String>,
    #[serde(default)]
    pub wwn: Option<String>,
    #[serde(default)]
    pub bootloom_installed: bool,
    #[serde(default)]
    pub bootloom_version: Option<String>,
}

/// Hardware identity snapshot captured before privilege elevation and re-verified after `pkexec`/UAC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedDeviceBinding {
    pub device_id: String,
    pub dev_name: String,
    pub expected_size_bytes: u64,
    pub expected_serial: String,
    pub expected_wwn: String,
    pub expected_major_minor: String,
    pub expected_by_id_path: String,
    pub expected_model: String,
    pub is_removable_usb: bool,
    pub has_system_mount: bool,
}

impl VerifiedDeviceBinding {
    /// Validate that a live post-elevation snapshot matches this captured removable USB device.
    pub fn matches_live(&self, live: &VerifiedDeviceBinding) -> Result<(), String> {
        if !live.is_removable_usb {
            return Err(format!(
                "Post-elevation block: {} is no longer reported as a removable USB device.",
                live.device_id
            ));
        }
        if live.has_system_mount {
            return Err(format!(
                "Post-elevation block: {} hosts a protected OS/system mountpoint.",
                live.device_id
            ));
        }
        if live.device_id != self.device_id {
            return Err(format!(
                "Post-elevation device mismatch: expected {}, got {}.",
                self.device_id, live.device_id
            ));
        }
        if live.expected_size_bytes != self.expected_size_bytes {
            return Err(format!(
                "Post-elevation size mismatch on {}: expected {} bytes, got {}.",
                self.device_id, self.expected_size_bytes, live.expected_size_bytes
            ));
        }
        if !self.expected_major_minor.is_empty()
            && live.expected_major_minor != self.expected_major_minor
        {
            return Err(format!(
                "Post-elevation major:minor mismatch on {}: expected {}, got {}.",
                self.device_id, self.expected_major_minor, live.expected_major_minor
            ));
        }
        if !self.expected_serial.is_empty() && live.expected_serial != self.expected_serial {
            return Err(format!(
                "Post-elevation serial mismatch on {}: expected '{}', got '{}'.",
                self.device_id, self.expected_serial, live.expected_serial
            ));
        }
        if !self.expected_wwn.is_empty() && live.expected_wwn != self.expected_wwn {
            return Err(format!(
                "Post-elevation WWN mismatch on {}: expected '{}', got '{}'.",
                self.device_id, self.expected_wwn, live.expected_wwn
            ));
        }
        Ok(())
    }

    /// Key=value environment arguments passed across `pkexec env ...` into privileged scripts.
    pub fn pkexec_env_args(&self) -> Vec<String> {
        vec![
            format!("BOOTLOOM_EXPECT_DEV={}", self.device_id),
            format!("BOOTLOOM_EXPECT_SIZE={}", self.expected_size_bytes),
            format!("BOOTLOOM_EXPECT_MAJMIN={}", self.expected_major_minor),
            format!("BOOTLOOM_EXPECT_SERIAL={}", self.expected_serial),
            format!("BOOTLOOM_EXPECT_WWN={}", self.expected_wwn),
            format!("BOOTLOOM_EXPECT_BY_ID={}", self.expected_by_id_path),
        ]
    }

    /// Shared POSIX shell snippet run inside `pkexec` immediately before formatting/flashing/installing.
    pub fn linux_revalidation_preamble() -> &'static str {
        r#"REAL_DISK=$(readlink -f "$DISK" 2>/dev/null || true)
[ -n "$REAL_DISK" ] && [ -b "$REAL_DISK" ] || { echo "Post-elevation error: $DISK is not a valid block device" >&2; exit 1; }
[ "$REAL_DISK" = "$BOOTLOOM_EXPECT_DEV" ] || { echo "Post-elevation device mismatch: expected $BOOTLOOM_EXPECT_DEV got $REAL_DISK" >&2; exit 1; }
DEV_NAME=$(basename "$REAL_DISK")
LIVE_MAJMIN=$(cat "/sys/class/block/$DEV_NAME/dev" 2>/dev/null || true)
[ -n "$BOOTLOOM_EXPECT_MAJMIN" ] || { echo "Post-elevation error: missing expected major:minor binding" >&2; exit 1; }
[ "$LIVE_MAJMIN" = "$BOOTLOOM_EXPECT_MAJMIN" ] || { echo "Post-elevation major:minor changed ($LIVE_MAJMIN != $BOOTLOOM_EXPECT_MAJMIN)" >&2; exit 1; }
if [ -n "$BOOTLOOM_EXPECT_BY_ID" ]; then
  BYID_TARGET=$(readlink -f "$BOOTLOOM_EXPECT_BY_ID" 2>/dev/null || true)
  [ "$BYID_TARGET" = "$REAL_DISK" ] || { echo "Post-elevation /dev/disk/by-id mismatch ($BYID_TARGET != $REAL_DISK)" >&2; exit 1; }
fi
LIVE_RM=$(lsblk -dn -o RM "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
LIVE_HOT=$(lsblk -dn -o HOTPLUG "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
LIVE_TRAN=$(lsblk -dn -o TRAN "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' | tr '[:upper:]' '[:lower:]' || true)
if [ "$LIVE_TRAN" != "usb" ] && [ "$LIVE_RM" != "1" ] && [ "$LIVE_HOT" != "1" ]; then
  echo "Post-elevation block: $REAL_DISK is not removable USB media (tran=$LIVE_TRAN rm=$LIVE_RM)" >&2
  exit 1
fi
while IFS= read -r MNT; do
  [ -n "$MNT" ] || continue
  case "$MNT" in
    /var/run/media/*) ;;
    /|/boot|/boot/*|/home|/home/*|/usr|/usr/*|/var|/var/*|/etc|/etc/*|/efi|/efi/*)
      echo "Post-elevation block: $REAL_DISK mounts protected OS path $MNT" >&2
      exit 1
      ;;
  esac
done <<EOF_BL_MNTS
$(lsblk -ln -o MOUNTPOINT "$REAL_DISK" 2>/dev/null || true)
EOF_BL_MNTS
LIVE_SIZE=$(lsblk -bdn -o SIZE "$REAL_DISK" 2>/dev/null | tr -d '[:space:]' || true)
[ "$LIVE_SIZE" = "$BOOTLOOM_EXPECT_SIZE" ] || { echo "Post-elevation size mismatch ($LIVE_SIZE != $BOOTLOOM_EXPECT_SIZE)" >&2; exit 1; }
if [ -n "$BOOTLOOM_EXPECT_SERIAL" ]; then
  LIVE_SER=$(lsblk -dn -o SERIAL "$REAL_DISK" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' || true)
  [ "$LIVE_SER" = "$BOOTLOOM_EXPECT_SERIAL" ] || { echo "Post-elevation serial mismatch" >&2; exit 1; }
fi
if [ -n "$BOOTLOOM_EXPECT_WWN" ]; then
  LIVE_WWN=$(lsblk -dn -o WWN "$REAL_DISK" 2>/dev/null | sed 's/^[[:space:]]*//; s/[[:space:]]*$//' || true)
  [ "$LIVE_WWN" = "$BOOTLOOM_EXPECT_WWN" ] || { echo "Post-elevation WWN mismatch" >&2; exit 1; }
fi
"#
    }

    /// Windows PowerShell verification guard run inside elevated PowerShell before touching disk.
    pub fn windows_revalidation_ps(&self, phy_num: u32) -> String {
        let ser_check = if !self.expected_serial.is_empty() {
            let sq = self.expected_serial.replace('\'', "''");
            format!(" -or (\"$($d.SerialNumber)\".Trim() -ne '{sq}' -and \"$($d.UniqueId)\".Trim() -ne '{sq}')")
        } else {
            String::new()
        };
        format!(
            "$d = Get-Disk -Number {phy_num} -ErrorAction Stop; \
if ($d.BusType -ne 'USB' -or $d.IsSystem -or $d.IsBoot -or ($d.Size -ne {}){ser_check}) {{ \
throw \"Post-elevation hardware identity mismatch on PhysicalDrive{phy_num}\" }};",
            self.expected_size_bytes
        )
    }

    /// macOS shell verification guard run inside elevated `osascript` before touching disk.
    /// Accepts either `Internal: No` or `Device Location: External` and verifies exact byte size.
    pub fn macos_revalidation_shell(&self) -> String {
        let disk_q = self.device_id.replace('\'', "'\\''");
        let expect_size = self.expected_size_bytes;
        format!(
            "INFO=$(diskutil info '{disk_q}') || exit 1; \
printf '%s\\n' \"$INFO\" | grep -Eq 'Internal:[[:space:]]*No|Device Location:[[:space:]]*External' || {{ echo 'Post-elevation block: not external media' >&2; exit 1; }}; \
LIVE_SIZE=$(printf '%s\\n' \"$INFO\" | awk -F'[()]' '/Disk Size:/ {{split($2,a,\" \"); print a[1]; exit}}'); \
[ \"$LIVE_SIZE\" = '{expect_size}' ] || {{ echo 'Post-elevation block: disk size mismatch' >&2; exit 1; }}"
        )
    }
}

/// Encode a PowerShell script as UTF-16LE Base64 for `-EncodedCommand` (immune to quote stripping & expansion).
#[cfg(target_os = "windows")]
pub fn encode_ps_utf16le_base64(script: &str) -> String {
    const TBL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bytes = Vec::with_capacity(script.len() * 2);
    for u in script.encode_utf16() {
        bytes.extend_from_slice(&u.to_le_bytes());
    }
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(TBL[((n >> 18) & 63) as usize] as char);
        out.push(TBL[((n >> 12) & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TBL[((n >> 6) & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TBL[(n & 63) as usize] as char } else { '=' });
    }
    out
}

/// Build a `Command` that suppresses console windows (`CREATE_NO_WINDOW`) on Windows.
pub fn hidden_command(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Run an elevated PowerShell script via `-Verb RunAs -EncodedCommand`, capturing errors across UAC boundary.
#[cfg(target_os = "windows")]
pub fn run_elevated_powershell(
    script: &str,
    working_dir: Option<&std::path::Path>,
) -> Result<(), String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(1);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let err_log = std::env::temp_dir().join(format!("bootloom_ps_{}_{seq}.err", std::process::id()));
    let _ = std::fs::remove_file(&err_log);
    let err_log_q = err_log.display().to_string().replace('\'', "''");
    let wrapped = format!(
        "$ErrorActionPreference = 'Stop';\n\
try {{\n{script}\n}} catch {{\n\
  try {{ [IO.File]::WriteAllText('{err_log_q}', $_.Exception.Message) }} catch {{}}\n\
  exit 1\n\
}}"
    );
    let encoded = encode_ps_utf16le_base64(&wrapped);
    let wd_part = match working_dir {
        Some(wd) => format!(" -WorkingDirectory '{}'", wd.display().to_string().replace('\'', "''")),
        None => String::new(),
    };
    let runner = format!(
        "$ErrorActionPreference = 'Stop'; $p = Start-Process -FilePath 'powershell'{wd_part} -ArgumentList '-NoProfile', '-WindowStyle', 'Hidden', '-EncodedCommand', '{encoded}' -Verb RunAs -WindowStyle Hidden -Wait -PassThru -ErrorAction Stop; if ($null -eq $p -or $null -eq $p.ExitCode) {{ exit 1 }}; exit $p.ExitCode"
    );
    let out = hidden_command("powershell")
        .args(["-NoProfile", "-Command", &runner])
        .output()
        .map_err(|e| format!("Failed to invoke elevated PowerShell: {e}"))?;
    let logged_err = std::fs::read_to_string(&err_log).unwrap_or_default();
    let _ = std::fs::remove_file(&err_log);
    if !out.status.success() {
        let log_trim = logged_err.trim();
        if !log_trim.is_empty() {
            return Err(log_trim.to_string());
        }
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let detail = if !err.is_empty() { err } else { msg };
        return Err(if detail.is_empty() {
            format!("Elevated Windows command failed with exit status {}", out.status)
        } else {
            detail
        });
    }
    Ok(())
}

/// Capture and bind hardware identity (`major:minor`, `by-id`, size, serial, WWN) before elevation.
pub fn capture_verified_device_binding(device_id: &str) -> Result<VerifiedDeviceBinding, String> {
    let trimmed = device_id.trim();
    if trimmed.is_empty() {
        return Err("Select a target removable USB drive first.".to_string());
    }
    let drives = list_removable_drives().map_err(|e| e.to_string())?;
    let drv = drives
        .into_iter()
        .find(|d| d.id == trimmed)
        .ok_or_else(|| {
            format!("Safety block: {trimmed} is not in the verified removable USB drive list.")
        })?;

    #[cfg(target_os = "linux")]
    {
        let canon = std::fs::canonicalize(&drv.id)
            .map_err(|e| format!("Cannot canonicalize device {}: {e}", drv.id))?;
        let canon_str = canon.to_string_lossy().into_owned();
        if canon_str != drv.id || !canon_str.starts_with("/dev/") {
            return Err(format!(
                "Safety block: unexpected canonical block path {canon_str} for {}",
                drv.id
            ));
        }
        let majmin = std::fs::read_to_string(format!("/sys/class/block/{}/dev", drv.name))
            .map(|s| s.trim().to_string())
            .map_err(|e| format!("Cannot read kernel major:minor for {}: {e}", drv.id))?;

        let mut by_id_path = String::new();
        if let Ok(entries) = std::fs::read_dir("/dev/disk/by-id") {
            let mut cands: Vec<String> = entries
                .flatten()
                .filter_map(|e| {
                    let p = e.path();
                    if std::fs::canonicalize(&p).ok().as_ref() == Some(&canon) {
                        Some(p.to_string_lossy().into_owned())
                    } else {
                        None
                    }
                })
                .collect();
            cands.sort_by_key(|s| (!s.contains("/usb-"), s.clone()));
            if let Some(first) = cands.into_iter().next() {
                by_id_path = first;
            }
        }

        let binding = VerifiedDeviceBinding {
            device_id: drv.id.clone(),
            dev_name: drv.name.clone(),
            expected_size_bytes: drv.size_bytes,
            expected_serial: drv.serial.unwrap_or_default(),
            expected_wwn: drv.wwn.unwrap_or_default(),
            expected_major_minor: majmin,
            expected_by_id_path: by_id_path,
            expected_model: drv.model,
            is_removable_usb: drv.is_removable,
            has_system_mount: drv
                .mountpoints
                .iter()
                .any(|m| m == "/" || m.starts_with("/boot") || m.starts_with("/home")),
        };
        binding.matches_live(&binding)?;
        Ok(binding)
    }

    #[cfg(not(target_os = "linux"))]
    {
        #[cfg(target_os = "macos")]
        {
            if !drv.id.starts_with("/dev/disk") {
                return Err(format!("Safety block: unexpected macOS device {}", drv.id));
            }
        }
        let binding = VerifiedDeviceBinding {
            device_id: drv.id.clone(),
            dev_name: drv.name,
            expected_size_bytes: drv.size_bytes,
            expected_serial: drv.serial.unwrap_or_default(),
            expected_wwn: drv.wwn.unwrap_or_default(),
            expected_major_minor: String::new(),
            expected_by_id_path: String::new(),
            expected_model: drv.model,
            is_removable_usb: drv.is_removable,
            has_system_mount: false,
        };
        binding.matches_live(&binding)?;
        Ok(binding)
    }
}

fn detect_ventoy_on_mounts(mounts: &[String], initial_installed: bool) -> (bool, Option<String>) {
    let mut installed = initial_installed;
    let mut version = None;
    for m in mounts {
        let vdir = std::path::Path::new(m).join("ventoy");
        if let Ok(txt) = std::fs::read_to_string(vdir.join("version")) {
            let v = txt.trim().to_string();
            if !v.is_empty() {
                installed = true;
                version = Some(v);
                break;
            }
        }
        if vdir.is_dir() {
            installed = true;
        }
    }
    (installed, version)
}

/// List only safe, removable USB/external drives, filtering out internal OS disks.
pub fn list_removable_drives() -> Result<Vec<DriveInfo>, DriveError> {
    #[cfg(target_os = "linux")]
    {
        list_linux_drives()
    }
    #[cfg(target_os = "macos")]
    {
        list_macos_drives()
    }
    #[cfg(target_os = "windows")]
    {
        list_windows_drives()
    }
}

#[cfg(target_os = "linux")]
fn list_linux_drives() -> Result<Vec<DriveInfo>, DriveError> {
    #[derive(Deserialize)]
    struct LsblkOutput {
        blockdevices: Vec<LsblkDevice>,
    }
    #[derive(Deserialize)]
    struct LsblkDevice {
        name: String,
        #[serde(default)]
        size: Option<serde_json::Value>,
        #[serde(default)]
        tran: Option<String>,
        #[serde(default)]
        rm: Option<bool>,
        #[serde(default)]
        hotplug: Option<bool>,
        #[serde(default)]
        model: Option<String>,
        #[serde(default)]
        serial: Option<String>,
        #[serde(default)]
        wwn: Option<String>,
        #[serde(default)]
        mountpoint: Option<String>,
        #[serde(default)]
        label: Option<String>,
        #[serde(default)]
        partlabel: Option<String>,
        #[serde(default)]
        children: Option<Vec<LsblkDevice>>,
    }

    fn collect_meta(dev: &LsblkDevice, out: &mut Vec<String>, has_efi: &mut bool) {
        if let Some(m) = &dev.mountpoint {
            if !m.is_empty() {
                out.push(m.clone());
            }
        }
        if dev
            .label
            .as_deref()
            .is_some_and(|l| l.eq_ignore_ascii_case("VTOYEFI") || l.eq_ignore_ascii_case("BootLoom"))
            || dev
                .partlabel
                .as_deref()
                .is_some_and(|l| l.eq_ignore_ascii_case("VTOYEFI"))
        {
            *has_efi = true;
        }
        if let Some(children) = &dev.children {
            for c in children {
                collect_meta(c, out, has_efi);
            }
        }
    }

    let out = Command::new("lsblk")
        .args(["-J", "-b", "-o", "NAME,SIZE,TRAN,RM,HOTPLUG,MOUNTPOINT,MODEL,LABEL,PARTLABEL,SERIAL,WWN"])
        .output()?;
    if !out.status.success() {
        return Err(DriveError::ParseFailed(
            String::from_utf8_lossy(&out.stderr).into_owned(),
        ));
    }
    let parsed: LsblkOutput = serde_json::from_slice(&out.stdout)
        .map_err(|e| DriveError::ParseFailed(e.to_string()))?;

    let mut drives = Vec::new();
    for dev in parsed.blockdevices {
        let tran = dev.tran.clone().unwrap_or_default().to_lowercase();
        let is_usb = tran == "usb" || dev.rm.unwrap_or(false) || dev.hotplug.unwrap_or(false);
        if !is_usb {
            continue;
        }
        let mut mountpoints = Vec::new();
        let mut has_efi = false;
        collect_meta(&dev, &mut mountpoints, &mut has_efi);
        // Never expose a disk that hosts root, /boot, or /home
        if mountpoints.iter().any(|m| m == "/" || m.starts_with("/boot") || m == "/home") {
            continue;
        }
        let (bootloom_installed, bootloom_version) = detect_ventoy_on_mounts(&mountpoints, has_efi);
        let size_bytes = match &dev.size {
            Some(serde_json::Value::Number(n)) => n.as_u64().unwrap_or(0),
            Some(serde_json::Value::String(s)) => s.parse::<u64>().unwrap_or(0),
            _ => 0,
        };
        drives.push(DriveInfo {
            id: format!("/dev/{}", dev.name),
            name: dev.name,
            model: dev.model.unwrap_or_else(|| "USB Drive".to_string()).trim().to_string(),
            size_bytes,
            transport: if tran.is_empty() { "usb".to_string() } else { tran },
            mountpoints,
            is_removable: true,
            serial: dev.serial.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            wwn: dev.wwn.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
            bootloom_installed,
            bootloom_version,
        });
    }
    Ok(drives)
}

#[cfg(target_os = "macos")]
fn list_macos_drives() -> Result<Vec<DriveInfo>, DriveError> {
    let out = Command::new("diskutil").args(["list", "external"]).output()?;
    if !out.status.success() {
        return Ok(Vec::new());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut drives = Vec::new();
    for line in text.lines() {
        if line.starts_with("/dev/disk") {
            let id = line.split_whitespace().next().unwrap_or("").to_string();
            if id.is_empty() {
                continue;
            }
            let disk_name = id.trim_start_matches("/dev/").to_string();
            let mut model = "External USB Drive".to_string();
            let mut size_bytes: u64 = 0;

            if let Ok(info) = Command::new("diskutil").args(["info", &id]).output() {
                let itext = String::from_utf8_lossy(&info.stdout);
                for il in itext.lines() {
                    let t = il.trim();
                    if let Some(rest) = t.strip_prefix("Device / Media Name:") {
                        let m = rest.trim();
                        if !m.is_empty() {
                            model = m.to_string();
                        }
                    } else if t.starts_with("Disk Size:") {
                        if let Some(start) = t.find('(') {
                            let after = &t[start + 1..];
                            if let Some(num) = after.split_whitespace().next() {
                                size_bytes = num.parse::<u64>().unwrap_or(0);
                            }
                        }
                    }
                }
            }

            let mut mountpoints = Vec::new();
            if let Ok(df_out) = Command::new("df").args(["-P"]).output() {
                let dtext = String::from_utf8_lossy(&df_out.stdout);
                for dl in dtext.lines().skip(1) {
                    if let Some(dev_col) = dl.split_whitespace().next() {
                        if dev_col == id || dev_col.starts_with(&format!("{id}s")) {
                            if let Some(idx) = dl.find(" /Volumes/") {
                                mountpoints.push(dl[idx + 1..].trim().to_string());
                            }
                        }
                    }
                }
            }

            let (bootloom_installed, bootloom_version) = detect_ventoy_on_mounts(&mountpoints, false);
            drives.push(DriveInfo {
                name: disk_name,
                id,
                model,
                size_bytes,
                transport: "usb".to_string(),
                mountpoints,
                is_removable: true,
                serial: None,
                wwn: None,
                bootloom_installed,
                bootloom_version,
            });
        }
    }
    Ok(drives)
}

#[cfg(target_os = "windows")]
fn list_windows_drives() -> Result<Vec<DriveInfo>, DriveError> {
    let ps_cmd = "$ErrorActionPreference='SilentlyContinue'; \
Get-Disk | Where-Object { $_.BusType -eq 'USB' -and -not $_.IsSystem -and -not $_.IsBoot } | ForEach-Object { \
  $d = $_; \
  $vols = @(Get-Partition -DiskNumber $d.Number | Get-Volume | Where-Object { $_.DriveLetter } | ForEach-Object { \"$($_.DriveLetter):\\\\\" }); \
  [PSCustomObject]@{ Number = $d.Number; FriendlyName = $d.FriendlyName; Size = $d.Size; Serial = if ($d.SerialNumber) { $d.SerialNumber } else { $d.UniqueId }; Mounts = $vols } \
} | ConvertTo-Json -Depth 3";
    let out = hidden_command("powershell")
        .args(["-NoProfile", "-Command", ps_cmd])
        .output()?;
    if !out.status.success() || out.stdout.is_empty() {
        return Ok(Vec::new());
    }
    #[derive(Deserialize)]
    struct WinDisk {
        #[serde(rename = "Number")]
        number: u32,
        #[serde(rename = "FriendlyName")]
        friendly_name: Option<String>,
        #[serde(rename = "Size")]
        size: Option<u64>,
        #[serde(rename = "Serial")]
        serial: Option<String>,
        #[serde(rename = "Mounts", default)]
        mounts: Vec<String>,
    }
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let disks: Vec<WinDisk> = if text.starts_with('[') {
        serde_json::from_str(&text).unwrap_or_default()
    } else if text.starts_with('{') {
        serde_json::from_str::<WinDisk>(&text).map(|d| vec![d]).unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(disks
        .into_iter()
        .map(|d| {
            let (bootloom_installed, bootloom_version) = detect_ventoy_on_mounts(&d.mounts, false);
            DriveInfo {
                id: format!("\\\\.\\PhysicalDrive{}", d.number),
                name: format!("Disk {}", d.number),
                model: d.friendly_name.unwrap_or_else(|| "USB Drive".to_string()),
                size_bytes: d.size.unwrap_or(0),
                transport: "usb".to_string(),
                mountpoints: d.mounts,
                is_removable: true,
                serial: d.serial.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
                wwn: None,
                bootloom_installed,
                bootloom_version,
            }
        })
        .collect())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiskPartitionInfo {
    pub path: String,
    pub fstype: String,
    pub size: String,
    pub label: String,
}

/// List available partitions on disk (useful as an optional picker for BitLocker / LUKS rescue).
pub fn list_disk_partitions() -> Vec<DiskPartitionInfo> {
    #[cfg(target_os = "linux")]
    {
        let Ok(out) = Command::new("lsblk")
            .args(["-rn", "-o", "NAME,TYPE,FSTYPE,SIZE,LABEL"])
            .output()
        else {
            return Vec::new();
        };
        if !out.status.success() {
            return Vec::new();
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = Vec::new();
        for line in text.lines() {
            let cols: Vec<&str> = line.split(' ').collect();
            if cols.len() >= 4 && cols[1] == "part" {
                parts.push(DiskPartitionInfo {
                    path: format!("/dev/{}", cols[0]),
                    fstype: cols.get(2).copied().unwrap_or("").to_string(),
                    size: cols.get(3).copied().unwrap_or("").to_string(),
                    label: cols.get(4..).map(|s| s.join(" ")).unwrap_or_default(),
                });
            }
        }
        parts
    }
    #[cfg(target_os = "windows")]
    {
        let ps = "$ErrorActionPreference='SilentlyContinue'; \
Get-Partition | Where-Object { $_.PartitionNumber -gt 0 } | ForEach-Object { \
  $v = $_ | Get-Volume; \
  [PSCustomObject]@{ \
    Path = if ($_.DriveLetter) { \"$($_.DriveLetter):\" } else { \"Disk$($_.DiskNumber)Part$($_.PartitionNumber)\" }; \
    Fs = if ($v.FileSystem) { $v.FileSystem } else { $_.Type }; \
    Size = \"$([math]::Round($_.Size / 1GB, 1))G\"; \
    Label = if ($v.FileSystemLabel) { $v.FileSystemLabel } else { '' } \
  } \
} | ConvertTo-Json";
        let Ok(out) = hidden_command("powershell").args(["-NoProfile", "-Command", ps]).output() else {
            return Vec::new();
        };
        #[derive(Deserialize)]
        struct WinPart {
            #[serde(rename = "Path")]
            path: String,
            #[serde(rename = "Fs")]
            fs: Option<String>,
            #[serde(rename = "Size")]
            size: Option<String>,
            #[serde(rename = "Label")]
            label: Option<String>,
        }
        let txt = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let list: Vec<WinPart> = if txt.starts_with('[') {
            serde_json::from_str(&txt).unwrap_or_default()
        } else if txt.starts_with('{') {
            serde_json::from_str::<WinPart>(&txt).map(|p| vec![p]).unwrap_or_default()
        } else {
            Vec::new()
        };
        list.into_iter()
            .map(|p| DiskPartitionInfo {
                path: p.path,
                fstype: p.fs.unwrap_or_default(),
                size: p.size.unwrap_or_default(),
                label: p.label.unwrap_or_default(),
            })
            .collect()
    }
    #[cfg(target_os = "macos")]
    {
        let Ok(out) = Command::new("diskutil").args(["list"]).output() else {
            return Vec::new();
        };
        let text = String::from_utf8_lossy(&out.stdout);
        let mut parts = Vec::new();
        for line in text.lines() {
            let trimmed = line.trim();
            if trimmed.contains("disk") && !trimmed.starts_with("/dev/") {
                let cols: Vec<&str> = trimmed.split_whitespace().collect();
                if let Some(dev) = cols.last().filter(|c| c.starts_with("disk")) {
                    parts.push(DiskPartitionInfo {
                        path: format!("/dev/{dev}"),
                        fstype: cols.get(1).copied().unwrap_or("").to_string(),
                        size: String::new(),
                        label: cols.get(2).copied().unwrap_or("").to_string(),
                    });
                }
            }
        }
        parts
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_binding() -> VerifiedDeviceBinding {
        VerifiedDeviceBinding {
            device_id: "/dev/sdb".into(),
            dev_name: "sdb".into(),
            expected_size_bytes: 32_000_000_000,
            expected_serial: "SER12345".into(),
            expected_wwn: "0x5000000000000001".into(),
            expected_major_minor: "8:16".into(),
            expected_by_id_path: "/dev/disk/by-id/usb-Vendor_Flash-0:0".into(),
            expected_model: "Flash Drive".into(),
            is_removable_usb: true,
            has_system_mount: false,
        }
    }

    #[test]
    fn test_post_elevation_device_binding_checks() {
        let base = sample_binding();
        assert!(base.matches_live(&base).is_ok());

        let mut swapped_serial = base.clone();
        swapped_serial.expected_serial = "OTHER999".into();
        assert!(base.matches_live(&swapped_serial).is_err());

        let mut swapped_majmin = base.clone();
        swapped_majmin.expected_major_minor = "8:0".into();
        assert!(base.matches_live(&swapped_majmin).is_err());

        let mut non_usb = base.clone();
        non_usb.is_removable_usb = false;
        assert!(base.matches_live(&non_usb).is_err());

        let mut sys_mount = base.clone();
        sys_mount.has_system_mount = true;
        assert!(base.matches_live(&sys_mount).is_err());

        let preamble = VerifiedDeviceBinding::linux_revalidation_preamble();
        assert!(preamble.contains("BOOTLOOM_EXPECT_MAJMIN"));
        assert!(preamble.contains("BOOTLOOM_EXPECT_SERIAL"));
    }
}
