use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum AppCategory {
    DevTools,
    Browsers,
    Utilities,
    Security,
    Media,
    Runtimes,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AppCatalogEntry {
    pub id: String,
    pub name: String,
    pub category: AppCategory,
    pub description: String,
    pub winget_id: Option<String>,
    pub linux_apt: Option<String>,
    pub linux_dnf: Option<String>,
    pub linux_pacman: Option<String>,
    pub popular: bool,
}

#[allow(clippy::too_many_arguments)]
fn app(
    id: &str,
    name: &str,
    category: AppCategory,
    description: &str,
    winget_id: Option<&str>,
    linux_apt: Option<&str>,
    linux_dnf: Option<&str>,
    linux_pacman: Option<&str>,
    popular: bool,
) -> AppCatalogEntry {
    AppCatalogEntry {
        id: id.to_string(),
        name: name.to_string(),
        category,
        description: description.to_string(),
        winget_id: winget_id.map(str::to_string),
        linux_apt: linux_apt.map(str::to_string),
        linux_dnf: linux_dnf.map(str::to_string),
        linux_pacman: linux_pacman.map(str::to_string),
        popular,
    }
}

pub fn curated_app_catalog() -> Vec<AppCatalogEntry> {
    vec![
        // Dev Tools
        app(
            "vscode",
            "Visual Studio Code",
            AppCategory::DevTools,
            "Popular extensible code editor with integrated terminal & Git support.",
            Some("Microsoft.VisualStudioCode"),
            Some("code"),
            Some("code"),
            Some("visual-studio-code-bin"),
            true,
        ),
        app(
            "git",
            "Git",
            AppCategory::DevTools,
            "Distributed version control CLI & credential helpers.",
            Some("Git.Git"),
            Some("git"),
            Some("git"),
            Some("git"),
            true,
        ),
        app(
            "docker",
            "Docker",
            AppCategory::DevTools,
            "Container runtime & CLI (Docker Desktop on Windows / Docker Engine on Linux).",
            Some("Docker.DockerDesktop"),
            Some("docker.io"),
            Some("docker"),
            Some("docker"),
            false,
        ),
        app(
            "neovim",
            "Neovim",
            AppCategory::DevTools,
            "Hyperextensible Vim-based terminal text editor.",
            Some("Neovim.Neovim"),
            Some("neovim"),
            Some("neovim"),
            Some("neovim"),
            false,
        ),
        app(
            "win-terminal",
            "Windows Terminal / Alacritty",
            AppCategory::DevTools,
            "Modern GPU-accelerated tabbed terminal emulator.",
            Some("Microsoft.WindowsTerminal"),
            Some("alacritty"),
            Some("alacritty"),
            Some("alacritty"),
            true,
        ),
        app(
            "dbeaver",
            "DBeaver Community",
            AppCategory::DevTools,
            "Universal SQL database GUI for Postgres, MySQL, SQLite, and more.",
            Some("dbeaver.dbeaver"),
            None,
            None,
            Some("dbeaver"),
            false,
        ),
        // Browsers
        app(
            "firefox",
            "Mozilla Firefox",
            AppCategory::Browsers,
            "Fast open-source privacy-respecting web browser.",
            Some("Mozilla.Firefox"),
            Some("firefox"),
            Some("firefox"),
            Some("firefox"),
            true,
        ),
        app(
            "chrome",
            "Google Chrome",
            AppCategory::Browsers,
            "Widely supported Chromium browser with Google sync.",
            Some("Google.Chrome"),
            None,
            None,
            None,
            false,
        ),
        app(
            "brave",
            "Brave Browser",
            AppCategory::Browsers,
            "Chromium-based browser with built-in ad & tracker blocking.",
            Some("Brave.Brave"),
            None,
            None,
            Some("brave-bin"),
            false,
        ),
        app(
            "chromium",
            "Chromium",
            AppCategory::Browsers,
            "Open-source upstream browser project behind Chrome & Edge.",
            Some("Hibbiki.Chromium"),
            Some("chromium"),
            Some("chromium"),
            Some("chromium"),
            false,
        ),
        // Utilities
        app(
            "7zip",
            "7-Zip / p7zip",
            AppCategory::Utilities,
            "High-ratio archive manager supporting 7z, ZIP, ISO, WIM, TAR, XZ.",
            Some("7zip.7zip"),
            Some("p7zip-full"),
            Some("p7zip"),
            Some("7zip"),
            true,
        ),
        app(
            "powertoys",
            "Microsoft PowerToys",
            AppCategory::Utilities,
            "FancyZones window tiling, PowerToys Run launcher, & color picker.",
            Some("Microsoft.PowerToys"),
            None,
            None,
            None,
            true,
        ),
        app(
            "everything",
            "Everything Search / ripgrep + fzf",
            AppCategory::Utilities,
            "Instant filesystem & text search utilities for Windows and Linux.",
            Some("voidtools.Everything"),
            Some("ripgrep fzf"),
            Some("ripgrep fzf"),
            Some("ripgrep fzf"),
            false,
        ),
        app(
            "notepadpp",
            "Notepad++ / Geany",
            AppCategory::Utilities,
            "Lightweight fast text & hex/log editor for quick system tweaks.",
            Some("Notepad++.Notepad++"),
            Some("geany"),
            Some("geany"),
            Some("geany"),
            false,
        ),
        app(
            "btop",
            "Sysinternals / btop++",
            AppCategory::Utilities,
            "Hardware, CPU, disk, and process resource monitor toolkit.",
            Some("Microsoft.Sysinternals.Suite"),
            Some("btop htop"),
            Some("btop htop"),
            Some("btop htop"),
            true,
        ),
        app(
            "rclone",
            "Rclone",
            AppCategory::Utilities,
            "Rsync for cloud storage, S3, SFTP, and encrypted off-site backups.",
            Some("Rclone.Rclone"),
            Some("rclone"),
            Some("rclone"),
            Some("rclone"),
            false,
        ),
        app(
            "fastfetch",
            "Fastfetch",
            AppCategory::Utilities,
            "Fast neofetch-like system & hardware summary banner CLI.",
            Some("Fastfetch-cli.Fastfetch"),
            Some("fastfetch"),
            Some("fastfetch"),
            Some("fastfetch"),
            false,
        ),
        // Security & Network
        app(
            "tailscale",
            "Tailscale",
            AppCategory::Security,
            "Zero-config WireGuard mesh VPN for remote SSH/RDP access.",
            Some("Tailscale.Tailscale"),
            None,
            None,
            Some("tailscale"),
            true,
        ),
        app(
            "wireguard",
            "WireGuard",
            AppCategory::Security,
            "Fast, modern, audited kernel VPN tunnel client & tools.",
            Some("WireGuard.WireGuard"),
            Some("wireguard-tools"),
            Some("wireguard-tools"),
            Some("wireguard-tools"),
            false,
        ),
        app(
            "bitwarden",
            "Bitwarden",
            AppCategory::Security,
            "Open-source encrypted password manager desktop client.",
            Some("Bitwarden.Bitwarden"),
            None,
            None,
            Some("bitwarden"),
            false,
        ),
        app(
            "keepassxc",
            "KeePassXC",
            AppCategory::Security,
            "Offline local-database password manager compatible with USB vaults.",
            Some("KeePassXCTeam.KeePassXC"),
            Some("keepassxc"),
            Some("keepassxc"),
            Some("keepassxc"),
            true,
        ),
        app(
            "wireshark",
            "Wireshark",
            AppCategory::Security,
            "Deep packet capture & network protocol troubleshooting analyzer.",
            Some("WiresharkFoundation.Wireshark"),
            Some("wireshark"),
            Some("wireshark"),
            Some("wireshark-qt"),
            false,
        ),
        app(
            "nmap",
            "Nmap",
            AppCategory::Security,
            "LAN port scanner, host discovery, and security auditing CLI.",
            Some("Insecure.Nmap"),
            Some("nmap"),
            Some("nmap"),
            Some("nmap"),
            false,
        ),
        // Media & Docs
        app(
            "vlc",
            "VLC Media Player",
            AppCategory::Media,
            "Cross-platform multimedia player supporting virtually all codecs.",
            Some("VideoLAN.VLC"),
            Some("vlc"),
            Some("vlc"),
            Some("vlc"),
            true,
        ),
        app(
            "obs",
            "OBS Studio",
            AppCategory::Media,
            "Screen recording, hardware capture, and live streaming studio.",
            Some("OBSProject.OBSStudio"),
            Some("obs-studio"),
            Some("obs-studio"),
            Some("obs-studio"),
            false,
        ),
        app(
            "libreoffice",
            "LibreOffice",
            AppCategory::Media,
            "Full open-source office suite (Writer, Calc, Impress).",
            Some("TheDocumentFoundation.LibreOffice"),
            Some("libreoffice"),
            Some("libreoffice"),
            Some("libreoffice-fresh"),
            false,
        ),
        app(
            "sharex",
            "ShareX / Flameshot",
            AppCategory::Media,
            "Annotate screenshots & capture workflows fast.",
            Some("ShareX.ShareX"),
            Some("flameshot"),
            Some("flameshot"),
            Some("flameshot"),
            false,
        ),
        // Runtimes & CLI
        app(
            "python3",
            "Python 3",
            AppCategory::Runtimes,
            "Python interpreter & pip tooling for automation scripts.",
            Some("Python.Python.3.12"),
            Some("python3 python3-pip"),
            Some("python3 python3-pip"),
            Some("python python-pip"),
            true,
        ),
        app(
            "nodejs",
            "Node.js LTS",
            AppCategory::Runtimes,
            "JavaScript runtime & npm package manager.",
            Some("OpenJS.NodeJS.LTS"),
            Some("nodejs npm"),
            Some("nodejs npm"),
            Some("nodejs npm"),
            false,
        ),
        app(
            "curl-wget",
            "cURL / wget / jq",
            AppCategory::Runtimes,
            "Essential HTTP & JSON CLI utilities for provisioning scripts.",
            Some("jqlang.jq"),
            Some("curl wget jq"),
            Some("curl wget jq"),
            Some("curl wget jq"),
            true,
        ),
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LivePackageResult {
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SelectedLivePkg {
    pub id: String,
    pub source: String,
}

fn encode_query_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else if b == b' ' {
            out.push_str("%20");
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

async fn fetch_json(req: reqwest::RequestBuilder, label: &str) -> Result<serde_json::Value, String> {
    let text = req
        .send()
        .await
        .map_err(|e| format!("{label} request failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("{label} HTTP error: {e}"))?
        .text()
        .await
        .map_err(|e| format!("{label} read failed: {e}"))?;
    serde_json::from_str(&text).map_err(|e| format!("{label} JSON error: {e}"))
}

/// Search live package repositories for Windows (`winget`) or Linux (`pacman`, `aur`, `apt`, `dnf`, `flatpak`).
pub async fn search_live_packages(
    query: &str,
    manager: &str,
) -> Result<Vec<LivePackageResult>, String> {
    let q = query.trim();
    if q.len() < 2 {
        return Err("Enter at least 2 characters to search packages.".to_string());
    }

    let client = reqwest::Client::builder()
        .user_agent("BootLoom/0.1 (Linux; UEFI-Multiboot)")
        .connect_timeout(std::time::Duration::from_secs(10))
        .build()
        .map_err(|e| e.to_string())?;
    let enc = encode_query_component(q);

    match manager {
        "winget" => {
            let url = format!("https://api.winget.run/v2/packages?query={enc}&take=20");
            let val = fetch_json(client.get(&url), "Winget").await?;

            let mut out = Vec::new();
            if let Some(arr) = val.get("Packages").and_then(|v| v.as_array()) {
                for item in arr.iter().take(20) {
                    let id = item.get("Id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if id.is_empty() {
                        continue;
                    }
                    let latest = item.get("Latest");
                    let name = latest
                        .and_then(|l| l.get("Name"))
                        .and_then(|v| v.as_str())
                        .unwrap_or(&id)
                        .to_string();
                    let desc = latest
                        .and_then(|l| l.get("Description"))
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .lines()
                        .next()
                        .unwrap_or("")
                        .to_string();
                    let version = item
                        .get("Versions")
                        .and_then(|v| v.as_array())
                        .and_then(|v| v.first())
                        .and_then(|v| v.as_str())
                        .unwrap_or("latest")
                        .to_string();
                    out.push(LivePackageResult {
                        id,
                        name,
                        version,
                        description: desc,
                        source: "winget".to_string(),
                    });
                }
            }
            Ok(out)
        }
        "pacman" => {
            let url = format!("https://archlinux.org/packages/search/json/?q={enc}");
            let val = fetch_json(client.get(&url), "Arch Linux").await?;

            let mut out = Vec::new();
            let mut seen = std::collections::HashSet::new();
            if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
                for item in arr {
                    let pkgname = item.get("pkgname").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if pkgname.is_empty() || !seen.insert(pkgname.clone()) {
                        continue;
                    }
                    let repo = item.get("repo").and_then(|v| v.as_str()).unwrap_or("extra");
                    let pkgver = item.get("pkgver").and_then(|v| v.as_str()).unwrap_or("");
                    let pkgdesc = item.get("pkgdesc").and_then(|v| v.as_str()).unwrap_or("");
                    out.push(LivePackageResult {
                        id: pkgname.clone(),
                        name: pkgname,
                        version: format!("{repo} • {pkgver}"),
                        description: pkgdesc.to_string(),
                        source: "pacman".to_string(),
                    });
                    if out.len() >= 25 {
                        break;
                    }
                }
            }
            Ok(out)
        }
        "aur" => {
            let url = format!("https://aur.archlinux.org/rpc/v5/search/{enc}");
            let val = fetch_json(client.get(&url), "AUR").await?;

            let mut out = Vec::new();
            if let Some(arr) = val.get("results").and_then(|v| v.as_array()) {
                for item in arr.iter().take(25) {
                    let name = item.get("Name").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if name.is_empty() {
                        continue;
                    }
                    let ver = item.get("Version").and_then(|v| v.as_str()).unwrap_or("");
                    let desc = item.get("Description").and_then(|v| v.as_str()).unwrap_or("");
                    out.push(LivePackageResult {
                        id: name.clone(),
                        name,
                        version: format!("AUR • {ver}"),
                        description: desc.to_string(),
                        source: "aur".to_string(),
                    });
                }
            }
            Ok(out)
        }
        "apt" | "dnf" => {
            let (inrepo, match_prefix) = if manager == "apt" {
                ("ubuntu_24_04", "ubuntu_")
            } else {
                ("fedora_41", "fedora_")
            };
            let url = format!("https://repology.org/api/v1/projects/?search={enc}&inrepo={inrepo}");
            let val = fetch_json(client.get(&url), "Repology").await?;

            let mut out = Vec::new();
            if let Some(map) = val.as_object() {
                for (proj, entries_val) in map {
                    if let Some(entries) = entries_val.as_array() {
                        let picked = entries
                            .iter()
                            .find(|p| p.get("repo").and_then(|r| r.as_str()).unwrap_or("").starts_with(match_prefix))
                            .or_else(|| entries.first());
                        if let Some(p) = picked {
                            let pkg = p
                                .get("visiblename")
                                .or_else(|| p.get("srcname"))
                                .and_then(|v| v.as_str())
                                .unwrap_or(proj)
                                .to_string();
                            let ver = p.get("version").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            let desc = p.get("summary").and_then(|v| v.as_str()).unwrap_or("").to_string();
                            out.push(LivePackageResult {
                                id: pkg.clone(),
                                name: pkg,
                                version: ver,
                                description: desc,
                                source: manager.to_string(),
                            });
                            if out.len() >= 25 {
                                break;
                            }
                        }
                    }
                }
            }
            Ok(out)
        }
        "flatpak" => {
            let body = serde_json::json!({ "query": q, "hits_per_page": 20 }).to_string();
            let req = client
                .post("https://flathub.org/api/v2/search")
                .header("Content-Type", "application/json")
                .body(body);
            let val = fetch_json(req, "Flathub").await?;

            let mut out = Vec::new();
            if let Some(arr) = val.get("hits").and_then(|v| v.as_array()) {
                for item in arr.iter().take(20) {
                    let app_id = item.get("app_id").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    if app_id.is_empty() {
                        continue;
                    }
                    let name = item.get("name").and_then(|v| v.as_str()).unwrap_or(&app_id).to_string();
                    let summary = item.get("summary").and_then(|v| v.as_str()).unwrap_or("").to_string();
                    out.push(LivePackageResult {
                        id: app_id,
                        name,
                        version: "Flathub".to_string(),
                        description: summary,
                        source: "flatpak".to_string(),
                    });
                }
            }
            Ok(out)
        }
        _ => Err(format!("Unsupported package manager: {manager}")),
    }
}

fn sanitize_pkg_id(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() || s.len() > 128 || s.starts_with('-') {
        return None;
    }
    if s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '@' | ':' | '/' | '-')) {
        Some(s.to_string())
    } else {
        None
    }
}

fn ps_single_quote_escape(s: &str) -> String {
    s.replace('\'', "''")
}

/// Generate a Windows PowerShell post-install script using selected catalog apps or raw winget IDs.
pub fn generate_windows_bootstrap(apps: &[String]) -> String {
    generate_windows_bootstrap_targeted(apps, &[], "")
}

pub fn generate_windows_bootstrap_with_extra(apps: &[String], extra_cmds: &str) -> String {
    generate_windows_bootstrap_targeted(apps, &[], extra_cmds)
}

pub fn generate_windows_bootstrap_targeted(
    apps: &[String],
    live_pkgs: &[SelectedLivePkg],
    extra_cmds: &str,
) -> String {
    let catalog = curated_app_catalog();
    let mut out = String::from(
        "# BootLoom Post-Install Bootstrapper (Windows PowerShell)\n$ErrorActionPreference = 'Continue'\n",
    );
    for id in apps {
        if let Some(entry) = catalog.iter().find(|e| e.id == *id) {
            if let Some(wg) = &entry.winget_id {
                if let Some(safe_id) = sanitize_pkg_id(wg) {
                    out.push_str(&format!(
                        "Write-Host 'Installing {}...'\nwinget install --id '{}' -e --silent --accept-package-agreements --accept-source-agreements\n",
                        ps_single_quote_escape(&entry.name),
                        ps_single_quote_escape(&safe_id)
                    ));
                }
            }
        }
    }
    for pkg in live_pkgs.iter().filter(|p| p.source == "winget") {
        if let Some(safe_id) = sanitize_pkg_id(&pkg.id) {
            out.push_str(&format!(
                "winget install --id '{}' -e --silent --accept-package-agreements --accept-source-agreements\n",
                ps_single_quote_escape(&safe_id)
            ));
        }
    }
    let trimmed = extra_cmds.trim();
    if !trimmed.is_empty() {
        out.push_str("\n# Custom Post-Install Commands / Dotfiles\n");
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

/// Generate a cross-distro Linux post-install shell script (supports apt, dnf, pacman, aur, flatpak).
pub fn generate_linux_bootstrap(apps: &[String]) -> String {
    generate_linux_bootstrap_targeted(apps, &[], "auto", "")
}

pub fn generate_linux_bootstrap_with_extra(apps: &[String], extra_cmds: &str) -> String {
    generate_linux_bootstrap_targeted(apps, &[], "auto", extra_cmds)
}

pub fn generate_linux_bootstrap_targeted(
    apps: &[String],
    live_pkgs: &[SelectedLivePkg],
    linux_pm: &str,
    extra_cmds: &str,
) -> String {
    let catalog = curated_app_catalog();
    let mut apt_pkgs = Vec::new();
    let mut dnf_pkgs = Vec::new();
    let mut pacman_pkgs = Vec::new();
    let mut aur_pkgs = Vec::new();
    let mut flatpak_pkgs = Vec::new();

    for id in apps {
        if let Some(entry) = catalog.iter().find(|e| e.id == *id) {
            if let Some(p) = &entry.linux_apt {
                apt_pkgs.push(p.clone());
            }
            if let Some(p) = &entry.linux_dnf {
                dnf_pkgs.push(p.clone());
            }
            if let Some(p) = &entry.linux_pacman {
                pacman_pkgs.push(p.clone());
            }
        }
    }

    for pkg in live_pkgs {
        let Some(safe_id) = sanitize_pkg_id(&pkg.id) else {
            continue;
        };
        match pkg.source.as_str() {
            "pacman" => pacman_pkgs.push(safe_id),
            "aur" => aur_pkgs.push(safe_id),
            "apt" => apt_pkgs.push(safe_id),
            "dnf" => dnf_pkgs.push(safe_id),
            "flatpak" => flatpak_pkgs.push(safe_id),
            _ => {}
        }
    }

    let mut out = format!("#!/usr/bin/env bash\nset -e\n\necho \"[BootLoom] Installing Linux apps (mode: {linux_pm})...\"\n");
    match linux_pm {
        "pacman" => {
            if !pacman_pkgs.is_empty() {
                out.push_str(&format!("sudo pacman -Sy --noconfirm --needed {}\n", pacman_pkgs.join(" ")));
            }
            if !aur_pkgs.is_empty() {
                out.push_str(&format!(
                    "if command -v paru >/dev/null 2>&1; then paru -S --noconfirm --needed {0}; elif command -v yay >/dev/null 2>&1; then yay -S --noconfirm --needed {0}; fi\n",
                    aur_pkgs.join(" ")
                ));
            }
        }
        "apt" => {
            if !apt_pkgs.is_empty() {
                out.push_str(&format!("sudo apt-get update && sudo apt-get install -y {}\n", apt_pkgs.join(" ")));
            }
        }
        "dnf" => {
            if !dnf_pkgs.is_empty() {
                out.push_str(&format!("sudo dnf install -y {}\n", dnf_pkgs.join(" ")));
            }
        }
        "flatpak" => {
            if !flatpak_pkgs.is_empty() {
                out.push_str(&format!("flatpak install -y flathub {}\n", flatpak_pkgs.join(" ")));
            }
        }
        _ => {
            out.push_str(&format!(
                "if command -v pacman >/dev/null 2>&1; then\n  {}\nelif command -v apt-get >/dev/null 2>&1; then\n  {}\nelif command -v dnf >/dev/null 2>&1; then\n  {}\nfi\n",
                if pacman_pkgs.is_empty() { ":".to_string() } else { format!("sudo pacman -Sy --noconfirm --needed {}", pacman_pkgs.join(" ")) },
                if apt_pkgs.is_empty() { ":".to_string() } else { format!("sudo apt-get update && sudo apt-get install -y {}", apt_pkgs.join(" ")) },
                if dnf_pkgs.is_empty() { ":".to_string() } else { format!("sudo dnf install -y {}", dnf_pkgs.join(" ")) },
            ));
            if !aur_pkgs.is_empty() {
                out.push_str(&format!(
                    "if command -v paru >/dev/null 2>&1; then paru -S --noconfirm --needed {0}; elif command -v yay >/dev/null 2>&1; then yay -S --noconfirm --needed {0}; fi\n",
                    aur_pkgs.join(" ")
                ));
            }
        }
    }

    if linux_pm != "flatpak" && !flatpak_pkgs.is_empty() {
        out.push_str(&format!(
            "if command -v flatpak >/dev/null 2>&1; then\n  flatpak install -y flathub {}\nfi\n",
            flatpak_pkgs.join(" ")
        ));
    }

    let trimmed = extra_cmds.trim();
    if !trimmed.is_empty() {
        out.push_str("\n# Custom Post-Install Commands / Dotfiles\n");
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

/// Save generated `post-install.ps1` and `setup.sh` scripts into `<usb_root>/BootLoom-Apps`.
pub fn write_post_install_scripts_to_usb(
    usb_root: &Path,
    ps1: &str,
    sh: &str,
) -> Result<String, String> {
    let apps_dir = usb_root.join("BootLoom-Apps");
    std::fs::create_dir_all(&apps_dir).map_err(|e| format!("Cannot create BootLoom-Apps: {e}"))?;
    let ps1_path = apps_dir.join("post-install.ps1");
    let sh_path = apps_dir.join("setup.sh");
    std::fs::write(&ps1_path, ps1).map_err(|e| e.to_string())?;
    std::fs::write(&sh_path, sh).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&sh_path, std::fs::Permissions::from_mode(0o755));
    }
    Ok(format!(
        "Saved post-install.ps1 & setup.sh to {}",
        apps_dir.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_windows_and_linux_targeted_scripts() {
        let win = generate_windows_bootstrap_targeted(
            &["git".into()],
            &[SelectedLivePkg {
                id: "Mozilla.Firefox".into(),
                source: "winget".into(),
            }],
            "",
        );
        assert!(win.contains("winget install"));
        assert!(win.contains("Mozilla.Firefox"));

        let lin = generate_linux_bootstrap_targeted(
            &["git".into()],
            &[SelectedLivePkg {
                id: "neovim".into(),
                source: "pacman".into(),
            }],
            "pacman",
            "echo done",
        );
        assert!(lin.contains("sudo pacman -Sy"));
        assert!(lin.contains("neovim"));
        assert!(lin.contains("echo done"));
    }
}
