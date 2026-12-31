use bootloom_core::{
    clone_bootloom_usb_dirs, collect_live_host_diag, compute_file_hashes,
    create_bootloom_persistence, create_luks_vault, create_vlnk_shortcut,
    curated_catalog_effective, deploy_windows_to_go, download_catalog_iso_verified,
    export_diag_bundle, extend_bootloom_persistence, find_core_resources_dir,
    format_usb_single_partition, generate_autounattend_xml, generate_kickstart_cfg,
    generate_ubuntu_autoinstall, install_bootloom_bootloader, launch_qemu_with_options,
    list_removable_drives, pack_host_drivers, reclaim_true_flash, refresh_catalog_from_feed,
    reset_windows_password_linux, start_netboot_server, true_flash_write, unlock_bitlocker_linux,
    validate_uefi_boot_media, verify_usb_flash, BootLoomConfig, BootLoomProfile, DriveInfo,
    FormatFs, InstallBootLoomOptions, IsoCategory, IsoEntry, PartitionScheme, QemuLaunchOptions,
    UnattendedParams,
};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind},
    execute,
    terminal::{self, ClearType},
};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::Duration;

struct TuiGuard;

impl TuiGuard {
    fn enter() -> io::Result<Self> {
        terminal::enable_raw_mode()?;
        let mut out = io::stdout();
        execute!(out, terminal::EnterAlternateScreen, cursor::Hide)?;
        Ok(Self)
    }
}

impl Drop for TuiGuard {
    fn drop(&mut self) {
        let mut out = io::stdout();
        let _ = execute!(out, cursor::Show, terminal::LeaveAlternateScreen);
        let _ = terminal::disable_raw_mode();
    }
}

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

async fn run_tui() {
    let _guard = match TuiGuard::enter() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Failed to initialize terminal TUI: {e}");
            return;
        }
    };

    let mut tab = 0usize; // 0: Drives, 1: Catalog, 2: Tools, 3: Netboot, 4: Config
    let mut selected_iso_idx = 0usize;
    let mut selected_drive_idx = 0usize;
    let mut drives: Vec<DriveInfo> = list_removable_drives().unwrap_or_default();
    let catalog: Vec<IsoEntry> = curated_catalog_effective();
    let host_diag = collect_live_host_diag();
    let mut status = String::from(
        "Ready — [1-5 / Tab / ← →] views  [↑ ↓ / j k] select  [r] refresh  [Enter] action  [q] quit",
    );

    loop {
        let mut out = io::stdout();
        let _ = execute!(
            out,
            cursor::MoveTo(0, 0),
            terminal::Clear(ClearType::All)
        );

        let sel_drive = drives.get(selected_drive_idx);
        let sel_mount = sel_drive.and_then(|d| d.mountpoints.first()).cloned();

        let _ = write!(
            out,
            "\x1b[1;36mBootLoom Cross-Platform TUI\x1b[0m  |  [1] Drives ({})  [2] Catalog ({})  [3] USB Tools  [4] Netboot  [5] Config/Diag\r\n",
            drives.len(),
            catalog.len()
        );
        let _ = write!(
            out,
            "Active Target: {}\r\n\r\n",
            sel_drive
                .map(|d| format!(
                    "{} ({} • {:.1} GB • {})",
                    d.model,
                    d.id,
                    d.size_bytes as f64 / 1e9,
                    sel_mount.as_deref().unwrap_or("unmounted")
                ))
                .unwrap_or_else(|| "None selected".to_string())
        );

        match tab {
            0 => {
                let _ = write!(out, "\x1b[1mConnected Removable USB Drives\x1b[0m  ([Enter] = Install/Upgrade BootLoom, [r] = Refresh)\r\n");
                if drives.is_empty() {
                    let _ = write!(out, "  (No removable USB drives detected. Plug one in and press 'r'.)\r\n");
                } else {
                    for (i, d) in drives.iter().enumerate() {
                        let mark = if i == selected_drive_idx { ">" } else { " " };
                        let mnt = d.mountpoints.first().map(String::as_str).unwrap_or("unmounted");
                        let ver = if d.bootloom_installed {
                            format!(" [BootLoom {}]", d.bootloom_version.as_deref().unwrap_or("installed"))
                        } else {
                            String::new()
                        };
                        let _ = write!(
                            out,
                            "  {mark} {} — {} ({:.1} GB) [{}]{ver}\r\n",
                            d.id,
                            d.model,
                            d.size_bytes as f64 / 1e9,
                            mnt
                        );
                    }
                }
            }
            1 => {
                let _ = write!(out, "\x1b[1mISO Catalog\x1b[0m  ([Enter] = Download + SHA-256/GPG verify to selected USB/temp)\r\n");
                let start = selected_iso_idx.saturating_sub(8);
                let end = (start + 16).min(catalog.len());
                for (i, iso) in catalog.iter().enumerate().skip(start).take(end - start) {
                    let prefix = if i == selected_iso_idx { "\x1b[1;32m>\x1b[0m" } else { " " };
                    let _ = write!(
                        out,
                        "  {prefix} [{:?}] {} {} (~{} GB)\r\n",
                        iso.category, iso.name, iso.version, iso.size_hint_gb
                    );
                }
            }
            2 => {
                let _ = write!(out, "\x1b[1mUSB Validation, Verification & Drivers\x1b[0m\r\n");
                let _ = write!(out, "  [v] Validate UEFI boot media, MOK & ISO headers on selected USB\r\n");
                let _ = write!(out, "  [f] Run 64 MB non-destructive fake-flash speed/integrity verify\r\n");
                let _ = write!(out, "  [d] Pack host Wi-Fi/network firmware to BootLoom-Drivers\r\n");
                let _ = write!(out, "  [x] Deploy bootloom-diag.iso + hardware report kit to USB\r\n");
            }
            3 => {
                let dir = sel_mount.as_deref().unwrap_or(".");
                let _ = write!(out, "\x1b[1mLAN HTTP + iPXE Netboot Server\x1b[0m\r\n");
                let _ = write!(out, "  Serve Directory: {dir}\r\n");
                let _ = write!(out, "  Port: 8080 (HTTP Range 206 enabled)\r\n");
                let _ = write!(out, "  Press [Enter] to start blocking LAN server (Ctrl+C to stop).\r\n");
            }
            _ => {
                let _ = write!(out, "\x1b[1mHost Diagnostics & USB Config Summary\x1b[0m\r\n");
                let _ = write!(
                    out,
                    "  Host: {} | CPU: {} | RAM: {} MB\r\n",
                    host_diag.hostname, host_diag.cpu_model, host_diag.ram_mb
                );
                if let Some(ref m) = sel_mount {
                    let cfg = BootLoomConfig::load_from_drive(&PathBuf::from(m));
                    let _ = write!(
                        out,
                        "  ventoy.json on {m}: {} alias(es), {} persistence entry(s), {} autoinstall(s)\r\n",
                        cfg.menu_alias.len(),
                        cfg.persistence.len(),
                        cfg.auto_install.len()
                    );
                } else {
                    let _ = write!(out, "  Select a mounted USB drive to inspect ventoy.json.\r\n");
                }
            }
        }

        let _ = write!(out, "\r\n\x1b[33mStatus:\x1b[0m {status}\r\n");
        let _ = out.flush();

        if !event::poll(Duration::from_millis(250)).unwrap_or(false) {
            continue;
        }
        let Ok(Event::Key(ke)) = event::read() else {
            continue;
        };
        if ke.kind != KeyEventKind::Press {
            continue;
        }

        match ke.code {
            KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => break,
            KeyCode::Tab | KeyCode::Right => tab = (tab + 1) % 5,
            KeyCode::Left | KeyCode::BackTab => tab = tab.checked_sub(1).unwrap_or(4),
            KeyCode::Char('1') => tab = 0,
            KeyCode::Char('2') => tab = 1,
            KeyCode::Char('3') => tab = 2,
            KeyCode::Char('4') => tab = 3,
            KeyCode::Char('5') => tab = 4,
            KeyCode::Char('r') | KeyCode::Char('R') => {
                drives = list_removable_drives().unwrap_or_default();
                if selected_drive_idx >= drives.len() {
                    selected_drive_idx = 0;
                }
                status = format!("Refreshed: {} removable USB drive(s).", drives.len());
            }
            KeyCode::Down | KeyCode::Char('j') => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = (selected_drive_idx + 1) % drives.len();
                } else if tab == 1 && !catalog.is_empty() {
                    selected_iso_idx = (selected_iso_idx + 1) % catalog.len();
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = selected_drive_idx.checked_sub(1).unwrap_or(drives.len() - 1);
                } else if tab == 1 && !catalog.is_empty() {
                    selected_iso_idx = selected_iso_idx.checked_sub(1).unwrap_or(catalog.len() - 1);
                }
            }
            KeyCode::Char('v') if tab == 2 => {
                if let Some(m) = sel_mount {
                    let rep = validate_uefi_boot_media(&PathBuf::from(&m), None);
                    status = rep.summary;
                } else {
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char('f') if tab == 2 => {
                if let Some(m) = sel_mount {
                    let _ = write!(out, "\r\nRunning 64 MB fake-flash test...\r\n");
                    let _ = out.flush();
                    match verify_usb_flash(&PathBuf::from(&m), 64, |_| {}) {
                        Ok(rep) => status = rep.summary,
                        Err(e) => status = format!("Verify error: {e}"),
                    }
                } else {
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char('d') if tab == 2 => {
                if let Some(m) = sel_mount {
                    match pack_host_drivers(&PathBuf::from(&m)) {
                        Ok(msg) => status = msg,
                        Err(e) => status = format!("Driver pack error: {e}"),
                    }
                } else {
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char('x') if tab == 2 => {
                if let Some(m) = sel_mount {
                    match export_diag_bundle(&PathBuf::from(&m)) {
                        Ok((msg, _)) => status = msg,
                        Err(e) => status = format!("Diag export error: {e}"),
                    }
                } else {
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Enter => {
                if tab == 0 {
                    if let Some(drv) = sel_drive {
                        let Some(res_dir) = find_core_resources_dir() else {
                            status = "Cannot locate BootLoom resources/ directory.".to_string();
                            continue;
                        };
                        let upgrade = drv.bootloom_installed;
                        let _ = write!(
                            out,
                            "\r\n{} BootLoom on {}...\r\n",
                            if upgrade { "Upgrading" } else { "Installing" },
                            drv.id
                        );
                        let _ = out.flush();
                        match install_bootloom_bootloader(
                            InstallBootLoomOptions {
                                device_id: drv.id.clone(),
                                non_destructive: upgrade,
                                use_gpt: true,
                                secure_boot: true,
                                resources_dir: res_dir,
                            },
                            |_, _| {},
                        )
                        .await
                        {
                            Ok(msg) => {
                                drives = list_removable_drives().unwrap_or_default();
                                status = msg;
                            }
                            Err(e) => status = format!("Install error: {e}"),
                        }
                    }
                } else if tab == 1 {
                    let entry = &catalog[selected_iso_idx];
                    let base = sel_mount
                        .map(PathBuf::from)
                        .unwrap_or_else(|| std::env::temp_dir().join("BootLoom-ISOs"));
                    let _ = execute!(out, cursor::MoveTo(0, 22));
                    let _ = writeln!(out, "\r\nDownloading {} to {}...", entry.name, base.display());
                    let _ = out.flush();
                    match download_catalog_iso_verified(&entry.id, &base, None, None, |p| {
                        let pct = (p.downloaded_bytes * 100)
                            .checked_div(p.total_bytes)
                            .unwrap_or(0)
                            .min(100);
                        print!("\r  {}% ({:.1} MB/s)   ", pct, p.speed_mbps);
                        let _ = io::stdout().flush();
                    })
                    .await
                    {
                        Ok(res) => status = res.summary,
                        Err(e) => status = format!("Download failed: {e}"),
                    }
                } else if tab == 3 {
                    let dir = sel_mount
                        .map(PathBuf::from)
                        .unwrap_or_else(|| PathBuf::from("."));
                    drop(_guard);
                    println!("Serving Netboot HTTP on 0.0.0.0:8080 from {}...", dir.display());
                    let _ = start_netboot_server(dir, 8080).await;
                    return;
                }
            }
            _ => {}
        }
    }
}

fn print_usage() {
    println!("BootLoom CLI & Cross-Platform TUI");
    println!("Usage:");
    println!("  bootloom-cli tui");
    println!("  bootloom-cli drives");
    println!("  bootloom-cli catalog [--category linux|windows|rescue|bsd] [--feed https://...]");
    println!("  bootloom-cli download <catalog_id> [dest_dir]");
    println!("  bootloom-cli install <device_id> [--upgrade] [--mbr] [--no-secure-boot] [--yes]");
    println!("  bootloom-cli format <device_id> <fat32|exfat|ntfs|refs|udf|ext2|ext3|ext4> [--mbr|--gpt] [--label BootLoom] [--yes]");
    println!("  bootloom-cli verify <usb_mount_dir> [size_mb]");
    println!("  bootloom-cli hashes <file_path>");
    println!("  bootloom-cli persistence <usb_mount_dir> <filename> <size_mb> [--label casper-rw] [--fs ext4|xfs] [--iso /os.iso] [--passphrase P]");
    println!("  bootloom-cli resize <persistence.dat> <delta_mb>");
    println!("  bootloom-cli vlnk <local_image_path> <usb_mount_dir>");
    println!("  bootloom-cli clone <master_usb_mount> <target_usb_mount> [more...]");
    println!("  bootloom-cli wtg <device_id> <win_iso_or_wim> [--index 1] [--label WinToGo] [--yes]");
    println!("  bootloom-cli unattended <windows|ubuntu|kickstart> [--user U] [--pass P] [--host H] [--tz TZ] [--wifi-ssid S] [--wifi-pass P] [--bypass-hw] [--bypass-nro] [--no-bitlocker] [--debloat]");
    println!("  bootloom-cli trueflash <device_id> <image_path> [--raw-disk] [--yes]");
    println!("  bootloom-cli reclaim <device_id> [--yes]");
    println!("  bootloom-cli vault <dest_path> <size_mb> <passphrase>");
    println!("  bootloom-cli drivers <usb_mount_dir>");
    println!("  bootloom-cli qemu <usb_or_iso> [--bios] [--ram 2048]");
    println!("  bootloom-cli validate <usb_mount_dir> [efi_mount]");
    println!("  bootloom-cli netboot <dir> [port]");
    println!("  bootloom-cli diag <usb_mount_dir>");
    println!("  bootloom-cli profile <export|provision> <usb_mount_dir>");
    println!("  bootloom-cli rescue <bitlocker|winpass> <target> <key_or_user> [mount_dir]");
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = run_cli(&args).await;
    if code != 0 {
        std::process::exit(code);
    }
}

async fn run_cli(args: &[String]) -> i32 {
    match args.first().map(String::as_str) {
        Some("tui") => {
            run_tui().await;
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
                    .min(100);
                print!("\r  {}% ({:.1} MB/s)   ", pct, p.speed_mbps);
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
            match verify_usb_flash(&dir, mb, |p| {
                print!("\r[{}%] {}   ", p.pct, p.phase);
                let _ = io::stdout().flush();
            }) {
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
    }
}
