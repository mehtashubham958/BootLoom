use crate::banner::{
    compact_header_badge, logo_lines, progress_bar, truncate_col, AMBER, BOLD, CYAN, EMERALD,
    MUTED, RED, RESET, TEAL,
};
use bootloom_core::{
    bind_netboot_listener, bind_tftp_socket, clone_bootloom_usb_dirs, collect_live_host_diag,
    create_bootloom_persistence_with_progress, curated_catalog_effective,
    download_catalog_iso_verified, export_diag_bundle, find_core_resources_dir,
    format_usb_single_partition, generate_autounattend_xml, generate_kickstart_cfg,
    generate_ubuntu_autoinstall, install_bootloom_bootloader, launch_qemu_with_options,
    list_removable_drives, pack_host_drivers, query_mount_fstype, serve_netboot_with_assets,
    serve_tftp_with_logs, validate_uefi_boot_media, verify_usb_flash, BootLoomConfig,
    BootLoomProfile, DriveInfo, FormatFs, InstallBootLoomOptions, IsoCategory, IsoEntry,
    PartitionScheme, QemuLaunchOptions, UnattendedParams,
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
    Finished { ok: bool, msg: String, refresh_drives: bool },
}

enum ModalState {
    None,
    ConfirmInstall { device_id: String, upgrade: bool },
    ConfirmFormat { device_id: String, fs: FormatFs },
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

const TOOL_LABELS: [&str; 6] = [
    "Validate UEFI Boot Media, ESP & ISO Headers",
    "Fake-Flash & Bad-Blocks Integrity Test (256 MB)",
    "Format Selected USB Drive (GPT)",
    "Pack Host Wi-Fi / Network Firmware -> BootLoom-Drivers",
    "Deploy Offline Hardware Diagnostics Kit (bootloom-diag)",
    "Clone Master USB (ISOs + ventoy/) to Other Mounted USBs",
];

const FS_CYCLE: [FormatFs; 5] = [
    FormatFs::Exfat,
    FormatFs::Fat32,
    FormatFs::Ext4,
    FormatFs::Ntfs,
    FormatFs::Udf,
];

fn box_top(title: &str, w: usize) -> String {
    let inner = w.saturating_sub(4);
    let clean = truncate_col(title, inner);
    let rem = w.saturating_sub(4 + clean.chars().count());
    format!(
        "{TEAL}╭─{BOLD}{CYAN} {clean} {RESET}{TEAL}{}╮{RESET}",
        "─".repeat(rem)
    )
}

fn box_row(content: &str, visible_chars: usize, w: usize) -> String {
    let inner = w.saturating_sub(4);
    let pad = inner.saturating_sub(visible_chars);
    format!("{TEAL}│{RESET} {content}{} {TEAL}│{RESET}", " ".repeat(pad))
}

fn box_bottom(w: usize) -> String {
    let inner = w.saturating_sub(2);
    format!("{TEAL}╰{}╯{RESET}", "─".repeat(inner))
}

fn category_badge(cat: &IsoCategory) -> (&'static str, &'static str) {
    match cat {
        IsoCategory::Linux => (EMERALD, "LIN"),
        IsoCategory::Windows => (CYAN, "WIN"),
        IsoCategory::Rescue => (AMBER, "RSC"),
        IsoCategory::Bsd => ("\x1b[38;2;192;132;252m", "BSD"),
    }
}

pub async fn run_tui() {
    let _guard = match TuiGuard::enter() {
        Ok(g) => g,
        Err(e) => {
            eprintln!("Failed to initialize terminal TUI: {e}");
            return;
        }
    };

    let mut tab = 0usize; // 0: Drives, 1: Catalog, 2: Tools, 3: Config, 4: Netboot, 5: About/Logo
    let mut selected_drive_idx = 0usize;
    let mut selected_iso_idx = 0usize;
    let mut selected_tool_idx = 0usize;
    let mut fs_idx = 0usize;
    let mut persist_gb_idx = 1usize; // 1GB, 2GB, 4GB
    let persist_sizes_mb: [u64; 3] = [1024, 2048, 3840];

    let mut cat_filter = CatFilter::All;
    let mut search_mode = false;
    let mut search_query = String::new();

    let mut drives: Vec<DriveInfo> = list_removable_drives().unwrap_or_default();
    let catalog: Vec<IsoEntry> = curated_catalog_effective();
    let host_diag = collect_live_host_diag();

    let mut status = String::from("Ready — press 1-5 or ← → / Tab to switch views, [h] Host/MOK info, [q] quit.");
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
                BgMsg::Finished {
                    ok,
                    msg,
                    refresh_drives,
                } => {
                    active_task = None;
                    status_ok = ok;
                    status = msg;
                    if refresh_drives {
                        drives = list_removable_drives().unwrap_or_default();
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

        let (cols_u, rows_u) = terminal::size().unwrap_or((100, 30));
        let w = (cols_u as usize).clamp(72, 118);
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

        // Render persistent BootLoom logo & header cleanly from (0, 0)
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

        let tab_names = [
            "1:Drives",
            "2:Catalog",
            "3:Tools",
            "4:Persistence/Cfg",
            "5:Netboot",
        ];
        for (i, label) in tab_names.iter().enumerate() {
            if i == tab {
                frame.push_str(&format!("\x1b[48;2;16;185;129m\x1b[38;2;9;13;22m{BOLD} {label} {RESET} "));
            } else {
                frame.push_str(&format!("{MUTED}[{label}]{RESET} "));
            }
        }
        frame.push_str(&format!("{MUTED}  [h:Host/MOK]{RESET}\x1b[K\r\n"));

        let host_mini = format!("{} ({} GB)", host_diag.hostname, (host_diag.ram_mb / 1024).max(1));
        let target_line = sel_drive
            .as_ref()
            .map(|d| {
                let fs_tag = sel_mount
                    .as_deref()
                    .and_then(|m| query_mount_fstype(&PathBuf::from(m)))
                    .unwrap_or_else(|| "unmounted".to_string());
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
            ModalState::ConfirmInstall { device_id, upgrade } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm BootLoom Action", w - 4)));
                let kind = if *upgrade {
                    format!("{EMERALD}Non-destructive UPGRADE{RESET} on {BOLD}{device_id}{RESET} (ISOs & data preserved)")
                } else {
                    format!("{RED}{BOLD}FRESH INSTALL WILL WIPE{RESET} {BOLD}{device_id}{RESET} (creates ESP + exFAT)")
                };
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&kind, 58, w - 4)));
                frame.push_str(&format!(
                    "  {}\x1b[K\r\n",
                    box_row("Press [y] to proceed or [n / Esc] to cancel.", 44, w - 4)
                ));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::ConfirmFormat { device_id, fs } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Confirm USB Wipe & Format", w - 4)));
                let warn = format!("{RED}{BOLD}PERMANENT DATA LOSS:{RESET} Format {BOLD}{device_id}{RESET} as GPT + {fs:?}");
                frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&warn, 54, w - 4)));
                frame.push_str(&format!(
                    "  {}\x1b[K\r\n",
                    box_row("Press [y] to wipe and format or [n / Esc] to cancel.", 52, w - 4)
                ));
                frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
            }
            ModalState::TextPreview { title, lines, scroll } => {
                frame.push_str(&format!("  {}\x1b[K\r\n", box_top(title, w - 4)));
                let vis = body_budget.saturating_sub(3);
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
                0 => {
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Connected Removable USB Drives", w - 4)));
                    if drives.is_empty() {
                        let empty = "No removable USB drives detected. Plug in a USB stick and press [r].";
                        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{empty}{RESET}"), empty.chars().count(), w - 4)));
                    } else {
                        for (i, d) in drives.iter().take(body_budget.saturating_sub(4)).enumerate() {
                            let is_sel = i == selected_drive_idx;
                            let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
                            let mnt = d.mountpoints.first().map(String::as_str).unwrap_or("unmounted");
                            let st = if d.bootloom_installed {
                                format!("BootLoom {}", d.bootloom_version.as_deref().unwrap_or("OK"))
                            } else {
                                "Raw/Unprovisioned".to_string()
                            };
                            let text_plain = format!(
                                "  {:<12} {:<20} {:>6.1} GB  {:<18} [{st}]",
                                d.id,
                                truncate_col(&d.model, 20),
                                d.size_bytes as f64 / 1e9,
                                truncate_col(mnt, 18)
                            );
                            let line = if is_sel {
                                format!("{ptr}{BOLD}{CYAN}{text_plain}{RESET}")
                            } else {
                                format!("{ptr}{text_plain}")
                            };
                            let vis_len = text_plain.chars().count() + 1;
                            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&line, vis_len.min(w - 8), w - 4)));
                        }
                    }
                    let foot = "[Enter] Install/Upgrade   [g] Validate ESP   [t] QEMU Test Boot   [r] Rescan";
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count(), w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
                }
                1 => {
                    let hdr = format!(
                        "ISO Catalog [{}]  ({} shown)  Search: {}",
                        cat_filter.label(),
                        filtered_catalog.len(),
                        if search_mode {
                            format!("/{search_query}_")
                        } else if search_query.is_empty() {
                            "<press / to filter>".to_string()
                        } else {
                            format!("'{}'", search_query)
                        }
                    );
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_top(&hdr, w - 4)));
                    let rows_vis = body_budget.saturating_sub(4).max(5);
                    let start = selected_iso_idx.saturating_sub(rows_vis / 2);
                    for (pos, (_, iso)) in filtered_catalog.iter().enumerate().skip(start).take(rows_vis) {
                        let is_sel = pos == selected_iso_idx;
                        let (c_col, c_tag) = category_badge(&iso.category);
                        let sha_badge = if iso.sha256_url.is_some() {
                            format!("{EMERALD}✓SHA{RESET}")
                        } else {
                            format!("{MUTED}○RAW{RESET}")
                        };
                        let name_part = truncate_col(&format!("{} {}", iso.name, iso.version), (w - 32).max(16));
                        let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
                        let vis_str = format!("  [{c_tag}] {name_part:<w_name$}  {:>5.1}G  ✓SHA", iso.size_hint_gb, w_name = (w - 32).max(16));
                        let colored = if is_sel {
                            format!("{ptr} {c_col}[{c_tag}]{RESET} {BOLD}{CYAN}{name_part:<w_name$}{RESET}  {:>5.1}G  {sha_badge}", iso.size_hint_gb, w_name = (w - 32).max(16))
                        } else {
                            format!("{ptr} {c_col}[{c_tag}]{RESET} {name_part:<w_name$}  {:>5.1}G  {sha_badge}", iso.size_hint_gb, w_name = (w - 32).max(16))
                        };
                        frame.push_str(&format!(
                            "  {}\x1b[K\r\n",
                            box_row(&colored, vis_str.chars().count().min(w - 8), w - 4)
                        ));
                    }
                    let foot = "[Enter] Download + Verify to USB   [c] Category   [/] Search   [↑↓] Move";
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count(), w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
                }
                2 => {
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("USB Tools, Verification & Formatting", w - 4)));
                    for (i, tool) in TOOL_LABELS.iter().enumerate() {
                        let is_sel = i == selected_tool_idx;
                        let ptr = if is_sel { format!("{EMERALD}▶{RESET}") } else { " ".to_string() };
                        let extra = if i == 2 {
                            format!(" [FS: {:?}]", FS_CYCLE[fs_idx])
                        } else {
                            String::new()
                        };
                        let plain = format!(" {tool}{extra}");
                        let colored = if is_sel {
                            format!("{ptr}{BOLD}{CYAN}{plain}{RESET}")
                        } else {
                            format!("{ptr}{plain}")
                        };
                        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&colored, plain.chars().count() + 1, w - 4)));
                    }
                    let foot = "[Enter] Run Selected Tool   [f] Cycle Format FS (exFAT/FAT32/ext4/NTFS/UDF)";
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count(), w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
                }
                3 => {
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("Persistence, Profiles & Unattended Templates", w - 4)));
                    if let Some(ref m) = sel_mount {
                        let cfg = BootLoomConfig::load_from_drive(&PathBuf::from(m));
                        let summary = format!(
                            "ventoy.json: {} alias(es) • {} persistence • {} auto_install • {} blacklist",
                            cfg.menu_alias.len(),
                            cfg.persistence.len(),
                            cfg.auto_install.len(),
                            cfg.image_blacklist.len()
                        );
                        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&summary, summary.chars().count(), w - 4)));
                        if let Ok(prof) = BootLoomProfile::load_any(&PathBuf::from(m)) {
                            let pline = format!("Blueprint: '{}' ({} ISOs, {} apps)", prof.name, prof.iso_ids.len(), prof.app_ids.len());
                            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&pline, pline.chars().count(), w - 4)));
                        }
                    } else {
                        let msg = "Select a mounted USB drive to manage persistence.dat & bootloom.yaml.";
                        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{AMBER}{msg}{RESET}"), msg.chars().count(), w - 4)));
                    }
                    let psize = format!("Persistence size preset ([s] cycle): {} MB ext4", persist_sizes_mb[persist_gb_idx]);
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{CYAN}{psize}{RESET}"), psize.chars().count(), w - 4)));
                    let foot = "[p] Create persistence.dat   [e] Export bootloom.yaml   [w/u/k] Preview Win11/Ubuntu/KS";
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count(), w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
                }
                _ => {
                    let running = netboot_stops.is_some();
                    let state_str = if running {
                        format!("{EMERALD}● LIVE{RESET} HTTP :8080 (Range 206 + iPXE/wimboot) • TFTP UDP :6969")
                    } else {
                        format!("{MUTED}○ STOPPED{RESET} — Press [Enter] to start HTTP :8080 + TFTP :6969")
                    };
                    let dir = sel_mount.as_deref().unwrap_or(".");
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_top("LAN Netboot HTTP / iPXE / TFTP Server", w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&state_str, 58, w - 4)));
                    let dir_line = format!("Serving Directory: {}", truncate_col(dir, w - 26));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&dir_line, dir_line.chars().count(), w - 4)));
                    let max_logs = body_budget.saturating_sub(6).max(3);
                    let skip_n = netboot_logs.len().saturating_sub(max_logs);
                    if netboot_logs.is_empty() {
                        let empty = "(Waiting for client connections — PXE/iPXE clients will log here)";
                        frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{empty}{RESET}"), empty.chars().count(), w - 4)));
                    } else {
                        for l in netboot_logs.iter().skip(skip_n) {
                            let clean = truncate_col(l, w - 8);
                            frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&clean, clean.chars().count(), w - 4)));
                        }
                    }
                    let foot = "[Enter / Space] Start or Stop LAN Netboot Server   [x] Clear Logs";
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_row(&format!("{MUTED}{foot}{RESET}"), foot.chars().count(), w - 4)));
                    frame.push_str(&format!("  {}\x1b[K\r\n", box_bottom(w - 4)));
                }
            },
        }

        // Persistent Status + Live Gauge Footer
        frame.push_str("\x1b[K\r\n  ");
        if let Some((pct, ref label)) = active_task {
            let gauge = progress_bar(pct, 24);
            frame.push_str(&format!("{gauge}  {CYAN}{}{RESET}", truncate_col(label, w - 36)));
        } else {
            let s_col = if status_ok { EMERALD } else { RED };
            frame.push_str(&format!("{s_col}●{RESET} {}", truncate_col(&status, w - 6)));
        }
        frame.push_str("\x1b[K\r\n");
        frame.push_str("\x1b[J");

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

        // Modal input takes priority
        match &mut modal {
            ModalState::ConfirmInstall { device_id, upgrade } => {
                match ke.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        let dev = device_id.clone();
                        let upg = *upgrade;
                        modal = ModalState::None;
                        if let Some(res_dir) = find_core_resources_dir() {
                            let tx = bg_tx.clone();
                            active_task = Some((5, format!("Installing BootLoom on {dev}...")));
                            tokio::spawn(async move {
                                let tx_p = tx.clone();
                                let res = install_bootloom_bootloader(
                                    InstallBootLoomOptions {
                                        device_id: dev,
                                        non_destructive: upg,
                                        use_gpt: true,
                                        secure_boot: true,
                                        resources_dir: res_dir,
                                    },
                                    move |pct, lbl| {
                                        let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string()));
                                    },
                                )
                                .await;
                                let _ = tx.send(match res {
                                    Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                                    Err(e) => BgMsg::Finished { ok: false, msg: format!("Install failed: {e}"), refresh_drives: true },
                                });
                            });
                        } else {
                            status_ok = false;
                            status = "Cannot locate BootLoom resources/ directory.".to_string();
                        }
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        modal = ModalState::None;
                        status = "Cancelled BootLoom install.".to_string();
                    }
                    _ => {}
                }
                continue;
            }
            ModalState::ConfirmFormat { device_id, fs } => {
                match ke.code {
                    KeyCode::Char('y') | KeyCode::Char('Y') => {
                        let dev = device_id.clone();
                        let target_fs = *fs;
                        modal = ModalState::None;
                        let tx = bg_tx.clone();
                        active_task = Some((15, format!("Formatting {dev} ({target_fs:?})...")));
                        tokio::task::spawn_blocking(move || {
                            let res = format_usb_single_partition(&dev, target_fs, PartitionScheme::Gpt, "BootLoom");
                            let _ = tx.send(match res {
                                Ok(m) => BgMsg::Finished { ok: true, msg: m, refresh_drives: true },
                                Err(e) => BgMsg::Finished { ok: false, msg: format!("Format failed: {e}"), refresh_drives: true },
                            });
                        });
                    }
                    KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                        modal = ModalState::None;
                        status = "Cancelled format.".to_string();
                    }
                    _ => {}
                }
                continue;
            }
            ModalState::TextPreview { lines, scroll, .. } => {
                match ke.code {
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') => modal = ModalState::None,
                    KeyCode::Down | KeyCode::Char('j') => {
                        if *scroll + 1 < lines.len() {
                            *scroll += 1;
                        }
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        *scroll = scroll.saturating_sub(1);
                    }
                    _ => {}
                }
                continue;
            }
            ModalState::None => {}
        }

        // Catalog inline search mode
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

        match ke.code {
            KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => break,
            KeyCode::Tab | KeyCode::Right => tab = (tab + 1) % 5,
            KeyCode::Left | KeyCode::BackTab => tab = tab.checked_sub(1).unwrap_or(4),
            KeyCode::Char('1') => tab = 0,
            KeyCode::Char('2') => tab = 1,
            KeyCode::Char('3') => tab = 2,
            KeyCode::Char('4') => tab = 3,
            KeyCode::Char('5') => tab = 4,
            KeyCode::Char('h') | KeyCode::Char('?') => {
                modal = ModalState::TextPreview {
                    title: "Host Info, MOK Secure Boot & Shortcuts".into(),
                    lines: vec![
                        format!("Host       : {}", host_diag.hostname),
                        format!("CPU        : {}", host_diag.cpu_model),
                        format!("RAM        : {} MB", host_diag.ram_mb),
                        String::new(),
                        "UEFI Secure Boot MOK Enrollment:".into(),
                        "  1. On first BootLoom boot -> OK -> Enroll key from disk".into(),
                        "  2. Select VTOYEFI partition -> ENROLL_THIS_KEY_IN_MOKMANAGER.cer".into(),
                        "  3. Continue -> Yes -> Reboot (once per PC).".into(),
                        String::new(),
                        "Shortcuts  : 1-5/Tab tabs | ↑/↓ select | Enter run | r rescan | q quit".into(),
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
            KeyCode::Down => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = (selected_drive_idx + 1) % drives.len();
                } else if tab == 1 && !filtered_catalog.is_empty() {
                    selected_iso_idx = (selected_iso_idx + 1) % filtered_catalog.len();
                } else if tab == 2 {
                    selected_tool_idx = (selected_tool_idx + 1) % TOOL_LABELS.len();
                }
            }
            KeyCode::Char('j') if tab <= 2 => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = (selected_drive_idx + 1) % drives.len();
                } else if tab == 1 && !filtered_catalog.is_empty() {
                    selected_iso_idx = (selected_iso_idx + 1) % filtered_catalog.len();
                } else if tab == 2 {
                    selected_tool_idx = (selected_tool_idx + 1) % TOOL_LABELS.len();
                }
            }
            KeyCode::Up => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = selected_drive_idx.checked_sub(1).unwrap_or(drives.len() - 1);
                } else if tab == 1 && !filtered_catalog.is_empty() {
                    selected_iso_idx = selected_iso_idx.checked_sub(1).unwrap_or(filtered_catalog.len() - 1);
                } else if tab == 2 {
                    selected_tool_idx = selected_tool_idx.checked_sub(1).unwrap_or(TOOL_LABELS.len() - 1);
                }
            }
            KeyCode::Char('k') if tab <= 2 => {
                if tab == 0 && !drives.is_empty() {
                    selected_drive_idx = selected_drive_idx.checked_sub(1).unwrap_or(drives.len() - 1);
                } else if tab == 1 && !filtered_catalog.is_empty() {
                    selected_iso_idx = selected_iso_idx.checked_sub(1).unwrap_or(filtered_catalog.len() - 1);
                } else if tab == 2 {
                    selected_tool_idx = selected_tool_idx.checked_sub(1).unwrap_or(TOOL_LABELS.len() - 1);
                }
            }
            KeyCode::Char('c') if tab == 1 => {
                cat_filter = cat_filter.next();
                selected_iso_idx = 0;
            }
            KeyCode::Char('/') if tab == 1 => {
                search_mode = true;
            }
            KeyCode::Char('g') if tab == 0 => {
                if let Some(m) = sel_mount {
                    let rep = validate_uefi_boot_media(&PathBuf::from(m), None);
                    status_ok = rep.passed;
                    status = rep.summary;
                } else {
                    status_ok = false;
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char('f') if tab == 2 => {
                fs_idx = (fs_idx + 1) % FS_CYCLE.len();
            }
            KeyCode::Char('s') if tab == 3 => {
                persist_gb_idx = (persist_gb_idx + 1) % persist_sizes_mb.len();
            }
            KeyCode::Char('x') if tab == 4 => {
                netboot_logs.clear();
            }
            KeyCode::Char('p') if tab == 3 => {
                if active_task.is_some() {
                    continue;
                }
                if let Some(m) = sel_mount {
                    let size_mb = persist_sizes_mb[persist_gb_idx];
                    let script = find_core_resources_dir()
                        .map(|r| r.join("installer").join("CreatePersistentImg.sh"))
                        .unwrap_or_else(|| PathBuf::from("resources/installer/CreatePersistentImg.sh"));
                    let tx = bg_tx.clone();
                    active_task = Some((10, format!("Creating persistence.dat ({size_mb} MB)...")));
                    tokio::task::spawn_blocking(move || {
                        let tx_p = tx.clone();
                        let res = create_bootloom_persistence_with_progress(
                            &PathBuf::from(&m),
                            &script,
                            "persistence.dat",
                            size_mb,
                            "casper-rw",
                            "ext4",
                            None,
                            None,
                            None,
                            move |pct, lbl| {
                                let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string()));
                            },
                        );
                        let _ = tx.send(match res {
                            Ok(msg) => BgMsg::Finished { ok: true, msg, refresh_drives: false },
                            Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                        });
                    });
                } else {
                    status_ok = false;
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char('e') if tab == 3 => {
                if let Some(m) = sel_mount {
                    let root = PathBuf::from(&m);
                    let prof = BootLoomProfile {
                        name: "BootLoom TUI Blueprint".into(),
                        version: "1.0".into(),
                        iso_ids: Vec::new(),
                        persistence_mb: None,
                        app_ids: Vec::new(),
                        live_pkgs: Vec::new(),
                        linux_pm: "auto".into(),
                        config: BootLoomConfig::load_from_drive(&root),
                    };
                    match prof.save_yaml(&root.join("bootloom.yaml")) {
                        Ok(()) => {
                            status_ok = true;
                            status = format!("Saved {}", root.join("bootloom.yaml").display());
                        }
                        Err(e) => {
                            status_ok = false;
                            status = e;
                        }
                    }
                } else {
                    status_ok = false;
                    status = "Mount/select a USB drive first.".to_string();
                }
            }
            KeyCode::Char(ch @ ('w' | 'u' | 'k')) if tab == 3 => {
                let p = UnattendedParams {
                    username: String::new(),
                    password: String::new(),
                    hostname: "bootloom-node".into(),
                    timezone: "UTC".into(),
                    wifi_ssid: None,
                    wifi_password: None,
                    win11_bypass_tpm_ram_sb: true,
                    win11_bypass_nro: true,
                    disable_bitlocker: true,
                    disable_telemetry_bloat: true,
                    run_post_install_ps1: false,
                };
                let (title, body) = match ch {
                    'w' => ("Preview: Windows 11 autounattend.xml", generate_autounattend_xml(&p)),
                    'u' => ("Preview: Ubuntu Subiquity user-data", generate_ubuntu_autoinstall(&p)),
                    _ => ("Preview: Kickstart ks.cfg", generate_kickstart_cfg(&p)),
                };
                modal = ModalState::TextPreview {
                    title: title.into(),
                    lines: body.lines().map(str::to_string).collect(),
                    scroll: 0,
                };
            }
            KeyCode::Char(' ') | KeyCode::Enter if tab == 4 => {
                if let Some((tx_http, tx_tftp)) = netboot_stops.take() {
                    let _ = tx_http.send(());
                    let _ = tx_tftp.send(());
                    status_ok = true;
                    status = "Stopped BootLoom Netboot HTTP + TFTP servers.".to_string();
                } else {
                    let dir = sel_mount.map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
                    let assets_dir = find_core_resources_dir().map(|r| r.join("installer").join("ventoy"));
                    match (bind_netboot_listener(8080).await, bind_tftp_socket(6969).await) {
                        (Ok(http_ln), Ok(tftp_sk)) => {
                            let (tx_h, rx_h) = oneshot::channel();
                            let (tx_t, rx_t) = oneshot::channel();
                            let log1 = net_log_tx.clone();
                            let log2 = net_log_tx.clone();
                            let dir2 = dir.clone();
                            let assets2 = assets_dir.clone();
                            tokio::spawn(async move {
                                serve_netboot_with_assets(http_ln, dir2, 8080, assets2, Some(log1), rx_h).await;
                            });
                            let ipxe_krn = assets_dir
                                .as_ref()
                                .map(|d| d.join("ipxe.krn"))
                                .filter(|p| p.is_file());
                            tokio::spawn(async move {
                                serve_tftp_with_logs(tftp_sk, dir, 8080, ipxe_krn, Some(log2), rx_t).await;
                            });
                            netboot_stops = Some((tx_h, tx_t));
                            status_ok = true;
                            status = "Netboot running on HTTP :8080 + TFTP UDP :6969".to_string();
                        }
                        (Err(e), _) | (_, Err(e)) => {
                            status_ok = false;
                            status = format!("Failed to bind Netboot server: {e}");
                        }
                    }
                }
            }
            KeyCode::Enter => {
                if active_task.is_some() {
                    status_ok = false;
                    status = "Wait for the active background task to finish.".to_string();
                    continue;
                }
                if tab == 0 {
                    if let Some(drv) = sel_drive {
                        modal = ModalState::ConfirmInstall {
                            device_id: drv.id,
                            upgrade: drv.bootloom_installed,
                        };
                    }
                } else if tab == 1 {
                    if let Some((_, entry)) = filtered_catalog.get(selected_iso_idx).cloned() {
                        let iso = entry.clone();
                        let base = sel_mount
                            .map(PathBuf::from)
                            .unwrap_or_else(|| std::env::temp_dir().join("BootLoom-ISOs"));
                        let tx = bg_tx.clone();
                        active_task = Some((1, format!("Fetching {} -> {}...", iso.name, base.display())));
                        tokio::spawn(async move {
                            let tx_p = tx.clone();
                            let res = download_catalog_iso_verified(&iso.id, &base, None, None, move |p| {
                                let pct = (p.downloaded_bytes * 99)
                                    .checked_div(p.total_bytes)
                                    .map(|v| v.clamp(1, 99) as u8)
                                    .unwrap_or(50);
                                let _ = tx_p.send(BgMsg::Progress(
                                    pct,
                                    format!("{} ({:.1} MB/s)", iso.filename, p.speed_mbps),
                                ));
                            })
                            .await;
                            let _ = tx.send(match res {
                                Ok(r) => BgMsg::Finished { ok: true, msg: r.summary, refresh_drives: false },
                                Err(e) => BgMsg::Finished { ok: false, msg: format!("Download error: {e}"), refresh_drives: false },
                            });
                        });
                    }
                } else if tab == 2 {
                    match selected_tool_idx {
                        0 => {
                            if let Some(m) = sel_mount {
                                let rep = validate_uefi_boot_media(&PathBuf::from(m), None);
                                status_ok = rep.passed;
                                status = rep.summary;
                            } else {
                                status_ok = false;
                                status = "Mount/select a USB drive first.".to_string();
                            }
                        }
                        1 => {
                            if let Some(m) = sel_mount {
                                let tx = bg_tx.clone();
                                active_task = Some((1, "Running 256 MB fake-flash test...".to_string()));
                                tokio::task::spawn_blocking(move || {
                                    let tx_p = tx.clone();
                                    let res = verify_usb_flash(&PathBuf::from(m), 256, move |vp| {
                                        let _ = tx_p.send(BgMsg::Progress(vp.pct, vp.phase));
                                    });
                                    let _ = tx.send(match res {
                                        Ok(rep) => BgMsg::Finished { ok: rep.passed, msg: rep.summary, refresh_drives: false },
                                        Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                                    });
                                });
                            } else {
                                status_ok = false;
                                status = "Mount/select a USB drive first.".to_string();
                            }
                        }
                        2 => {
                            if let Some(drv) = sel_drive {
                                modal = ModalState::ConfirmFormat {
                                    device_id: drv.id,
                                    fs: FS_CYCLE[fs_idx],
                                };
                            }
                        }
                        3 => {
                            if let Some(m) = sel_mount {
                                match pack_host_drivers(&PathBuf::from(m)) {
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
                                status = "Mount/select a USB drive first.".to_string();
                            }
                        }
                        4 => {
                            if let Some(m) = sel_mount {
                                match export_diag_bundle(&PathBuf::from(m)) {
                                    Ok((msg, _)) => {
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
                                status = "Mount/select a USB drive first.".to_string();
                            }
                        }
                        _ => {
                            if let Some(master_m) = sel_mount {
                                let dests: Vec<PathBuf> = drives
                                    .iter()
                                    .filter_map(|d| d.mountpoints.first())
                                    .filter(|p| p.as_str() != master_m)
                                    .map(PathBuf::from)
                                    .collect();
                                if dests.is_empty() {
                                    status_ok = false;
                                    status = "Need at least one other mounted USB drive to clone into.".to_string();
                                } else {
                                    let tx = bg_tx.clone();
                                    active_task = Some((1, format!("Cloning master USB to {} drive(s)...", dests.len())));
                                    tokio::task::spawn_blocking(move || {
                                        let tx_p = tx.clone();
                                        let res = clone_bootloom_usb_dirs(&PathBuf::from(master_m), &dests, move |pct, lbl| {
                                            let _ = tx_p.send(BgMsg::Progress(pct, lbl.to_string()));
                                        });
                                        let _ = tx.send(match res {
                                            Ok(rep) => BgMsg::Finished {
                                                ok: true,
                                                msg: format!("Cloned {} file(s) to {} drive(s)", rep.files_copied, rep.targets_ok),
                                                refresh_drives: false,
                                            },
                                            Err(e) => BgMsg::Finished { ok: false, msg: e, refresh_drives: false },
                                        });
                                    });
                                }
                            } else {
                                status_ok = false;
                                status = "Mount/select a master USB drive first.".to_string();
                            }
                        }
                    }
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
                            status = "Launched QEMU UEFI sandbox boot test.".to_string();
                        }
                        Err(e) => {
                            status_ok = false;
                            status = e;
                        }
                    }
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
