use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

fn temp_part_path(dst: &Path) -> PathBuf {
    let leaf = dst.file_name().and_then(|s| s.to_str()).unwrap_or("file");
    dst.parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{leaf}.bootloom.part"))
}

pub type BatchCopyResult = Result<Vec<(PathBuf, Result<(), String>)>, String>;

/// Copy `src_file` across `target_dirs` atomically while streaming combined percentage progress.
pub fn batch_copy_to_targets_with_progress<F>(
    src_file: &Path,
    target_dirs: &[PathBuf],
    mut on_progress: F,
) -> BatchCopyResult
where
    F: FnMut(u8, &str),
{
    if !src_file.is_file() {
        return Err(format!("Source image not found: {}", src_file.display()));
    }
    if target_dirs.is_empty() {
        return Err("Select at least one target USB directory.".to_string());
    }
    let meta = fs::metadata(src_file).map_err(|e| e.to_string())?;
    let file_sz = meta.len();
    let grand_total = (file_sz.saturating_mul(target_dirs.len() as u64)).max(1);
    let fname = src_file
        .file_name()
        .ok_or_else(|| "Missing source filename".to_string())?;

    let mut total_done: u64 = 0;
    let mut results = Vec::new();
    let mut buf = vec![0u8; 4 * 1024 * 1024];

    for dir in target_dirs {
        if let Some(avail) = available_space_bytes(dir) {
            if avail < file_sz {
                results.push((
                    dir.clone(),
                    Err(format!(
                        "Insufficient free space ({} MB free, need {} MB)",
                        avail / (1024 * 1024),
                        file_sz / (1024 * 1024)
                    )),
                ));
                total_done += file_sz;
                continue;
            }
        }
        let dst = dir.join(fname);
        let tmp = temp_part_path(&dst);
        let res = (|| -> Result<(), String> {
            let mut r = fs::File::open(src_file).map_err(|e| e.to_string())?;
            let mut w = fs::File::create(&tmp).map_err(|e| e.to_string())?;
            loop {
                let n = r.read(&mut buf).map_err(|e| e.to_string())?;
                if n == 0 {
                    break;
                }
                w.write_all(&buf[..n]).map_err(|e| e.to_string())?;
                total_done += n as u64;
                let pct = ((total_done * 99) / grand_total).clamp(1, 99) as u8;
                on_progress(pct, &format!("Copying to {} ({pct}%)...", dir.display()));
            }
            w.sync_all().map_err(|e| e.to_string())?;
            fs::rename(&tmp, &dst).map_err(|e| e.to_string())?;
            Ok(())
        })();
        if res.is_err() {
            let _ = fs::remove_file(&tmp);
        }
        results.push((dir.clone(), res));
    }
    on_progress(100, "Multi-USB ISO sync finished");
    Ok(results)
}

/// Copy an image or directory payload to multiple USB mount roots in parallel.
pub async fn batch_copy_to_targets(
    src_file: PathBuf,
    target_dirs: Vec<PathBuf>,
) -> Vec<(PathBuf, Result<(), String>)> {
    let mut handles = Vec::new();
    for dir in target_dirs {
        let src = src_file.clone();
        handles.push(tokio::spawn(async move {
            let fname = src.file_name().unwrap_or_default();
            let dest = Path::new(&dir).join(fname);
            let res = tokio::fs::copy(&src, &dest)
                .await
                .map(|_| ())
                .map_err(|e| e.to_string());
            (dir, res)
        }));
    }
    let mut results = Vec::new();
    for h in handles {
        if let Ok(r) = h.await {
            results.push(r);
        }
    }
    results
}

#[derive(Debug, Clone)]
pub struct CloneReport {
    pub targets_ok: usize,
    pub files_copied: usize,
    pub bytes_copied: u64,
    pub details: Vec<(String, String)>,
}

fn should_skip_clone_entry(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.starts_with('.')
        || lower.contains(".bootloom.part")
        || lower == "system volume information"
        || lower == "$recycle.bin"
        || lower == "lost+found"
}

fn collect_clone_files(root: &Path, rel: &Path, out: &mut Vec<(PathBuf, PathBuf, u64)>) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    for e in entries.flatten() {
        let fname = e.file_name();
        let fname_s = fname.to_string_lossy();
        if should_skip_clone_entry(&fname_s) {
            continue;
        }
        let Ok(meta) = fs::symlink_metadata(e.path()) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let next_rel = rel.join(&fname);
        if meta.is_dir() {
            collect_clone_files(&e.path(), &next_rel, out);
        } else if meta.is_file() {
            out.push((e.path(), next_rel, meta.len()));
        }
    }
}

fn available_space_bytes(mount: &Path) -> Option<u64> {
    #[cfg(not(target_os = "windows"))]
    {
        let out = std::process::Command::new("df")
            .args(["-kP"])
            .arg(mount)
            .output()
            .ok()?;
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            if let Some(line) = text.lines().nth(1) {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 4 {
                    return cols[3].parse::<u64>().ok().map(|kb| kb.saturating_mul(1024));
                }
            }
        }
        None
    }
    #[cfg(target_os = "windows")]
    {
        let q = mount.display().to_string().replace('\'', "''");
        let ps = format!(
            "$p = [System.IO.Path]::GetPathRoot('{q}'); [System.IO.DriveInfo]::new($p).AvailableFreeSpace"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps])
            .output()
            .ok()?;
        String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok()
    }
}

/// Master USB-to-USB cloner: copies all BootLoom ISOs, `ventoy/` configs/themes, `.dat` persistence files,
/// and `BootLoom-*` assets from `master_root` onto each destination mounted USB drive with live byte progress.
pub fn clone_bootloom_usb_dirs<F>(
    master_root: &Path,
    target_mounts: &[PathBuf],
    mut on_progress: F,
) -> Result<CloneReport, String>
where
    F: FnMut(u8, &str),
{
    if !master_root.is_dir() {
        return Err(format!(
            "Master USB mount directory does not exist: {}",
            master_root.display()
        ));
    }
    let canon_master = fs::canonicalize(master_root).map_err(|e| e.to_string())?;
    let mut files = Vec::new();
    collect_clone_files(&canon_master, Path::new(""), &mut files);
    if files.is_empty() {
        return Err("Master USB contains no files to clone.".to_string());
    }

    let valid_targets: Vec<PathBuf> = target_mounts
        .iter()
        .filter(|t| fs::canonicalize(t).ok().is_some_and(|c| c != canon_master && c.is_dir()))
        .cloned()
        .collect();
    if valid_targets.is_empty() {
        return Err("Select at least one different mounted target USB drive.".to_string());
    }

    let per_target_bytes: u64 = files.iter().map(|(_, _, sz)| *sz).sum();
    let grand_total = (per_target_bytes.saturating_mul(valid_targets.len() as u64)).max(1);
    let mut total_done: u64 = 0;
    let mut files_copied: usize = 0;
    let mut targets_ok: usize = 0;
    let mut details = Vec::new();
    let mut buf = vec![0u8; 4 * 1024 * 1024];

    for target_root in &valid_targets {
        if let Some(avail) = available_space_bytes(target_root) {
            if avail < per_target_bytes {
                let need_mb = per_target_bytes / (1024 * 1024);
                let have_mb = avail / (1024 * 1024);
                details.push((
                    target_root.display().to_string(),
                    format!("Failed: insufficient space ({have_mb} MB free, need {need_mb} MB)"),
                ));
                total_done += per_target_bytes;
                continue;
            }
        }
        let mut target_err: Option<String> = None;
        for (src, rel, _) in &files {
            let dst = target_root.join(rel);
            if let Some(p) = dst.parent() {
                if let Err(e) = fs::create_dir_all(p) {
                    target_err = Some(e.to_string());
                    break;
                }
            }
            let tmp = temp_part_path(&dst);
            let mut r = match fs::File::open(src) {
                Ok(f) => f,
                Err(e) => {
                    target_err = Some(e.to_string());
                    break;
                }
            };
            let mut w = match fs::File::create(&tmp) {
                Ok(f) => f,
                Err(e) => {
                    target_err = Some(e.to_string());
                    break;
                }
            };

            loop {
                let n = match r.read(&mut buf) {
                    Ok(n) => n,
                    Err(e) => {
                        target_err = Some(e.to_string());
                        break;
                    }
                };
                if n == 0 {
                    break;
                }
                if let Err(e) = w.write_all(&buf[..n]) {
                    target_err = Some(e.to_string());
                    break;
                }
                total_done += n as u64;
                let pct = ((total_done * 99) / grand_total).clamp(1, 99) as u8;
                on_progress(
                    pct,
                    &format!(
                        "Cloning {} -> {} ({pct}%)...",
                        rel.display(),
                        target_root.display()
                    ),
                );
            }
            if target_err.is_some() {
                let _ = fs::remove_file(&tmp);
                break;
            }
            if let Err(e) = w.sync_all().and_then(|_| fs::rename(&tmp, &dst)) {
                let _ = fs::remove_file(&tmp);
                target_err = Some(e.to_string());
                break;
            }
            files_copied += 1;
        }

        match target_err {
            None => {
                targets_ok += 1;
                details.push((target_root.display().to_string(), "Cloned OK".to_string()));
            }
            Some(e) => {
                details.push((target_root.display().to_string(), format!("Failed: {e}")));
            }
        }
    }

    on_progress(100, "Master USB clone complete");
    Ok(CloneReport {
        targets_ok,
        files_copied,
        bytes_copied: total_done,
        details,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_clone_bootloom_usb_dirs_preserves_isos_and_ventoy() {
        let base = std::env::temp_dir().join(format!("bootloom_clone_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let master = base.join("master");
        let dst = base.join("dst");
        fs::create_dir_all(master.join("ventoy/theme")).unwrap();
        fs::create_dir_all(&dst).unwrap();
        fs::write(master.join("ventoy/ventoy.json"), r#"{"menu_alias":[]}"#).unwrap();
        fs::write(master.join("ubuntu.iso"), b"ISO_BYTES").unwrap();

        let rep = clone_bootloom_usb_dirs(&master, std::slice::from_ref(&dst), |_, _| {}).unwrap();
        assert_eq!(rep.targets_ok, 1);
        assert_eq!(rep.files_copied, 2);
        assert!(dst.join("ventoy/ventoy.json").is_file());
        assert_eq!(fs::read(dst.join("ubuntu.iso")).unwrap(), b"ISO_BYTES");

        let part_p = temp_part_path(&dst.join("ubuntu.iso"));
        assert_eq!(
            part_p.file_name().and_then(|s| s.to_str()),
            Some(".ubuntu.iso.bootloom.part")
        );

        let mut pcts = Vec::new();
        let sync_res = batch_copy_to_targets_with_progress(
            &master.join("ubuntu.iso"),
            &[dst.join("sub")],
            |pct, _| pcts.push(pct),
        );
        // dst/sub doesn't exist yet -> verify error cleanup doesn't panic
        assert!(sync_res.is_ok());
        assert_eq!(pcts.last().copied(), Some(100));

        let _ = fs::remove_dir_all(&base);
    }
}
