use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IsoCategory {
    Linux,
    Windows,
    Rescue,
    Bsd,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoEntry {
    pub id: String,
    pub name: String,
    pub version: String,
    pub category: IsoCategory,
    pub filename: String,
    pub description: String,
    pub url: String,
    pub sha256_url: Option<String>,
    pub size_hint_gb: f32,
}

#[allow(clippy::too_many_arguments)]
fn iso(
    id: &str,
    name: &str,
    version: &str,
    category: IsoCategory,
    filename: &str,
    description: &str,
    url: &str,
    sha256_url: Option<&str>,
    size_hint_gb: f32,
) -> IsoEntry {
    IsoEntry {
        id: id.to_string(),
        name: name.to_string(),
        version: version.to_string(),
        category,
        filename: filename.to_string(),
        description: description.to_string(),
        url: url.to_string(),
        sha256_url: sha256_url.map(str::to_string),
        size_hint_gb,
    }
}

pub fn curated_catalog() -> Vec<IsoEntry> {
    vec![
        // ==================== LINUX ====================
        iso(
            "ubuntu-26.04",
            "Ubuntu Desktop",
            "26.04.1 LTS",
            IsoCategory::Linux,
            "ubuntu-26.04.1-desktop-amd64.iso",
            "Latest Ubuntu Desktop long-term support release with GNOME.",
            "https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-desktop-amd64.iso",
            Some("https://releases.ubuntu.com/26.04.1/SHA256SUMS"),
            6.0,
        ),
        iso(
            "ubuntu-24.04",
            "Ubuntu Desktop LTS",
            "24.04.5.1 LTS",
            IsoCategory::Linux,
            "ubuntu-24.04.5.1-desktop-amd64.iso",
            "Previous Noble Numbat LTS desktop release for legacy compatibility.",
            "https://releases.ubuntu.com/24.04/ubuntu-24.04.5.1-desktop-amd64.iso",
            Some("https://releases.ubuntu.com/24.04/SHA256SUMS"),
            5.8,
        ),
        iso(
            "ubuntu-server",
            "Ubuntu Server",
            "26.04.1 LTS",
            IsoCategory::Linux,
            "ubuntu-26.04.1-live-server-amd64.iso",
            "Headless LTS server installer with Cloud-Init & Subiquity autoinstall.",
            "https://releases.ubuntu.com/26.04.1/ubuntu-26.04.1-live-server-amd64.iso",
            Some("https://releases.ubuntu.com/26.04.1/SHA256SUMS"),
            2.7,
        ),
        iso(
            "linux-mint",
            "Linux Mint Cinnamon",
            "27",
            IsoCategory::Linux,
            "linuxmint-27-cinnamon-64bit.iso",
            "Polished desktop Linux with Cinnamon, codecs, and beginner-friendly tools.",
            "https://mirrors.edge.kernel.org/linuxmint/stable/27/linuxmint-27-cinnamon-64bit.iso",
            Some("https://mirrors.edge.kernel.org/linuxmint/stable/27/sha256sum.txt"),
            3.1,
        ),
        iso(
            "debian-live",
            "Debian Live GNOME",
            "13.8.0",
            IsoCategory::Linux,
            "debian-live-13.8.0-amd64-gnome.iso",
            "Rock-solid universal Linux live desktop & installer image.",
            "https://cdimage.debian.org/debian-cd/current-live/amd64/iso-hybrid/debian-live-13.8.0-amd64-gnome.iso",
            Some("https://cdimage.debian.org/debian-cd/current-live/amd64/iso-hybrid/SHA256SUMS"),
            3.6,
        ),
        iso(
            "debian-netinst",
            "Debian Netinst",
            "13.8.0",
            IsoCategory::Linux,
            "debian-13.8.0-amd64-netinst.iso",
            "Minimal network installer CD for lightweight server & custom installs.",
            "https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/debian-13.8.0-amd64-netinst.iso",
            Some("https://cdimage.debian.org/debian-cd/current/amd64/iso-cd/SHA256SUMS"),
            0.7,
        ),
        iso(
            "fedora-ws",
            "Fedora Workstation",
            "45",
            IsoCategory::Linux,
            "Fedora-Workstation-Live-45-1.4.x86_64.iso",
            "Cutting-edge GNOME desktop with Wayland, PipeWire, and systemd-boot.",
            "https://download.fedoraproject.org/pub/fedora/linux/releases/45/Workstation/x86_64/iso/Fedora-Workstation-Live-45-1.4.x86_64.iso",
            Some("https://download.fedoraproject.org/pub/fedora/linux/releases/45/Workstation/x86_64/iso/Fedora-Workstation-45-1.4-x86_64-CHECKSUM"),
            2.7,
        ),
        iso(
            "fedora-kde",
            "Fedora KDE Desktop",
            "45",
            IsoCategory::Linux,
            "Fedora-KDE-Desktop-Live-45-1.4.x86_64.iso",
            "Official Fedora spin powered by KDE Plasma desktop.",
            "https://download.fedoraproject.org/pub/fedora/linux/releases/45/KDE/x86_64/iso/Fedora-KDE-Desktop-Live-45-1.4.x86_64.iso",
            Some("https://download.fedoraproject.org/pub/fedora/linux/releases/45/KDE/x86_64/iso/Fedora-KDE-45-1.4-x86_64-CHECKSUM"),
            3.3,
        ),
        iso(
            "arch-linux",
            "Arch Linux",
            "Latest",
            IsoCategory::Linux,
            "archlinux-x86_64.iso",
            "Minimal, rolling-release Linux distribution with archinstall guided setup.",
            "https://geo.mirror.pkgbuild.com/iso/latest/archlinux-x86_64.iso",
            Some("https://geo.mirror.pkgbuild.com/iso/latest/sha256sums.txt"),
            1.2,
        ),
        iso(
            "cachyos",
            "CachyOS Desktop",
            "Latest",
            IsoCategory::Linux,
            "cachyos-desktop-linux-latest.iso",
            "Performance-tuned Arch-based desktop with x86-64-v3/v4 optimized packages.",
            "https://mirror.cachyos.org/ISO/desktop/cachyos-desktop-linux-latest.iso",
            None,
            2.6,
        ),
        iso(
            "opensuse-tw",
            "openSUSE Tumbleweed",
            "Rolling",
            IsoCategory::Linux,
            "openSUSE-Tumbleweed-DVD-x86_64-Current.iso",
            "Tested rolling-release Linux DVD installer with Btrfs snapshots & YaST.",
            "https://download.opensuse.org/tumbleweed/iso/openSUSE-Tumbleweed-DVD-x86_64-Current.iso",
            Some("https://download.opensuse.org/tumbleweed/iso/openSUSE-Tumbleweed-DVD-x86_64-Current.iso.sha256"),
            4.4,
        ),
        iso(
            "pop-os",
            "Pop!_OS",
            "22.04 LTS",
            IsoCategory::Linux,
            "pop-os_22.04_amd64_intel_47.iso",
            "Developer & workstation Ubuntu derivative with tiling window workflows.",
            "https://iso.pop-os.org/22.04/amd64/intel/47/pop-os_22.04_amd64_intel_47.iso",
            None,
            2.5,
        ),
        iso(
            "nixos",
            "NixOS Graphical",
            "26.11",
            IsoCategory::Linux,
            "nixos-graphical-26.11-x86_64-linux.iso",
            "Declarative, reproducible Linux system configured from a single nix file.",
            "https://channels.nixos.org/nixos-26.11/latest-nixos-graphical-x86_64-linux.iso",
            Some("https://channels.nixos.org/nixos-26.11/latest-nixos-graphical-x86_64-linux.iso.sha256"),
            3.7,
        ),
        iso(
            "kali-linux",
            "Kali Linux",
            "2026.4",
            IsoCategory::Linux,
            "kali-linux-2026.4-installer-amd64.iso",
            "Security auditing, forensics, and penetration testing distribution.",
            "https://cdimage.kali.org/current/kali-linux-2026.4-installer-amd64.iso",
            Some("https://cdimage.kali.org/current/SHA256SUMS"),
            4.6,
        ),
        iso(
            "tails",
            "Tails",
            "7.19.1",
            IsoCategory::Linux,
            "tails-amd64-7.19.1.iso",
            "Amnesic incognito live OS routing all network connections through Tor.",
            "https://download.tails.net/tails/stable/tails-amd64-7.19.1/tails-amd64-7.19.1.iso",
            Some("https://tails.net/install/v2/Tails/amd64/stable/latest.json"),
            1.8,
        ),
        iso(
            "alpine-linux",
            "Alpine Linux",
            "3.25.1",
            IsoCategory::Linux,
            "alpine-standard-3.25.1-x86_64.iso",
            "Tiny security-oriented musl/BusyBox Linux for containers and embedded servers.",
            "https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/alpine-standard-3.25.1-x86_64.iso",
            Some("https://dl-cdn.alpinelinux.org/alpine/latest-stable/releases/x86_64/alpine-standard-3.25.1-x86_64.iso.sha256"),
            0.4,
        ),
        iso(
            "rocky-9",
            "Rocky Linux Boot",
            "9 Latest",
            IsoCategory::Linux,
            "Rocky-9-latest-x86_64-boot.iso",
            "Enterprise RHEL-compatible Linux network/boot installer ISO.",
            "https://download.rockylinux.org/pub/rocky/9/isos/x86_64/Rocky-9-latest-x86_64-boot.iso",
            Some("https://download.rockylinux.org/pub/rocky/9/isos/x86_64/CHECKSUM"),
            1.5,
        ),
        iso(
            "almalinux-9",
            "AlmaLinux Boot",
            "9 Latest",
            IsoCategory::Linux,
            "AlmaLinux-9-latest-x86_64-boot.iso",
            "Community-owned RHEL binary-compatible server network installer.",
            "https://repo.almalinux.org/almalinux/9/isos/x86_64/AlmaLinux-9-latest-x86_64-boot.iso",
            Some("https://repo.almalinux.org/almalinux/9/isos/x86_64/CHECKSUM"),
            1.5,
        ),
        iso(
            "proxmox-ve",
            "Proxmox VE",
            "9.3",
            IsoCategory::Linux,
            "proxmox-ve_9.3-1.iso",
            "Type-1 open-source hypervisor managing KVM virtual machines & LXC containers.",
            "https://enterprise.proxmox.com/iso/proxmox-ve_9.3-1.iso",
            Some("https://enterprise.proxmox.com/iso/SHA256SUMS"),
            1.7,
        ),
        iso(
            "truenas",
            "TrueNAS Community",
            "27.0.1",
            IsoCategory::Linux,
            "TrueNAS-27.0.1.iso",
            "OpenZFS NAS storage & virtualization appliance OS.",
            "https://iso.sys.truenas.net/TrueNAS-27/27.0.1/TrueNAS-27.0.1.iso",
            Some("https://iso.sys.truenas.net/TrueNAS-27/27.0.1/TrueNAS-27.0.1.iso.sha256"),
            2.5,
        ),
        // ==================== WINDOWS ====================
        iso(
            "win11-ent-eval",
            "Windows 11 Enterprise Eval",
            "24H2 (26100)",
            IsoCategory::Windows,
            "Win11_24H2_Enterprise_Eval_x64.iso",
            "Direct official Microsoft Windows 11 Enterprise 90-day ISO (supports TPM/NRO bypass).",
            "https://go.microsoft.com/fwlink/p/?linkid=2289031&clcid=0x409&culture=en-us&country=us",
            None,
            5.0,
        ),
        iso(
            "win11-ltsc-eval",
            "Windows 11 LTSC Eval",
            "2024 (26100)",
            IsoCategory::Windows,
            "Win11_LTSC_2024_Eval_x64.iso",
            "Debloated long-term servicing Windows 11 Enterprise LTSC official Microsoft ISO.",
            "https://go.microsoft.com/fwlink/p/?linkid=2289029&clcid=0x409&culture=en-us&country=us",
            None,
            4.8,
        ),
        iso(
            "win10-ent-eval",
            "Windows 10 Enterprise Eval",
            "22H2 (19045)",
            IsoCategory::Windows,
            "Win10_22H2_Enterprise_Eval_x64.iso",
            "Direct official Microsoft Windows 10 22H2 Enterprise x64 installation ISO.",
            "https://go.microsoft.com/fwlink/p/?linkid=2208844&clcid=0x409&culture=en-us&country=us",
            None,
            5.2,
        ),
        iso(
            "winsrv-2025",
            "Windows Server 2025 Eval",
            "26100",
            IsoCategory::Windows,
            "WinServer_2025_Eval_x64.iso",
            "Official Microsoft Windows Server 2025 180-day evaluation ISO.",
            "https://go.microsoft.com/fwlink/p/?linkid=2293312&clcid=0x409&culture=en-us&country=us",
            None,
            5.6,
        ),
        iso(
            "winsrv-2022",
            "Windows Server 2022 Eval",
            "20348",
            IsoCategory::Windows,
            "WinServer_2022_Eval_x64.iso",
            "Official Microsoft Windows Server 2022 LTSC evaluation ISO.",
            "https://go.microsoft.com/fwlink/p/?linkid=2195280&clcid=0x409&culture=en-us&country=us",
            None,
            4.7,
        ),
        iso(
            "hirens-pe",
            "Hiren's BootCD PE x64",
            "2.0.3 (Win11 PE)",
            IsoCategory::Windows,
            "HBCD_PE_x64_v2.0.3.iso",
            "Emergency Windows 11 Preinstallation Environment with NTFS, BCD, & password repair tools.",
            "https://www.hirensbootcd.org/files/HBCD_PE_x64.iso",
            None,
            4.4,
        ),
        // ==================== RESCUE UTILITIES ====================
        iso(
            "clonezilla",
            "Clonezilla Live",
            "3.2.0-5",
            IsoCategory::Rescue,
            "clonezilla-live-3.2.0-5-amd64.iso",
            "Fast partition & bare-metal disk imaging/cloning utility.",
            "https://downloads.sourceforge.net/project/clonezilla/clonezilla_live_stable/3.2.0-5/clonezilla-live-3.2.0-5-amd64.iso",
            None,
            0.4,
        ),
        iso(
            "rescuezilla",
            "Rescuezilla",
            "2.6.2",
            IsoCategory::Rescue,
            "rescuezilla-2.6.2-64bit.noble.iso",
            "User-friendly GUI disk backup & bare-metal recovery (Clonezilla-compatible).",
            "https://github.com/rescuezilla/rescuezilla/releases/download/2.6.2/rescuezilla-2.6.2-64bit.noble.iso",
            Some("https://github.com/rescuezilla/rescuezilla/releases/download/2.6.2/SHA256SUM"),
            1.5,
        ),
        iso(
            "gparted-live",
            "GParted Live",
            "1.6.0-10",
            IsoCategory::Rescue,
            "gparted-live-1.6.0-10-amd64.iso",
            "Dedicated graphical partition editor for resizing, moving, and repairing disks.",
            "https://downloads.sourceforge.net/project/gparted/gparted-live-stable/1.6.0-10/gparted-live-1.6.0-10-amd64.iso",
            None,
            0.5,
        ),
        iso(
            "systemrescue",
            "SystemRescue",
            "13.04",
            IsoCategory::Rescue,
            "systemrescue-13.04-amd64.iso",
            "Arch-based emergency toolkit for repairing unbootable OSes, LVM, and filesystems.",
            "https://fastly-cdn.system-rescue.org/releases/13.04/systemrescue-13.04-amd64.iso",
            Some("https://fastly-cdn.system-rescue.org/releases/13.04/systemrescue-13.04-amd64.iso.sha256"),
            1.4,
        ),
        iso(
            "shredos",
            "ShredOS",
            "2025.11 (0.43.1)",
            IsoCategory::Rescue,
            "shredos-2025.11_32_x86-64_v0.43.1_20261010.iso",
            "Secure NIST/DoD disk & NVMe wiping live environment (nwipe).",
            "https://github.com/PartialVolume/shredos.x86_64/releases/download/v2025.11_32_x86-64_0.43.1/shredos-2025.11_32_x86-64_v0.43.1_20261010.iso",
            None,
            0.3,
        ),
        iso(
            "finnix",
            "Finnix",
            "252",
            IsoCategory::Rescue,
            "finnix-252.iso",
            "Compact Debian-based sysadmin console live CD for network & disk recovery.",
            "https://www.finnix.org/releases/252/finnix-252.iso",
            None,
            0.6,
        ),
        iso(
            "memtest86plus",
            "Memtest86+",
            "9.20",
            IsoCategory::Rescue,
            "mt86plus_9.20_x86_64.iso.zip",
            "Standalone x64 RAM stress-testing utility (.zip — auto-extracted to .iso).",
            "https://www.memtest.org/download/v9.20/mt86plus_9.20_x86_64.iso.zip",
            Some("https://www.memtest.org/download/v9.20/sha256sum.txt"),
            0.01,
        ),
        iso(
            "uefi-shell",
            "EDK2 UEFI Shell",
            "2.2 (26H2)",
            IsoCategory::Rescue,
            "UEFI-Shell-2.2-26H2-RELEASE.iso",
            "Standalone Tianocore EDK2 UEFI Shell ISO for firmware & NVRAM diagnostics.",
            "https://github.com/pbatard/UEFI-Shell/releases/download/26H2/UEFI-Shell-2.2-26H2-RELEASE.iso",
            None,
            0.02,
        ),
        iso(
            "freedos",
            "FreeDOS LiveCD",
            "1.3",
            IsoCategory::Rescue,
            "FD13-LiveCD.zip",
            "DOS-compatible environment for legacy BIOS flashers (.zip — auto-extracted to .iso).",
            "https://www.ibiblio.org/pub/micro/pc-stuff/freedos/files/distributions/1.3/official/FD13-LiveCD.zip",
            None,
            0.4,
        ),
        // ==================== BSD ====================
        iso(
            "freebsd-15",
            "FreeBSD",
            "15.2-RELEASE",
            IsoCategory::Bsd,
            "FreeBSD-15.2-RELEASE-amd64-disc1.iso",
            "High-performance UNIX OS with OpenZFS, Jails, and DTrace (latest 15.x release).",
            "https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/15.2/FreeBSD-15.2-RELEASE-amd64-disc1.iso",
            Some("https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/15.2/CHECKSUM.SHA256-FreeBSD-15.2-RELEASE-amd64"),
            1.3,
        ),
        iso(
            "freebsd-14",
            "FreeBSD Legacy LTS",
            "14.5-RELEASE",
            IsoCategory::Bsd,
            "FreeBSD-14.5-RELEASE-amd64-disc1.iso",
            "Stable FreeBSD 14-STABLE branch installer disc for production servers.",
            "https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/14.5/FreeBSD-14.5-RELEASE-amd64-disc1.iso",
            Some("https://download.freebsd.org/releases/amd64/amd64/ISO-IMAGES/14.5/CHECKSUM.SHA256-FreeBSD-14.5-RELEASE-amd64"),
            1.2,
        ),
        iso(
            "openbsd",
            "OpenBSD",
            "8.0",
            IsoCategory::Bsd,
            "install80.iso",
            "Proactive-security UNIX OS known for OpenSSH, pf firewall, and code audits.",
            "https://cdn.openbsd.org/pub/OpenBSD/8.0/amd64/install80.iso",
            Some("https://cdn.openbsd.org/pub/OpenBSD/8.0/amd64/SHA256"),
            0.8,
        ),
        iso(
            "netbsd",
            "NetBSD",
            "11.1",
            IsoCategory::Bsd,
            "NetBSD-11.1-amd64.iso",
            "Clean, ultra-portable BSD UNIX supporting clean cross-platform hardware.",
            "https://cdn.netbsd.org/pub/NetBSD/NetBSD-11.1/images/NetBSD-11.1-amd64.iso",
            None,
            0.6,
        ),
        iso(
            "ghostbsd",
            "GhostBSD",
            "26.3-R15.1p6",
            IsoCategory::Bsd,
            "GhostBSD-26.3.R15.1p6.iso",
            "User-friendly FreeBSD desktop OS preconfigured with MATE & OpenZFS.",
            "https://download.ghostbsd.org/releases/amd64/latest/GhostBSD-26.3.R15.1p6.iso",
            Some("https://download.ghostbsd.org/releases/amd64/latest/GhostBSD-26.3.R15.1p6.iso.sha256"),
            3.8,
        ),
        iso(
            "dragonflybsd",
            "DragonFly BSD",
            "6.4.2",
            IsoCategory::Bsd,
            "dfly-x86_64-6.4.2_REL.iso.bz2",
            "SMP-focused BSD featuring HAMMER2 filesystem (.iso.bz2 auto-extracted to .iso).",
            "https://mirror-master.dragonflybsd.org/iso-images/dfly-x86_64-6.4.2_REL.iso.bz2",
            None,
            0.3,
        ),
        iso(
            "opnsense",
            "OPNsense",
            "26.7",
            IsoCategory::Bsd,
            "OPNsense-26.7-dvd-amd64.iso.bz2",
            "Open-source FreeBSD-based firewall & routing platform (.iso.bz2 auto-extracted to .iso).",
            "https://mirror.ams1.nl.leaseweb.net/opnsense/releases/26.7/OPNsense-26.7-dvd-amd64.iso.bz2",
            Some("https://mirror.ams1.nl.leaseweb.net/opnsense/releases/26.7/OPNsense-26.7-checksums-amd64.sha256"),
            0.5,
        ),
    ]
}

/// Strip single-file compressed archive wrappers (`.zip`/`.bz2`/`.xz`) to derive the expected extracted boot filename.
pub fn effective_iso_filename(filename: &str) -> String {
    let lower = filename.to_ascii_lowercase();
    for ext in [".iso.zip", ".iso.bz2", ".iso.xz", ".img.zip", ".img.bz2", ".img.xz"] {
        if lower.ends_with(ext) {
            let cut = filename.len() - ext.len() + 4;
            return filename[..cut].to_string();
        }
    }
    if lower.ends_with(".zip") {
        let stem = &filename[..filename.len() - 4];
        return format!("{stem}.iso");
    }
    if lower.ends_with(".bz2") || lower.ends_with(".xz") {
        return filename[..filename.len() - 4].to_string();
    }
    filename.to_string()
}

/// Extract normalized version-free product prefix (preserving tokens like `mt86plus`, `x86_64`, `FD13` heuristics cleanly).
pub fn catalog_product_stem(filename: &str) -> String {
    let clean = effective_iso_filename(filename);
    let base = clean
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(&clean);
    let mut parts: Vec<&str> = Vec::new();
    for seg in base.split(['-', '_']) {
        let trimmed = seg.strip_prefix('v').unwrap_or(seg);
        let starts_version = trimmed.chars().next().is_some_and(|ch| ch.is_ascii_digit());
        if starts_version && !parts.is_empty() {
            break;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        base.to_ascii_lowercase()
    } else {
        parts.join("-").to_ascii_lowercase()
    }
}

/// Return true if a catalog image (raw or post-extraction) is already present on `usb_root`.
pub fn is_catalog_image_present(usb_root: &std::path::Path, entry: &IsoEntry) -> bool {
    if usb_root.join(&entry.filename).is_file() {
        return true;
    }
    let extracted = effective_iso_filename(&entry.filename);
    if usb_root.join(&extracted).is_file() {
        return true;
    }
    let stem = catalog_product_stem(&entry.filename);
    if stem.len() >= 4 {
        if let Ok(rd) = std::fs::read_dir(usb_root) {
            for item in rd.flatten() {
                if item.path().is_file() {
                    if let Some(name) = item.file_name().to_str() {
                        let nl = name.to_ascii_lowercase();
                        if (nl.ends_with(".iso") || nl.ends_with(".img"))
                            && (nl.starts_with(&stem)
                                || (entry.id == "freedos" && nl.starts_with("fd") && nl.contains("live"))
                                || (entry.id == "memtest86plus" && nl.starts_with("mt86")))
                        {
                            return true;
                        }
                    }
                }
            }
        }
    }
    false
}

fn feed_cache_path() -> std::path::PathBuf {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|h| std::path::PathBuf::from(h).join(".config"))
        })
        .unwrap_or_else(std::env::temp_dir);
    base.join("bootloom").join("catalog-feed.json")
}

fn host_root_domain(host: &str) -> String {
    let lower = host.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('.').collect();
    if parts.len() >= 3 {
        let sld = parts[parts.len() - 2];
        let tld = parts[parts.len() - 1];
        if tld.len() == 2 && matches!(sld, "co" | "ac" | "org" | "net" | "gov" | "edu" | "com" | "or" | "ne") {
            return format!("{}.{}.{}", parts[parts.len() - 3], sld, tld);
        }
    }
    if parts.len() >= 2 {
        format!("{}.{}", parts[parts.len() - 2], parts[parts.len() - 1])
    } else {
        lower
    }
}

fn shared_forge_prefix(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://")?;
    let (host, raw_path) = rest.split_once('/')?;
    let path = raw_path.split(&['?', '#'][..]).next().unwrap_or(raw_path);
    let h = host.to_ascii_lowercase();
    let raw_segs: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    if raw_segs.iter().any(|s| {
        let low = s.to_ascii_lowercase();
        *s == "." || *s == ".." || low.contains("%2e") || low.contains("%2f") || low.contains('\\')
    }) {
        return None;
    }
    if h == "github.com" {
        let owner = *raw_segs.first()?;
        return Some(format!("github.com/{}", owner.to_ascii_lowercase()));
    }
    if h == "downloads.sourceforge.net" && raw_segs.first().copied() == Some("project") {
        let proj = *raw_segs.get(1)?;
        return Some(format!("downloads.sourceforge.net/project/{}", proj.to_ascii_lowercase()));
    }
    None
}

fn override_preserves_trust(orig: &IsoEntry, upd: &IsoEntry) -> bool {
    let Ok(orig_host) = crate::downloader::validate_download_url(&orig.url, None) else {
        return false;
    };
    let Ok(new_host) = crate::downloader::validate_download_url(&upd.url, None) else {
        return false;
    };
    if host_root_domain(&orig_host) != host_root_domain(&new_host) {
        return false;
    }
    if let Some(orig_prefix) = shared_forge_prefix(&orig.url) {
        if shared_forge_prefix(&upd.url).as_deref() != Some(orig_prefix.as_str()) {
            return false;
        }
    }
    if let Some(orig_sha) = &orig.sha256_url {
        let Some(upd_sha) = &upd.sha256_url else {
            return false;
        };
        let Ok(orig_sha_host) = crate::downloader::validate_download_url(orig_sha, None) else {
            return false;
        };
        let Ok(new_sha_host) = crate::downloader::validate_download_url(upd_sha, None) else {
            return false;
        };
        if host_root_domain(&orig_sha_host) != host_root_domain(&new_sha_host) {
            return false;
        }
        if let Some(orig_sha_prefix) = shared_forge_prefix(orig_sha) {
            if shared_forge_prefix(upd_sha).as_deref() != Some(orig_sha_prefix.as_str()) {
                return false;
            }
        }
    }
    true
}

/// Merge updated `IsoEntry` records over the curated catalog by unique `id` (enforcing URL & domain trust invariants).
pub fn merge_catalog_entries(mut base: Vec<IsoEntry>, updates: Vec<IsoEntry>) -> Vec<IsoEntry> {
    for upd in updates {
        if upd.id.trim().is_empty()
            || crate::downloader::validate_download_url(&upd.url, None).is_err()
            || crate::downloader::validate_safe_filename(&upd.filename).is_err()
        {
            continue;
        }
        if let Some(su) = &upd.sha256_url {
            if crate::downloader::validate_download_url(su, None).is_err() {
                continue;
            }
        }
        if let Some(slot) = base.iter_mut().find(|e| e.id == upd.id) {
            if override_preserves_trust(slot, &upd) {
                *slot = upd;
            }
        } else {
            base.push(upd);
        }
    }
    base
}

/// Return the built-in curated catalog merged with any locally cached remote feed updates.
pub fn curated_catalog_effective() -> Vec<IsoEntry> {
    let base = curated_catalog();
    let cache_p = feed_cache_path();
    if let Ok(txt) = std::fs::read_to_string(&cache_p) {
        if let Ok(updates) = serde_json::from_str::<Vec<IsoEntry>>(&txt) {
            return merge_catalog_entries(base, updates);
        }
    }
    base
}

/// Fetch a remote JSON ISO catalog feed over HTTPS, validate every entry, cache it locally, and return the merged catalog.
pub async fn refresh_catalog_from_feed(feed_url: &str) -> Result<Vec<IsoEntry>, String> {
    const MAX_FEED_BYTES: usize = 2 * 1024 * 1024;
    let trimmed = feed_url.trim();
    crate::downloader::validate_download_url(trimmed, None).map_err(|e| e.to_string())?;
    let client = crate::downloader::build_hardened_http_client_pub(std::time::Duration::from_secs(12))
        .map_err(|e| e.to_string())?;
    let bytes = tokio::time::timeout(std::time::Duration::from_secs(20), async {
        let res = client
            .get(trimmed)
            .send()
            .await
            .map_err(|e| format!("Failed to fetch catalog feed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("Catalog feed HTTP error: {e}"))?;
        if res.content_length().is_some_and(|n| n > MAX_FEED_BYTES as u64) {
            return Err("Catalog feed exceeds 2 MB safety limit".to_string());
        }
        res.bytes()
            .await
            .map_err(|e| format!("Failed reading catalog feed: {e}"))
    })
    .await
    .map_err(|_| "Catalog feed request timed out after 20s".to_string())??;
    if bytes.len() > MAX_FEED_BYTES {
        return Err("Catalog feed exceeds 2 MB safety limit".to_string());
    }
    let body = String::from_utf8(bytes.to_vec())
        .map_err(|e| format!("Catalog feed is not valid UTF-8: {e}"))?;
    let updates: Vec<IsoEntry> = serde_json::from_str(&body)
        .map_err(|e| format!("Invalid catalog JSON feed: {e}"))?;

    let merged = merge_catalog_entries(curated_catalog(), updates.clone());
    let cache_p = feed_cache_path();
    if let Some(parent) = cache_p.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(pretty) = serde_json::to_string_pretty(&updates) {
        let _ = std::fs::write(&cache_p, pretty);
    }
    Ok(merged)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn test_catalog_categories_and_unique_ids() {
        let cat = curated_catalog();
        assert!(cat.len() >= 40);
        let mut seen = HashSet::new();
        for item in &cat {
            assert!(seen.insert(&item.id), "duplicate catalog id: {}", item.id);
            assert!(item.url.starts_with("https://"), "non-https URL for {}", item.id);
        }
        assert!(cat.iter().any(|c| c.category == IsoCategory::Linux));
        assert!(cat.iter().any(|c| c.category == IsoCategory::Windows));
        assert!(cat.iter().any(|c| c.category == IsoCategory::Rescue));
        assert!(cat.iter().any(|c| c.category == IsoCategory::Bsd));

        let merged = merge_catalog_entries(
            cat.clone(),
            vec![iso(
                "ubuntu-26.04",
                "Ubuntu Desktop",
                "26.04.2 LTS",
                IsoCategory::Linux,
                "ubuntu-26.04.2-desktop-amd64.iso",
                "Updated feed entry",
                "https://releases.ubuntu.com/26.04.2/ubuntu-26.04.2-desktop-amd64.iso",
                Some("https://releases.ubuntu.com/26.04.2/SHA256SUMS"),
                6.1,
            )],
        );
        assert_eq!(
            merged.iter().find(|e| e.id == "ubuntu-26.04").unwrap().version,
            "26.04.2 LTS"
        );

        // Verify domain-pinning & checksum-downgrade protection against malicious feed overrides
        let hijacked = merge_catalog_entries(
            cat.clone(),
            vec![iso(
                "ubuntu-26.04",
                "Ubuntu Evil",
                "99.0",
                IsoCategory::Linux,
                "evil.iso",
                "Hijacked domain",
                "https://evil.example.com/evil.iso",
                None,
                1.0,
            )],
        );
        assert_eq!(
            hijacked.iter().find(|e| e.id == "ubuntu-26.04").unwrap().url,
            cat.iter().find(|e| e.id == "ubuntu-26.04").unwrap().url
        );

        let gh_hijack = merge_catalog_entries(
            cat.clone(),
            vec![iso(
                "rescuezilla",
                "Rescuezilla Evil",
                "9.9",
                IsoCategory::Rescue,
                "evil.iso",
                "Hijacked GitHub owner",
                "https://github.com/attacker/rescuezilla/releases/download/v9/evil.iso",
                Some("https://github.com/attacker/rescuezilla/releases/download/v9/SHA256SUM"),
                1.0,
            )],
        );
        assert_eq!(
            gh_hijack.iter().find(|e| e.id == "rescuezilla").unwrap().url,
            cat.iter().find(|e| e.id == "rescuezilla").unwrap().url
        );
        let gh_dotdot_hijack = merge_catalog_entries(
            cat.clone(),
            vec![iso(
                "rescuezilla",
                "Rescuezilla Evil",
                "9.9",
                IsoCategory::Rescue,
                "evil.iso",
                "Dot-segment traversal hijack",
                "https://github.com/rescuezilla/../attacker/repo/releases/download/v9/evil.iso",
                Some("https://github.com/rescuezilla/../attacker/repo/releases/download/v9/SHA256SUM"),
                1.0,
            )],
        );
        assert_eq!(
            gh_dotdot_hijack.iter().find(|e| e.id == "rescuezilla").unwrap().url,
            cat.iter().find(|e| e.id == "rescuezilla").unwrap().url
        );
        assert_ne!(host_root_domain("mirror.ox.ac.uk"), host_root_domain("evil.ac.uk"));
    }
}
