mod banner;
mod tui;

use banner::{print_cli_banner, progress_bar, CYAN, EMERALD, MUTED, RESET};
use bootloom_core::{
    clone_bootloom_usb_dirs, compute_file_hashes, create_bootloom_persistence, create_luks_vault,
    create_vlnk_shortcut, curated_catalog_effective, deploy_windows_to_go,
    download_catalog_iso_verified, export_diag_bundle, extend_bootloom_persistence,
    find_core_resources_dir, format_usb_single_partition, generate_autounattend_xml,
    generate_kickstart_cfg, generate_ubuntu_autoinstall, install_bootloom_bootloader,
    launch_qemu_with_options, list_removable_drives, pack_host_drivers, reclaim_true_flash,
    refresh_catalog_from_feed, reset_windows_password_linux, start_netboot_server,
    true_flash_write, unlock_bitlocker_linux, validate_uefi_boot_media, verify_usb_flash,
    BootLoomConfig, BootLoomProfile, FormatFs, InstallBootLoomOptions, IsoCategory,
    PartitionScheme, QemuLaunchOptions, UnattendedParams,
};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;

fn confirm_yes(args: &[String], prompt_msg: &str) -> bool {
    if has_flag(args, "--yes") || has_flag(args, "-y") {
        return true;
    }
    print!("{prompt_msg} Type 'yes' to continue: ");
    let _ = io::stdout().flush();
    let mut line = String::new();
    if io::stdin().read_line(&mut line).is_ok() {
        return line.trim().eq_ignore_ascii_case("yes");
    }
    false
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn flag_value<'a>(args: &'a [String], key: &str) -> Option<&'a str> {
    args.windows(2)
        .find(|w| w[0] == key)
        .map(|w| w[1].as_str())
}

fn parse_format_fs(s: &str) -> Result<FormatFs, String> {
    match s.trim().to_ascii_lowercase().as_str() {
        "fat32" | "vfat" => Ok(FormatFs::Fat32),
        "exfat" => Ok(FormatFs::Exfat),
        "ntfs" => Ok(FormatFs::Ntfs),
        "refs" => Ok(FormatFs::Refs),
        "udf" => Ok(FormatFs::Udf),
        "ext2" => Ok(FormatFs::Ext2),
        "ext3" => Ok(FormatFs::Ext3),
        "ext4" => Ok(FormatFs::Ext4),
        other => Err(format!(
            "Unsupported filesystem '{other}'. Use fat32, exfat, ntfs, refs, udf, ext2, ext3, or ext4."
        )),
    }
}

fn parse_iso_category(s: &str) -> Option<IsoCategory> {
    match s.trim().to_ascii_lowercase().as_str() {
        "linux" => Some(IsoCategory::Linux),
        "windows" => Some(IsoCategory::Windows),
        "rescue" => Some(IsoCategory::Rescue),
        "bsd" => Some(IsoCategory::Bsd),
        _ => None,
    }
}

fn print_usage() {
    print_cli_banner();
    println!("{CYAN}Usage:{RESET}");
    println!("  {EMERALD}bootloom-cli{RESET}                          {MUTED}Launch interactive TUI (default in terminal){RESET}");
    println!("  {EMERALD}bootloom-cli tui{RESET}                      {MUTED}Launch full interactive multi-tab TUI{RESET}");
    println!("  {EMERALD}bootloom-cli drives{RESET}                   {MUTED}List removable USB targets & BootLoom status{RESET}");
    println!("  {EMERALD}bootloom-cli catalog{RESET} [--category linux|windows|rescue|bsd] [--feed https://...]");
    println!("  {EMERALD}bootloom-cli download{RESET} <catalog_id> [dest_dir]");
    println!("  {EMERALD}bootloom-cli install{RESET} <device_id> [--upgrade] [--mbr] [--no-secure-boot] [--yes]");
    println!("  {EMERALD}bootloom-cli format{RESET} <device_id> <fat32|exfat|ntfs|refs|udf|ext2|ext3|ext4> [--mbr|--gpt] [--label BootLoom] [--yes]");
    println!("  {EMERALD}bootloom-cli verify{RESET} <usb_mount_dir> [size_mb]");
    println!("  {EMERALD}bootloom-cli hashes{RESET} <file_path>");
    println!("  {EMERALD}bootloom-cli persistence{RESET} <usb_mount_dir> <filename> <size_mb> [--label casper-rw] [--fs ext4|xfs] [--iso /os.iso] [--passphrase P]");
    println!("  {EMERALD}bootloom-cli resize{RESET} <persistence.dat> <delta_mb>");
    println!("  {EMERALD}bootloom-cli vlnk{RESET} <local_image_path> <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli clone{RESET} <master_usb_mount> <target_usb_mount> [more...]");
    println!("  {EMERALD}bootloom-cli wtg{RESET} <device_id> <win_iso_or_wim> [--index 1] [--label WinToGo] [--yes]");
    println!("  {EMERALD}bootloom-cli unattended{RESET} <windows|ubuntu|kickstart> [--user U] [--pass P] [--host H] [--tz TZ] [--wifi-ssid S] [--wifi-pass P] [--bypass-hw] [--bypass-nro] [--no-bitlocker] [--debloat]");
    println!("  {EMERALD}bootloom-cli trueflash{RESET} <device_id> <image_path> [--raw-disk] [--yes]");
    println!("  {EMERALD}bootloom-cli reclaim{RESET} <device_id> [--yes]");
    println!("  {EMERALD}bootloom-cli vault{RESET} <dest_path> <size_mb> <passphrase>");
    println!("  {EMERALD}bootloom-cli drivers{RESET} <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli qemu{RESET} <usb_or_iso> [--bios] [--ram 2048]");
    println!("  {EMERALD}bootloom-cli validate{RESET} <usb_mount_dir> [efi_mount]");
    println!("  {EMERALD}bootloom-cli netboot{RESET} <dir> [port]");
    println!("  {EMERALD}bootloom-cli diag{RESET} <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli profile{RESET} <export|provision> <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli rescue{RESET} <bitlocker|winpass> <target> <key_or_user> [mount_dir]");
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run_cli(&args).await;
    if code != 0 {
        std::process::exit(code);
    }
}

#[cfg(unix)]
fn build_terminal_launchers(exe_path: &str, desktop_env: &str) -> Vec<(String, Vec<String>)> {
    let mut cands: Vec<(String, Vec<String>)> = Vec::new();
    let d_upper = desktop_env.to_ascii_uppercase();
    if d_upper.contains("KDE") {
        cands.push((
            "konsole".into(),
            vec!["-e".into(), exe_path.into(), "tui".into()],
        ));
    } else if d_upper.contains("GNOME") {
        cands.push((
            "ptyxis".into(),
            vec!["--".into(), exe_path.into(), "tui".into()],
        ));
        cands.push((
            "kgx".into(),
            vec!["-e".into(), exe_path.into(), "tui".into()],
        ));
        cands.push((
            "gnome-terminal".into(),
            vec!["--".into(), exe_path.into(), "tui".into()],
        ));
    } else if d_upper.contains("XFCE") {
        cands.push((
            "xfce4-terminal".into(),
            vec!["-x".into(), exe_path.into(), "tui".into()],
        ));
    }
    for (bin, prefix) in [
        ("x-terminal-emulator", vec!["-e"]),
        ("konsole", vec!["-e"]),
        ("ptyxis", vec!["--"]),
        ("kgx", vec!["-e"]),
        ("gnome-terminal", vec!["--"]),
        ("xfce4-terminal", vec!["-x"]),
        ("alacritty", vec!["-e"]),
        ("kitty", vec![]),
        ("wezterm", vec!["start", "--"]),
        ("foot", vec![]),
        ("xterm", vec!["-e"]),
    ] {
        let mut args: Vec<String> = prefix.into_iter().map(str::to_string).collect();
        args.push(exe_path.to_string());
        args.push("tui".to_string());
        cands.push((bin.to_string(), args));
    }
    cands
}

fn try_spawn_terminal_tui() -> bool {
    if std::env::var_os("BOOTLOOM_TUI_SPAWNED").is_some() {
        return false;
    }
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    let exe_str = exe.to_string_lossy().into_owned();

    #[cfg(target_os = "linux")]
    {
        if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
            return false;
        }
        let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        for (term, targs) in build_terminal_launchers(&exe_str, &desktop) {
            if std::process::Command::new(&term)
                .args(&targs)
                .env("BOOTLOOM_TUI_SPAWNED", "1")
                .spawn()
                .is_ok()
            {
                return true;
            }
        }
        false
    }

    #[cfg(target_os = "macos")]
    {
        let script = format!(
            "tell application \"Terminal\" to do script \"BOOTLOOM_TUI_SPAWNED=1 '{}' tui\"\ntell application \"Terminal\" to activate",
            exe_str.replace('\\', "\\\\").replace('"', "\\\"")
        );
        std::process::Command::new("osascript")
            .args(["-e", &script])
            .spawn()
            .is_ok()
    }

    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "BootLoom CLI", &exe_str, "tui"])
            .env("BOOTLOOM_TUI_SPAWNED", "1")
            .spawn()
            .is_ok()
    }
}

async fn run_cli(args: &[String]) -> i32 {
    if args.is_empty() {
        if io::stdin().is_terminal() && io::stdout().is_terminal() {
            tui::run_tui().await;
            return 0;
        }
        if !io::stdin().is_terminal() && !io::stdout().is_terminal() && try_spawn_terminal_tui() {
            return 0;
        }
    }
    match args.first().map(String::as_str) {
        Some("tui") => {
            tui::run_tui().await;
            0
        }
        Some("drives") => match list_removable_drives() {
            Ok(drives) if drives.is_empty() => {
                println!("No removable USB drives found.");
                0
            }
            Ok(drives) => {
                for d in drives {
                    let bl = if d.bootloom_installed {
                        format!(
                            " [BootLoom {}]",
                            d.bootloom_version.as_deref().unwrap_or("installed")
                        )
                    } else {
                        String::new()
                    };
                    println!(
                        "{} — {} ({:.1} GB){bl} [{}]",
                        d.id,
                        d.model,
                        d.size_bytes as f64 / 1e9,
                        d.mountpoints.join(", ")
                    );
                }
                0
            }
            Err(e) => {
                eprintln!("Error: {e}");
                1
            }
        },
        Some("catalog") => {
            let filter = flag_value(args, "--category").and_then(parse_iso_category);
            let list = if let Some(feed_url) = flag_value(args, "--feed") {
                match refresh_catalog_from_feed(feed_url).await {
                    Ok(v) => v,
                    Err(e) => {
                        eprintln!("Feed error: {e}");
                        return 1;
                    }
                }
            } else {
                curated_catalog_effective()
            };
            for item in list {
                if filter.as_ref().is_some_and(|c| &item.category != c) {
                    continue;
                }
                println!(
                    "{:<16} [{:?}] {} ({}) — {} GB",
                    item.id, item.category, item.name, item.version, item.size_hint_gb
                );
            }
            0
        }
        Some("download") => {
            let Some(id) = args.get(1) else {
                eprintln!("Usage: bootloom-cli download <catalog_id> [dest_dir]");
                return 2;
            };
            let dest_dir = args
                .get(2)
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir().join("BootLoom-ISOs"));
            println!("Downloading & verifying '{id}' to {}...", dest_dir.display());
            match download_catalog_iso_verified(id, &dest_dir, None, None, |p| {
                let pct = (p.downloaded_bytes * 100)
                    .checked_div(p.total_bytes)
                    .unwrap_or(0)
                    .min(100) as u8;
                print!("\r  {} ({:.1} MB/s)   ", progress_bar(pct, 22), p.speed_mbps);
                let _ = io::stdout().flush();
            })
            .await
            {
                Ok(res) => {
                    println!("\n{}\nSaved: {}\nSHA256: {}", res.summary, res.dest_path.display(), res.sha256);
                    0
                }
                Err(e) => {
                    eprintln!("\nDownload failed: {e}");
                    1
                }
            }
        }
        Some("install") => {
            let Some(dev) = args.get(1) else {
                eprintln!("Usage: bootloom-cli install <device_id> [--upgrade] [--mbr] [--no-secure-boot] [--yes]");
                return 2;
            };
            let Some(resources_dir) = find_core_resources_dir() else {
                eprintln!("Cannot locate BootLoom resources/ directory.");
                return 1;
            };
            let non_destructive = has_flag(args, "--upgrade");
            let use_gpt = !has_flag(args, "--mbr");
            let secure_boot = !has_flag(args, "--no-secure-boot");
            if !non_destructive
                && !confirm_yes(args, &format!("WARNING: Fresh install will WIPE {dev}!"))
            {
                eprintln!("Cancelled.");
                return 1;
            }
            match install_bootloom_bootloader(
                InstallBootLoomOptions {
                    device_id: dev.clone(),
                    non_destructive,
                    use_gpt,
                    secure_boot,
                    resources_dir,
                },
                |pct, lbl| println!("[{pct}%] {lbl}"),
            )
            .await
            {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Install error: {e}");
                    1
                }
            }
        }
        Some("format") => {
            let (Some(dev), Some(fs_arg)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli format <device_id> <fat32|exfat|ntfs|udf|ext2|ext3|ext4> [--mbr|--gpt] [--label BootLoom] [--yes]");
                return 2;
            };
            let fs = match parse_format_fs(fs_arg) {
                Ok(v) => v,
                Err(e) => {
                    eprintln!("{e}");
                    return 2;
                }
            };
            let scheme = if has_flag(args, "--mbr") {
                PartitionScheme::Mbr
            } else {
                PartitionScheme::Gpt
            };
            let label = flag_value(args, "--label").unwrap_or("BootLoom");
            if !confirm_yes(args, &format!("WARNING: Format will WIPE {dev} ({fs:?}/{scheme:?})!")) {
                eprintln!("Cancelled.");
                return 1;
            }
            match format_usb_single_partition(dev, fs, scheme, label) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Format error: {e}");
                    1
                }
            }
        }
        Some("verify") => {
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let mb: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(128);
            let rep = verify_usb_flash(&dir, mb, |p| {
                print!("\r  {} {}   ", progress_bar(p.pct, 20), p.phase);
                let _ = io::stdout().flush();
            });
            match rep {
                Ok(rep) => {
                    println!("\n{}", rep.summary);
                    if rep.passed { 0 } else { 1 }
                }
                Err(e) => {
                    eprintln!("\nVerify error: {e}");
                    1
                }
            }
        }
        Some("hashes") => {
            let Some(fp) = args.get(1) else {
                eprintln!("Usage: bootloom-cli hashes <file_path>");
                return 2;
            };
            match compute_file_hashes(&PathBuf::from(fp), |_| {}) {
                Ok(h) => {
                    println!("Size  : {} bytes", h.size_bytes);
                    println!("MD5   : {}", h.md5);
                    println!("SHA1  : {}", h.sha1);
                    println!("SHA256: {}", h.sha256);
                    println!("SHA512: {}", h.sha512);
                    0
                }
                Err(e) => {
                    eprintln!("Hash error: {e}");
                    1
                }
            }
        }
        Some("persistence") => {
            let (Some(root), Some(fname), Some(mb_s)) = (args.get(1), args.get(2), args.get(3)) else {
                eprintln!("Usage: bootloom-cli persistence <usb_mount_dir> <filename> <size_mb> [--label casper-rw] [--fs ext4|xfs] [--iso /os.iso] [--passphrase P]");
                return 2;
            };
            let size_mb: u64 = mb_s.parse().unwrap_or(1024);
            let label = flag_value(args, "--label").unwrap_or("casper-rw");
            let fs = flag_value(args, "--fs").unwrap_or("ext4");
            let iso = flag_value(args, "--iso");
            let pass = flag_value(args, "--passphrase");
            let script = find_core_resources_dir()
                .map(|r| r.join("installer").join("CreatePersistentImg.sh"))
                .unwrap_or_else(|| PathBuf::from("resources/installer/CreatePersistentImg.sh"));
            match create_bootloom_persistence(
                &PathBuf::from(root),
                &script,
                fname,
                size_mb,
                label,
                fs,
                pass,
                iso,
                None,
            ) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Persistence error: {e}");
                    1
                }
            }
        }
        Some("resize") => {
            let (Some(dat), Some(delta_s)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli resize <persistence.dat> <delta_mb>");
                return 2;
            };
            let Ok(delta_mb) = delta_s.parse::<i64>() else {
                eprintln!("Invalid delta MB integer: {delta_s}");
                return 2;
            };
            let script = find_core_resources_dir()
                .map(|r| r.join("installer").join("ExtendPersistentImg.sh"))
                .unwrap_or_else(|| PathBuf::from("resources/installer/ExtendPersistentImg.sh"));
            match extend_bootloom_persistence(&script, &PathBuf::from(dat), delta_mb) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Resize error: {e}");
                    1
                }
            }
        }
        Some("vlnk") => {
            let (Some(local_img), Some(usb_dir)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli vlnk <local_image_path> <usb_mount_dir>");
                return 2;
            };
            let script = find_core_resources_dir()
                .map(|r| r.join("installer").join("VentoyVlnk.sh"))
                .unwrap_or_else(|| PathBuf::from("resources/installer/VentoyVlnk.sh"));
            match create_vlnk_shortcut(&script, &PathBuf::from(local_img), &PathBuf::from(usb_dir)) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("VLNK error: {e}");
                    1
                }
            }
        }
        Some("clone") => {
            if args.len() < 3 {
                eprintln!("Usage: bootloom-cli clone <master_usb_mount> <target_usb_mount> [more_targets...]");
                return 2;
            }
            let master = PathBuf::from(&args[1]);
            let targets: Vec<PathBuf> = args[2..].iter().map(PathBuf::from).collect();
            match clone_bootloom_usb_dirs(&master, &targets, |pct, lbl| {
                print!("\r[{pct}%] {lbl}   ");
                let _ = io::stdout().flush();
            }) {
                Ok(rep) => {
                    println!(
                        "\nCloned {} file(s) ({:.1} MB) across {} target(s)",
                        rep.files_copied,
                        rep.bytes_copied as f64 / (1024.0 * 1024.0),
                        rep.targets_ok
                    );
                    0
                }
                Err(e) => {
                    eprintln!("\nClone error: {e}");
                    1
                }
            }
        }
        Some("wtg") => {
            let (Some(dev), Some(src)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli wtg <device_id> <win_iso_or_wim> [--index 1] [--label WinToGo] [--yes]");
                return 2;
            };
            let idx: u32 = flag_value(args, "--index").and_then(|s| s.parse().ok()).unwrap_or(1);
            let lbl = flag_value(args, "--label").unwrap_or("WinToGo");
            if !confirm_yes(args, &format!("WARNING: Windows To Go will WIPE {dev}!")) {
                eprintln!("Cancelled.");
                return 1;
            }
            match deploy_windows_to_go(dev, &PathBuf::from(src), idx, lbl) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("WTG error: {e}");
                    1
                }
            }
        }
        Some("unattended") => {
            let kind = args.get(1).map(String::as_str).unwrap_or("windows");
            let params = UnattendedParams {
                username: flag_value(args, "--user").unwrap_or("").to_string(),
                password: flag_value(args, "--pass").unwrap_or("").to_string(),
                hostname: flag_value(args, "--host").unwrap_or("").to_string(),
                timezone: flag_value(args, "--tz").unwrap_or("").to_string(),
                wifi_ssid: flag_value(args, "--wifi-ssid").map(str::to_string),
                wifi_password: flag_value(args, "--wifi-pass").map(str::to_string),
                win11_bypass_tpm_ram_sb: has_flag(args, "--bypass-hw"),
                win11_bypass_nro: has_flag(args, "--bypass-nro"),
                disable_bitlocker: has_flag(args, "--no-bitlocker"),
                disable_telemetry_bloat: has_flag(args, "--debloat"),
                run_post_install_ps1: false,
            };
            let out = match kind {
                "windows" => generate_autounattend_xml(&params),
                "ubuntu" => generate_ubuntu_autoinstall(&params),
                _ => generate_kickstart_cfg(&params),
            };
            println!("{out}");
            0
        }
        Some("trueflash") => {
            let (Some(dev), Some(img)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli trueflash <device_id> <image_path> [--raw-disk] [--yes]");
                return 2;
            };
            let raw = has_flag(args, "--raw-disk");
            if raw && !confirm_yes(args, &format!("WARNING: Raw True Flash will WIPE {dev}!")) {
                eprintln!("Cancelled.");
                return 1;
            }
            match true_flash_write(dev, &PathBuf::from(img), raw) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("True Flash error: {e}");
                    1
                }
            }
        }
        Some("reclaim") => {
            let Some(dev) = args.get(1) else {
                eprintln!("Usage: bootloom-cli reclaim <device_id> [--yes]");
                return 2;
            };
            if !confirm_yes(args, &format!("Reclaim BootLoomTrueFlash scratch partition on {dev}?")) {
                eprintln!("Cancelled.");
                return 1;
            }
            match reclaim_true_flash(dev) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Reclaim error: {e}");
                    1
                }
            }
        }
        Some("vault") => {
            let (Some(dest), Some(mb_s), Some(pass)) = (args.get(1), args.get(2), args.get(3)) else {
                eprintln!("Usage: bootloom-cli vault <dest_path> <size_mb> <passphrase>");
                return 2;
            };
            let mb: u64 = mb_s.parse().unwrap_or(512);
            match create_luks_vault(&PathBuf::from(dest), mb, pass) {
                Ok(()) => {
                    println!("Created encrypted vault ({mb} MB) at {dest}");
                    0
                }
                Err(e) => {
                    eprintln!("Vault error: {e}");
                    1
                }
            }
        }
        Some("drivers") => {
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            match pack_host_drivers(&dir) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Driver pack error: {e}");
                    1
                }
            }
        }
        Some("qemu") => {
            let Some(target) = args.get(1) else {
                eprintln!("Usage: bootloom-cli qemu <usb_or_iso> [--bios] [--ram 2048]");
                return 2;
            };
            let ram: u32 = flag_value(args, "--ram").and_then(|s| s.parse().ok()).unwrap_or(2048);
            match launch_qemu_with_options(&QemuLaunchOptions {
                target: target.clone(),
                memory_mb: ram,
                use_accel: true,
                use_uefi: !has_flag(args, "--bios"),
            }) {
                Ok(_) => {
                    println!("Launched QEMU VM for {target}");
                    0
                }
                Err(e) => {
                    eprintln!("QEMU error: {e}");
                    1
                }
            }
        }
        Some("netboot") => {
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let port: u16 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(8080);
            println!("BootLoom Netboot Server listening on 0.0.0.0:{port} serving {}", dir.display());
            if let Err(e) = start_netboot_server(dir, port).await {
                eprintln!("Netboot error: {e}");
                return 1;
            }
            0
        }
        Some("diag") => {
            let dir = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            match export_diag_bundle(&dir) {
                Ok((msg, rep)) => {
                    println!("{msg}\nHost: {} | CPU: {} | RAM: {} MB", rep.hostname, rep.cpu_model, rep.ram_mb);
                    0
                }
                Err(e) => {
                    eprintln!("Diag export error: {e}");
                    1
                }
            }
        }
        Some("validate") => {
            let usb = args.get(1).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
            let efi = args.get(2).map(PathBuf::from);
            let rep = validate_uefi_boot_media(&usb, efi.as_deref());
            println!("{} (fs={}, isos={}, mok={})", rep.summary, rep.fstype, rep.iso_checked_count, rep.secure_boot_mok_present);
            for b in rep.efi_binaries {
                println!("  EFI: {b}");
            }
            for w in rep.warnings {
                println!("  WARN: {w}");
            }
            if rep.passed { 0 } else { 1 }
        }
        Some("profile") => {
            let (Some(act), Some(root_s)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli profile <export|provision> <usb_mount_dir>");
                return 2;
            };
            let root = PathBuf::from(root_s);
            if act == "export" {
                let prof = BootLoomProfile {
                    name: "BootLoom CLI Blueprint".into(),
                    version: "1.0".into(),
                    iso_ids: Vec::new(),
                    persistence_mb: None,
                    app_ids: Vec::new(),
                    live_pkgs: Vec::new(),
                    linux_pm: "auto".into(),
                    config: BootLoomConfig::load_from_drive(&root),
                };
                if let Err(e) = prof.save_yaml(&root.join("bootloom.yaml")) {
                    eprintln!("Export failed: {e}");
                    return 1;
                }
                println!("Saved blueprint to {}", root.join("bootloom.yaml").display());
                0
            } else {
                match BootLoomProfile::load_any(&root) {
                    Ok(p) => {
                        println!(
                            "Loaded blueprint '{}' ({} ISOs, {} apps). Provision ISOs via GUI or `bootloom-cli download <id>`.",
                            p.name,
                            p.iso_ids.len(),
                            p.app_ids.len() + p.live_pkgs.len()
                        );
                        0
                    }
                    Err(e) => {
                        eprintln!("Profile load error: {e}");
                        1
                    }
                }
            }
        }
        Some("rescue") => {
            let (Some(kind), Some(target), Some(secret)) = (args.get(1), args.get(2), args.get(3)) else {
                eprintln!("Usage: bootloom-cli rescue <bitlocker|winpass> <target> <key_or_user> [mount_dir]");
                return 2;
            };
            let mnt = args.get(4).map(String::as_str).unwrap_or("/mnt/bootloom-rescue");
            let res = match kind.as_str() {
                "bitlocker" => unlock_bitlocker_linux(target, secret, mnt),
                "winpass" => reset_windows_password_linux(target, secret),
                other => Err(format!("Unsupported CLI rescue action '{other}'")),
            };
            match res {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Rescue error: {e}");
                    1
                }
            }
        }
        _ => {
            print_usage();
            0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cli_parsers_and_flags() {
        assert!(matches!(parse_format_fs("fat32").unwrap(), FormatFs::Fat32));
        assert!(matches!(parse_format_fs("ExFAT").unwrap(), FormatFs::Exfat));
        assert!(parse_format_fs("btrfs").is_err());

        let args = vec![
            "format".into(),
            "/dev/sdb".into(),
            "exfat".into(),
            "--label".into(),
            "MyUSB".into(),
            "--yes".into(),
        ];
        assert!(has_flag(&args, "--yes"));
        assert!(!has_flag(&args, "--mbr"));
        assert_eq!(flag_value(&args, "--label"), Some("MyUSB"));
        assert_eq!(parse_iso_category("rescue"), Some(IsoCategory::Rescue));
        assert_eq!(parse_iso_category("unknown"), None);
    }

    #[tokio::test]
    async fn test_cli_catalog_and_unattended_output() {
        let cat_args = vec!["catalog".into(), "--category".into(), "bsd".into()];
        assert_eq!(run_cli(&cat_args).await, 0);

        let un_args = vec![
            "unattended".into(),
            "windows".into(),
            "--host".into(),
            "srv-01".into(),
            "--no-bitlocker".into(),
            "--bypass-hw".into(),
        ];
        assert_eq!(run_cli(&un_args).await, 0);
        assert_eq!(banner::logo_lines().len(), 6);
        assert!(banner::progress_bar(50, 10).contains("50%"));

        #[cfg(unix)]
        {
            let kde = build_terminal_launchers("/tmp/bootloom-cli", "KDE");
            assert_eq!(kde[0].0, "konsole");
            assert_eq!(kde[0].1, vec!["-e", "/tmp/bootloom-cli", "tui"]);
        }
    }
}
