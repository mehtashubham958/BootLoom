use crate::banner::{
    compact_header_badge, logo_lines, progress_bar, truncate_col, AMBER, BOLD, CYAN, EMERALD,
    MUTED, RED, RESET,
};
use crate::tui_widgets::{
    box_bottom, box_row, box_top, category_badge, WizardField, WizardKind, WizardState,
};
use bootloom_core::{
    add_artifact_to_offline_vault, apply_bootloom_theme_bundle, backup_source_to_image,
    bind_netboot_listener, bind_tftp_socket, clone_bootloom_usb_dirs, collect_live_host_diag,
    compute_file_hashes, create_bootloom_persistence_with_progress, create_luks_vault_with_progress,
    create_vlnk_shortcut, curated_app_catalog, curated_catalog_effective, deploy_windows_to_go,
    download_catalog_iso_verified, export_diag_bundle, export_profile_to_usb,
    extend_bootloom_persistence_with_pass, find_core_resources_dir, find_outdated_iso_pairs,
    format_usb_single_partition, generate_autounattend_xml, generate_kickstart_cfg,
    generate_linux_bootstrap_targeted, generate_ubuntu_autoinstall,
    generate_windows_bootstrap_targeted, index_offline_vault, inspect_wim_editions,
    install_bootloom_bootloader, launch_qemu_with_options, list_disk_partitions,
    list_removable_drives, pack_host_drivers, provision_profile_on_usb, query_mount_fstype,
    reclaim_true_flash, refresh_catalog_from_feed, reset_windows_password_linux,
    search_live_packages, serve_netboot_with_assets, serve_tftp_with_logs, true_flash_write,
    unlock_bitlocker_linux, unlock_luks_linux, validate_uefi_boot_media, verify_usb_flash,
    write_post_install_scripts_to_usb, write_unattended_to_usb, AppCatalogEntry, BootLoomConfig,
    BootLoomProfile, DriveInfo, DudEntry, FormatFs, GrubThemeConfig, HomelabNodeConfig,
    InstallBootLoomOptions, IsoCategory, IsoEntry, IsoUpdateCandidate, LivePackageResult,
    MenuAlias, PartitionScheme, QemuLaunchOptions, SelectedLivePkg, UnattendedParams,
};
use crossterm::{
    cursor,
    event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
    execute,
    terminal::{self, ClearType},
};
use std::collections::HashSet;
use std::io::{self, IsTerminal, Write};
use std::path::PathBuf;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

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

enum BgMsg {
    Progress(u8, String),
    CatalogUpdated(Vec<IsoEntry>, String),
    LivePkgsFound(Vec<LivePackageResult>, String),
    TextResult(String, String),
    Finished { ok: bool, msg: String, refresh_drives: bool },
}

enum ModalState {
    None,
    Wizard(WizardState),
    ConfirmInstall { device_id: String, upgrade: bool },
    ConfirmFormat { device_id: String, fs: FormatFs, scheme: PartitionScheme, label: String },
    ConfirmTrueFlash { device_id: String, image_path: String, raw_full_disk: bool },
    ConfirmReclaim { device_id: String },
    ConfirmWtg { device_id: String, image_path: String, index: u32, label: String },
    ConfirmUpdateIsos { usb_root: String, updates: Vec<IsoUpdateCandidate> },
    TextPreview { title: String, lines: Vec<String>, scroll: usize },
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum CatFilter {
    All,
    Linux,
    Windows,
    Rescue,
    Bsd,
}

impl CatFilter {
    fn next(self) -> Self {
        match self {
            Self::All => Self::Linux,
            Self::Linux => Self::Windows,
            Self::Windows => Self::Rescue,
            Self::Rescue => Self::Bsd,
            Self::Bsd => Self::All,
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Linux => "Linux",
            Self::Windows => "Windows",
            Self::Rescue => "Rescue",
            Self::Bsd => "BSD",
        }
    }
    fn matches(self, cat: &IsoCategory) -> bool {
        match self {
            Self::All => true,
            Self::Linux => matches!(cat, IsoCategory::Linux),
            Self::Windows => matches!(cat, IsoCategory::Windows),
            Self::Rescue => matches!(cat, IsoCategory::Rescue),
            Self::Bsd => matches!(cat, IsoCategory::Bsd),
        }
    }
}

const TOOL_MENU: [&str; 12] = [
    "Validate UEFI Boot Media, ESP, MOK & ISO Headers",
    "Fake-Flash & Bad-Blocks Integrity Verification",
    "Format USB Drive (GPT/MBR + FAT32/exFAT/NTFS/ext4/UDF/ReFS)",
    "Backup USB / Partition to Fixed VHD or Raw IMG",
    "Compute Checksums (MD5, SHA-1, SHA-256 & SHA-512)",
    "True Flash Raw Image Write (Tail Scratch Partition / Full Disk)",
    "Reclaim True Flash Scratch Partition",
    "Create Virtual Link (.vlnk) Shortcut from PC ISO to USB",
    "Deploy Windows To Go (Inspect Editions + DISM Apply)",
    "Pack Host Wi-Fi / Network Firmware -> BootLoom-Drivers",
    "Deploy Hardware Diagnostics Kit (bootloom-diag)",
    "Clone Master USB (ISOs + ventoy/ + Persistence) to Mounted USBs",
];

const CONFIG_MENU: [&str; 9] = [
    "Create Persistence Overlay (.dat) [Standard / LUKS2 Encrypted]",
    "Resize Existing Persistence (.dat) [Grow / Shrink]",
    "Unattended OS Answer File Wizard (Win11 Bypass / Ubuntu / Kickstart)",
    "Edit ventoy.json Menu, Passwords, Blacklist, Allowlist & DUD",
    "Inspect Live ventoy.json on Selected USB",
    "Custom GRUB2 Theme & Boot Splash Export",
    "Cloud-Init Homelab Node Provisioner (Seeds + cidata.iso)",
    "Export USB Blueprint (bootloom.yaml + bootloom-profile.json)",
    "Auto-Provision USB from Blueprint (Downloads ISOs + Restores Apps)",
];

const PM_CYCLE: [&str; 5] = ["auto", "pacman", "apt", "dnf", "flatpak"];

fn parse_fs_choice(s: &str) -> FormatFs {
    match s.to_ascii_lowercase().as_str() {
        "fat32" => FormatFs::Fat32,
        "ntfs" => FormatFs::Ntfs,
        "refs" => FormatFs::Refs,
        "udf" => FormatFs::Udf,
        "ext2" => FormatFs::Ext2,
        "ext3" => FormatFs::Ext3,
        "ext4" => FormatFs::Ext4,
        _ => FormatFs::Exfat,
    }
}

fn list_usb_boot_images(usb_mount: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(usb_mount) {
        for e in rd.flatten() {
            if e.path().is_file() {
                if let Some(name) = e.file_name().to_str() {
                    let low = name.to_ascii_lowercase();
                    if low.ends_with(".iso")
                        || low.ends_with(".img")
                        || low.ends_with(".wim")
                        || low.ends_with(".vhd")
                        || low.ends_with(".vhdx")
                    {
                        out.push(format!("/{name}"));
                    }
                }
            }
        }
    }
    out.sort();
    out
}

pub async fn run_tui() {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return;
    }
    let _guard = match TuiGuard::enter() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Failed to initialize terminal TUI: {e}");
            return;
        }
    };

    let mut tab = 0usize; // 0:Drives 1:Catalog 2:Apps/Vault 3:Tools 4:Config/Persist 5:Netboot
    let mut selected_drive_idx = 0usize;
    let mut selected_iso_idx = 0usize;
    let mut selected_app_idx = 0usize;
    let mut selected_tool_idx = 0usize;
    let mut selected_cfg_idx = 0usize;

    let mut cat_filter = CatFilter::All;
    let mut search_mode = false;
    let mut search_query = String::new();

    let mut drives: Vec<DriveInfo> = list_removable_drives().unwrap_or_default();
    let mut catalog: Vec<IsoEntry> = curated_catalog_effective();
    let app_catalog: Vec<AppCatalogEntry> = curated_app_catalog();
    let mut selected_app_ids: HashSet<String> = HashSet::new();
    let mut live_search_results: Vec<LivePackageResult> = Vec::new();
    let mut showing_live_apps = false;
    let mut selected_live_pkgs: Vec<SelectedLivePkg> = Vec::new();
    let mut pm_idx = 0usize;
    let host_diag = collect_live_host_diag();

    let mut netboot_dir_override: Option<String> = None;
    let mut cached_fstype: (String, String) = (String::new(), "unmounted".to_string());
    let mut status = String::from(
        "Ready — [1-6/Tab] views  [↑↓] select  [Enter] run guided action  [h] Host/MOK  [q] quit",
    );
    let mut status_ok = true;
    let mut active_task: Option<(u8, String)> = None;
    let mut modal = ModalState::None;

    let (bg_tx, mut bg_rx) = mpsc::unbounded_channel::<BgMsg>();
    let (net_log_tx, mut net_log_rx) = mpsc::unbounded_channel::<String>();
    let mut netboot_logs: Vec<String> = Vec::new();
    let mut netboot_stops: Option<(oneshot::Sender<()>, oneshot::Sender<()>)> = None;

    let mut out = io::stdout();
    let _ = execute!(out, terminal::Clear(ClearType::All));

    loop {
        while let Ok(msg) = bg_rx.try_recv() {
            match msg {
                BgMsg::Progress(pct, label) => {
                    active_task = Some((pct, label.clone()));
                    status = label;
                    status_ok = true;
                }
                BgMsg::CatalogUpdated(next, msg) => {
                    active_task = None;
                    catalog = next;
                    selected_iso_idx = 0;
                    status_ok = true;
                    status = msg;
                }
                BgMsg::LivePkgsFound(items, msg) => {
                    active_task = None;
                    live_search_results = items;
                    showing_live_apps = true;
                    selected_app_idx = 0;
                    status_ok = true;
                    status = msg;
                }
                BgMsg::TextResult(title, body) => {
                    active_task = None;
                    status_ok = true;
                    modal = ModalState::TextPreview {
                        title,
                        lines: body.lines().map(str::to_string).collect(),
                        scroll: 0,
                    };
                }
                BgMsg::Finished { ok, msg, refresh_drives } => {
                    active_task = None;
                    status_ok = ok;
                    status = msg;
                    if refresh_drives {
                        drives = list_removable_drives().unwrap_or_default();
                        cached_fstype.0.clear();
                        if selected_drive_idx >= drives.len() {
                            selected_drive_idx = 0;
                        }
                    }
                }
            }
        }
        while let Ok(line) = net_log_rx.try_recv() {
            if netboot_logs.len() >= 120 {
                netboot_logs.remove(0);
            }
            netboot_logs.push(line);
        }

        let (cols_u, rows_u) = terminal::size().unwrap_or((104, 32));
        let w = (cols_u as usize).clamp(76, 120);
        let h = rows_u as usize;

        let sel_drive = drives.get(selected_drive_idx).cloned();
        let sel_mount = sel_drive.as_ref().and_then(|d| d.mountpoints.first()).cloned();

        let filtered_catalog: Vec<(usize, &IsoEntry)> = catalog
            .iter()
            .enumerate()
            .filter(|(_, e)| cat_filter.matches(&e.category))
            .filter(|(_, e)| {
                let q = search_query.trim().to_ascii_lowercase();
                if q.is_empty() {
                    true
                } else {
                    e.name.to_ascii_lowercase().contains(&q)
                        || e.id.to_ascii_lowercase().contains(&q)
                        || e.version.to_ascii_lowercase().contains(&q)
                }
            })
            .collect();
        if selected_iso_idx >= filtered_catalog.len() && !filtered_catalog.is_empty() {
            selected_iso_idx = filtered_catalog.len() - 1;
        }

        let mut frame = String::with_capacity(4096);
        frame.push_str("\x1b[H");
        let show_full_logo = h >= 22;
        if show_full_logo {
            for l in logo_lines() {
                frame.push_str("  ");
                frame.push_str(&l);
                frame.push_str("\x1b[K\r\n");
            }
        } else {
            frame.push_str("  ");
            frame.push_str(&compact_header_badge());
            frame.push_str("\x1b[K\r\n");
        }
        frame.push_str("  ");

        let tabs = [
            "1:Drives",
            "2:Catalog",
            "3:Apps/Vault",
            "4:DiskTools",
            "5:Persist/Cfg",
            "6:Netboot",
        ];
        for (i, label) in tabs.iter().enumerate() {
            if i == tab {
                frame.push_str(&format!("\x1b[48;2;16;185;129m\x1b[38;2;9;13;22m{BOLD} {label} {RESET} "));
            } else {
                frame.push_str(&format!("{MUTED}[{label}]{RESET} "));
            }
        }
        frame.push_str(&format!("{MUTED} [h:Help/MOK]{RESET}\x1b[K\r\n"));

        let host_mini = format!("{} ({} GB)", host_diag.hostname, (host_diag.ram_mb / 1024).max(1));
        let target_line = sel_drive
            .as_ref()
            .map(|d| {
                let fs_tag = match sel_mount.as_deref() {
                    Some(m) => {
                        if cached_fstype.0 != m {
                            let fs = query_mount_fstype(&PathBuf::from(m))
                                .unwrap_or_else(|| "unknown".to_string());
                            cached_fstype = (m.to_string(), fs);
                        }
                        cached_fstype.1.clone()
                    }
                    None => "unmounted".to_string(),
                };
                let bl_badge = if d.bootloom_installed {
                    format!(
                        "{EMERALD}BootLoom {}{RESET}",
                        d.bootloom_version.as_deref().unwrap_or("OK")
                    )
                } else {
                    format!("{AMBER}No BootLoom{RESET}")
                };
                format!(
                    "{BOLD}{CYAN}Target:{RESET} {} ({}) • {:.1} GB • {fs_tag} • {bl_badge}  {MUTED}| Host: {host_mini}{RESET}",
                    truncate_col(&d.model, 22),
                    d.id,
                    d.size_bytes as f64 / 1e9
                )
            })
            .unwrap_or_else(|| format!("{AMBER}Target: No USB detected ([r] rescan){RESET}  {MUTED}| Host: {host_mini}{RESET}"));
        frame.push_str(&format!("  {target_line}\x1b[K\r\n"));

        let header_rows = if show_full_logo { 8 } else { 3 };
        let body_budget = h.saturating_sub(header_rows + 3).clamp(7, 22);

        match &modal {
            ModalState::Wizard(wiz) => wiz.render(&mut frame, w),
            ModalState::ConfirmInstall { device_id, upgrade } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm BootLoom Action", w - 4)));
                let kind = if *upgrade {
                    format!("{EMERALD}Non-destructive UPGRADE{RESET} on {BOLD}{device_id}{RESET} (ISOs preserved)")
                } else {
                    format!("{RED}{BOLD}FRESH INSTALL WILL WIPE{RESET} {BOLD}{device_id}{RESET} (ESP + exFAT)")
                };
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&kind, 56, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row("Press [y] to proceed or [n / Esc] to cancel.", 44, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmFormat { device_id, fs, scheme, label } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm USB Wipe & Format", w - 4)));
                let warn = format!("{RED}{BOLD}PERMANENT DATA LOSS:{RESET} Format {device_id} as {scheme:?} {fs:?} ('{label}')");
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&warn, 58, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row("Press [y] to wipe & format or [n / Esc] to cancel.", 50, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmTrueFlash { device_id, image_path, raw_full_disk } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm True Flash Write", w - 4)));
                let msg = format!(
                    "{AMBER}Target:{RESET} {device_id}  Mode: {}  Img: {}",
                    if *raw_full_disk { "FULL DISK WIPE" } else { "Tail Scratch Partition" },
                    truncate_col(image_path, 32)
                );
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&msg, 60, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row("Press [y] to write or [n / Esc] to cancel.", 42, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmReclaim { device_id } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm Scratch Reclaim", w - 4)));
                let msg = format!("Remove BootLoomTrueFlash partition on {BOLD}{device_id}{RESET}?");
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&msg, 46, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row("Press [y] to reclaim or [n / Esc] to cancel.", 44, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmWtg { device_id, image_path, index, label } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm Windows To Go Deploy", w - 4)));
                let msg = format!(
                    "{RED}WIPES {device_id}{RESET} — Index [{index}] Label '{label}' Src: {}",
                    truncate_col(image_path, 26)
                );
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&msg, 58, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row("Press [y] to deploy or [n / Esc] to cancel.", 43, w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmUpdateIsos { usb_root, updates } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Outdated ISOs Detected (Watchdog)", w - 4)));
                for cand in updates.iter().take(6) {
                    let row = format!("{}  ->  {} ({})", cand.local_filename, cand.latest.filename, cand.latest.version);
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&truncate_col(&row, w - 8), row.chars().count().min(w - 8), w - 4)));
                }
                let hint = format!("Press [y] to update {} ISO(s) on {} or [n/Esc] cancel.", updates.len(), truncate_col(usb_root, 20));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&hint, hint.chars().count().min(w - 8), w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::TextPreview { title, lines, scroll } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top(title, w - 4)));
                let vis = body_budget.saturating_sub(3).max(4);
                for line in lines.iter().skip(*scroll).take(vis) {
                    let clean = truncate_col(line, w - 8);
                    let len = clean.chars().count();
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&clean, len, w - 4)));
                }
                let hint = "↑/↓ scroll • Esc / Enter close";
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{hint}{RESET}"), hint.len(), w - 4)));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::None => match tab {
                0 => render_drives_tab(&mut frame, &drives, selected_drive_idx, body_budget, w),
                1 => render_catalog_tab(&mut frame, &filtered_catalog, selected_iso_idx, cat_filter, search_mode, &search_query, body_budget, w),
                2 => render_apps_tab(&mut frame, &app_catalog, &selected_app_ids, &live_search_results, showing_live_apps, &selected_live_pkgs, selected_app_idx, PM_CYCLE[pm_idx], body_budget, w),
                3 => render_menu_tab(&mut frame, "Disk Tools, Backup, Rescue & True Flash", &TOOL_MENU, selected_tool_idx, "[Enter] Open Guided Prompt for Tool   [↑↓] Select Tool", body_budget, w),
                4 => render_menu_tab(&mut frame, "Persistence, Unattended, Themes, Cloud-Init & Profiles", &CONFIG_MENU, selected_cfg_idx, "[Enter] Open Guided Wizard   [↑↓] Select Config Tool", body_budget, w),
                _ => render_netboot_tab(&mut frame, netboot_stops.is_some(), netboot_dir_override.as_deref().or(sel_mount.as_deref()).unwrap_or("."), &netboot_logs, body_budget, w),
            },
        }

        frame.push_str("\x1b[K\r\n  ");
        if let Some((pct, ref label)) = active_task {
            let gauge = progress_bar(pct, 22);
            frame.push_str(&format!("{gauge}  {CYAN}{}{RESET}", truncate_col(label, w - 34)));
        } else {
            let s_col = if status_ok { EMERALD } else { RED };
            frame.push_str(&format!("{s_col}●{RESET} {}", truncate_col(&status, w - 6)));
        }
        frame.push_str("\x1b[K\r\n\x1b[J");

        let _ = out.write_all(frame.as_bytes());
        let _ = out.flush();

        if !event::poll(Duration::from_millis(80)).unwrap_or(false) {
            continue;
        }
        let Ok(Event::Key(ke)) = event::read() else {
            continue;
        };
        if ke.kind != KeyEventKind::Press {
            continue;
        }

        // Priority 1: Active Modals / Guided Wizards
        if !matches!(modal, ModalState::None) {
            let action = handle_modal_key(ke.code, &mut modal, &mut status, &mut status_ok);
            if let Some(exec) = action {
                dispatch_modal_action(
                    exec,
                    &mut active_task,
                    &mut status,
                    &mut status_ok,
                    &mut modal,
                    &bg_tx,
                    &mut netboot_dir_override,
                    sel_mount.as_deref(),
                    sel_drive.as_ref().map(|d| d.id.as_str()),
                );
            }
            continue;
        }

        // Priority 2: Inline search in Catalog
        if search_mode && tab == 1 {
            match ke.code {
                KeyCode::Esc => {
                    search_mode = false;
                    search_query.clear();
                    selected_iso_idx = 0;
                }
                KeyCode::Enter => search_mode = false,
                KeyCode::Backspace => {
                    search_query.pop();
                    selected_iso_idx = 0;
                }
                KeyCode::Char(c) => {
                    search_query.push(c);
                    selected_iso_idx = 0;
                }
                _ => {}
            }
            continue;
        }

        // Priority 3: Global & Tab Keybindings
        if ke.modifiers.contains(KeyModifiers::CONTROL) && matches!(ke.code, KeyCode::Char('c') | KeyCode::Char('C')) {
            if active_task.is_some() {
                status_ok = false;
                status = "Background task is running — wait for completion before exiting.".into();
                continue;
            }
            break;
        }
        match ke.code {
            KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => {
                if active_task.is_some() {
                    status_ok = false;
                    status = "Background task is running — wait for completion before quitting.".into();
                } else {
                    break;
                }
            }
            KeyCode::Tab | KeyCode::Right => tab = (tab + 1) % 6,
            KeyCode::Left | KeyCode::BackTab => tab = tab.checked_sub(1).unwrap_or(5),
            KeyCode::Char('1') => tab = 0,
            KeyCode::Char('2') => tab = 1,
            KeyCode::Char('3') => tab = 2,
            KeyCode::Char('4') => tab = 3,
            KeyCode::Char('5') => tab = 4,
            KeyCode::Char('6') => tab = 5,
            KeyCode::Char('h') | KeyCode::Char('?') => {
                modal = ModalState::TextPreview {
                    title: "Host Info, Secure Boot MOK & Shortcuts".into(),
                    lines: vec![
                        format!("Host : {} | CPU: {} | RAM: {} MB", host_diag.hostname, host_diag.cpu_model, host_diag.ram_mb),
                        String::new(),
                        "UEFI Secure Boot MOK Enrollment (once per PC):".into(),
                        "  1. OK -> Enroll key from disk -> VTOYEFI -> ENROLL_THIS_KEY_IN_MOKMANAGER.cer".into(),
                        "  2. Continue -> Yes -> Reboot.".into(),
                        String::new(),
                        "Global : 1-6/Tab tabs | ↑↓ select | Enter run | r rescan USB | q quit".into(),
                        "Drives : Enter Install/Upgrade | g Validate ESP | t QEMU VM | u ISO Watchdog".into(),
                        "Catalog: c Filter category | / Search | s Sync Remote HTTPS Feed | Enter Download".into(),
                        "Apps   : Space Toggle | / Search Live PM | p Linux PM | v Vault | e EncVault | k Rescue".into(),
                        "Netboot: Enter/Space Start/Stop HTTP+TFTP | d Set ISO Dir | x Clear Logs".into(),
                    ],
                    scroll: 0,
                };
            }
            KeyCode::Char('r') | KeyCode::Char('R') => {
                drives = list_removable_drives().unwrap_or_default();
                if selected_drive_idx >= drives.len() {
                    selected_drive_idx = 0;
                }
                status_ok = true;
                status = format!("Scanned: {} removable USB drive(s).", drives.len());
            }
            KeyCode::Down => move_list_cursor(tab, 1, &drives, &filtered_catalog, showing_live_apps, &live_search_results, &app_catalog, &mut selected_drive_idx, &mut selected_iso_idx, &mut selected_app_idx, &mut selected_tool_idx, &mut selected_cfg_idx),
            KeyCode::Up => move_list_cursor(tab, -1, &drives, &filtered_catalog, showing_live_apps, &live_search_results, &app_catalog, &mut selected_drive_idx, &mut selected_iso_idx, &mut selected_app_idx, &mut selected_tool_idx, &mut selected_cfg_idx),
            // Tab-specific shortcuts
            KeyCode::Char('c') if tab == 1 => {
                cat_filter = cat_filter.next();
                selected_iso_idx = 0;
            }
            KeyCode::Char('/') if tab == 1 => search_mode = true,
            KeyCode::Char('s') if tab == 1 => {
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::SyncFeed,
                    title: "Sync Remote HTTPS ISO Catalog Feed".into(),
                    fields: vec![WizardField::text("url", "HTTPS Catalog JSON URL", "https://")],
                    step: 0,
                });
            }
            KeyCode::Char('g') if tab == 0 => {
                if let Some(m) = sel_mount {
                    let rep = validate_uefi_boot_media(&PathBuf::from(m), None);
                    status_ok = rep.passed;
                    status = rep.summary;
                } else {
                    status_ok = false;
                    status = "Select/mount a USB drive first.".into();
                }
            }
            KeyCode::Char('u') if tab == 0 => {
                if let Some(m) = sel_mount {
                    let mut files = Vec::new();
                    if let Ok(rd) = std::fs::read_dir(&m) {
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
                        status_ok = true;
                        status = format!("All tracked ISOs on {m} are up to date.");
                    } else {
                        modal = ModalState::ConfirmUpdateIsos { usb_root: m, updates };
                    }
                } else {
                    status_ok = false;
                    status = "Select/mount a USB drive first.".into();
                }
            }
            KeyCode::Char('t') if tab == 0 => {
                if let Some(drv) = sel_drive {
                    match launch_qemu_with_options(&QemuLaunchOptions {
                        target: drv.id,
                        memory_mb: 2048,
                        use_accel: true,
                        use_uefi: true,
                    }) {
                        Ok(_) => {
                            status_ok = true;
                            status = "Launched QEMU UEFI sandbox boot test.".into();
                        }
                        Err(e) => {
                            status_ok = false;
                            status = e;
                        }
                    }
                }
            }
            // Apps & Vault Tab Actions
            KeyCode::Char(' ') if tab == 2 => {
                if showing_live_apps {
                    if let Some(pkg) = live_search_results.get(selected_app_idx) {
                        if let Some(pos) = selected_live_pkgs.iter().position(|p| p.id == pkg.id && p.source == pkg.source) {
                            selected_live_pkgs.remove(pos);
                        } else {
                            selected_live_pkgs.push(SelectedLivePkg { id: pkg.id.clone(), source: pkg.source.clone() });
                        }
                    }
                } else if let Some(app) = app_catalog.get(selected_app_idx) {
                    if selected_app_ids.contains(&app.id) {
                        selected_app_ids.remove(&app.id);
                    } else {
                        selected_app_ids.insert(app.id.clone());
                    }
                }
            }
            KeyCode::Char('p') if tab == 2 => pm_idx = (pm_idx + 1) % PM_CYCLE.len(),
            KeyCode::Char('b') if tab == 2 => {
                showing_live_apps = false;
                selected_app_idx = 0;
            }
            KeyCode::Char('/') if tab == 2 => {
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::LivePkgSearch,
                    title: "Live Package Manager Search".into(),
                    fields: vec![
                        WizardField::select("pm", "Package Manager", vec!["winget".into(), "pacman".into(), "aur".into(), "apt".into(), "dnf".into(), "flatpak".into()]),
                        WizardField::text("query", "Search keyword (e.g. tailscale, helix)", ""),
                    ],
                    step: 0,
                });
            }
            KeyCode::Char('v') if tab == 2 => {
                if let Some(m) = sel_mount {
                    let items = index_offline_vault(&PathBuf::from(&m)).unwrap_or_default();
                    let mut lines = vec![format!("Directory: {}/BootLoom-Vault ({} artifact(s))", m, items.len()), String::new()];
                    for it in items {
                        lines.push(format!("  {} ({:.2} MB)", it.name, it.size_bytes as f64 / 1e6));
                    }
                    modal = ModalState::TextPreview { title: "Offline /BootLoom-Vault Index".into(), lines, scroll: 0 };
                } else {
                    status_ok = false;
                    status = "Select/mount a USB drive first.".into();
                }
            }
            KeyCode::Char('a') if tab == 2 => {
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::VaultCacheAdd,
                    title: "Cache Offline Installer into /BootLoom-Vault".into(),
                    fields: vec![WizardField::text("src", "Path to offline installer / driver / BIOS file", "")],
                    step: 0,
                });
            }
            KeyCode::Char('e') if tab == 2 => {
                let default_dest = sel_mount.map(|m| format!("{m}/bootloom-vault.img")).unwrap_or_else(|| "/tmp/bootloom-vault.img".into());
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::CreateVault,
                    title: "Create Encrypted Sysadmin Vault".into(),
                    fields: vec![
                        WizardField::text("dest", "Vault output image path", default_dest),
                        WizardField::text("size", "Vault size in MB (e.g. 512)", "512"),
                        WizardField::secret("pass", "Vault encryption passphrase (min 4 chars)", ""),
                    ],
                    step: 0,
                });
            }
            KeyCode::Char('k') if tab == 2 => {
                let parts: Vec<String> = list_disk_partitions().into_iter().map(|p| p.path).collect();
                let target_field = if parts.is_empty() {
                    WizardField::text("target", "Partition / Drive / SAM path (e.g. /dev/sda3 or D:)", "")
                } else {
                    WizardField::select("target", "Pick Partition / Target", parts)
                };
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::GuidedRescue,
                    title: "Guided Recovery (BitLocker / LUKS2 / WinPass)".into(),
                    fields: vec![
                        WizardField::select("mode", "Recovery Mode", vec!["bitlocker".into(), "luks".into(), "winpass".into()]),
                        target_field,
                        WizardField::secret("secret", "48-digit Key (BitLocker), Passphrase (LUKS), or Windows User", ""),
                        WizardField::text("mount", "Mount point (ignored for winpass)", "/mnt/bootloom-rescue"),
                    ],
                    step: 0,
                });
            }
            // Netboot Actions
            KeyCode::Char('x') if tab == 5 => netboot_logs.clear(),
            KeyCode::Char('d') if tab == 5 => {
                modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::NetbootDir,
                    title: "Set Netboot Served ISO Directory".into(),
                    fields: vec![WizardField::text("dir", "Directory path to serve over HTTP/TFTP", netboot_dir_override.as_deref().or(sel_mount.as_deref()).unwrap_or("."))],
                    step: 0,
                });
            }
            KeyCode::Char(' ') | KeyCode::Enter if tab == 5 => {
                if let Some((tx_http, tx_tftp)) = netboot_stops.take() {
                    let _ = tx_http.send(());
                    let _ = tx_tftp.send(());
                    status_ok = true;
                    status = "Stopped BootLoom Netboot HTTP + TFTP servers.".into();
                } else {
                    let dir = PathBuf::from(netboot_dir_override.as_deref().or(sel_mount.as_deref()).unwrap_or("."));
                    let assets_dir = find_core_resources_dir().map(|r| r.join("installer").join("ventoy"));
                    match (bind_netboot_listener(8080).await, bind_tftp_socket(6969).await) {
                        (Ok(http_ln), Ok(tftp_sk)) => {
                            let (tx_h, rx_h) = oneshot::channel();
                            let (tx_t, rx_t) = oneshot::channel();
                            let log1 = net_log_tx.clone();
                            let log2 = net_log_tx.clone();
                            let dir2 = dir.clone();
                            let assets2 = assets_dir.clone();
                            let krn = assets_dir.as_ref().map(|d| d.join("ipxe.krn")).filter(|p| p.is_file());
                            tokio::spawn(async move {
                                serve_netboot_with_assets(http_ln, dir2, 8080, assets2, Some(log1), rx_h).await;
                            });
                            tokio::spawn(async move {
                                serve_tftp_with_logs(tftp_sk, dir, 8080, krn, Some(log2), rx_t).await;
                            });
                            netboot_stops = Some((tx_h, tx_t));
                            status_ok = true;
                            status = "Netboot running on HTTP :8080 + TFTP UDP :6969".into();
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            status_ok = false;
                            status = format!("Failed to bind Netboot server: {e}");
                        }
                    }
                }
            }
            // Primary Enter Dispatch on Tabs 0..4
            KeyCode::Enter => {
                if active_task.is_some() {
                    status_ok = false;
                    status = "Wait for the active background task to finish.".into();
                    continue;
                }
                match tab {
                    0 => {
                        if let Some(drv) = sel_drive {
                            modal = ModalState::ConfirmInstall { device_id: drv.id, upgrade: drv.bootloom_installed };
                        }
                    }
                    1 => {
                        if let Some((_, entry)) = filtered_catalog.get(selected_iso_idx).cloned() {
                            let iso = entry.clone();
                            let base = sel_mount.map(PathBuf::from).unwrap_or_else(|| std::env::temp_dir().join("BootLoom-ISOs"));
                            let tx = bg_tx.clone();
                            active_task = Some((1, format!("Fetching {} -> {}...", iso.name, base.display())));
                            tokio::spawn(async move {
                                let tx_p = tx.clone();
                                let res = download_catalog_iso_verified(&iso.id, &base, None, None, move |p| {
                                    let msg = if let Some(ph) = p.phase {
                                        ph
                                    } else {
                                        format!("{} ({:.1} MB/s)", iso.filename, p.speed_mbps)
                                    };
                                    let pct = (p.downloaded_bytes * 99)
                                        .checked_div(p.total_bytes)
                                        .map(|v| v.clamp(1, 99) as u8)
                                        .unwrap_or(50);
                                    let _ = tx_p.send(BgMsg::Progress(pct, msg));
                                })
                                .await;
                                let _ = tx.send(match res {
                                    Ok(r) => BgMsg::Finished { ok: true, msg: r.summary, refresh_drives: false },
                                    Err(e) => BgMsg::Finished { ok: false, msg: format!("Download error: {e}"), refresh_drives: false },
                                });
                            });
                        }
                    }
                    2 => {
                        let ids: Vec<String> = selected_app_ids.iter().cloned().collect();
                        if ids.is_empty() && selected_live_pkgs.is_empty() {
                            status_ok = false;
                            status = "Toggle at least one app with [Space] before saving.".into();
                            continue;
                        }
                        if let Some(m) = sel_mount {
                            let ps1 = generate_windows_bootstrap_targeted(&ids, &selected_live_pkgs, "");
                            let sh = generate_linux_bootstrap_targeted(&ids, &selected_live_pkgs, PM_CYCLE[pm_idx], "");
                            match write_post_install_scripts_to_usb(&PathBuf::from(&m), &ps1, &sh) {
                                Ok(msg) => {
                                    status_ok = true;
                                    status = msg;
                                }
                                Err(e) => {
                                    status_ok = false;
                                    status = e;
                                }
                            }
                        } else {
                            status_ok = false;
                            status = "Mount/select a USB drive first.".into();
                        }
                    }
                    3 => open_disk_tool_wizard(selected_tool_idx, sel_drive.as_ref(), sel_mount.as_deref(), &drives, &mut modal, &mut active_task, &mut status, &mut status_ok, &bg_tx),
                    _ => open_config_wizard(selected_cfg_idx, sel_mount.as_deref(), &selected_app_ids, &selected_live_pkgs, PM_CYCLE[pm_idx], &mut modal, &mut active_task, &mut status, &mut status_ok, &bg_tx),
                }
            }
            _ => {}
        }
    }

    if let Some((tx_h, tx_t)) = netboot_stops.take() {
        let _ = tx_h.send(());
        let _ = tx_t.send(());
    }
}

fn render_drives_tab(frame: &mut String, drives: &[DriveInfo], sel_idx: usize, budget: usize, w: usize) {
    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Connected Removable USB Drives", w - 4)));
    if drives.is_empty() {
        let empty = "No removable USB drives detected. Plug in a USB drive and press [r].";
        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{empty}{RESET}"), empty.chars().count(), w - 4)));
    } else {
        for (i, d) in drives.iter().take(budget.saturating_sub(4)).enumerate() {
            let is_sel = i == sel_idx;
            let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
            let mnt = d.mountpoints.first().map(String::as_str).unwrap_or("unmounted");
            let st = if d.bootloom_installed {
                format!("BootLoom {}", d.bootloom_version.as_deref().unwrap_or("OK"))
            } else {
                "No Bootloader".to_string()
            };
            let plain = format!(
                "  {:<12} {:<20} {:>6.1} GB  {:<18} [{st}]",
                d.id,
                truncate_col(&d.model, 20),
                d.size_bytes as f64 / 1e9,
                truncate_col(mnt, 18)
            );
            let line = if is_sel { format!("{ptr}{BOLD}{CYAN}{plain}{RESET}") } else { format!("{ptr}{plain}") };
            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&line, (plain.chars().count() + 1).min(w - 8), w - 4)));
        }
    }
    let foot = "[Enter] Install/Upgrade  [g] Validate ESP  [t] QEMU VM  [u] Update Outdated ISOs  [r] Rescan";
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{}{RESET}", truncate_col(foot, w - 8)), foot.chars().count().min(w - 8), w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
}

#[allow(clippy::too_many_arguments)]
fn render_catalog_tab(frame: &mut String, filtered: &[(usize, &IsoEntry)], sel_idx: usize, cat: CatFilter, search_mode: bool, q: &str, budget: usize, w: usize) {
    let hdr = format!(
        "ISO Catalog [{}] ({} shown)  Filter: {}",
        cat.label(),
        filtered.len(),
        if search_mode { format!("/{q}_") } else if q.is_empty() { "</ to search>".into() } else { format!("'{q}'") }
    );
    frame.push_str(&format!("  {}\x1b[K\r\n", box_top(&hdr, w - 4)));
    let rows_vis = budget.saturating_sub(4).max(4);
    let start = sel_idx.saturating_sub(rows_vis / 2);
    for (pos, (_, iso)) in filtered.iter().enumerate().skip(start).take(rows_vis) {
        let is_sel = pos == sel_idx;
        let (c_col, c_tag) = category_badge(&iso.category);
        let sha_badge = if iso.sha256_url.is_some() { format!("{EMERALD}✓SHA{RESET}") } else { format!("{MUTED}○RAW{RESET}") };
        let nw = (w - 32).max(16);
        let name_part = truncate_col(&format!("{} {}", iso.name, iso.version), nw);
        let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
        let vis_str = format!("  [{c_tag}] {name_part:<nw$}  {:>5.1}G  ✓SHA", iso.size_hint_gb);
        let colored = if is_sel {
            format!("{ptr} {c_col}[{c_tag}]{RESET} {BOLD}{CYAN}{name_part:<nw$}{RESET}  {:>5.1}G  {sha_badge}", iso.size_hint_gb)
        } else {
            format!("{ptr} {c_col}[{c_tag}]{RESET} {name_part:<nw$}  {:>5.1}G  {sha_badge}", iso.size_hint_gb)
        };
        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&colored, vis_str.chars().count().min(w - 8), w - 4)));
    }
    let foot = "[Enter] Download + Verify to USB   [c] Category   [/] Search   [s] Sync HTTPS Feed";
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count().min(w - 8), w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
}

#[allow(clippy::too_many_arguments)]
fn render_apps_tab(frame: &mut String, apps: &[AppCatalogEntry], checked: &HashSet<String>, live: &[LivePackageResult], show_live: bool, picked_live: &[SelectedLivePkg], sel_idx: usize, pm: &str, budget: usize, w: usize) {
    let hdr = format!(
        "Post-Install Apps ({}) [PM: {pm}] — Selected: {} curated, {} live",
        if show_live { "Live PM Search (b=Curated)" } else { "Curated" },
        checked.len(),
        picked_live.len()
    );
    frame.push_str(&format!("  {}\x1b[K\r\n", box_top(&hdr, w - 4)));
    let rows_vis = budget.saturating_sub(4).max(4);
    let start = sel_idx.saturating_sub(rows_vis / 2);
    if show_live {
        for (i, pkg) in live.iter().enumerate().skip(start).take(rows_vis) {
            let is_sel = i == sel_idx;
            let on = picked_live.iter().any(|p| p.id == pkg.id && p.source == pkg.source);
            let box_ch = if on { "x" } else { " " };
            let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
            let txt = format!("[{box_ch}] [{}] {} — {}", pkg.source, pkg.id, truncate_col(&pkg.name, 26));
            let line = if is_sel { format!("{ptr} {BOLD}{CYAN}{txt}{RESET}") } else { format!("{ptr} {txt}") };
            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&line, (txt.chars().count() + 2).min(w - 8), w - 4)));
        }
    } else {
        for (i, app) in apps.iter().enumerate().skip(start).take(rows_vis) {
            let is_sel = i == sel_idx;
            let box_ch = if checked.contains(&app.id) { "x" } else { " " };
            let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
            let txt = format!("[{box_ch}] {:<18} {}", truncate_col(&app.name, 18), truncate_col(&app.description, w.saturating_sub(32)));
            let line = if is_sel { format!("{ptr} {BOLD}{CYAN}{txt}{RESET}") } else { format!("{ptr} {txt}") };
            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&line, (txt.chars().count() + 2).min(w - 8), w - 4)));
        }
    }
    let foot = "[Space] Toggle  [Enter] Save Scripts  [/] Live Search  [p] Linux PM  [v/a] VaultCache  [e] EncVault  [k] Rescue";
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{}{RESET}", truncate_col(foot, w - 8)), foot.chars().count().min(w - 8), w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
}

fn render_menu_tab(frame: &mut String, title: &str, items: &[&str], sel_idx: usize, footer: &str, budget: usize, w: usize) {
    frame.push_str(&format!("  {}\x1b[K\r\n", box_top(title, w - 4)));
    let rows_vis = budget.saturating_sub(4).max(4);
    let start = sel_idx.saturating_sub(rows_vis / 2);
    for (i, item) in items.iter().enumerate().skip(start).take(rows_vis) {
        let is_sel = i == sel_idx;
        let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
        let plain = format!(" {:>2}. {}", i + 1, truncate_col(item, w.saturating_sub(14)));
        let colored = if is_sel { format!("{ptr}{BOLD}{CYAN}{plain}{RESET}") } else { format!("{ptr}{plain}") };
        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&colored, (plain.chars().count() + 1).min(w - 8), w - 4)));
    }
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{}{RESET}", truncate_col(footer, w - 8)), footer.chars().count().min(w - 8), w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
}

fn render_netboot_tab(frame: &mut String, running: bool, dir: &str, logs: &[String], budget: usize, w: usize) {
    let state_str = if running {
        format!("{EMERALD}● LIVE{RESET} HTTP :8080 (Range 206 + iPXE/wimboot) • TFTP UDP :6969")
    } else {
        format!("{MUTED}○ STOPPED{RESET} — Press [Enter] to start HTTP :8080 + TFTP :6969")
    };
    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("LAN Netboot HTTP / iPXE / TFTP Server", w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&state_str, 58, w - 4)));
    let dir_line = format!("Serving Directory: {}", truncate_col(dir, w - 26));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&dir_line, dir_line.chars().count(), w - 4)));
    let max_logs = budget.saturating_sub(6).max(3);
    let skip_n = logs.len().saturating_sub(max_logs);
    if logs.is_empty() {
        let empty = "(Waiting for PXE / iPXE LAN clients...)";
        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{empty}{RESET}"), empty.chars().count(), w - 4)));
    } else {
        for l in logs.iter().skip(skip_n) {
            let clean = truncate_col(l, w - 8);
            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&clean, clean.chars().count(), w - 4)));
        }
    }
    let foot = "[Enter / Space] Start or Stop   [d] Change ISO Directory   [x] Clear Logs";
    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count().min(w - 8), w - 4)));
    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
}

#[allow(clippy::too_many_arguments)]
fn move_list_cursor(
    tab: usize,
    delta: i32,
    drives: &[DriveInfo],
    catalog: &[(usize, &IsoEntry)],
    show_live: bool,
    live: &[LivePackageResult],
    apps: &[AppCatalogEntry],
    d_idx: &mut usize,
    i_idx: &mut usize,
    a_idx: &mut usize,
    t_idx: &mut usize,
    c_idx: &mut usize,
) {
    let step = |cur: usize, len: usize| -> usize {
        if len == 0 { 0 } else if delta > 0 { (cur + 1) % len } else { cur.checked_sub(1).unwrap_or(len - 1) }
    };
    match tab {
        0 => *d_idx = step(*d_idx, drives.len()),
        1 => *i_idx = step(*i_idx, catalog.len()),
        2 => *a_idx = step(*a_idx, if show_live { live.len() } else { apps.len() }),
        3 => *t_idx = step(*t_idx, TOOL_MENU.len()),
        4 => *c_idx = step(*c_idx, CONFIG_MENU.len()),
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn open_disk_tool_wizard(
    idx: usize,
    sel_drive: Option<&DriveInfo>,
    sel_mount: Option<&str>,
    drives: &[DriveInfo],
    modal: &mut ModalState,
    active_task: &mut Option<(u8, String)>,
    status: &mut String,
    status_ok: &mut bool,
    bg_tx: &mpsc::UnboundedSender<BgMsg>,
) {
    match idx {
        0 => {
            if let Some(m) = sel_mount {
                let rep = validate_uefi_boot_media(&PathBuf::from(m), None);
                *status_ok = rep.passed;
                *status = rep.summary;
            } else {
                *status_ok = false;
                *status = "Select/mount a USB drive first.".into();
            }
        }
        1 => {
            if sel_mount.is_some() {
                *modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::VerifyFlash,
                    title: "Fake-Flash Integrity Verification".into(),
                    fields: vec![WizardField::select("size", "Test size in MB", vec!["256".into(), "512".into(), "2048".into(), "4096".into()])],
                    step: 0,
                });
            } else {
                *status_ok = false;
                *status = "Select/mount a USB drive first.".into();
            }
        }
        2 => {
            if sel_drive.is_some() {
                *modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::FormatUsb,
                    title: "Format USB Partition".into(),
                    fields: vec![
                        WizardField::select("fs", "Filesystem", vec!["exFAT".into(), "FAT32".into(), "ext4".into(), "NTFS".into(), "UDF".into(), "ReFS".into(), "ext3".into(), "ext2".into()]),
                        WizardField::select("scheme", "Partition Scheme", vec!["GPT".into(), "MBR".into()]),
                        WizardField::text("label", "Volume Label", "BootLoom"),
                    ],
                    step: 0,
                });
            } else {
                *status_ok = false;
                *status = "Select a target USB drive first.".into();
            }
        }
        3 => {
            let def_dst = sel_mount.map(|m| format!("{m}/../bootloom-backup.vhd")).unwrap_or_else(|| "/tmp/bootloom-backup.vhd".into());
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::BackupDrive,
                title: "Drive Backup to VHD / Raw IMG".into(),
                fields: vec![
                    WizardField::text("src", "Source block device or image path", sel_drive.map(|d| d.id.as_str()).unwrap_or("")),
                    WizardField::text("dst", "Output file (.vhd for Fixed VHD, .img for raw)", def_dst),
                ],
                step: 0,
            });
        }
        4 => {
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::ComputeHashes,
                title: "Compute MD5 / SHA-1 / SHA-256 / SHA-512".into(),
                fields: vec![WizardField::text("path", "Path to ISO / IMG file", "")],
                step: 0,
            });
        }
        5 => {
            if sel_drive.is_some() {
                *modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::TrueFlashPrompt,
                    title: "True Flash Raw Image Write".into(),
                    fields: vec![
                        WizardField::text("img", "Raw .iso / .img path", ""),
                        WizardField::select("mode", "Write Mode", vec!["scratch".into(), "full-disk-wipe".into()]),
                    ],
                    step: 0,
                });
            } else {
                *status_ok = false;
                *status = "Select a target USB drive first.".into();
            }
        }
        6 => {
            if let Some(drv) = sel_drive {
                *modal = ModalState::ConfirmReclaim { device_id: drv.id.clone() };
            }
        }
        7 => {
            if sel_mount.is_some() {
                *modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::CreateVlnk,
                    title: "Create Virtual Link (.vlnk) on USB".into(),
                    fields: vec![WizardField::text("img", "Local PC .iso / .img / .vhd path", "")],
                    step: 0,
                });
            } else {
                *status_ok = false;
                *status = "Mount/select a target USB drive first.".into();
            }
        }
        8 => {
            if sel_drive.is_some() {
                *modal = ModalState::Wizard(WizardState {
                    kind: WizardKind::DeployWtg,
                    title: "Deploy Windows To Go (DISM)".into(),
                    fields: vec![
                        WizardField::text("src", "Windows .iso or install.wim path", ""),
                        WizardField::text("index", "WIM Edition Index (leave empty to inspect)", "1"),
                        WizardField::text("label", "Volume Label", "WinToGo"),
                    ],
                    step: 0,
                });
            }
        }
        9 => {
            if let Some(m) = sel_mount {
                match pack_host_drivers(&PathBuf::from(m)) {
                    Ok(msg) => { *status_ok = true; *status = msg; }
                    Err(e) => { *status_ok = false; *status = e; }
                }
            } else {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
            }
        }
        10 => {
            if let Some(m) = sel_mount {
                match export_diag_bundle(&PathBuf::from(m)) {
                    Ok((msg, _)) => { *status_ok = true; *status = msg; }
                    Err(e) => { *status_ok = false; *status = e; }
                }
            } else {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
            }
        }
        _ => {
            if let Some(master_m) = sel_mount {
                let dests: Vec<PathBuf> = drives.iter().filter_map(|d| d.mountpoints.first()).filter(|p| p.as_str() != master_m).map(PathBuf::from).collect();
                if dests.is_empty() {
                    *status_ok = false;
                    *status = "Need another mounted USB target drive to clone into.".into();
                } else {
                    let master_p = PathBuf::from(master_m);
                    let tx = bg_tx.clone();
                    *active_task = Some((1, format!("Cloning USB to {} drive(s)...", dests.len())));
                    tokio::task::spawn_blocking(move || {
                        let tx_p = tx.clone();
                        let res = clone_bootloom_usb_dirs(&master_p, &dests, move |pct, lbl| {
                            let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string()));
                        });
                        let _ = tx.send(match res {
                            Ok(rep) => BgMsg::Finished { ok: true, msg: format!("Cloned {} files across {} drives", rep.files_copied, rep.targets_ok), refresh_drives: false },
                            Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                        });
                    });
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn open_config_wizard(
    idx: usize,
    sel_mount: Option<&str>,
    selected_app_ids: &HashSet<String>,
    selected_live_pkgs: &[SelectedLivePkg],
    pm: &str,
    modal: &mut ModalState,
    active_task: &mut Option<(u8, String)>,
    status: &mut String,
    status_ok: &mut bool,
    bg_tx: &mpsc::UnboundedSender<BgMsg>,
) {
    let mut isos = sel_mount.map(list_usb_boot_images).unwrap_or_default();
    if isos.is_empty() {
        isos.push(String::new());
    } else {
        isos.insert(0, String::new());
    }

    match idx {
        0 => {
            if sel_mount.is_none() {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
                return;
            }
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::CreatePersistence,
                title: "Create Persistence Overlay (.dat)".into(),
                fields: vec![
                    WizardField::text("file", "Output filename on USB", "persistence.dat"),
                    WizardField::select("preset", "Distro Preset Label", vec!["ubuntu (casper-rw)".into(), "debian (persistence)".into(), "custom (ext4)".into()]),
                    WizardField::text("size", "Size in MB (FAT32 max 3840)", "2048"),
                    WizardField::select("iso", "Link to USB ISO in ventoy.json (blank=skip)", isos),
                    WizardField::secret("pass", "LUKS2 Passphrase (optional, blank=unencrypted)", ""),
                ],
                step: 0,
            });
        }
        1 => {
            let def = sel_mount.map(|m| format!("{m}/persistence.dat")).unwrap_or_default();
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::ResizePersistence,
                title: "Resize Persistence Image (.dat)".into(),
                fields: vec![
                    WizardField::text("dat", "Path to existing .dat file", def),
                    WizardField::text("delta", "Size change MB (+1024 grow / -512 shrink)", "1024"),
                    WizardField::secret("pass", "LUKS2 Passphrase (optional, if .dat is encrypted)", ""),
                ],
                step: 0,
            });
        }
        2 => {
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::UnattendedWizard,
                title: "Unattended OS Install & Win11 Bypass Wizard".into(),
                fields: vec![
                    WizardField::select("kind", "Target OS Template", vec!["windows".into(), "ubuntu".into(), "kickstart".into()]),
                    WizardField::text("user", "Local Username (optional)", ""),
                    WizardField::secret("pass", "Local Password (optional)", ""),
                    WizardField::text("host", "Hostname (optional)", ""),
                    WizardField::select("tz", "Timezone", vec!["UTC".into(), "Asia/Kolkata".into(), "America/New_York".into(), "Europe/London".into(), "Europe/Berlin".into(), "Asia/Tokyo".into()]),
                    WizardField::text("wifi_ssid", "Wi-Fi SSID (optional)", ""),
                    WizardField::secret("wifi_pass", "Wi-Fi Password (optional)", ""),
                    WizardField::select("bypass_hw", "Windows 11 Bypass TPM/RAM/SecureBoot", vec!["no".into(), "yes".into()]),
                    WizardField::select("bypass_nro", "Windows 11 Bypass Online MS Account (OOBE/NRO)", vec!["no".into(), "yes".into()]),
                    WizardField::select("disable_bitlocker", "Disable BitLocker Auto-Encryption", vec!["no".into(), "yes".into()]),
                    WizardField::select("debloat", "Disable Telemetry, Bloat & OneDrive Setup", vec!["no".into(), "yes".into()]),
                    WizardField::select("postinstall", "Run /BootLoom-Apps Post-Install on First Boot", vec!["no".into(), "yes".into()]),
                    WizardField::select("action", "Save to USB /ventoy/ or Preview only", vec!["save-to-usb".into(), "preview-only".into()]),
                    WizardField::select("iso", "Link to USB ISO (optional)", isos),
                ],
                step: 0,
            });
        }
        3 => {
            if sel_mount.is_none() {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
                return;
            }
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::VentoyConfigWizard,
                title: "Edit ventoy.json Menu, Passwords & Plugins".into(),
                fields: vec![
                    WizardField::select("op", "Configuration Action", vec!["set-alias".into(), "remove-alias".into(), "set-controls".into(), "set-passwords".into(), "add-blacklist".into(), "add-allowlist".into(), "add-dud".into()]),
                    WizardField::text("a", "ISO Path / Timeout sec / Boot Password", ""),
                    WizardField::text("b", "Alias / Default OS / DUD Path / ISO Password", ""),
                    WizardField::select("mode", "Menu Style (for set-controls)", vec!["0 (ListView)".into(), "1 (TreeView)".into()]),
                ],
                step: 0,
            });
        }
        4 => {
            if let Some(m) = sel_mount {
                let cfg = BootLoomConfig::load_from_drive(&PathBuf::from(m));
                let json = serde_json::to_string_pretty(&cfg).unwrap_or_default();
                *modal = ModalState::TextPreview {
                    title: format!("{m}/ventoy/ventoy.json"),
                    lines: json.lines().map(str::to_string).collect(),
                    scroll: 0,
                };
            } else {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
            }
        }
        5 => {
            if sel_mount.is_none() {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
                return;
            }
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::CustomTheme,
                title: "GRUB2 Custom Theme & Boot Splash Export".into(),
                fields: vec![
                    WizardField::text("title", "Boot Menu Title", "BootLoom Multi-Boot"),
                    WizardField::text("bg", "Background Hex", "#0b0f17"),
                    WizardField::text("item", "Inactive Item Hex", "#94a3b8"),
                    WizardField::text("sel", "Highlight Accent Hex", "#10b981"),
                ],
                step: 0,
            });
        }
        6 => {
            if sel_mount.is_none() {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
                return;
            }
            *modal = ModalState::Wizard(WizardState {
                kind: WizardKind::CloudInit,
                title: "Cloud-Init Homelab Node Provisioner".into(),
                fields: vec![
                    WizardField::text("prefix", "Hostname Prefix", "node"),
                    WizardField::text("index", "Node Index", "1"),
                    WizardField::text("ip", "Static IP CIDR", "192.168.1.50/24"),
                    WizardField::text("gw", "Gateway IP", "192.168.1.1"),
                    WizardField::text("key", "SSH Authorized Key", ""),
                ],
                step: 0,
            });
        }
        7 => {
            if let Some(m) = sel_mount {
                let apps: Vec<String> = selected_app_ids.iter().cloned().collect();
                let live = selected_live_pkgs.to_vec();
                let root = PathBuf::from(m);
                match export_profile_to_usb(&root, BootLoomProfile {
                    name: "BootLoom TUI Blueprint".into(),
                    version: "1.0".into(),
                    iso_ids: Vec::new(),
                    persistence_mb: None,
                    app_ids: apps,
                    live_pkgs: live,
                    linux_pm: pm.to_string(),
                    config: BootLoomConfig::load_from_drive(&root),
                }) {
                    Ok(msg) => { *status_ok = true; *status = msg; }
                    Err(e) => { *status_ok = false; *status = e; }
                }
            } else {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
            }
        }
        _ => {
            if let Some(m) = sel_mount {
                let root = PathBuf::from(m);
                let tx = bg_tx.clone();
                *active_task = Some((3, "Provisioning USB from blueprint...".into()));
                tokio::spawn(async move {
                    let tx_s = tx.clone();
                    let tx_p = tx.clone();
                    let res = provision_profile_on_usb(
                        &root,
                        move |pct, lbl| { let _ = tx_s.send(BgMsg::Progress(pct, lbl.to_string())); },
                        move |dp| {
                            let pct = (dp.downloaded_bytes * 99).checked_div(dp.total_bytes).map(|v| v.clamp(1, 99) as u8).unwrap_or(50);
                            let _ = tx_p.send(BgMsg::Progress(pct, format!("{} ({:.1} MB/s)", dp.id, dp.speed_mbps)));
                        },
                    ).await;
                    let _ = tx.send(match res {
                        Ok((_, summary)) => BgMsg::Finished { ok: true, msg: summary, refresh_drives: false },
                        Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                    });
                });
            } else {
                *status_ok = false;
                *status = "Mount/select a USB drive first.".into();
            }
        }
    }
}

enum ResolvedModalAction {
    Install { device_id: String, upgrade: bool },
    Format { device_id: String, fs: FormatFs, scheme: PartitionScheme, label: String },
    TrueFlash { device_id: String, image_path: String, raw_full_disk: bool },
    Reclaim { device_id: String },
    Wtg { device_id: String, image_path: String, index: u32, label: String },
    UpdateIsos { usb_root: String, updates: Vec<IsoUpdateCandidate> },
    WizardCompleted(WizardState),
}

fn handle_modal_key(
    code: KeyCode,
    modal: &mut ModalState,
    status: &mut String,
    status_ok: &mut bool,
) -> Option<ResolvedModalAction> {
    match modal {
        ModalState::ConfirmInstall { device_id, upgrade } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::Install { device_id: device_id.clone(), upgrade: *upgrade };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Cancelled BootLoom install.".into();
            }
            _ => {}
        },
        ModalState::ConfirmFormat { device_id, fs, scheme, label } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::Format { device_id: device_id.clone(), fs: *fs, scheme: *scheme, label: label.clone() };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Cancelled format.".into();
            }
            _ => {}
        },
        ModalState::ConfirmTrueFlash { device_id, image_path, raw_full_disk } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::TrueFlash { device_id: device_id.clone(), image_path: image_path.clone(), raw_full_disk: *raw_full_disk };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Cancelled True Flash.".into();
            }
            _ => {}
        },
        ModalState::ConfirmReclaim { device_id } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::Reclaim { device_id: device_id.clone() };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Cancelled reclaim.".into();
            }
            _ => {}
        },
        ModalState::ConfirmWtg { device_id, image_path, index, label } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::Wtg { device_id: device_id.clone(), image_path: image_path.clone(), index: *index, label: label.clone() };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Cancelled Windows To Go deploy.".into();
            }
            _ => {}
        },
        ModalState::ConfirmUpdateIsos { usb_root, updates } => match code {
            KeyCode::Char('y') | KeyCode::Char('Y') => {
                let out = ResolvedModalAction::UpdateIsos { usb_root: usb_root.clone(), updates: updates.clone() };
                *modal = ModalState::None;
                return Some(out);
            }
            KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                *modal = ModalState::None;
                *status = "Skipped ISO updates.".into();
            }
            _ => {}
        },
        ModalState::TextPreview { lines, scroll, .. } => match code {
            KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => *modal = ModalState::None,
            KeyCode::Down | KeyCode::Char('j') => {
                if *scroll + 1 < lines.len() {
                    *scroll += 1;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => *scroll = scroll.saturating_sub(1),
            _ => {}
        },
        ModalState::Wizard(wiz) => match code {
            KeyCode::Esc => {
                *modal = ModalState::None;
                *status_ok = true;
                *status = "Wizard cancelled.".into();
            }
            KeyCode::Enter => {
                if wiz.step + 1 < wiz.fields.len() {
                    wiz.step += 1;
                } else if let ModalState::Wizard(done) = std::mem::replace(modal, ModalState::None) {
                    return Some(ResolvedModalAction::WizardCompleted(done));
                }
            }
            KeyCode::Tab | KeyCode::Down | KeyCode::Right => {
                if let Some(f) = wiz.fields.get_mut(wiz.step) {
                    f.cycle_choice(true);
                }
            }
            KeyCode::BackTab | KeyCode::Up | KeyCode::Left => {
                if let Some(f) = wiz.fields.get_mut(wiz.step) {
                    f.cycle_choice(false);
                }
            }
            KeyCode::Backspace => {
                if let Some(f) = wiz.fields.get_mut(wiz.step) {
                    if f.choices.is_empty() {
                        f.value.pop();
                    }
                }
            }
            KeyCode::Char(c) => {
                if let Some(f) = wiz.fields.get_mut(wiz.step) {
                    if f.choices.is_empty() {
                        f.value.push(c);
                    }
                }
            }
            _ => {}
        },
        ModalState::None => {}
    }
    None
}

#[allow(clippy::too_many_arguments)]
fn dispatch_modal_action(
    action: ResolvedModalAction,
    active_task: &mut Option<(u8, String)>,
    status: &mut String,
    status_ok: &mut bool,
    modal: &mut ModalState,
    bg_tx: &mpsc::UnboundedSender<BgMsg>,
    netboot_dir_override: &mut Option<String>,
    sel_mount: Option<&str>,
    sel_dev: Option<&str>,
) {
    match action {
        ResolvedModalAction::Install { device_id, upgrade } => {
            if let Some(res_dir) = find_core_resources_dir() {
                let tx = bg_tx.clone();
                *active_task = Some((5, format!("Installing BootLoom on {device_id}...")));
                tokio::spawn(async move {
                    let tx_p = tx.clone();
                    let res = install_bootloom_bootloader(
                        InstallBootLoomOptions { device_id, non_destructive: upgrade, use_gpt: true, secure_boot: true, resources_dir: res_dir },
                        move |pct, lbl| { let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string())); },
                    ).await;
                    let _ = tx.send(match res {
                        Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                        Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: true },
                    });
                });
            } else {
                *status_ok = false;
                *status = "Cannot locate BootLoom resources/ directory.".into();
            }
        }
        ResolvedModalAction::Format { device_id, fs, scheme, label } => {
            let tx = bg_tx.clone();
            *active_task = Some((15, format!("Formatting {device_id} ({fs:?})...")));
            tokio::task::spawn_blocking(move || {
                let res = format_usb_single_partition(&device_id, fs, scheme, &label);
                let _ = tx.send(match res {
                    Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: true },
                });
            });
        }
        ResolvedModalAction::TrueFlash { device_id, image_path, raw_full_disk } => {
            let tx = bg_tx.clone();
            *active_task = Some((20, format!("Writing True Flash image to {device_id}...")));
            tokio::task::spawn_blocking(move || {
                let res = true_flash_write(&device_id, &PathBuf::from(image_path), raw_full_disk);
                let _ = tx.send(match res {
                    Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: true },
                });
            });
        }
        ResolvedModalAction::Reclaim { device_id } => {
            let tx = bg_tx.clone();
            *active_task = Some((30, format!("Reclaiming scratch partition on {device_id}...")));
            tokio::task::spawn_blocking(move || {
                let res = reclaim_true_flash(&device_id);
                let _ = tx.send(match res {
                    Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: true },
                });
            });
        }
        ResolvedModalAction::Wtg { device_id, image_path, index, label } => {
            let tx = bg_tx.clone();
            *active_task = Some((25, format!("Deploying Windows To Go (Index {index})...")));
            tokio::task::spawn_blocking(move || {
                let res = deploy_windows_to_go(&device_id, &PathBuf::from(image_path), index, &label);
                let _ = tx.send(match res {
                    Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: true },
                });
            });
        }
        ResolvedModalAction::UpdateIsos { usb_root, updates } => {
            let tx = bg_tx.clone();
            let root = PathBuf::from(&usb_root);
            *active_task = Some((1, format!("Updating {} ISO(s)...", updates.len())));
            tokio::spawn(async move {
                let mut done = 0usize;
                for cand in updates {
                    let tx_p = tx.clone();
                    let name = cand.latest.name.clone();
                    match download_catalog_iso_verified(&cand.latest.id, &root, None, None, move |p| {
                        let pct = (p.downloaded_bytes * 99).checked_div(p.total_bytes).map(|v| v.clamp(1, 99) as u8).unwrap_or(50);
                        let _ = tx_p.send(BgMsg::Progress(pct, format!("Updating {name} ({:.1} MB/s)", p.speed_mbps)));
                    }).await {
                        Ok(_) => {
                            let old_p = root.join(&cand.local_filename);
                            if cand.local_filename != cand.latest.filename && old_p.is_file() {
                                let _ = std::fs::remove_file(&old_p);
                            }
                            done += 1;
                        }
                        Err(e) => {
                            let _ = tx.send(BgMsg::Finished { ok: false, msg: format!("Update failed for {}: {e}", cand.latest.name), refresh_drives: false });
                            return;
                        }
                    }
                }
                let _ = tx.send(BgMsg::Finished { ok: true, msg: format!("Updated {done} outdated ISO(s) cleanly."), refresh_drives: false });
            });
        }
        ResolvedModalAction::WizardCompleted(wiz) => {
            dispatch_wizard_submit(wiz, active_task, status, status_ok, modal, bg_tx, netboot_dir_override, sel_mount, sel_dev);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn dispatch_wizard_submit(
    wiz: WizardState,
    active_task: &mut Option<(u8, String)>,
    status: &mut String,
    status_ok: &mut bool,
    modal: &mut ModalState,
    bg_tx: &mpsc::UnboundedSender<BgMsg>,
    netboot_dir_override: &mut Option<String>,
    sel_mount: Option<&str>,
    sel_dev: Option<&str>,
) {
    match wiz.kind {
        WizardKind::VerifyFlash => if let Some(m) = sel_mount {
            let mb: u64 = wiz.value_of("size").parse().unwrap_or(256);
            let dir = PathBuf::from(m);
            let tx = bg_tx.clone();
            *active_task = Some((1, format!("Running {mb} MB fake-flash test...")));
            tokio::task::spawn_blocking(move || {
                let tx_p = tx.clone();
                let res = verify_usb_flash(&dir, mb, move |vp| { let _ = tx_p.send(BgMsg::Progress(vp.pct, vp.phase)); });
                let _ = tx.send(match res {
                    Ok(rep) => BgMsg::Finished { ok: rep.passed, msg: rep.summary, refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        },
        WizardKind::FormatUsb => if let Some(dev) = sel_dev {
            let fs = parse_fs_choice(&wiz.value_of("fs"));
            let scheme = if wiz.value_of("scheme") == "MBR" { PartitionScheme::Mbr } else { PartitionScheme::Gpt };
            let label = wiz.value_of("label");
            *modal = ModalState::ConfirmFormat { device_id: dev.to_string(), fs, scheme, label };
        },
        WizardKind::BackupDrive => {
            let src = PathBuf::from(wiz.value_of("src"));
            let dst = PathBuf::from(wiz.value_of("dst"));
            let as_vhd = !dst.to_string_lossy().to_ascii_lowercase().ends_with(".img");
            let tx = bg_tx.clone();
            *active_task = Some((2, format!("Backing up {}...", src.display())));
            tokio::task::spawn_blocking(move || {
                let tx_p = tx.clone();
                let res = backup_source_to_image(&src, &dst, as_vhd, move |pct| { let _ = tx_p.send(BgMsg::Progress(pct, format!("Backing up image... ({pct}%)"))); });
                let _ = tx.send(match res {
                    Ok(bytes) => BgMsg::Finished { ok: true, msg: format!("Saved backup ({:.1} MB) -> {}", bytes as f64 / (1024.0 * 1024.0), dst.display()), refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        }
        WizardKind::ComputeHashes => {
            let path = PathBuf::from(wiz.value_of("path"));
            let tx = bg_tx.clone();
            *active_task = Some((2, format!("Hashing {}...", path.display())));
            tokio::task::spawn_blocking(move || {
                let tx_p = tx.clone();
                match compute_file_hashes(&path, move |pct| { let _ = tx_p.send(BgMsg::Progress(pct, format!("Computing hashes... ({pct}%)"))); }) {
                    Ok(h) => {
                        let txt = format!("File  : {}\nSize  : {} bytes\nMD5   : {}\nSHA1  : {}\nSHA256: {}\nSHA512: {}", path.display(), h.size_bytes, h.md5, h.sha1, h.sha256, h.sha512);
                        let _ = tx.send(BgMsg::TextResult("Cryptographic Checksums".into(), txt));
                    }
                    Err(e) => { let _ = tx.send(BgMsg::Finished { ok: false, msg: e, refresh_drives: false }); }
                }
            });
        }
        WizardKind::TrueFlashPrompt => if let Some(dev) = sel_dev {
            let img = wiz.value_of("img");
            let raw = wiz.value_of("mode") != "scratch";
            *modal = ModalState::ConfirmTrueFlash { device_id: dev.to_string(), image_path: img, raw_full_disk: raw };
        },
        WizardKind::CreateVlnk => if let Some(m) = sel_mount {
            let script = find_core_resources_dir().map(|r| r.join("installer").join("VentoyVlnk.sh")).unwrap_or_else(|| PathBuf::from("resources/installer/VentoyVlnk.sh"));
            match create_vlnk_shortcut(&script, &PathBuf::from(wiz.value_of("img")), &PathBuf::from(m)) {
                Ok(msg) => { *status_ok = true; *status = msg; }
                Err(e) => { *status_ok = false; *status = e; }
            }
        },
        WizardKind::DeployWtg => if let Some(dev) = sel_dev {
            let src = wiz.value_of("src");
            let idx_raw = wiz.value_of("index");
            let label = wiz.value_of("label");
            if idx_raw.trim().is_empty() {
                match inspect_wim_editions(&PathBuf::from(&src)) {
                    Ok(eds) => {
                        let lines = eds.iter().map(|(i, n)| format!("[{i}] {n}")).collect();
                        *modal = ModalState::TextPreview { title: "Detected WIM Editions (re-run tool w/ Index)".into(), lines, scroll: 0 };
                    }
                    Err(e) => { *status_ok = false; *status = e; }
                }
            } else {
                *modal = ModalState::ConfirmWtg { device_id: dev.to_string(), image_path: src, index: idx_raw.parse().unwrap_or(1), label };
            }
        },
        WizardKind::CreatePersistence => if let Some(m) = sel_mount {
            let file = wiz.value_of("file");
            let preset = wiz.value_of("preset");
            let size_mb: u64 = wiz.value_of("size").parse().unwrap_or(2048);
            let iso = wiz.value_of("iso");
            let pass = wiz.value_of("pass");
            let (label, conf) = if preset.starts_with("debian") { ("persistence", Some("persistence.conf".to_string())) } else { ("casper-rw", None) };
            let script = find_core_resources_dir().map(|r| r.join("installer").join("CreatePersistentImg.sh")).unwrap_or_else(|| PathBuf::from("resources/installer/CreatePersistentImg.sh"));
            let root = PathBuf::from(m);
            let tx = bg_tx.clone();
            *active_task = Some((10, format!("Creating {file} ({size_mb} MB)...")));
            tokio::task::spawn_blocking(move || {
                let tx_p = tx.clone();
                let res = create_bootloom_persistence_with_progress(
                    &root,
                    &script,
                    &file,
                    size_mb,
                    label,
                    "ext4",
                    if pass.trim().is_empty() { None } else { Some(pass.as_str()) },
                    if iso.trim().is_empty() { None } else { Some(iso.as_str()) },
                    conf.as_deref(),
                    move |pct, lbl| { let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string())); },
                );
                let _ = tx.send(match res {
                    Ok(msg) => BgMsg::Finished { ok: true, msg, refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        },
        WizardKind::ResizePersistence => {
            let dat = PathBuf::from(wiz.value_of("dat"));
            let delta: i64 = wiz.value_of("delta").parse().unwrap_or(0);
            let pass = wiz.value_of("pass");
            let script = find_core_resources_dir().map(|r| r.join("installer").join("ExtendPersistentImg.sh")).unwrap_or_else(|| PathBuf::from("resources/installer/ExtendPersistentImg.sh"));
            let tx = bg_tx.clone();
            *active_task = Some((20, format!("Resizing {} by {delta} MB...", dat.display())));
            tokio::task::spawn_blocking(move || {
                let res = extend_bootloom_persistence_with_pass(&script, &dat, delta, (!pass.is_empty()).then_some(pass.as_str()));
                let _ = tx.send(match res {
                    Ok(msg) => BgMsg::Finished { ok: true, msg, refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        }
        WizardKind::UnattendedWizard => {
            let kind = wiz.value_of("kind");
            let ssid = wiz.value_of("wifi_ssid");
            let wpass = wiz.value_of("wifi_pass");
            let params = UnattendedParams {
                username: wiz.value_of("user"),
                password: wiz.value_of("pass"),
                hostname: wiz.value_of("host"),
                timezone: wiz.value_of("tz"),
                wifi_ssid: (!ssid.trim().is_empty()).then_some(ssid),
                wifi_password: (!wpass.is_empty()).then_some(wpass),
                win11_bypass_tpm_ram_sb: wiz.value_of("bypass_hw") == "yes",
                win11_bypass_nro: wiz.value_of("bypass_nro") == "yes",
                disable_bitlocker: wiz.value_of("disable_bitlocker") == "yes",
                disable_telemetry_bloat: wiz.value_of("debloat") == "yes",
                run_post_install_ps1: wiz.value_of("postinstall") == "yes",
            };
            let content = match kind.as_str() {
                "windows" => generate_autounattend_xml(&params),
                "ubuntu" => generate_ubuntu_autoinstall(&params),
                _ => generate_kickstart_cfg(&params),
            };
            if wiz.value_of("action") == "save-to-usb" {
                if let Some(m) = sel_mount {
                    let iso = wiz.value_of("iso");
                    match write_unattended_to_usb(&PathBuf::from(m), &kind, &content, (!iso.is_empty()).then_some(iso.as_str())) {
                        Ok(msg) => { *status_ok = true; *status = msg; }
                        Err(e) => { *status_ok = false; *status = e; }
                    }
                } else {
                    *status_ok = false;
                    *status = "Mount/select a USB drive to save to /ventoy/.".into();
                }
            } else {
                *modal = ModalState::TextPreview { title: format!("Preview ({kind})"), lines: content.lines().map(str::to_string).collect(), scroll: 0 };
            }
        }
        WizardKind::VentoyConfigWizard => if let Some(m) = sel_mount {
            let root = PathBuf::from(m);
            let mut cfg = BootLoomConfig::load_from_drive(&root);
            let op = wiz.value_of("op");
            let a = wiz.value_of("a");
            let b = wiz.value_of("b");
            let mode = wiz.value_of("mode");
            match op.as_str() {
                "set-alias" if !a.is_empty() && !b.is_empty() => {
                    cfg.menu_alias.retain(|x| x.image != a);
                    cfg.menu_alias.push(MenuAlias { image: a, alias: b });
                }
                "remove-alias" if !a.is_empty() => cfg.menu_alias.retain(|x| x.image != a),
                "add-blacklist" if !a.is_empty() && !cfg.image_blacklist.contains(&a) => cfg.image_blacklist.push(a),
                "add-allowlist" if !a.is_empty() && !cfg.image_list.contains(&a) => cfg.image_list.push(a),
                "add-dud" if !a.is_empty() && !b.is_empty() => {
                    cfg.dud.retain(|d| d.image != a);
                    cfg.dud.push(DudEntry { image: a, dud: vec![b] });
                }
                "set-passwords" => {
                    let mut mp = serde_json::Map::new();
                    if !a.trim().is_empty() { mp.insert("bootpwd".into(), a.trim().into()); }
                    if !b.trim().is_empty() { mp.insert("isopwd".into(), b.trim().into()); }
                    cfg.password = if mp.is_empty() { None } else { Some(serde_json::Value::Object(mp)) };
                }
                "set-controls" => {
                    let mut mp = serde_json::Map::new();
                    mp.insert("VTOY_DEFAULT_MENU_MODE".into(), if mode.starts_with('1') { "1".into() } else { "0".into() });
                    if !a.trim().is_empty() { mp.insert("VTOY_MENU_TIMEOUT".into(), a.trim().into()); }
                    if !b.trim().is_empty() { mp.insert("VTOY_DEFAULT_IMAGE".into(), b.trim().into()); }
                    cfg.control = Some(serde_json::Value::Array(vec![serde_json::Value::Object(mp)]));
                }
                _ => {}
            }
            match cfg.save_to_drive(&root) {
                Ok(()) => { *status_ok = true; *status = format!("Updated ventoy.json ({op})"); }
                Err(e) => { *status_ok = false; *status = e.to_string(); }
            }
        },
        WizardKind::CustomTheme => if let Some(m) = sel_mount {
            if let Some(res_dir) = find_core_resources_dir() {
                let tc = GrubThemeConfig { title_text: wiz.value_of("title"), desktop_color: wiz.value_of("bg"), item_color: wiz.value_of("item"), selected_item_color: wiz.value_of("sel") };
                match apply_bootloom_theme_bundle(&res_dir, &PathBuf::from(m), tc) {
                    Ok(msg) => { *status_ok = true; *status = msg; }
                    Err(e) => { *status_ok = false; *status = e; }
                }
            }
        },
        WizardKind::CloudInit => if let Some(m) = sel_mount {
            let cfg = HomelabNodeConfig {
                hostname_prefix: wiz.value_of("prefix"),
                node_index: wiz.value_of("index").parse().unwrap_or(1),
                static_ip_cidr: wiz.value_of("ip"),
                gateway: wiz.value_of("gw"),
                ssh_authorized_key: wiz.value_of("key"),
            };
            let host = cfg.hostname();
            let root = PathBuf::from(m);
            match cfg.build_cidata_iso(&root.join("BootLoom-CloudInit").join(&host), &root.join(format!("{host}-cidata.iso"))) {
                Ok(()) => { *status_ok = true; *status = format!("Exported {host} Cloud-Init seeds + cidata.iso"); }
                Err(e) => { *status_ok = false; *status = e; }
            }
        },
        WizardKind::SyncFeed => {
            let url = wiz.value_of("url");
            let tx = bg_tx.clone();
            *active_task = Some((20, "Syncing HTTPS catalog feed...".into()));
            tokio::spawn(async move {
                match refresh_catalog_from_feed(&url).await {
                    Ok(list) => { let _ = tx.send(BgMsg::CatalogUpdated(list.clone(), format!("Synced {} entries from feed", list.len()))); }
                    Err(e) => { let _ = tx.send(BgMsg::Finished { ok: false, msg: e, refresh_drives: false }); }
                }
            });
        }
        WizardKind::LivePkgSearch => {
            let pm = wiz.value_of("pm");
            let query = wiz.value_of("query");
            let tx = bg_tx.clone();
            *active_task = Some((25, format!("Searching {pm} for '{query}'...")));
            tokio::spawn(async move {
                match search_live_packages(&query, &pm).await {
                    Ok(items) => { let _ = tx.send(BgMsg::LivePkgsFound(items.clone(), format!("Found {} {pm} package(s) — press [Space] to select", items.len()))); }
                    Err(e) => { let _ = tx.send(BgMsg::Finished { ok: false, msg: e, refresh_drives: false }); }
                }
            });
        }
        WizardKind::CreateVault => {
            let dest = PathBuf::from(wiz.value_of("dest"));
            let mb: u64 = wiz.value_of("size").parse().unwrap_or(512);
            let pass = wiz.value_of("pass");
            let tx = bg_tx.clone();
            *active_task = Some((5, format!("Creating {mb} MB encrypted vault...")));
            tokio::task::spawn_blocking(move || {
                let tx_p = tx.clone();
                let res = create_luks_vault_with_progress(&dest, mb, &pass, move |pct, lbl| { let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string())); });
                let _ = tx.send(match res {
                    Ok(()) => BgMsg::Finished { ok: true, msg: format!("Created encrypted vault at {}", dest.display()), refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        }
        WizardKind::VaultCacheAdd => {
            if let Some(m) = sel_mount {
                let src = PathBuf::from(wiz.value_of("src"));
                let root = PathBuf::from(m);
                let tx = bg_tx.clone();
                *active_task = Some((25, "Copying artifact to BootLoom-Vault...".into()));
                tokio::task::spawn_blocking(move || {
                    let res = add_artifact_to_offline_vault(&src, &root);
                    let _ = tx.send(match res {
                        Ok(msg) => BgMsg::Finished { ok: true, msg, refresh_drives: false },
                        Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                    });
                });
            } else {
                *status_ok = false;
                *status = "Mount or select a USB drive first.".into();
            }
        }
        WizardKind::GuidedRescue => {
            let mode = wiz.value_of("mode");
            let target = wiz.value_of("target");
            let secret = wiz.value_of("secret");
            let mnt = wiz.value_of("mount");
            let tx = bg_tx.clone();
            *active_task = Some((25, format!("Running rescue ({mode})...")));
            tokio::task::spawn_blocking(move || {
                let res = match mode.as_str() {
                    "bitlocker" => unlock_bitlocker_linux(&target, &secret, &mnt),
                    "luks" => unlock_luks_linux(&target, "bootloom_rescue", &mnt, &secret),
                    _ => reset_windows_password_linux(&target, &secret),
                };
                let _ = tx.send(match res {
                    Ok(msg) => BgMsg::Finished { ok: true, msg, refresh_drives: false },
                    Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                });
            });
        }
        WizardKind::NetbootDir => {
            let dir = wiz.value_of("dir").trim().to_string();
            *netboot_dir_override = if dir.is_empty() { None } else { Some(dir.clone()) };
            *status_ok = true;
            *status = format!("Netboot directory set to {} (restart server to apply)", if dir.is_empty() { "USB root" } else { &dir });
        }
    }
}
