#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;

use commands::system::NetbootState;
use std::sync::Mutex;

fn main() {
    tauri::Builder::default()
        .manage(NetbootState(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            commands::disk::list_removable_drives,
            commands::disk::get_drive_space,
            commands::disk::get_mount_fstype,
            commands::disk::list_wim_editions_cmd,
            commands::disk::list_partitions,
            commands::disk::install_bootloom,
            commands::disk::verify_usb_drive,
            commands::disk::format_usb_rufus,
            commands::disk::validate_uefi_media_cmd,
            commands::disk::backup_drive_image_cmd,
            commands::disk::deploy_wtg_cmd,
            commands::disk::run_true_flash,
            commands::disk::reclaim_true_flash_cmd,
            commands::disk::create_vlnk_cmd,
            commands::iso::get_iso_catalog,
            commands::iso::refresh_catalog_cmd,
            commands::iso::download_iso,
            commands::iso::list_usb_isos,
            commands::iso::pick_iso_file,
            commands::iso::pick_directory,
            commands::iso::copy_local_iso,
            commands::iso::check_outdated_iso_pairs,
            commands::iso::update_usb_iso,
            commands::iso::compute_hashes_cmd,
            commands::storage::create_encrypted_persistence,
            commands::storage::resize_persistence_cmd,
            commands::storage::create_vault,
            commands::storage::unlock_luks_device,
            commands::storage::unlock_bitlocker_device,
            commands::storage::reset_windows_password,
            commands::storage::list_offline_vault,
            commands::storage::add_to_offline_vault,
            commands::storage::sync_iso_multi_usb,
            commands::storage::clone_master_usb_cmd,
            commands::automation::save_custom_grub_theme,
            commands::automation::save_bootloom_config,
            commands::automation::load_bootloom_config,
            commands::automation::generate_unattended,
            commands::automation::pack_drivers,
            commands::automation::get_app_catalog,
            commands::automation::search_packages,
            commands::automation::generate_post_install_scripts,
            commands::automation::save_post_install_scripts,
            commands::automation::save_unattended_to_usb,
            commands::automation::save_cloudinit_to_usb,
            commands::automation::export_usb_profile,
            commands::automation::import_usb_profile,
            commands::automation::provision_usb_profile,
            commands::system::launch_netboot,
            commands::system::stop_netboot,
            commands::system::check_qemu_status,
            commands::system::install_qemu,
            commands::system::test_boot_qemu,
            commands::system::open_external_url,
        ])
        .run(tauri::generate_context!())
        .expect("error while running BootLoom");
}

#[cfg(test)]
mod tests {
    use super::commands;

    #[test]
    fn test_list_usb_isos_includes_all_boot_formats() {
        let dir = std::env::temp_dir().join(format!("bootloom_app_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("nested_dir")).unwrap();
        std::fs::write(dir.join("ubuntu.iso"), b"iso").unwrap();
        std::fs::write(dir.join("tails.img"), b"img").unwrap();
        std::fs::write(dir.join("winpe.wim"), b"wim").unwrap();
        std::fs::write(dir.join("disk.vhdx"), b"vhdx").unwrap();
        std::fs::write(dir.join("readme.txt"), b"txt").unwrap();

        let listed = commands::iso::list_usb_isos(dir.to_string_lossy().into_owned());
        assert_eq!(
            listed,
            vec!["/disk.vhdx", "/tails.img", "/ubuntu.iso", "/winpe.wim"]
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_catalog_and_outdated_pair_ipc_adapters() {
        let cat = commands::iso::get_iso_catalog();
        assert!(cat.len() >= 42);

        let dir = std::env::temp_dir().join(format!("bootloom_app_upd_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("gparted-live-1.5.0-amd64.iso"), b"old").unwrap();

        let pairs = commands::iso::check_outdated_iso_pairs(dir.to_string_lossy().into_owned());
        assert!(pairs.iter().any(|p| p.latest.id == "gparted-live"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
