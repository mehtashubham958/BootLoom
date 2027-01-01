<div align="center">

<img src="src/assets/brand-logo.png" alt="BootLoom — UEFI Multiboot USB Utility" width="380" />

<h1>BootLoom</h1>

<p><strong>Modern Cross-Platform UEFI Multiboot USB Creator, ISO Manager, Unattended Provisioner & LAN Netboot Server</strong></p>

<p>
  <a href="#features"><img src="https://img.shields.io/badge/Desktop-Tauri%202%20%2B%20React-24C8DB?style=flat-square&logo=tauri&logoColor=white" alt="Tauri 2 + React" /></a>
  <a href="#cli--interactive-tui"><img src="https://img.shields.io/badge/Core%20%26%20CLI-Rust-CE422B?style=flat-square&logo=rust&logoColor=white" alt="Rust Core & CLI" /></a>
  <a href="#platform-support"><img src="https://img.shields.io/badge/Platforms-Linux%20%7C%20Windows%20%7C%20macOS-10B981?style=flat-square" alt="Linux | Windows | macOS" /></a>
  <a href="#verified-iso-catalog"><img src="https://img.shields.io/badge/Catalog-42%20Verified%20ISOs-3B82F6?style=flat-square" alt="42 Verified ISOs" /></a>
  <a href="#internationalization"><img src="https://img.shields.io/badge/Languages-12%20(incl.%20RTL)-8B5CF6?style=flat-square" alt="12 Languages" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-GPL--3.0-blue?style=flat-square" alt="GPL-3.0 License" /></a>
</p>

<p>
  <a href="#why-bootloom">Why BootLoom</a> •
  <a href="#features">Features</a> •
  <a href="#platform-support">Platform Support</a> •
  <a href="#cli--interactive-tui">CLI &amp; TUI</a> •
  <a href="#security--safety">Security</a> •
  <a href="#build-from-source">Build</a>
</p>

<p>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_x64-setup.exe"><img src="https://img.shields.io/badge/Windows-Installer%20(.exe)-0078D6?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows Installer" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_x64_en-US.msi"><img src="https://img.shields.io/badge/Windows-MSI-005A9E?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows MSI" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_portable_x64.zip"><img src="https://img.shields.io/badge/Windows-Portable%20(.zip)-0EA5E9?style=for-the-badge&logo=windows&logoColor=white" alt="Download Windows Portable ZIP" /></a>
  <br />
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_amd64.AppImage"><img src="https://img.shields.io/badge/Linux-AppImage-F59E0B?style=for-the-badge&logo=linux&logoColor=white" alt="Download Linux AppImage" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_amd64.deb"><img src="https://img.shields.io/badge/Debian%2FUbuntu-.deb-D70A53?style=for-the-badge&logo=debian&logoColor=white" alt="Download Debian/Ubuntu .deb" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom-0.1.21-1.x86_64.rpm"><img src="https://img.shields.io/badge/Fedora%2FRHEL-.rpm-51A2DA?style=for-the-badge&logo=fedora&logoColor=white" alt="Download Fedora/RHEL .rpm" /></a>
  <br />
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/BootLoom_0.1.21_universal.dmg"><img src="https://img.shields.io/badge/macOS-Universal%20(.dmg)-111827?style=for-the-badge&logo=apple&logoColor=white" alt="Download macOS Universal DMG" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/bootloom-cli-windows-x86_64.exe"><img src="https://img.shields.io/badge/CLI-Windows-334155?style=for-the-badge&logo=windowsterminal&logoColor=white" alt="Download Windows CLI" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/bootloom-cli-linux-x86_64"><img src="https://img.shields.io/badge/CLI-Linux-334155?style=for-the-badge&logo=gnubash&logoColor=white" alt="Download Linux CLI" /></a>
  <a href="https://github.com/mehtashubham958/BootLoom/releases/download/v0.1.21/bootloom-cli-macos-universal"><img src="https://img.shields.io/badge/CLI-macOS-334155?style=for-the-badge&logo=apple&logoColor=white" alt="Download macOS CLI" /></a>
</p>

</div>

---

**BootLoom** is a fast, security-hardened **open-source multiboot USB creator and sysadmin toolkit** built in **Rust, Tauri 2, and React** — with full **GUI, CLI, and interactive TUI** parity.

Create UEFI & Legacy BIOS multiboot drives (powered by Ventoy's boot layout with a custom GRUB2 theme), download and SHA-256/GPG-verify **42 curated Linux, Windows, BSD, and rescue ISOs**, build **LUKS2-encrypted persistence and vaults**, generate **Windows 11 unattended `autounattend.xml` (TPM/RAM/Secure Boot/NRO bypass)**, **Ubuntu autoinstall**, **Fedora/RHEL Kickstart**, and **Cloud-Init `cidata.iso`**, test USBs in **QEMU**, spot fake flash drives, and boot machines over LAN with the built-in **HTTP/TFTP iPXE Netboot server**.

---

## Why BootLoom

| Capability | BootLoom |
| :--- | :--- |
| **Multiboot USB + Custom Theme** | Install or non-destructively upgrade UEFI/MBR/GPT bootloaders with custom GRUB2 branding, Secure Boot MOK enrollment, and full `ventoy.json` management. |
| **All-in-One ISO Hub** | 42 built-in HTTPS distro links with automatic `.zip`/`.bz2`/`.xz` extraction, SHA-256 + GPG verification, and an outdated-ISO watchdog. |
| **GUI + CLI + Interactive TUI** | Every major workflow is available in the desktop app, scriptable `bootloom-cli` commands, and a full 6-tab terminal UI (`bootloom-cli tui`). |
| **Enterprise & Homelab Ready** | Windows 11 bypasses, Wi-Fi injection, post-install app bootstrappers (`winget`/`apt`/`dnf`/`pacman`/`AUR`/`flatpak`), Cloud-Init seed ISOs, YAML profiles, and master USB cloning. |
| **Built-In Rescue & Validation** | Fake-flash write/read verifier, UEFI boot media validator, disk-to-VHD/IMG backup, BitLocker/LUKS unlock, offline Windows SAM password reset (`chntpw`), and live hardware diagnostics. |
| **Zero-Install LAN Netboot** | Embedded read-only HTTP (`Range` 206) + RFC 1350 TFTP (`blksize` streaming) server with automatic `/boot.ipxe` menu generation for PXE/iPXE clients. |

---

## Features

### 1. Verified ISO Catalog & Watchdog
- **42 curated entries** across 4 categories: **20 Linux** (Ubuntu, Debian, Mint, Fedora, Arch, CachyOS, openSUSE, Pop!_OS, NixOS, Kali, Tails, Alpine, Rocky, AlmaLinux, Proxmox VE, TrueNAS), **6 Windows/PE** (Windows 11/10/Server evaluation + Hiren's BootCD PE), **9 Rescue & Utilities** (Clonezilla, Rescuezilla, GParted, SystemRescue, ShredOS, Finnix, Memtest86+, UEFI Shell, FreeDOS), and **7 BSD** (FreeBSD, OpenBSD, NetBSD, GhostBSD, DragonFly BSD, OPNsense).
- **Custom HTTPS catalog feeds** with domain-pinning, dot-segment traversal rejection, and checksum-downgrade protection.
- **Auto-extraction & preflight:** Decompresses `.zip`, `.bz2`, and `.xz` images atomically with a 16 GiB safety cap and FAT32 `< 4 GiB` / free-space preflight checks before writing.
- **Outdated ISO watchdog:** Scans your USB drive, flags older versions while keeping distinct tracks separate (e.g., Ubuntu 26.04 vs. 24.04 LTS, FreeBSD 15 vs. 14), and updates them cleanly.

### 2. Bootloader, Persistence & Encrypted Storage
- **Install & Non-Destructive Upgrade:** GPT/MBR layout with Secure Boot support (`ENROLL_THIS_KEY_IN_MOKMANAGER.cer`) and safe preservation of `-S` (No Secure Boot) on upgrades.
- **Persistent Overlays (`.dat`):** Create `ext4` or `xfs` persistence files (with optional LUKS2 encryption on Linux), link them automatically in `/ventoy/ventoy.json`, and **extend/shrink** existing containers (including encrypted LUKS2 ext4/XFS resizing with pre-extend passphrase verification).
- **Encrypted Sysadmin Vault:** Create `LUKS2` containers on Linux, `BitLocker VHD` containers on Windows Pro/Enterprise, or `AES-256 DMG` vaults on macOS for recovery keys and sensitive offline files.
- **Offline Artifact Vault & Multi-USB Sync:** Cache installers in `BootLoom-Vault`, copy ISOs to multiple sticks with progress reporting, or clone a master USB layout to target drives (with missing-bootloader warnings).
- **True Flash & Windows To Go:** Raw full-disk or GPT scratch-tail image writing (with reclaim support), plus Windows To Go deployment (`DISM` + `bcdboot`) with WIM/ESD edition inspection.
- **Virtual Links (`.vlnk`):** Boot large local images on Linux without copying them onto the USB stick.

### 3. Unattended Provisioning, Post-Install Apps & Cloud-Init
- **Windows 11 / 10 `autounattend.xml`:**
  - Bypass TPM, Secure Boot, and RAM checks (`windowsPE` `LabConfig`).
  - Bypass mandatory Microsoft Account / network OOBE (`BypassNRO` in `specialize` pass).
  - Disable automatic BitLocker encryption, telemetry, consumer bloat, and OneDrive setup.
  - Pre-configure Wi-Fi profiles (via UTF-16LE `-EncodedCommand`) and auto-run `/BootLoom-Apps/post-install.ps1`.
- **Ubuntu Autoinstall & Fedora/RHEL Kickstart:** Generates `user-data` / `ks.cfg` with SHA-512 hashed passwords, Netplan Wi-Fi config, and late-command/post hooks that mount your USB and run `setup.sh`.
- **Post-Install App Bootstrapper:** **30 curated apps** plus live package search across **Winget, Arch/AUR, Debian/Ubuntu (`apt`), Fedora (`dnf`), and Flathub** — generating sanitized `post-install.ps1` and `setup.sh` scripts.
- **Homelab Cloud-Init Builder:** Creates NoCloud `cidata.iso` seed images with static IPv4 Netplan `routes`, gateway, hostname prefix, and YAML-quoted SSH authorized keys.
- **Reusable YAML Profiles:** Export and re-provision USB configurations across teams and labs.

### 4. Rescue, Diagnostics, Testing & Formatting
- **Fake Flash / Speed Verifier:** Sequential write + cache-evicted read-back pattern check (Linux `posix_fadvise`) to detect counterfeit or failing USB drives.
- **UEFI Boot Media Validator:** Checks EFI binaries, MOK certificate, `ventoy.json` syntax, FAT32 size limits, and ISO9660 headers.
- **Disk Backup & Formatting:** Format removable drives as `FAT32`, `exFAT`, `NTFS`, `ReFS` (Windows), `UDF`, `ext2/3/4` (Linux) and back up drives/files to raw `.img` or fixed `.vhd` (with Connectix footer).
- **QEMU Instant Boot Tester:** Test USB sticks or ISOs with UEFI (OVMF) or BIOS and hardware acceleration (`KVM`, `WHPX`, `HVF`).
- **Host Driver Packer:** Export Windows drivers via elevated `pnputil` or Linux host-matched network/storage firmware + executable `install_drivers.sh` + hardware inventory.
- **Rescue Toolkit:** Unlock BitLocker (`dislocker` / `manage-bde`), unlock LUKS/LUKS2 (`cryptsetup`), and reset/unlock local Windows accounts (`chntpw`).
- **Hardware Diagnostics Kit:** Exports live JSON/HTML hardware reports (CPU, RAM, disks, SMART health, battery, NICs) plus optional `bootloom-diag.iso` deployment.

### 5. Embedded LAN Netboot Server (HTTP + TFTP + iPXE)
- Serves bootable images (`.iso`, `.img`, `.wim`, `.vhd`, `.vhdx`, `.efi`) plus `ipxe.krn`, `ipxe.efi`, and `wimboot` over **HTTP (`Range` 206)** and **RFC 1350 TFTP (`blksize` streaming)**.
- Generates dynamic `/boot.ipxe` menus with proper IPv4/IPv6 `Host` handling.
- Strict allowlisting blocks `/ventoy/*`, `autounattend.xml`, `ventoy.json`, `user-data`, `ks.cfg`, and `bootloom-vault.img` from LAN access.

### 6. Internationalization
Built-in translations for **12 languages**: English, हिन्दी (Hindi), Español, Français, Deutsch, Português, Русский, 日本語, 简体中文, 한국어, Italiano, and العربية (Arabic, **RTL**).

---

## Platform Support

| Feature | Linux | Windows | macOS |
| :--- | :---: | :---: | :---: |
| GUI, CLI & Interactive TUI | ✅ | ✅ | ✅ (Universal ARM64 + Intel) |
| USB Discovery & FAT32/exFAT Format | ✅ | ✅ | ✅ |
| Format NTFS / ext2-4 / UDF / ReFS | ✅ (ext/UDF/NTFS) | ✅ (NTFS/ReFS) | — |
| Bootloader Install / Upgrade | ✅ | ✅ | — |
| ISO Catalog, Verified Download & Watchdog | ✅ | ✅ | ✅ |
| Unattended, Apps, Cloud-Init & `ventoy.json` | ✅ | ✅ | ✅ |
| LAN Netboot Server (HTTP + TFTP + iPXE) | ✅ | ✅ | ✅ |
| Persistence Create / Resize (`.dat`) | ✅ (incl. LUKS2) | ✅ (via WSL create) | — |
| Encrypted Sysadmin Vault | ✅ (`LUKS2`) | ✅ (`BitLocker VHD`) | ✅ (`AES-256 DMG`) |
| True Flash Raw Write | ✅ | ✅ | ✅ (raw full-disk) |
| Windows To Go (`DISM` + `bcdboot`) | — (list via `wimlib`) | ✅ | — (list via `wimlib`) |
| Virtual Links (`.vlnk`) | ✅ | — | — |
| BitLocker Unlock | ✅ (`dislocker`) | ✅ (`manage-bde`) | — |
| LUKS Unlock & Windows SAM Reset | ✅ | — | — |
| QEMU Test Boot | ✅ (`KVM`) | ✅ (`WHPX`) | ✅ (`HVF`) |

---

## CLI & Interactive TUI

Run `bootloom-cli` with no arguments inside a terminal to launch the **6-tab interactive TUI**, or script any operation directly:

```bash
bootloom-cli drives                                                   # List removable USB drives
bootloom-cli catalog --category linux                                 # Browse curated catalog
bootloom-cli download ubuntu-26.04 /mnt/usb                           # Verified HTTPS download
bootloom-cli update-isos /mnt/usb --apply                             # Check & update outdated ISOs
bootloom-cli install /dev/sdb --upgrade                               # Non-destructive upgrade
bootloom-cli format /dev/sdb exfat --gpt --label BootLoom --yes       # Format removable drive
bootloom-cli persistence /mnt/usb ubuntu.dat 4096 --iso /ubuntu.iso   # Create persistence overlay
bootloom-cli resize /mnt/usb/ubuntu.dat 2048 --passphrase "$PASS"     # Extend ext4/XFS/LUKS2 .dat
bootloom-cli unattended windows --user admin --bypass-hw --bypass-nro --debloat --out-usb /mnt/usb
bootloom-cli apps generate --apps vscode,git --pm pacman --out-usb /mnt/usb
bootloom-cli cloudinit /mnt/usb --prefix k3s --index 1 --ip 10.0.0.10/24 --gw 10.0.0.1
bootloom-cli netboot /mnt/usb 8080 6969                               # Start HTTP + TFTP Netboot
bootloom-cli verify /mnt/usb 1024                                     # Fake-flash write/read test
bootloom-cli validate /mnt/usb                                        # Validate UEFI media & JSON
bootloom-cli qemu /dev/sdb --ram 4096                                 # Instant QEMU boot test
bootloom-cli vault /mnt/usb/bootloom-vault.img 1024 "$PASS"           # Encrypted sysadmin vault
bootloom-cli clone /mnt/master /mnt/target1 /mnt/target2              # Master USB-to-USB clone
bootloom-cli wtg Win11.iso --list                                     # Inspect Windows WIM editions
bootloom-cli rescue bitlocker /dev/sdb2 "$RECOVERY_KEY" /mnt/win      # Unlock BitLocker volume
```

---

## Security & Safety

BootLoom is engineered to prevent accidental wipes, supply-chain tampering, and privilege-escalation pitfalls:

- **Post-Elevation Hardware Revalidation:** Before every destructive operation, BootLoom captures the target device's identity (bus/removability, size, serial/WWN, `major:minor`, `by-id`) and re-verifies it *after* privilege elevation on **Linux** (`pkexec`), **Windows** (`-Verb RunAs -EncodedCommand` with strict error capture), and **macOS** (`osascript` checking `Device Location: External` / `Internal: No` + exact byte size).
- **Hardened ISO Verification:** HTTPS-only downloads, internal/private/loopback/CGNAT/IPv6-ULA/dot-segment SSRF blocking, strict exact-filename checksum parsing (GNU, BSD, JSON, bare), fail-closed behavior on declared `sha256_url`, exclusive temp files (`O_EXCL`), and system GPG keyring verification (`.gpg`/`.kbx`).
- **Atomic Writes & Safe Configs:** ISO copies, decompressions, vault creation, cloning, and `ventoy.json` updates use temporary staging + atomic rename, and malformed existing `ventoy.json` files are never silently overwritten.
- **Staging Hygiene:** Privileged Linux helper scripts run inside `mktemp -d` staging directories cleaned up on `EXIT`, and passphrases are passed via `0600` keyfiles rather than command-line arguments.
- **LAN Netboot Isolation:** Strict canonical path containment, symlink rejection, and bootable-extension allowlisting prevent exposing configs, answer files, or vaults over HTTP/TFTP.

---

## Architecture

```mermaid
flowchart LR
    UI["Desktop GUI<br/>(Tauri 2 + React + TS)"] --> IPC["Tauri Commands<br/>(src-tauri)"]
    CLI["CLI & Interactive TUI<br/>(crates/bootloom-cli)"] --> CORE["bootloom-core<br/>(Rust Library)"]
    IPC --> CORE
    CORE --> OS["Disk / Elevation / Verification<br/>(Linux • Windows • macOS)"]
    CORE --> NET["HTTP / TFTP iPXE Server<br/>+ Verified HTTPS Downloader"]
    CORE --> PROV["Unattended / Cloud-Init /<br/>Apps / Theme / Profiles"]
```

| Path | Description |
| :--- | :--- |
| `crates/bootloom-core` | Shared Rust library for disks, installer, downloader, persistence, vaults, Netboot, unattended generators, verification, rescue, and profiles. |
| `crates/bootloom-cli` | Standalone CLI and 6-tab interactive TUI (`bootloom-cli`). |
| `src-tauri` | Tauri 2 desktop backend, capabilities, and Linux/Windows/macOS bundle configs. |
| `src` | Modular React 18 + TypeScript UI with 12-language i18n. |
| `resources` | Bootloader installer scripts, GRUB2 theme assets, and iPXE/wimboot payloads. |
| `scripts` | Docker cross-build helpers (`build_linux_packages.sh`, `build_windows_exe.sh`, `build_diag_iso.sh`) and frontend/i18n test runners. |

---

## Build from Source

### Prerequisites
- **Rust** (stable via `rustup`)
- **Node.js 20+** and `npm`
- **Docker** (optional, for reproducible Linux/Windows cross-builds from Linux)

### Development & Tests
```bash
npm ci
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
npm test
npm run build
```

### Release Packages

- **Linux (`.AppImage`, `.deb`, `.rpm`, and `bootloom-cli`) via Docker (`ubuntu:22.04`):**
  ```bash
  BOOTLOOM_LNX_BUNDLES=deb,appimage,rpm bash scripts/build_linux_packages.sh
  ```
- **Windows (`.exe`, NSIS installer, and `bootloom-cli.exe`) via Docker (`mingw-w64` + `nsis`):**
  ```bash
  bash scripts/build_windows_exe.sh
  ```
- **macOS (Universal ARM64 + Intel `.dmg` and `bootloom-cli`):**
  - **Automated:** Push a `v*` tag (or trigger `workflow_dispatch`) to run [.github/workflows/release.yml](.github/workflows/release.yml) on `macos-latest`.
  - **Native on a Mac:**
    ```bash
    npm ci
    cargo build --release -p bootloom-cli
    npm run tauri build -- --bundles dmg,app
    ```

> **macOS Gatekeeper note:** Unsigned builds downloaded from outside the App Store can be opened by right-clicking → **Open**, or running `xattr -cr /Applications/BootLoom.app`.

---

## Contributing

Bug reports, catalog link updates, translations, and pull requests are welcome. Before opening a PR, run:

```bash
cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && npm test && npm run build
```

---

## License & Third-Party Attribution

BootLoom is open-source software licensed under the **GNU General Public License v3.0 (`GPL-3.0-or-later`)** — see [LICENSE](LICENSE) for the full text.

This project bundles and builds upon GPL-compatible upstream boot tooling, including:
- **[Ventoy](https://github.com/ventoy/Ventoy)** (`GPL-3.0`) — bootloader layout, disk installer scripts, and persistence/vlnk helpers under `resources/installer/`.
- **[iPXE](https://ipxe.org/)** & **[wimboot](https://ipxe.org/wimboot)** — LAN PXE/HTTP bootloaders (`ipxe.krn`, `ipxe.efi`, `wimboot`).

---

<div align="center">
  <sub>Built with Rust, Tauri 2, and React — crafted for sysadmins, homelabbers, and distro hoppers.</sub>
</div>
