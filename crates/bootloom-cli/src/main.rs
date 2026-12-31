mod banner;
mod tui;
mod tui_widgets;

use banner::{print_cli_banner, progress_bar, CYAN, EMERALD, MUTED, RESET};
use bootloom_core::{
    add_artifact_to_offline_vault, apply_bootloom_theme_bundle, backup_source_to_image,
    bind_netboot_listener, bind_tftp_socket, clone_bootloom_usb_dirs, compute_file_hashes,
    create_bootloom_persistence, create_luks_vault, create_vlnk_shortcut, curated_app_catalog,
    curated_catalog_effective, deploy_windows_to_go, download_catalog_iso_verified,
    export_diag_bundle, export_profile_to_usb, extend_bootloom_persistence_with_pass,
    find_core_resources_dir, find_outdated_iso_pairs, format_usb_single_partition,
    generate_autounattend_xml, generate_kickstart_cfg, generate_linux_bootstrap_targeted,
    generate_ubuntu_autoinstall, generate_windows_bootstrap_targeted, index_offline_vault,
    inspect_wim_editions, install_bootloom_bootloader, launch_qemu_with_options,
    list_disk_partitions, list_removable_drives, pack_host_drivers, provision_profile_on_usb,
    reclaim_true_flash, refresh_catalog_from_feed, reset_windows_password_linux,
    search_live_packages, serve_netboot_with_assets, serve_tftp_with_logs, true_flash_write,
    unlock_bitlocker_linux, unlock_luks_linux, validate_uefi_boot_media, verify_usb_flash,
    write_post_install_scripts_to_usb, write_unattended_to_usb, BootLoomConfig,
    BootLoomProfile, DudEntry, FormatFs, GrubThemeConfig, HomelabNodeConfig,
    InstallBootLoomOptions, IsoCategory, MenuAlias, PartitionScheme, QemuLaunchOptions,
    SelectedLivePkg, UnattendedParams,
};
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use tokio::sync::{mpsc, oneshot};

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
    println!("  {EMERALD}bootloom-cli partitions{RESET}               {MUTED}Scan disk partitions & filesystems for rescue{RESET}");
    println!("  {EMERALD}bootloom-cli catalog{RESET} [--category linux|windows|rescue|bsd] [--feed https://...]");
    println!("  {EMERALD}bootloom-cli download{RESET} <catalog_id> [dest_dir]");
    println!("  {EMERALD}bootloom-cli update-isos{RESET} <usb_mount_dir> [--apply]");
    println!("  {EMERALD}bootloom-cli install{RESET} <device_id> [--upgrade] [--mbr] [--no-secure-boot] [--yes]");
    println!("  {EMERALD}bootloom-cli format{RESET} <device_id> <fat32|exfat|ntfs|refs|udf|ext2|ext3|ext4> [--mbr|--gpt] [--label BootLoom] [--yes]");
    println!("  {EMERALD}bootloom-cli backup{RESET} <source_dev_or_file> <dest_path.vhd|img> [--raw]");
    println!("  {EMERALD}bootloom-cli verify{RESET} <usb_mount_dir> [size_mb]");
    println!("  {EMERALD}bootloom-cli hashes{RESET} <file_path>");
    println!("  {EMERALD}bootloom-cli persistence{RESET} <usb_mount_dir> <filename> <size_mb> [--label casper-rw] [--fs ext4|xfs] [--iso /os.iso] [--passphrase P]");
    println!("  {EMERALD}bootloom-cli resize{RESET} <persistence.dat> <delta_mb> [--passphrase P]");
    println!("  {EMERALD}bootloom-cli vlnk{RESET} <local_image_path> <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli clone{RESET} <master_usb_mount> <target_usb_mount> [more...]");
    println!("  {EMERALD}bootloom-cli wtg{RESET} <win_iso_or_wim> --list  |  wtg <device_id> <win_iso_or_wim> [--index 1 --label WinToGo --yes]");
    println!("  {EMERALD}bootloom-cli unattended{RESET} <windows|ubuntu|kickstart> [--user U] [--pass P] [--host H] [--tz TZ] [--wifi-ssid S] [--wifi-pass P] [--bypass-hw] [--bypass-nro] [--no-bitlocker] [--debloat] [--out-usb DIR] [--iso /os.iso]");
    println!("  {EMERALD}bootloom-cli apps{RESET} <list | search <pm> <query> | generate --apps a,b [--pm auto] [--live winget:Pkg] [--out-usb DIR]>");
    println!("  {EMERALD}bootloom-cli cloudinit{RESET} <usb_mount_dir> [--prefix node] [--index 1] [--ip CIDR] [--gw IP] [--ssh-key KEY]");
    println!("  {EMERALD}bootloom-cli config{RESET} <show|alias|blacklist|allowlist|dud|control|password> <usb_mount_dir> [...]");
    println!("  {EMERALD}bootloom-cli theme{RESET} <usb_mount_dir> [--title T] [--bg #0b0f17] [--item #94a3b8] [--accent #10b981]");
    println!("  {EMERALD}bootloom-cli trueflash{RESET} <device_id> <image_path> [--raw-disk] [--yes]");
    println!("  {EMERALD}bootloom-cli reclaim{RESET} <device_id> [--yes]");
    println!("  {EMERALD}bootloom-cli vault{RESET} <dest_path> <size_mb> <passphrase>");
    println!("  {EMERALD}bootloom-cli vault-cache{RESET} <list|add> <usb_mount_dir> [src_file]");
    println!("  {EMERALD}bootloom-cli drivers{RESET} <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli qemu{RESET} <usb_or_iso> [--bios] [--ram 2048]");
    println!("  {EMERALD}bootloom-cli validate{RESET} <usb_mount_dir> [efi_mount]");
    println!("  {EMERALD}bootloom-cli netboot{RESET} <dir> [http_port] [tftp_port|--no-tftp]");
    println!("  {EMERALD}bootloom-cli diag{RESET} <usb_mount_dir>");
    println!("  {EMERALD}bootloom-cli profile{RESET} <export|provision> <usb_mount_dir> [--apps a,b] [--pm auto]");
    println!("  {EMERALD}bootloom-cli rescue{RESET} <bitlocker|luks|winpass> <target> <key_pass_or_user> [mount_dir]");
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
        let shell_q = exe_str.replace('\'', "'\\''");
        let as_q = shell_q.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!(
            "tell application \"Terminal\" to do script \"BOOTLOOM_TUI_SPAWNED=1 '{as_q}' tui\"\ntell application \"Terminal\" to activate"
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
            let mut out = std::io::stdout().lock();
            for item in list {
                if filter.as_ref().is_some_and(|c| &item.category != c) {
                    continue;
                }
                if std::io::Write::write_fmt(
                    &mut out,
                    format_args!(
                        "{:<16} [{:?}] {} ({}) — {} GB\n",
                        item.id, item.category, item.name, item.version, item.size_hint_gb
                    ),
                )
                .is_err()
                {
                    break;
                }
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
                eprintln!("Usage: bootloom-cli resize <persistence.dat> <delta_mb> [--passphrase P]");
                return 2;
            };
            let Ok(delta_mb) = delta_s.parse::<i64>() else {
                eprintln!("Invalid delta MB integer: {delta_s}");
                return 2;
            };
            let pass = flag_value(args, "--passphrase");
            let script = find_core_resources_dir()
                .map(|r| r.join("installer").join("ExtendPersistentImg.sh"))
                .unwrap_or_else(|| PathBuf::from("resources/installer/ExtendPersistentImg.sh"));
            match extend_bootloom_persistence_with_pass(&script, &PathBuf::from(dat), delta_mb, pass) {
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
            if has_flag(args, "--list") {
                let Some(src) = args.get(1) else {
                    eprintln!("Usage: bootloom-cli wtg <win_iso_or_wim> --list");
                    return 2;
                };
                match inspect_wim_editions(&PathBuf::from(src)) {
                    Ok(eds) => {
                        for (idx, name) in eds {
                            println!("  [{idx}] {name}");
                        }
                        return 0;
                    }
                    Err(e) => {
                        eprintln!("WIM inspect error: {e}");
                        return 1;
                    }
                }
            }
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
                run_post_install_ps1: has_flag(args, "--postinstall"),
            };
            let out = match kind {
                "windows" => generate_autounattend_xml(&params),
                "ubuntu" => generate_ubuntu_autoinstall(&params),
                _ => generate_kickstart_cfg(&params),
            };
            if let Some(usb_dir) = flag_value(args, "--out-usb") {
                match write_unattended_to_usb(
                    &PathBuf::from(usb_dir),
                    kind,
                    &out,
                    flag_value(args, "--iso"),
                ) {
                    Ok(msg) => {
                        println!("{msg}");
                        return 0;
                    }
                    Err(e) => {
                        eprintln!("Failed writing unattended file: {e}");
                        return 1;
                    }
                }
            }
            println!("{out}");
            0
        }
        Some("partitions") => {
            let parts = list_disk_partitions();
            if parts.is_empty() {
                println!("No block partitions detected.");
            } else {
                for p in parts {
                    println!(
                        "{:<16} {:<8} {:<8} {}",
                        p.path,
                        if p.fstype.is_empty() { "raw" } else { &p.fstype },
                        p.size,
                        p.label
                    );
                }
            }
            0
        }
        Some("backup") => {
            let (Some(src), Some(dst)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli backup <source_dev_or_file> <dest_path.vhd|img> [--raw]");
                return 2;
            };
            let as_vhd = !has_flag(args, "--raw") && !dst.to_ascii_lowercase().ends_with(".img");
            match backup_source_to_image(&PathBuf::from(src), &PathBuf::from(dst), as_vhd, |pct| {
                print!("\r  {}   ", progress_bar(pct, 22));
                let _ = io::stdout().flush();
            }) {
                Ok(bytes) => {
                    println!("\nSaved {} backup ({:.1} MB) -> {dst}", if as_vhd { "Fixed VHD" } else { "Raw IMG" }, bytes as f64 / (1024.0 * 1024.0));
                    0
                }
                Err(e) => {
                    eprintln!("\nBackup failed: {e}");
                    1
                }
            }
        }
        Some("update-isos") => {
            let Some(usb_s) = args.get(1) else {
                eprintln!("Usage: bootloom-cli update-isos <usb_mount_dir> [--apply]");
                return 2;
            };
            let usb = PathBuf::from(usb_s);
            let mut files = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&usb) {
                for e in rd.flatten() {
                    if e.path().is_file() {
                        if let Some(n) = e.file_name().to_str() {
                            files.push(n.to_string());
                        }
                    }
                }
            }
            let updates = find_outdated_iso_pairs(&files);
            if updates.is_empty() {
                println!("All tracked ISOs on {} are up to date.", usb.display());
                return 0;
            }
            for cand in &updates {
                println!("  {} -> {} ({})", cand.local_filename, cand.latest.filename, cand.latest.version);
            }
            if has_flag(args, "--apply") {
                for cand in updates {
                    println!("Updating {} -> {}...", cand.local_filename, cand.latest.name);
                    match download_catalog_iso_verified(&cand.latest.id, &usb, None, None, |p| {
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
                            let old_p = usb.join(&cand.local_filename);
                            if cand.local_filename != cand.latest.filename && old_p.is_file() {
                                let _ = std::fs::remove_file(&old_p);
                            }
                            println!("\n{}", res.summary);
                        }
                        Err(e) => {
                            eprintln!("\nUpdate error: {e}");
                            return 1;
                        }
                    }
                }
            }
            0
        }
        Some("apps") => {
            let sub = args.get(1).map(String::as_str).unwrap_or("list");
            match sub {
                "list" => {
                    let mut out = std::io::stdout().lock();
                    for app in curated_app_catalog() {
                        if std::io::Write::write_fmt(
                            &mut out,
                            format_args!(
                                "{:<14} [{:?}] {} — {}\n",
                                app.id, app.category, app.name, app.description
                            ),
                        )
                        .is_err()
                        {
                            break;
                        }
                    }
                    0
                }
                "search" => {
                    let (Some(pm), Some(q)) = (args.get(2), args.get(3)) else {
                        eprintln!("Usage: bootloom-cli apps search <winget|pacman|apt|dnf|aur|flatpak> <query>");
                        return 2;
                    };
                    match search_live_packages(q, pm).await {
                        Ok(res) => {
                            let mut out = std::io::stdout().lock();
                            for p in res {
                                if std::io::Write::write_fmt(
                                    &mut out,
                                    format_args!("[{}] {:<32} {:<10} {}\n", p.source, p.id, p.version, p.name),
                                )
                                .is_err()
                                {
                                    break;
                                }
                            }
                            0
                        }
                        Err(e) => {
                            eprintln!("Search error: {e}");
                            1
                        }
                    }
                }
                "generate" => {
                    let app_ids: Vec<String> = flag_value(args, "--apps")
                        .unwrap_or("git,vscode")
                        .split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect();
                    let pm = flag_value(args, "--pm").unwrap_or("auto");
                    let extra = flag_value(args, "--extra").unwrap_or("");
                    let live: Vec<SelectedLivePkg> = flag_value(args, "--live")
                        .unwrap_or("")
                        .split(',')
                        .filter_map(|item| {
                            item.split_once(':').map(|(src, id)| SelectedLivePkg {
                                source: src.trim().to_string(),
                                id: id.trim().to_string(),
                            })
                        })
                        .collect();
                    let ps1 = generate_windows_bootstrap_targeted(&app_ids, &live, extra);
                    let sh = generate_linux_bootstrap_targeted(&app_ids, &live, pm, extra);
                    if let Some(usb_dir) = flag_value(args, "--out-usb") {
                        match write_post_install_scripts_to_usb(&PathBuf::from(usb_dir), &ps1, &sh) {
                            Ok(m) => {
                                println!("{m}");
                                0
                            }
                            Err(e) => {
                                eprintln!("Apps save error: {e}");
                                1
                            }
                        }
                    } else {
                        println!("--- post-install.ps1 ---\n{ps1}\n--- setup.sh ---\n{sh}");
                        0
                    }
                }
                _ => {
                    eprintln!("Usage: bootloom-cli apps <list|search|generate>");
                    2
                }
            }
        }
        Some("cloudinit") => {
            let Some(usb_s) = args.get(1) else {
                eprintln!("Usage: bootloom-cli cloudinit <usb_mount_dir> [--prefix node] [--index 1] [--ip 192.168.1.50/24] [--gw 192.168.1.1] [--ssh-key KEY]");
                return 2;
            };
            let cfg = HomelabNodeConfig {
                hostname_prefix: flag_value(args, "--prefix").unwrap_or("node").to_string(),
                node_index: flag_value(args, "--index").and_then(|s| s.parse().ok()).unwrap_or(1),
                static_ip_cidr: flag_value(args, "--ip").unwrap_or("192.168.1.50/24").to_string(),
                gateway: flag_value(args, "--gw").unwrap_or("192.168.1.1").to_string(),
                ssh_authorized_key: flag_value(args, "--ssh-key").unwrap_or("").to_string(),
            };
            let root = PathBuf::from(usb_s);
            let host = cfg.hostname();
            let seed_dir = root.join("BootLoom-CloudInit").join(&host);
            let iso_out = root.join(format!("{host}-cidata.iso"));
            match cfg.build_cidata_iso(&seed_dir, &iso_out) {
                Ok(()) => {
                    println!("Exported Cloud-Init seeds + {} -> {}", iso_out.display(), seed_dir.display());
                    0
                }
                Err(e) => {
                    eprintln!("Cloud-Init error: {e}");
                    1
                }
            }
        }
        Some("theme") => {
            let Some(usb_s) = args.get(1) else {
                eprintln!("Usage: bootloom-cli theme <usb_mount_dir> [--title T] [--bg #0b0f17] [--item #94a3b8] [--accent #10b981]");
                return 2;
            };
            let Some(res_dir) = find_core_resources_dir() else {
                eprintln!("Cannot locate BootLoom resources/ directory.");
                return 1;
            };
            let cfg = GrubThemeConfig {
                title_text: flag_value(args, "--title").unwrap_or("BootLoom Multi-Boot").to_string(),
                desktop_color: flag_value(args, "--bg").unwrap_or("#0b0f17").to_string(),
                item_color: flag_value(args, "--item").unwrap_or("#94a3b8").to_string(),
                selected_item_color: flag_value(args, "--accent").unwrap_or("#10b981").to_string(),
            };
            match apply_bootloom_theme_bundle(&res_dir, &PathBuf::from(usb_s), cfg) {
                Ok(msg) => {
                    println!("{msg}");
                    0
                }
                Err(e) => {
                    eprintln!("Theme error: {e}");
                    1
                }
            }
        }
        Some("vault-cache") => {
            let (Some(act), Some(usb_s)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli vault-cache <list|add> <usb_mount_dir> [src_file]");
                return 2;
            };
            let usb = PathBuf::from(usb_s);
            if act == "add" {
                let Some(src) = args.get(3) else {
                    eprintln!("Usage: bootloom-cli vault-cache add <usb_mount_dir> <src_file>");
                    return 2;
                };
                match add_artifact_to_offline_vault(&PathBuf::from(src), &usb) {
                    Ok(m) => {
                        println!("{m}");
                        0
                    }
                    Err(e) => {
                        eprintln!("Vault cache error: {e}");
                        1
                    }
                }
            } else {
                match index_offline_vault(&usb) {
                    Ok(items) => {
                        for i in items {
                            println!("  {} ({:.2} MB)", i.name, i.size_bytes as f64 / 1e6);
                        }
                        0
                    }
                    Err(e) => {
                        eprintln!("Vault cache list error: {e}");
                        1
                    }
                }
            }
        }
        Some("config") => {
            let (Some(act), Some(usb_s)) = (args.get(1), args.get(2)) else {
                eprintln!("Usage: bootloom-cli config <show|alias|blacklist|allowlist|dud|control|password> <usb_mount_dir> ...");
                return 2;
            };
            let root = PathBuf::from(usb_s);
            let mut cfg = BootLoomConfig::load_from_drive(&root);
            match act.as_str() {
                "show" => {
                    println!("{}", serde_json::to_string_pretty(&cfg).unwrap_or_default());
                    return 0;
                }
                "alias" => {
                    let (Some(img), Some(lbl)) = (args.get(3), args.get(4)) else {
                        eprintln!("Usage: bootloom-cli config alias <usb_mount_dir> <iso_path> <alias_label>");
                        return 2;
                    };
                    cfg.menu_alias.retain(|a| a.image != *img);
                    cfg.menu_alias.push(MenuAlias { image: img.clone(), alias: lbl.clone() });
                }
                "blacklist" => {
                    let Some(img) = args.get(3) else {
                        eprintln!("Usage: bootloom-cli config blacklist <usb_mount_dir> <iso_path>");
                        return 2;
                    };
                    if !cfg.image_blacklist.contains(img) {
                        cfg.image_blacklist.push(img.clone());
                    }
                }
                "allowlist" => {
                    let Some(img) = args.get(3) else {
                        eprintln!("Usage: bootloom-cli config allowlist <usb_mount_dir> <iso_path>");
                        return 2;
                    };
                    if !cfg.image_list.contains(img) {
                        cfg.image_list.push(img.clone());
                    }
                }
                "dud" => {
                    let (Some(img), Some(dud_p)) = (args.get(3), args.get(4)) else {
                        eprintln!("Usage: bootloom-cli config dud <usb_mount_dir> <iso_path> <dud_img>");
                        return 2;
                    };
                    cfg.dud.retain(|d| d.image != *img);
                    cfg.dud.push(DudEntry { image: img.clone(), dud: vec![dud_p.clone()] });
                }
                "password" => {
                    let bootpwd = flag_value(args, "--boot").map(str::to_string);
                    let isopwd = flag_value(args, "--iso").map(str::to_string);
                    let mut map = serde_json::Map::new();
                    if let Some(b) = bootpwd { map.insert("bootpwd".into(), serde_json::Value::String(b)); }
                    if let Some(i) = isopwd { map.insert("isopwd".into(), serde_json::Value::String(i)); }
                    cfg.password = if map.is_empty() { None } else { Some(serde_json::Value::Object(map)) };
                }
                "control" => {
                    let mut map = serde_json::Map::new();
                    if let Some(m) = flag_value(args, "--menu-mode") { map.insert("VTOY_DEFAULT_MENU_MODE".into(), m.into()); }
                    if let Some(t) = flag_value(args, "--timeout") { map.insert("VTOY_MENU_TIMEOUT".into(), t.into()); }
                    if let Some(d) = flag_value(args, "--default") { map.insert("VTOY_DEFAULT_IMAGE".into(), d.into()); }
                    if let Some(k) = flag_value(args, "--kbd") { map.insert("VTOY_DEFAULT_KBD_LAYOUT".into(), k.into()); }
                    if has_flag(args, "--bypass-hw") { map.insert("VTOY_WIN11_BYPASS_CHECK".into(), "1".into()); }
                    if has_flag(args, "--bypass-nro") { map.insert("VTOY_WIN11_BYPASS_NRO".into(), "1".into()); }
                    cfg.control = Some(serde_json::Value::Array(vec![serde_json::Value::Object(map)]));
                }
                other => {
                    eprintln!("Unknown config action '{other}'");
                    return 2;
                }
            }
            match cfg.save_to_drive(&root) {
                Ok(()) => {
                    println!("Saved ventoy.json cleanly to {}", root.display());
                    0
                }
                Err(e) => {
                    eprintln!("Config save error: {e}");
                    1
                }
            }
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
            let tftp_port: u16 = if has_flag(args, "--no-tftp") {
                0
            } else {
                args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6969)
            };
            let assets_dir = find_core_resources_dir().map(|r| r.join("installer").join("ventoy"));
            let (tx_log, mut rx_log) = mpsc::unbounded_channel::<String>();
            let listener = match bind_netboot_listener(port).await {
                Ok(l) => l,
                Err(e) => {
                    eprintln!("Netboot HTTP bind failed: {e}");
                    return 1;
                }
            };
            println!("BootLoom Netboot HTTP listening on 0.0.0.0:{port} serving {}", dir.display());
            let mut _tx_stop_t_keep = None;
            if tftp_port > 0 {
                match bind_tftp_socket(tftp_port).await {
                    Ok(sk) => {
                        let dir2 = dir.clone();
                        let krn = assets_dir.as_ref().map(|d| d.join("ipxe.krn")).filter(|p| p.is_file());
                        let tx2 = tx_log.clone();
                        let (tx_stop_t, rx_stop_t) = oneshot::channel();
                        _tx_stop_t_keep = Some(tx_stop_t);
                        println!("BootLoom TFTP listening on UDP :{tftp_port}");
                        tokio::spawn(async move {
                            serve_tftp_with_logs(sk, dir2, port, krn, Some(tx2), rx_stop_t).await;
                        });
                    }
                    Err(e) => {
                        eprintln!("Warning: TFTP UDP :{tftp_port} bind failed ({e}); running HTTP-only (use --no-tftp to silence).");
                    }
                }
            }
            let (_tx_stop_h, rx_stop_h) = oneshot::channel();
            tokio::spawn(async move {
                serve_netboot_with_assets(listener, dir, port, assets_dir, Some(tx_log), rx_stop_h).await;
            });
            while let Some(line) = rx_log.recv().await {
                println!("{line}");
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
                eprintln!("Usage: bootloom-cli profile <export|provision> <usb_mount_dir> [--apps a,b] [--pm auto]");
                return 2;
            };
            let root = PathBuf::from(root_s);
            if act == "export" {
                let app_ids = flag_value(args, "--apps")
                    .unwrap_or("")
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                let prof = BootLoomProfile {
                    name: "BootLoom CLI Blueprint".into(),
                    version: "1.0".into(),
                    iso_ids: Vec::new(),
                    persistence_mb: None,
                    app_ids,
                    live_pkgs: Vec::new(),
                    linux_pm: flag_value(args, "--pm").unwrap_or("auto").to_string(),
                    config: BootLoomConfig::load_from_drive(&root),
                };
                match export_profile_to_usb(&root, prof) {
                    Ok(msg) => {
                        println!("{msg}");
                        0
                    }
                    Err(e) => {
                        eprintln!("Export failed: {e}");
                        1
                    }
                }
            } else {
                match provision_profile_on_usb(
                    &root,
                    |pct, lbl| println!("[{pct}%] {lbl}"),
                    |p| {
                        let pct = (p.downloaded_bytes * 100)
                            .checked_div(p.total_bytes)
                            .unwrap_or(0)
                            .min(100) as u8;
                        print!("\r  {} ({:.1} MB/s)   ", progress_bar(pct, 22), p.speed_mbps);
                        let _ = io::stdout().flush();
                    },
                )
                .await
                {
                    Ok((_prof, summary)) => {
                        println!("\n{summary}");
                        0
                    }
                    Err(e) => {
                        eprintln!("\nProfile provision error: {e}");
                        1
                    }
                }
            }
        }
        Some("rescue") => {
            let (Some(kind), Some(target), Some(secret)) = (args.get(1), args.get(2), args.get(3)) else {
                eprintln!("Usage: bootloom-cli rescue <bitlocker|luks|winpass> <target> <key_pass_or_user> [mount_dir]");
                return 2;
            };
            let mnt = args.get(4).map(String::as_str).unwrap_or("/mnt/bootloom-rescue");
            let res = match kind.as_str() {
                "bitlocker" => unlock_bitlocker_linux(target, secret, mnt),
                "luks" => unlock_luks_linux(target, "bootloom_rescue", mnt, secret),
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
        Some("help" | "-h" | "--help") => {
            print_usage();
            0
        }
        Some(unknown) => {
            eprintln!("Unknown command: '{unknown}'\n");
            print_usage();
            2
        }
        None => {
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
        assert_eq!(run_cli(&["apps".into(), "list".into()]).await, 0);
        assert_eq!(run_cli(&["partitions".into()]).await, 0);

        let dir = std::env::temp_dir().join(format!("bootloom_cli_p11_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let d_str = dir.to_string_lossy().into_owned();
        assert_eq!(
            run_cli(&["config".into(), "alias".into(), d_str.clone(), "/test.iso".into(), "Test OS".into()]).await,
            0
        );
        assert_eq!(run_cli(&["config".into(), "show".into(), d_str.clone()]).await, 0);
        assert_eq!(run_cli(&["cloudinit".into(), d_str.clone(), "--prefix".into(), "lab".into()]).await, 0);
        assert!(dir.join("lab-01-cidata.iso").is_file());
        assert_eq!(run_cli(&["update-isos".into(), d_str]).await, 0);
        let _ = std::fs::remove_dir_all(&dir);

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
