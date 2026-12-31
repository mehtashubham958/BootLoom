//! Native Win32/COM disk locking, partitioning, formatting (`fmifs.dll` `FormatEx`),
//! and volume mount-point assignment — modeled directly on Rufus 4.16's `format.c` / `drive.c`.
//!
//! Only compiled on Windows (`#[cfg(target_os = "windows")]`).

#![cfg(target_os = "windows")]

use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::ptr;

use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetLogicalDrives,
    GetVolumeNameForVolumeMountPointW, SetVolumeMountPointW, FILE_SHARE_READ, FILE_SHARE_WRITE,
    OPEN_EXISTING,
};
use windows_sys::Win32::System::Ioctl::{
    CREATE_DISK, CREATE_DISK_MBR, DRIVE_LAYOUT_INFORMATION_EX, FSCTL_DISMOUNT_VOLUME,
    FSCTL_LOCK_VOLUME, IOCTL_DISK_CREATE_DISK, IOCTL_DISK_GET_LENGTH_INFO,
    IOCTL_DISK_SET_DRIVE_LAYOUT_EX, IOCTL_DISK_UPDATE_PROPERTIES, PARTITION_INFORMATION_EX,
    PARTITION_STYLE_GPT, PARTITION_STYLE_MBR,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};

use crate::formatter::{FormatFs, PartitionScheme};

// Microsoft Basic Data Partition GUID: {EBD0A0A2-B9E5-4433-87C0-68B6B72699C7}
const PARTITION_BASIC_DATA_GUID: windows_sys::core::GUID = windows_sys::core::GUID {
    data1: 0xEBD0A0A2,
    data2: 0xB9E5,
    data3: 0x4433,
    data4: [0x87, 0xC0, 0x68, 0xB6, 0xB7, 0x26, 0x99, 0xC7],
};

// Fmifs.dll FormatEx callback command codes (matches Rufus `src/format.h`)
const FMIFS_PROGRESS: u32 = 0;
const FMIFS_DONE: u32 = 11;

type FormatExCallback =
    unsafe extern "system" fn(command: u32, sub_action: u32, action_info: *mut core::ffi::c_void) -> u8;

type FnFormatEx = unsafe extern "system" fn(
    drive_root: *const u16,
    media_flag: u32,
    format: *const u16,
    label: *const u16,
    quick_format: i32,
    cluster_size: u32,
    callback: FormatExCallback,
);

const FMIFS_REMOVABLE_MEDIA: u32 = 11;

thread_local! {
    static FORMAT_DONE_OK: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

unsafe extern "system" fn format_ex_callback(
    command: u32,
    _sub_action: u32,
    action_info: *mut core::ffi::c_void,
) -> u8 {
    if command == FMIFS_DONE && !action_info.is_null() {
        let success = *(action_info as *const u8) != 0;
        FORMAT_DONE_OK.with(|c| c.set(Some(success)));
    } else if command == FMIFS_PROGRESS {
        // Continue
    }
    1
}

fn to_wide_null(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(Some(0)).collect()
}

struct OwnedHandle(HANDLE);
impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE && !self.0.is_null() {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }
}

fn open_physical_drive(phy_num: u32) -> Result<OwnedHandle, String> {
    let path = format!("\\\\.\\PhysicalDrive{phy_num}");
    let wide = to_wide_null(&path);
    let h = unsafe {
        CreateFileW(
            wide.as_ptr(),
            GENERIC_READ | GENERIC_WRITE,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            ptr::null(),
            OPEN_EXISTING,
            0,
            ptr::null_mut(),
        )
    };
    if h == INVALID_HANDLE_VALUE {
        let err = unsafe { GetLastError() };
        if err == 5 {
            return Err(format!(
                "Access denied opening {path} (Win32 error 5). Please run BootLoom as Administrator."
            ));
        }
        return Err(format!("CreateFileW({path}) failed (Win32 error {err})"));
    }
    Ok(OwnedHandle(h))
}

fn ioctl_simple(h: HANDLE, code: u32) -> Result<(), u32> {
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            code,
            ptr::null(),
            0,
            ptr::null_mut(),
            0,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

fn get_disk_length(h: HANDLE) -> Result<i64, String> {
    let mut len: i64 = 0;
    let mut returned = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_GET_LENGTH_INFO,
            ptr::null(),
            0,
            (&mut len as *mut i64).cast(),
            core::mem::size_of::<i64>() as u32,
            &mut returned,
            ptr::null_mut(),
        )
    };
    if ok == 0 || len <= 0 {
        let err = unsafe { GetLastError() };
        return Err(format!("IOCTL_DISK_GET_LENGTH_INFO failed (Win32 error {err})"));
    }
    Ok(len)
}

fn create_and_layout_single_partition(
    h: HANDLE,
    disk_len: i64,
    scheme: PartitionScheme,
    fs: FormatFs,
) -> Result<(), String> {
    // 1. Lock & dismount best-effort (matches Rufus before layout changes)
    let _ = ioctl_simple(h, FSCTL_LOCK_VOLUME);
    let _ = ioctl_simple(h, FSCTL_DISMOUNT_VOLUME);

    // 2. Initialize partition table
    let mut create = unsafe { core::mem::zeroed::<CREATE_DISK>() };
    match scheme {
        PartitionScheme::Mbr => {
            create.PartitionStyle = PARTITION_STYLE_MBR;
            create.Anonymous.Mbr = CREATE_DISK_MBR {
                Signature: 0x424C_4F4D, // "BLOM"
            };
        }
        PartitionScheme::Gpt => {
            create.PartitionStyle = PARTITION_STYLE_GPT;
            create.Anonymous.Gpt.DiskId = PARTITION_BASIC_DATA_GUID;
            create.Anonymous.Gpt.MaxPartitionCount = 128;
        }
    }
    let mut ret = 0u32;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_CREATE_DISK,
            (&create as *const CREATE_DISK).cast(),
            core::mem::size_of::<CREATE_DISK>() as u32,
            ptr::null_mut(),
            0,
            &mut ret,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!("IOCTL_DISK_CREATE_DISK failed (Win32 error {err})"));
    }

    // 3. Create single 1 MiB-aligned primary partition
    const ALIGN: i64 = 1024 * 1024;
    let start = ALIGN;
    let tail_reserve = match scheme {
        PartitionScheme::Gpt => 1024 * 1024, // leave room for backup GPT header
        PartitionScheme::Mbr => 0,
    };
    let part_len = (disk_len - start - tail_reserve).max(ALIGN);

    let mut layout = unsafe { core::mem::zeroed::<DRIVE_LAYOUT_INFORMATION_EX>() };
    layout.PartitionCount = 1;
    let mut part = unsafe { core::mem::zeroed::<PARTITION_INFORMATION_EX>() };
    part.StartingOffset = start;
    part.PartitionLength = part_len;
    part.PartitionNumber = 1;
    part.RewritePartition = 1;

    match scheme {
        PartitionScheme::Mbr => {
            layout.PartitionStyle = PARTITION_STYLE_MBR as u32;
            layout.Anonymous.Mbr.Signature = 0x424C_4F4D;
            part.PartitionStyle = PARTITION_STYLE_MBR;
            part.Anonymous.Mbr.PartitionType = match fs {
                FormatFs::Fat32 => 0x0C, // FAT32 LBA (never falls back to FAT16!)
                FormatFs::Exfat | FormatFs::Ntfs | FormatFs::Refs => 0x07, // IFS/NTFS/exFAT
                _ => 0x07,
            };
            part.Anonymous.Mbr.BootIndicator = 0;
            part.Anonymous.Mbr.RecognizedPartition = 1;
        }
        PartitionScheme::Gpt => {
            layout.PartitionStyle = PARTITION_STYLE_GPT as u32;
            layout.Anonymous.Gpt.StartingUsableOffset = ALIGN;
            layout.Anonymous.Gpt.UsableLength = (disk_len - 2 * ALIGN).max(ALIGN);
            layout.Anonymous.Gpt.MaxPartitionCount = 128;
            part.PartitionStyle = PARTITION_STYLE_GPT;
            part.Anonymous.Gpt.PartitionType = PARTITION_BASIC_DATA_GUID;
            part.Anonymous.Gpt.PartitionId = PARTITION_BASIC_DATA_GUID;
            part.Anonymous.Gpt.Attributes = 0;
        }
    }
    layout.PartitionEntry[0] = part;

    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_DISK_SET_DRIVE_LAYOUT_EX,
            (&layout as *const DRIVE_LAYOUT_INFORMATION_EX).cast(),
            core::mem::size_of::<DRIVE_LAYOUT_INFORMATION_EX>() as u32,
            ptr::null_mut(),
            0,
            &mut ret,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        let err = unsafe { GetLastError() };
        return Err(format!(
            "IOCTL_DISK_SET_DRIVE_LAYOUT_EX failed (Win32 error {err})"
        ));
    }

    let _ = ioctl_simple(h, IOCTL_DISK_UPDATE_PROPERTIES);
    Ok(())
}

fn find_first_free_drive_letter() -> Option<String> {
    let mask = unsafe { GetLogicalDrives() };
    for idx in 3..26u32 {
        // Start from D: (skip A:, B:, C:)
        if (mask & (1 << idx)) == 0 {
            let letter = (b'A' + idx as u8) as char;
            return Some(format!("{letter}:\\"));
        }
    }
    None
}

fn find_volume_for_drive_letter(letter_root: &str) -> Option<String> {
    let wide = to_wide_null(letter_root);
    let mut buf = [0u16; 64];
    let ok = unsafe { GetVolumeNameForVolumeMountPointW(wide.as_ptr(), buf.as_mut_ptr(), 64) };
    if ok == 0 {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

fn enumerate_volumes() -> Vec<String> {
    let mut out = Vec::new();
    let mut buf = [0u16; 64];
    let h = unsafe { FindFirstVolumeW(buf.as_mut_ptr(), 64) };
    if h == INVALID_HANDLE_VALUE {
        return out;
    }
    loop {
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        out.push(String::from_utf16_lossy(&buf[..end]));
        let more = unsafe { FindNextVolumeW(h, buf.as_mut_ptr(), 64) };
        if more == 0 {
            break;
        }
    }
    unsafe {
        FindVolumeClose(h);
    }
    out
}

/// Call `fmifs.dll`'s `FormatEx()` directly (same approach as Rufus 4.16 `src/format.c`).
fn call_fmifs_format_ex(volume_guid: &str, fs_name: &str, label: &str) -> Result<(), String> {
    // Rufus quirk note (`src/format.c:607`): FormatEx fails if Volume GUID path ends with `\`.
    let vol_no_slash = volume_guid.trim_end_matches('\\');
    let dll_name = to_wide_null("fmifs.dll");
    let lib = unsafe { LoadLibraryW(dll_name.as_ptr()) };
    if lib.is_null() {
        return Err("Failed to load fmifs.dll".to_string());
    }
    let proc = unsafe { GetProcAddress(lib, b"FormatEx\0".as_ptr()) };
    let Some(proc_fn) = proc else {
        return Err("FormatEx symbol not found in fmifs.dll".to_string());
    };
    let format_ex: FnFormatEx = unsafe { core::mem::transmute(proc_fn) };

    let w_vol = to_wide_null(vol_no_slash);
    let w_fs = to_wide_null(fs_name);
    let w_lbl = to_wide_null(label);

    FORMAT_DONE_OK.with(|c| c.set(None));
    unsafe {
        format_ex(
            w_vol.as_ptr(),
            FMIFS_REMOVABLE_MEDIA,
            w_fs.as_ptr(),
            w_lbl.as_ptr(),
            1, // quick format
            0, // default cluster size
            format_ex_callback,
        );
    }
    match FORMAT_DONE_OK.with(|c| c.get()) {
        Some(true) => Ok(()),
        Some(false) => Err(format!("fmifs.dll FormatEx({fs_name}) reported failure")),
        None => Err(format!("fmifs.dll FormatEx({fs_name}) did not signal completion")),
    }
}

/// Full native Win32 format pipeline for `\\.\PhysicalDrive{phy_num}`:
/// 1. Snapshot existing volumes
/// 2. Lock, dismount, `IOCTL_DISK_CREATE_DISK`, `IOCTL_DISK_SET_DRIVE_LAYOUT_EX`, `IOCTL_DISK_UPDATE_PROPERTIES`
/// 3. Wait for the newly created volume GUID to appear
/// 4. Format via `fmifs.dll` `FormatEx()` (no trailing backslash!)
/// 5. Mount via `SetVolumeMountPointW` so the USB always gets a drive letter
pub fn format_physical_drive_native(
    phy_num: u32,
    scheme: PartitionScheme,
    fs: FormatFs,
    label: &str,
) -> Result<String, String> {
    let win_fs = match fs {
        FormatFs::Fat32 => "FAT32",
        FormatFs::Exfat => "exFAT",
        FormatFs::Ntfs => "NTFS",
        FormatFs::Refs => "ReFS",
        _ => return Err(format!("{fs:?} formatting requires Linux host tools.")),
    };

    let before_vols = enumerate_volumes();
    let handle = open_physical_drive(phy_num)?;
    let disk_len = get_disk_length(handle.0)?;
    create_and_layout_single_partition(handle.0, disk_len, scheme, fs)?;
    drop(handle);

    // Wait up to 8s for Windows PnP / MountMgr to surface the new volume GUID
    let mut new_vol: Option<String> = None;
    for _ in 0..16 {
        std::thread::sleep(std::time::Duration::from_millis(500));
        let now_vols = enumerate_volumes();
        if let Some(v) = now_vols.into_iter().find(|v| !before_vols.contains(v)) {
            new_vol = Some(v);
            break;
        }
    }
    let vol_guid = new_vol.ok_or_else(|| {
        format!("Partition created on PhysicalDrive{phy_num}, but Windows did not expose a new volume GUID within 8s.")
    })?;

    call_fmifs_format_ex(&vol_guid, win_fs, label)?;

    let mut assigned = None;
    if let Some(letter_root) = find_first_free_drive_letter() {
        let w_mount = to_wide_null(&letter_root);
        let vol_with_slash = if vol_guid.ends_with('\\') {
            vol_guid.clone()
        } else {
            format!("{vol_guid}\\")
        };
        let w_vol = to_wide_null(&vol_with_slash);
        let ok = unsafe { SetVolumeMountPointW(w_mount.as_ptr(), w_vol.as_ptr()) };
        if ok != 0 {
            assigned = Some(letter_root);
        } else if find_volume_for_drive_letter(&letter_root).is_some() {
            assigned = Some(letter_root);
        }
    }

    let letter_note = match assigned {
        Some(l) => format!(" mounted at {l}"),
        None => String::new(),
    };
    Ok(format!(
        "Formatted \\\\.\\PhysicalDrive{phy_num} ({scheme:?} + {win_fs}, label '{label}') via native Win32/fmifs{letter_note}"
    ))
}

/// Read `Ventoy2Disk` CLI output files (`cli_done.txt` and `cli_log.txt`) if present.
pub fn read_ventoy_cli_result(win_dir: &Path) -> Result<String, String> {
    let done_path = win_dir.join("cli_done.txt");
    let log_path = win_dir.join("cli_log.txt");
    let log_text = std::fs::read_to_string(&log_path).unwrap_or_default();
    if let Ok(done) = std::fs::read_to_string(&done_path) {
        let trimmed = done.trim();
        if trimmed == "0" {
            return Ok(if log_text.trim().is_empty() {
                "Ventoy2Disk completed successfully".to_string()
            } else {
                log_text.trim().to_string()
            });
        }
        return Err(format!(
            "Ventoy2Disk exited with cli_done={trimmed}. {}",
            log_text.trim()
        ));
    }
    if !log_text.trim().is_empty() {
        return Err(format!(
            "Ventoy2Disk did not write cli_done.txt. Log: {}",
            log_text.trim()
        ));
    }
    Err("Ventoy2Disk did not write cli_done.txt or cli_log.txt — check if UAC was denied or antivirus blocked Ventoy2Disk_X64.exe.".to_string())
}
