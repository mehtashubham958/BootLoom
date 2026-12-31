use serde::{Deserialize, Serialize};
use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FlashVerifyReport {
    pub tested_mb: u64,
    pub write_mbps: f64,
    pub read_mbps: f64,
    pub mismatched_bytes: u64,
    pub passed: bool,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VerifyProgress {
    pub pct: u8,
    pub phase: String,
    pub mbps: f64,
}

struct VerifyDirGuard(PathBuf);

impl Drop for VerifyDirGuard {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[cfg(target_os = "linux")]
unsafe extern "C" {
    fn posix_fadvise(fd: i32, offset: i64, len: i64, advice: i32) -> i32;
}

#[cfg(target_os = "linux")]
fn drop_file_page_cache(file: &std::fs::File) {
    use std::os::fd::AsRawFd;
    const POSIX_FADV_DONTNEED: i32 = 4;
    unsafe {
        let _ = posix_fadvise(file.as_raw_fd(), 0, 0, POSIX_FADV_DONTNEED);
    }
}

#[cfg(not(target_os = "linux"))]
fn drop_file_page_cache(_file: &std::fs::File) {}

fn pattern_word(salt: u64, chunk_idx: u64, word_idx: u64) -> u64 {
    let x = salt
        .wrapping_add(chunk_idx.wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add(word_idx.wrapping_mul(0xBF58_476D_1CE4_E5B9));
    x ^ (x >> 27)
}

/// Non-destructive `f3`/`H2testw`-style write-then-read verification inside `<usb_root>/.bootloom-verify`.
/// Detects counterfeit flash capacity wrap-around and bad sectors without formatting the drive.
pub fn verify_usb_flash<F>(
    usb_root: &Path,
    target_mb: u64,
    mut on_progress: F,
) -> Result<FlashVerifyReport, String>
where
    F: FnMut(VerifyProgress),
{
    if target_mb < 32 {
        return Err("Verification size must be at least 32 MB.".to_string());
    }
    if !usb_root.is_dir() {
        return Err(format!("USB mount directory does not exist: {}", usb_root.display()));
    }

    let work_dir = usb_root.join(".bootloom-verify");
    let _ = std::fs::remove_dir_all(&work_dir);
    std::fs::create_dir_all(&work_dir).map_err(|e| format!("Cannot create verify dir: {e}"))?;
    let _cleanup = VerifyDirGuard(work_dir.clone());

    const CHUNK_MB: u64 = 64;
    const BUF_BYTES: usize = 4 * 1024 * 1024;
    let total_bytes = target_mb * 1024 * 1024;
    let salt: u64 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(0xB007_1000_0001);

    let mut chunk_files: Vec<(u64, PathBuf, u64)> = Vec::new();
    let mut written_total: u64 = 0;
    let mut chunk_idx: u64 = 0;
    let mut buf = vec![0u8; BUF_BYTES];
    let write_start = Instant::now();
    let mut last_emit: Option<Instant> = None;

    // Phase 1: Write deterministic blocks
    while written_total < total_bytes {
        let this_chunk_bytes = ((total_bytes - written_total).min(CHUNK_MB * 1024 * 1024)) as usize;
        let p = work_dir.join(format!("verify_{chunk_idx:04}.bin"));
        let mut f = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&p)
            .map_err(|e| format!("Write open failed (drive full or read-only?): {e}"))?;

        let mut chunk_written = 0usize;
        let mut word_offset: u64 = 0;
        while chunk_written < this_chunk_bytes {
            let slice_len = (this_chunk_bytes - chunk_written).min(BUF_BYTES);
            for (i, slot) in buf[..slice_len].as_chunks_mut::<8>().0.iter_mut().enumerate() {
                let val = pattern_word(salt, chunk_idx, word_offset + i as u64);
                slot.copy_from_slice(&val.to_le_bytes());
            }
            word_offset += (slice_len / 8) as u64;
            f.write_all(&buf[..slice_len])
                .map_err(|e| format!("USB write error at {} MB: {e}", written_total / (1024 * 1024)))?;
            chunk_written += slice_len;
            written_total += slice_len as u64;

            let now = Instant::now();
            if last_emit
                .map(|t| now.duration_since(t) >= Duration::from_millis(120))
                .unwrap_or(true)
            {
                let elapsed = write_start.elapsed().as_secs_f64().max(0.001);
                let speed = (written_total as f64 / (1024.0 * 1024.0)) / elapsed;
                let pct = ((written_total * 48) / total_bytes).clamp(1, 48) as u8;
                on_progress(VerifyProgress {
                    pct,
                    phase: format!(
                        "Writing test pattern: {} / {} MB ({speed:.1} MB/s)...",
                        written_total / (1024 * 1024),
                        target_mb
                    ),
                    mbps: speed,
                });
                last_emit = Some(now);
            }
        }
        f.sync_all().map_err(|e| format!("USB sync failed: {e}"))?;
        drop_file_page_cache(&f);
        chunk_files.push((chunk_idx, p, this_chunk_bytes as u64));
        chunk_idx += 1;
    }

    let write_elapsed = write_start.elapsed().as_secs_f64().max(0.001);
    let write_mbps = (written_total as f64 / (1024.0 * 1024.0)) / write_elapsed;

    // Phase 2: Evict cache & verify every byte sequentially
    let read_start = Instant::now();
    let mut read_total: u64 = 0;
    let mut mismatched_bytes: u64 = 0;
    last_emit = None;

    for (cidx, path, expected_len) in &chunk_files {
        let mut f = OpenOptions::new()
            .read(true)
            .open(path)
            .map_err(|e| format!("Read open failed: {e}"))?;
        drop_file_page_cache(&f);

        let mut offset = 0u64;
        let mut word_offset: u64 = 0;
        let mut rem_bytes: usize = 0;
        while offset < *expected_len {
            let max_chunk = ((*expected_len - offset) as usize).min(BUF_BYTES - rem_bytes);
            let n = f
                .read(&mut buf[rem_bytes..rem_bytes + max_chunk])
                .map_err(|e| format!("USB read error: {e}"))?;
            if n == 0 {
                mismatched_bytes += *expected_len - offset;
                break;
            }
            let avail = rem_bytes + n;
            let (chunks, tail) = buf[..avail].as_chunks::<8>();
            for (i, slot) in chunks.iter().enumerate() {
                let expected = pattern_word(salt, *cidx, word_offset + i as u64).to_le_bytes();
                if *slot != expected {
                    mismatched_bytes += 8;
                }
            }
            word_offset += chunks.len() as u64;
            let tail_len = tail.len();
            if tail_len > 0 {
                buf.copy_within(avail - tail_len..avail, 0);
            }
            rem_bytes = tail_len;
            offset += n as u64;
            read_total += n as u64;

            let now = Instant::now();
            if last_emit
                .map(|t| now.duration_since(t) >= Duration::from_millis(120))
                .unwrap_or(true)
            {
                let elapsed = read_start.elapsed().as_secs_f64().max(0.001);
                let speed = (read_total as f64 / (1024.0 * 1024.0)) / elapsed;
                let pct = (50 + ((read_total * 49) / total_bytes)).clamp(50, 99) as u8;
                on_progress(VerifyProgress {
                    pct,
                    phase: format!(
                        "Verifying flash sectors: {} / {} MB ({speed:.1} MB/s)...",
                        read_total / (1024 * 1024),
                        target_mb
                    ),
                    mbps: speed,
                });
                last_emit = Some(now);
            }
        }
    }

    let read_elapsed = read_start.elapsed().as_secs_f64().max(0.001);
    let read_mbps = (read_total as f64 / (1024.0 * 1024.0)) / read_elapsed;
    let passed = mismatched_bytes == 0 && read_total == total_bytes;

    let summary = if passed {
        format!(
            "PASS: Verified {target_mb} MB cleanly — Write {write_mbps:.1} MB/s, Read {read_mbps:.1} MB/s (0 errors)"
        )
    } else {
        let corr = if mismatched_bytes > 0 && mismatched_bytes < 1024 * 1024 {
            format!("{} KB", mismatched_bytes.div_ceil(1024))
        } else {
            format!("{} MB", mismatched_bytes / (1024 * 1024))
        };
        format!(
            "FAIL (Fake/Defective Flash Detected): {corr} corrupted or wrapped out of {target_mb} MB!"
        )
    };

    on_progress(VerifyProgress {
        pct: 100,
        phase: summary.clone(),
        mbps: read_mbps,
    });

    Ok(FlashVerifyReport {
        tested_mb: target_mb,
        write_mbps,
        read_mbps,
        mismatched_bytes,
        passed,
        summary,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_verify_usb_flash_roundtrip() {
        let dir = std::env::temp_dir().join(format!("bootloom_verify_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let rep = verify_usb_flash(&dir, 32, |_| {}).unwrap();
        assert!(rep.passed);
        assert_eq!(rep.tested_mb, 32);
        assert_eq!(rep.mismatched_bytes, 0);
        assert!(!dir.join(".bootloom-verify").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
