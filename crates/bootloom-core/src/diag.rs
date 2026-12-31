use crate::netboot::html_escape;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareReport {
    pub hostname: String,
    pub cpu_model: String,
    pub ram_mb: u64,
    pub disks: Vec<String>,
    #[serde(default)]
    pub smart_health: Vec<String>,
    #[serde(default)]
    pub battery: Option<String>,
    #[serde(default)]
    pub nics: Vec<String>,
}

/// Generate a standalone POSIX pre-boot hardware diagnostic & SMART inventory script.
pub fn generate_diag_script() -> &'static str {
    r#"#!/bin/sh
OUT_DIR="${1:-$(dirname "$0")}"
OUT="$OUT_DIR/bootloom_diag_report.json"
HOST=$(hostname 2>/dev/null || cat /etc/hostname 2>/dev/null || echo "unknown")
CPU=$(grep -m1 "model name" /proc/cpuinfo 2>/dev/null | cut -d: -f2 | xargs)
[ -z "$CPU" ] && CPU="Unknown CPU"
RAM=$(awk '/MemTotal/ {print int($2/1024)}' /proc/meminfo 2>/dev/null)
[ -z "$RAM" ] && RAM=0

DISKS_JSON="["
FIRST=1
if command -v lsblk >/dev/null 2>&1; then
  for LINE in $(lsblk -dn -P -o NAME,SIZE,MODEL 2>/dev/null | tr ' ' '~'); do
    CLEAN=$(echo "$LINE" | tr '~' ' ' | sed 's/"/\\"/g')
    [ $FIRST -eq 0 ] && DISKS_JSON="$DISKS_JSON,"
    DISKS_JSON="$DISKS_JSON\"$CLEAN\""
    FIRST=0
  done
fi
DISKS_JSON="$DISKS_JSON]"

SMART_JSON="["
SFIRST=1
if command -v smartctl >/dev/null 2>&1; then
  for DEV in /dev/sd[a-z] /dev/nvme[0-9]n[0-9]; do
    [ -b "$DEV" ] || continue
    ST=$(smartctl -H "$DEV" 2>/dev/null | grep -E "overall-health|result" | head -n 1 | xargs | sed 's/"/\\"/g')
    [ -z "$ST" ] && ST="No SMART status"
    [ $SFIRST -eq 0 ] && SMART_JSON="$SMART_JSON,"
    SMART_JSON="$SMART_JSON\"$DEV: $ST\""
    SFIRST=0
  done
fi
SMART_JSON="$SMART_JSON]"

BAT_JSON="null"
for B in /sys/class/power_supply/BAT*; do
  [ -d "$B" ] || continue
  CAP=$(cat "$B/capacity" 2>/dev/null || echo "?")
  STAT=$(cat "$B/status" 2>/dev/null || echo "?")
  BAT_JSON="\"$(basename "$B"): ${CAP}% (${STAT})\""
  break
done

NICS_JSON="["
NFIRST=1
for N in /sys/class/net/*; do
  [ -e "$N" ] || continue
  NAME=$(basename "$N")
  [ "$NAME" = "lo" ] && continue
  MAC=$(cat "$N/address" 2>/dev/null || echo "unknown")
  STATE=$(cat "$N/operstate" 2>/dev/null || echo "unknown")
  [ $NFIRST -eq 0 ] && NICS_JSON="$NICS_JSON,"
  NICS_JSON="$NICS_JSON\"$NAME ($STATE, $MAC)\""
  NFIRST=0
done
NICS_JSON="$NICS_JSON]"

printf '{"hostname":"%s","cpu_model":"%s","ram_mb":%s,"disks":%s,"smart_health":%s,"battery":%s,"nics":%s}\n' \
  "$HOST" "$CPU" "$RAM" "$DISKS_JSON" "$SMART_JSON" "$BAT_JSON" "$NICS_JSON" > "$OUT"
echo "Saved BootLoom hardware diagnostic report to $OUT"
"#
}

/// Collect a live hardware, SMART, battery, and NIC diagnostic report on the current host.
pub fn collect_live_host_diag() -> HardwareReport {
    #[cfg(target_os = "linux")]
    {
        let hostname = std::fs::read_to_string("/etc/hostname")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "linux-host".to_string());

        let cpu_model = std::fs::read_to_string("/proc/cpuinfo")
            .ok()
            .and_then(|txt| {
                txt.lines()
                    .find(|l| l.starts_with("model name"))
                    .and_then(|l| l.split(':').nth(1))
                    .map(|s| s.trim().to_string())
            })
            .unwrap_or_else(|| "Unknown CPU".to_string());

        let ram_mb = std::fs::read_to_string("/proc/meminfo")
            .ok()
            .and_then(|txt| {
                txt.lines()
                    .find(|l| l.starts_with("MemTotal:"))
                    .and_then(|l| l.split_whitespace().nth(1))
                    .and_then(|s| s.parse::<u64>().ok())
                    .map(|kb| kb / 1024)
            })
            .unwrap_or(0);

        let disks = Command::new("lsblk")
            .args(["-dn", "-o", "NAME,SIZE,TYPE,MODEL"])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .map(|l| l.split_whitespace().collect::<Vec<_>>().join(" "))
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default();

        let mut smart_health = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/dev") {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                let is_root_disk = (name.starts_with("sd") && name.len() == 3)
                    || (name.starts_with("nvme") && name.ends_with("n1"));
                if !is_root_disk {
                    continue;
                }
                let path = format!("/dev/{name}");
                if let Ok(out) = Command::new("smartctl").args(["-H", &path]).output() {
                    let txt = String::from_utf8_lossy(&out.stdout);
                    if let Some(line) = txt
                        .lines()
                        .find(|l| l.contains("overall-health") || l.contains("result:"))
                    {
                        smart_health.push(format!("{path}: {}", line.trim()));
                    }
                }
            }
        }

        let mut battery = None;
        if let Ok(entries) = std::fs::read_dir("/sys/class/power_supply") {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n.starts_with("BAT") {
                    let p = e.path();
                    let cap = std::fs::read_to_string(p.join("capacity"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    let st = std::fs::read_to_string(p.join("status"))
                        .unwrap_or_default()
                        .trim()
                        .to_string();
                    if !cap.is_empty() {
                        battery = Some(format!("{n}: {cap}% ({st})"));
                        break;
                    }
                }
            }
        }

        let mut nics = Vec::new();
        if let Ok(entries) = std::fs::read_dir("/sys/class/net") {
            for e in entries.flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if n == "lo" {
                    continue;
                }
                let p = e.path();
                let mac = std::fs::read_to_string(p.join("address"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                let state = std::fs::read_to_string(p.join("operstate"))
                    .unwrap_or_default()
                    .trim()
                    .to_string();
                nics.push(format!("{n} ({state}, {mac})"));
            }
        }

        HardwareReport {
            hostname,
            cpu_model,
            ram_mb,
            disks,
            smart_health,
            battery,
            nics,
        }
    }

    #[cfg(target_os = "windows")]
    {
        let ps = r#"
$ErrorActionPreference='SilentlyContinue';
$cs = Get-CimInstance Win32_ComputerSystem;
$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name;
$disks = @(Get-Disk | ForEach-Object { "$($_.FriendlyName) ($([math]::Round($_.Size/1GB,1)) GB, $($_.BusType))" });
$smart = @(Get-Disk | ForEach-Object {
  $rel = $_ | Get-StorageReliabilityCounter;
  if ($rel) { "Disk$($_.Number): wear=$($rel.Wear) temp=$($rel.Temperature)C readErr=$($rel.ReadErrorsTotal)" }
  else { "Disk$($_.Number): $($_.HealthStatus)" }
});
$bat = Get-CimInstance Win32_Battery | Select-Object -First 1;
$batStr = if ($bat) { "BAT0: $($bat.EstimatedChargeRemaining)% (Status=$($bat.BatteryStatus))" } else { $null };
$nics = @(Get-NetAdapter | Where-Object { $_.Status -eq 'Up' -or $_.MacAddress } | ForEach-Object { "$($_.Name) ($($_.Status), $($_.MacAddress))" });
[PSCustomObject]@{
  hostname = $env:COMPUTERNAME;
  cpu_model = if ($cpu) { $cpu.Trim() } else { $env:PROCESSOR_IDENTIFIER };
  ram_mb = if ($cs.TotalPhysicalMemory) { [math]::Floor($cs.TotalPhysicalMemory / 1MB) } else { 0 };
  disks = $disks;
  smart_health = $smart;
  battery = $batStr;
  nics = $nics
} | ConvertTo-Json -Depth 3
"#;
        if let Ok(out) = crate::drives::hidden_command("powershell")
            .args(["-NoProfile", "-Command", ps])
            .output()
        {
            if out.status.success() {
                if let Ok(rep) = serde_json::from_slice::<HardwareReport>(&out.stdout) {
                    return rep;
                }
            }
        }
        HardwareReport {
            hostname: std::env::var("COMPUTERNAME").unwrap_or_else(|_| "windows-host".to_string()),
            cpu_model: std::env::var("PROCESSOR_IDENTIFIER")
                .unwrap_or_else(|_| "x86_64 Processor".to_string()),
            ram_mb: 0,
            disks: Vec::new(),
            smart_health: Vec::new(),
            battery: None,
            nics: Vec::new(),
        }
    }

    #[cfg(target_os = "macos")]
    {
        let hostname = Command::new("hostname")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "macos-host".to_string());
        let cpu_model = Command::new("sysctl")
            .args(["-n", "machdep.cpu.brand_string"])
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "Apple / macOS CPU".to_string());
        let ram_mb = Command::new("sysctl")
            .args(["-n", "hw.memsize"])
            .output()
            .ok()
            .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<u64>().ok())
            .map(|b| b / (1024 * 1024))
            .unwrap_or(0);
        let disks = Command::new("diskutil")
            .args(["list"])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| l.starts_with("/dev/disk"))
                    .map(|l| l.trim().to_string())
                    .collect()
            })
            .unwrap_or_default();
        let battery = Command::new("pmset")
            .args(["-g", "batt"])
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .find(|l| l.contains('%'))
                    .map(|l| l.trim().to_string())
            });
        let nics = Command::new("networksetup")
            .args(["-listallhardwareports"])
            .output()
            .ok()
            .map(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .filter(|l| l.starts_with("Device:") || l.starts_with("Ethernet Address:"))
                    .map(|l| l.trim().to_string())
                    .collect()
            })
            .unwrap_or_default();

        return HardwareReport {
            hostname,
            cpu_model,
            ram_mb,
            disks,
            smart_health: Vec::new(),
            battery,
            nics,
        };
    }
}

/// Locate pre-bundled `bootloom-diag.iso` across resource, executable, and workspace paths.
pub fn find_diag_iso_path(extra_candidates: &[PathBuf]) -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = extra_candidates.to_vec();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("resources").join("bootloom-diag.iso"));
            candidates.push(dir.join("_up_").join("resources").join("bootloom-diag.iso"));
            candidates.push(dir.join("bootloom-diag.iso"));
            if let Some(up1) = dir.parent() {
                candidates.push(up1.join("resources").join("bootloom-diag.iso"));
                if let Some(up2) = up1.parent() {
                    candidates.push(up2.join("resources").join("bootloom-diag.iso"));
                }
            }
        }
    }
    candidates.push(PathBuf::from("resources").join("bootloom-diag.iso"));
    candidates.push(PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../resources/bootloom-diag.iso"
    )));

    candidates.into_iter().find(|p| p.is_file())
}

fn copy_file_buffered_sync(src: &Path, dst: &Path) -> Result<u64, String> {
    let mut reader =
        std::fs::File::open(src).map_err(|e| format!("Cannot open {}: {e}", src.display()))?;
    let mut writer =
        std::fs::File::create(dst).map_err(|e| format!("Cannot write {}: {e}", dst.display()))?;
    let mut buf = vec![0u8; 1024 * 1024];
    let mut total = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        writer.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        total += n as u64;
    }
    writer.flush().map_err(|e| e.to_string())?;
    let _ = writer.sync_all();
    Ok(total)
}

/// Deploy `bootloom-diag.iso` (when available) + `BootLoom-Diag` collector script and live HTML/JSON report to `usb_root`.
pub fn export_diag_bundle_with_iso(
    usb_root: &Path,
    iso_src: Option<&Path>,
) -> Result<(String, HardwareReport), String> {
    let dir = usb_root.join("BootLoom-Diag");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let script_path = dir.join("bootloom-diag.sh");
    std::fs::write(&script_path, generate_diag_script()).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755));
    }

    let report = collect_live_host_diag();
    let json_path = dir.join("bootloom_diag_report.json");
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(&json_path, json).map_err(|e| e.to_string())?;

    let html_path = dir.join("bootloom_diag_report.html");
    let html = format!(
        "<!doctype html><html><body style=\"font-family:sans-serif;background:#0b0f17;color:#eef2f7;padding:24px\"><h2>BootLoom Hardware Report — {}</h2><p><b>CPU:</b> {}</p><p><b>RAM:</b> {} MB</p><p><b>Battery:</b> {}</p><h3>Disks</h3><ul>{}</ul><h3>SMART</h3><ul>{}</ul><h3>Network</h3><ul>{}</ul></body></html>",
        html_escape(&report.hostname),
        html_escape(&report.cpu_model),
        report.ram_mb,
        html_escape(report.battery.as_deref().unwrap_or("N/A")),
        report.disks.iter().map(|d| format!("<li>{}</li>", html_escape(d))).collect::<String>(),
        report.smart_health.iter().map(|s| format!("<li>{}</li>", html_escape(s))).collect::<String>(),
        report.nics.iter().map(|n| format!("<li>{}</li>", html_escape(n))).collect::<String>(),
    );
    let _ = std::fs::write(&html_path, html);

    let resolved_iso = iso_src
        .filter(|p| p.is_file())
        .map(Path::to_path_buf)
        .or_else(|| find_diag_iso_path(&[]));

    if let Some(src_iso) = resolved_iso {
        let dst_iso = usb_root.join("bootloom-diag.iso");
        let bytes = copy_file_buffered_sync(&src_iso, &dst_iso)?;
        let mb = bytes as f64 / (1024.0 * 1024.0);
        return Ok((
            format!(
                "Deployed bootloom-diag.iso ({mb:.1} MB) to {} + BootLoom-Diag report kit",
                dst_iso.display()
            ),
            report,
        ));
    }

    Ok((
        format!("Exported bootloom-diag.sh + live hardware JSON/HTML report to {}", dir.display()),
        report,
    ))
}

/// Export diagnostic collector script + live snapshot HTML/JSON (+ bundled `bootloom-diag.iso` if present) into `usb_root`.
pub fn export_diag_bundle(usb_root: &Path) -> Result<(String, HardwareReport), String> {
    export_diag_bundle_with_iso(usb_root, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_export_diag_bundle_with_iso_copies_iso_and_reports() {
        let base = std::env::temp_dir().join(format!("bootloom_diag_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let usb = base.join("usb");
        std::fs::create_dir_all(&usb).unwrap();
        let fake_iso = base.join("sample-diag.iso");
        std::fs::write(&fake_iso, vec![0x42u8; 4096]).unwrap();

        let (msg, report) = export_diag_bundle_with_iso(&usb, Some(&fake_iso)).unwrap();
        assert!(msg.contains("Deployed bootloom-diag.iso"));
        assert!(usb.join("bootloom-diag.iso").is_file());
        assert_eq!(std::fs::metadata(usb.join("bootloom-diag.iso")).unwrap().len(), 4096);
        assert!(usb.join("BootLoom-Diag").join("bootloom-diag.sh").is_file());
        assert!(usb.join("BootLoom-Diag").join("bootloom_diag_report.html").is_file());

        let parsed: HardwareReport = serde_json::from_str(
            &std::fs::read_to_string(usb.join("BootLoom-Diag").join("bootloom_diag_report.json"))
                .unwrap(),
        )
        .unwrap();
        assert_eq!(parsed.hostname, report.hostname);

        let _ = std::fs::remove_dir_all(&base);
    }
}
