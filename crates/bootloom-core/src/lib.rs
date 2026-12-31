pub mod batch;
pub mod bootstrap;
pub mod catalog;
pub mod cloudinit;
pub mod config;
pub mod diag;
pub mod downloader;
pub mod drivers;
pub mod drives;
pub mod formatter;
pub mod installer;
pub mod netboot;
pub mod offline_cache;
pub mod persistence;
pub mod profile;
pub mod qemu;
pub mod rescue;
pub mod theme;
pub mod trueflash;
pub mod unattended;
pub mod vault;
pub mod verify;
pub mod watchdog;
#[cfg(target_os = "windows")]
pub mod win_disk;

pub use batch::{
    batch_copy_to_targets, batch_copy_to_targets_with_progress, clone_bootloom_usb_dirs, CloneReport,
};
pub use bootstrap::{
    curated_app_catalog, generate_linux_bootstrap, generate_linux_bootstrap_targeted,
    generate_linux_bootstrap_with_extra, generate_windows_bootstrap,
    generate_windows_bootstrap_targeted, generate_windows_bootstrap_with_extra, search_live_packages,
    write_post_install_scripts_to_usb, AppCatalogEntry, AppCategory, LivePackageResult,
    SelectedLivePkg,
};
pub use catalog::{
    curated_catalog, curated_catalog_effective, effective_iso_filename, is_catalog_image_present,
    merge_catalog_entries, refresh_catalog_from_feed, IsoCategory, IsoEntry,
};
pub use cloudinit::HomelabNodeConfig;
pub use config::{
    AutoInstallEntry, BootLoomConfig, ConfReplaceEntry, DudEntry, InjectionEntry, MenuAlias,
    MenuClassEntry, MenuTipConfig, MenuTipEntry, PersistenceEntry,
};
pub use diag::{
    collect_live_host_diag, export_diag_bundle, export_diag_bundle_with_iso, find_diag_iso_path,
    generate_diag_script, HardwareReport,
};
pub use downloader::{
    compute_file_hashes, download_and_verify, download_catalog_iso_verified,
    maybe_extract_compressed_image, parse_sha256_from_body, resolve_approved_catalog_entry,
    resolve_expected_sha256, resolve_expected_sha256_with_gpg, validate_download_url,
    validate_safe_filename, CatalogDownloadResult, DownloadError, DownloadProgress, FileHashes,
    VerificationOutcome,
};
pub use drivers::pack_host_drivers;
pub use drives::{
    capture_verified_device_binding, list_disk_partitions, list_removable_drives,
    DiskPartitionInfo, DriveError, DriveInfo, VerifiedDeviceBinding,
};
pub use formatter::{
    available_space_bytes, backup_source_to_image, build_fixed_vhd_footer, deploy_windows_to_go,
    format_usb_single_partition, inspect_wim_editions, preflight_usb_file_write,
    query_mount_fstype, sanitize_volume_label, validate_safe_removable_target,
    validate_uefi_boot_media, FAT32_MAX_FILE_BYTES, FormatFs, PartitionScheme,
    UefiMediaCheckReport,
};
pub use installer::{
    build_windows_installer_args, find_core_resources_dir, install_bootloom_bootloader,
    InstallBootLoomOptions, VENTOY_WIN_ZIP_SHA256, VENTOY_WIN_ZIP_URL,
};
pub use netboot::{
    bind_netboot_listener, bind_tftp_socket, serve_netboot, serve_netboot_with_assets,
    serve_netboot_with_logs, serve_tftp_with_logs, start_netboot_server,
};
pub use offline_cache::{
    add_artifact_to_offline_vault, index_offline_vault, CachedArtifact,
};
pub use persistence::{
    create_bootloom_persistence, create_bootloom_persistence_with_progress,
    create_persistence_file, extend_bootloom_persistence, extend_bootloom_persistence_with_pass,
};
pub use profile::{export_profile_to_usb, provision_profile_on_usb, BootLoomProfile};
pub use qemu::{
    find_ovmf_firmware, find_qemu_binary, install_qemu_native, launch_qemu_test,
    launch_qemu_with_options, qemu_install_command_preview, QemuLaunchOptions,
};
pub use rescue::{
    chntpw_reset_cmd, dislocker_unlock_cmd, luks_unlock_cmd, reset_windows_password_linux,
    unlock_bitlocker_linux, unlock_luks_linux,
};
pub use theme::{apply_bootloom_theme_bundle, GrubThemeConfig};
pub use trueflash::{create_vlnk_shortcut, reclaim_true_flash, true_flash_write};
pub use unattended::{
    generate_autounattend_xml, generate_kickstart_cfg, generate_ubuntu_autoinstall,
    write_unattended_to_usb, UnattendedParams,
};
pub use vault::{create_luks_vault, create_luks_vault_with_progress};
pub use verify::{verify_usb_flash, FlashVerifyReport, VerifyProgress};
pub use watchdog::{find_outdated_iso_pairs, find_outdated_isos, IsoUpdateCandidate};
