use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::{Child, Command};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QemuLaunchOptions {
    pub target: String,
    pub memory_mb: u32,
    pub use_accel: bool,
    pub use_uefi: bool,
}

pub fn find_qemu_binary() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            #[cfg(target_os = "windows")]
            let bundled = base.join("resources").join("qemu").join("qemu-system-x86_64.exe");
            #[cfg(not(target_os = "windows"))]
            let bundled = base.join("resources").join("qemu").join("qemu-system-x86_64");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }

    #[cfg(target_os = "windows")]
    let candidates: &[&str] = &[
        "qemu-system-x86_64.exe",
        r"C:\Program Files\qemu\qemu-system-x86_64.exe",
        r"C:\Program Files (x86)\qemu\qemu-system-x86_64.exe",
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates: &[&str] = &[
        "qemu-system-x86_64",
        "/usr/bin/qemu-system-x86_64",
        "/usr/local/bin/qemu-system-x86_64",
        "/opt/homebrew/bin/qemu-system-x86_64",
    ];

    for c in candidates {
        let p = Path::new(c);
        if p.is_absolute() && p.exists() {
            return Some(p.to_path_buf());
        }
        if !p.is_absolute() {
            if let Ok(path_var) = std::env::var("PATH") {
                for dir in std::env::split_paths(&path_var) {
                    let full = dir.join(c);
                    if full.is_file() {
                        return Some(full);
                    }
                }
            }
        }
    }
    None
}

pub fn find_ovmf_firmware() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(base) = exe.parent() {
            let bundled = base
                .join("resources")
                .join("qemu")
                .join("share")
                .join("edk2-x86_64-code.fd");
            if bundled.is_file() {
                return Some(bundled);
            }
        }
    }

    #[cfg(target_os = "windows")]
    let candidates: &[&str] = &[
        r"C:\Program Files\qemu\share\edk2-x86_64-code.fd",
        r"C:\Program Files (x86)\qemu\share\edk2-x86_64-code.fd",
    ];
    #[cfg(not(target_os = "windows"))]
    let candidates: &[&str] = &[
        "/usr/share/edk2/x64/OVMF_CODE.4m.fd",
        "/usr/share/edk2/x64/OVMF.4m.fd",
        "/usr/share/edk2/x64/OVMF.fd",
        "/usr/share/OVMF/OVMF_CODE_4M.fd",
        "/usr/share/OVMF/OVMF_CODE.fd",
        "/usr/share/edk2-ovmf/x64/OVMF_CODE.fd",
        "/usr/share/edk2-ovmf/x64/OVMF.fd",
        "/usr/share/qemu/edk2-x86_64-code.fd",
        "/opt/homebrew/share/qemu/edk2-x86_64-code.fd",
    ];

    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file())
}

fn missing_qemu_help() -> String {
    #[cfg(target_os = "windows")]
    {
        "QEMU not found. Install it on Windows via: winget install --id SoftwareFreedomConservancy.QEMU -e --accept-source-agreements --accept-package-agreements".to_string()
    }
    #[cfg(target_os = "linux")]
    {
        "QEMU not found. Install via: sudo pacman -S qemu-desktop edk2-ovmf (Arch/CachyOS) or sudo apt install qemu-system-x86 ovmf (Ubuntu/Debian)".to_string()
    }
    #[cfg(target_os = "macos")]
    {
        "QEMU not found. Install via: brew install qemu".to_string()
    }
}

/// Return a human-readable summary of how QEMU will be installed on this OS.
pub fn qemu_install_command_preview() -> String {
    #[cfg(target_os = "windows")]
    {
        "winget install --id SoftwareFreedomConservancy.QEMU -e --accept-source-agreements --accept-package-agreements".to_string()
    }
    #[cfg(target_os = "linux")]
    {
        if Path::new("/usr/bin/pacman").exists() {
            "pkexec pacman -S --noconfirm qemu-desktop edk2-ovmf".to_string()
        } else if Path::new("/usr/bin/apt-get").exists() {
            "pkexec apt-get install -y qemu-system-x86 ovmf".to_string()
        } else if Path::new("/usr/bin/dnf").exists() {
            "pkexec dnf install -y qemu-system-x86 edk2-ovmf".to_string()
        } else if Path::new("/usr/bin/zypper").exists() {
            "pkexec zypper install -y qemu-x86 qemu-ovmf-x86_64".to_string()
        } else {
            "Install qemu-system-x86_64 and OVMF via your system package manager".to_string()
        }
    }
    #[cfg(target_os = "macos")]
    {
        "brew install qemu".to_string()
    }
}

/// Install QEMU (+ UEFI OVMF firmware on Linux) using the OS native package manager.
pub fn install_qemu_native() -> Result<String, String> {
    #[cfg(target_os = "windows")]
    {
        let out = crate::drives::hidden_command("winget")
            .args([
                "install",
                "--id",
                "SoftwareFreedomConservancy.QEMU",
                "-e",
                "--accept-package-agreements",
                "--accept-source-agreements",
            ])
            .output()
            .map_err(|e| format!("Failed to run winget: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            return Err(if !err.is_empty() { err } else { msg });
        }
        Ok("QEMU installed via winget".to_string())
    }

    #[cfg(target_os = "linux")]
    {
        let out = if Path::new("/usr/bin/pacman").exists() {
            Command::new("pkexec")
                .args(["pacman", "-S", "--noconfirm", "qemu-desktop", "edk2-ovmf"])
                .output()
        } else if Path::new("/usr/bin/apt-get").exists() {
            Command::new("pkexec")
                .args([
                    "sh",
                    "-c",
                    "apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y qemu-system-x86 ovmf",
                ])
                .output()
        } else if Path::new("/usr/bin/dnf").exists() {
            Command::new("pkexec")
                .args(["dnf", "install", "-y", "qemu-system-x86", "edk2-ovmf"])
                .output()
        } else if Path::new("/usr/bin/zypper").exists() {
            Command::new("pkexec")
                .args(["zypper", "--non-interactive", "install", "qemu-x86", "qemu-ovmf-x86_64"])
                .output()
        } else {
            return Err("No supported package manager found (pacman, apt-get, dnf, zypper).".to_string());
        }
        .map_err(|e| format!("Failed to launch package manager: {e}"))?;

        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let msg = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let detail = if !err.is_empty() { err } else { msg };
            return Err(if detail.is_empty() {
                format!("QEMU installation exited with status {}", out.status)
            } else {
                detail
            });
        }
        Ok("QEMU & OVMF UEFI firmware installed cleanly".to_string())
    }

    #[cfg(target_os = "macos")]
    {
        let out = Command::new("brew")
            .args(["install", "qemu"])
            .output()
            .map_err(|e| format!("Failed to run brew: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).into_owned());
        }
        Ok("QEMU installed via Homebrew".to_string())
    }
}

/// Launch a lightweight cross-platform QEMU VM pointing to a USB device (snapshot=on) or ISO.
pub fn launch_qemu_test(target: &str, memory_mb: u32, use_accel: bool) -> Result<Child, String> {
    launch_qemu_with_options(&QemuLaunchOptions {
        target: target.to_string(),
        memory_mb,
        use_accel,
        use_uefi: true,
    })
}

fn spawn_and_verify_qemu(mut cmd: Command, desc: &str) -> Result<Child, String> {
    use std::process::Stdio;
    let log_path = std::env::temp_dir().join(format!("bootloom_qemu_{}.log", std::process::id()));
    let _ = std::fs::remove_file(&log_path);
    if let Ok(log_file) = std::fs::File::create(&log_path) {
        cmd.stderr(Stdio::from(log_file));
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to launch QEMU ({desc}): {e}"))?;

    // Briefly verify QEMU did not crash immediately on launch (e.g. X11/Wayland auth or disk ACL)
    std::thread::sleep(std::time::Duration::from_millis(350));
    match child.try_wait() {
        Ok(Some(status)) => {
            let err_txt = std::fs::read_to_string(&log_path).unwrap_or_default();
            let _ = std::fs::remove_file(&log_path);
            let trimmed = err_txt.trim();
            Err(if !trimmed.is_empty() {
                format!("QEMU exited early ({status}): {trimmed}")
            } else {
                format!("QEMU exited early with status {status}")
            })
        }
        _ => Ok(child),
    }
}

pub fn launch_qemu_with_options(opts: &QemuLaunchOptions) -> Result<Child, String> {
    let qemu_bin = find_qemu_binary().ok_or_else(missing_qemu_help)?;
    let target = opts.target.trim();
    if target.is_empty() {
        return Err("Select a USB drive or load a local ISO first.".to_string());
    }

    let is_raw_block = target.starts_with("/dev/") || target.starts_with(r"\\.\");
    let lower = target.to_lowercase();
    let is_iso = lower.ends_with(".iso");
    if !is_raw_block && !Path::new(target).exists() {
        return Err(format!("Target does not exist on disk: {target}"));
    }

    let mut args: Vec<String> = Vec::new();
    if let Some(share_dir) = qemu_bin.parent().map(|p| p.join("share")) {
        if share_dir.is_dir() {
            args.extend(["-L".into(), share_dir.display().to_string()]);
        }
    }
    let machine = if opts.use_accel {
        #[cfg(target_os = "linux")]
        { "q35,accel=kvm:tcg" }
        #[cfg(target_os = "windows")]
        { "q35,accel=whpx:tcg" }
        #[cfg(target_os = "macos")]
        { "q35,accel=hvf:tcg" }
    } else {
        "q35,accel=tcg"
    };

    args.extend(["-machine".into(), machine.into()]);
    args.extend(["-cpu".into(), "max".into()]);
    args.extend(["-m".into(), opts.memory_mb.max(512).to_string()]);
    args.extend(["-smp".into(), "2".into()]);
    args.extend(["-nic".into(), "none".into()]);

    if opts.use_uefi {
        if let Some(ovmf) = find_ovmf_firmware() {
            args.extend([
                "-drive".into(),
                format!("if=pflash,format=raw,readonly=on,file={}", ovmf.display()),
            ]);
        }
    }

    if is_iso {
        args.extend(["-cdrom".into(), target.into(), "-boot".into(), "d".into()]);
    } else {
        // Emulate USB 3.0 storage with snapshot=on so the host USB drive is never modified
        args.extend(["-device".into(), "qemu-xhci,id=xhci".into()]);
        args.extend([
            "-drive".into(),
            format!("if=none,id=usbboot,file={target},format=raw,snapshot=on"),
        ]);
        args.extend([
            "-device".into(),
            "usb-storage,bus=xhci.0,drive=usbboot,bootindex=1".into(),
        ]);
    }

    #[cfg(target_os = "linux")]
    if is_raw_block && std::fs::File::open(target).is_err() {
        // Raw block devices (/dev/sdX) require elevated read permission; preserve GUI display env via pkexec
        let mut pk_args: Vec<String> = vec!["env".into()];
        for var in ["DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "XDG_RUNTIME_DIR", "DBUS_SESSION_BUS_ADDRESS"] {
            if let Ok(val) = std::env::var(var) {
                pk_args.push(format!("{var}={val}"));
            }
        }
        pk_args.push(qemu_bin.to_string_lossy().into_owned());
        pk_args.extend(args);
        let mut cmd = Command::new("pkexec");
        cmd.args(&pk_args);
        return spawn_and_verify_qemu(cmd, "pkexec");
    }

    #[cfg(target_os = "windows")]
    if is_raw_block {
        let exe_q = qemu_bin.display().to_string().replace('\'', "''");
        let ps_args: String = args
            .iter()
            .map(|a| {
                let escaped = a.replace('"', "\\\"");
                let wrapped = if escaped.chars().any(|c| c.is_whitespace()) || escaped.is_empty() {
                    format!("\"{escaped}\"")
                } else {
                    escaped
                };
                format!("'{}'", wrapped.replace('\'', "''"))
            })
            .collect::<Vec<_>>()
            .join(", ");
        let runner = format!(
            "$ErrorActionPreference = 'Stop'; $p = Start-Process -FilePath '{exe_q}' -ArgumentList @({ps_args}) -Verb RunAs -Wait -PassThru -ErrorAction Stop; if ($null -eq $p -or $null -eq $p.ExitCode) {{ exit 1 }}; exit $p.ExitCode"
        );
        let mut cmd = crate::drives::hidden_command("powershell");
        cmd.args(["-NoProfile", "-Command", &runner]);
        return spawn_and_verify_qemu(cmd, "elevated QEMU");
    }

    let mut cmd = Command::new(&qemu_bin);
    cmd.args(&args);
    let label = qemu_bin.display().to_string();
    spawn_and_verify_qemu(cmd, &label)
}
