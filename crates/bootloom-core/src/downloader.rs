use crate::catalog::{curated_catalog_effective, IsoEntry};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256, Sha512};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use thiserror::Error;
use tokio::io::{AsyncWriteExt, BufWriter};

static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Error)]
pub enum DownloadError {
    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("SHA-256 mismatch: expected {expected}, got {actual}")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("Untrusted or unapproved download source: {0}")]
    UntrustedSource(String),
    #[error("Unsafe target filename: {0}")]
    UnsafeFilename(String),
    #[error("GPG signature verification failed: {0}")]
    SignatureInvalid(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationOutcome {
    GpgAndChecksumVerified,
    ChecksumOnlyUnsigned,
    Unverified,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CatalogDownloadResult {
    pub dest_path: PathBuf,
    pub sha256: String,
    pub verification: VerificationOutcome,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DownloadProgress {
    pub id: String,
    pub downloaded_bytes: u64,
    pub total_bytes: u64,
    pub speed_mbps: f64,
    pub verified: Option<bool>,
    #[serde(default)]
    pub trust: Option<VerificationOutcome>,
}

/// Validate that a filename is a single clean filename with no traversal or special characters.
pub fn validate_safe_filename(filename: &str) -> Result<String, DownloadError> {
    let trimmed = filename.trim();
    if trimmed.is_empty()
        || trimmed == "."
        || trimmed == ".."
        || trimmed.starts_with('.')
        || trimmed.len() > 255
        || trimmed.contains(['/', '\\', '\0', ':', '*', '?', '"', '<', '>', '|'])
        || trimmed.bytes().any(|b| b < 0x20)
    {
        return Err(DownloadError::UnsafeFilename(format!(
            "Rejected unsafe filename '{filename}'"
        )));
    }
    Ok(trimmed.to_string())
}

/// Validate HTTPS download URL, block loopback/link-local hosts, and enforce optional host allowlist.
pub fn validate_download_url(
    url: &str,
    allowed_hosts: Option<&[&str]>,
) -> Result<String, DownloadError> {
    let rest = url.strip_prefix("https://").ok_or_else(|| {
        DownloadError::UntrustedSource(format!("Only HTTPS downloads are permitted: {url}"))
    })?;
    let authority = rest.split(&['/', '?', '#'][..]).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(DownloadError::UntrustedSource(format!(
            "Invalid download authority in URL: {url}"
        )));
    }
    let host = if authority.starts_with('[') {
        authority
            .split(']')
            .next()
            .map(|s| format!("{s}]"))
            .unwrap_or_default()
    } else {
        authority.split(':').next().unwrap_or("").to_string()
    }
    .to_lowercase();

    if host.is_empty()
        || host == "localhost"
        || host == "[::1]"
        || host.starts_with("127.")
        || host.starts_with("169.254.")
        || host.starts_with("0.")
        || host.ends_with(".local")
    {
        return Err(DownloadError::UntrustedSource(format!(
            "Blocked internal/loopback download host '{host}'"
        )));
    }

    if let Some(allow) = allowed_hosts {
        let host_ok = allow
            .iter()
            .any(|h| h.eq_ignore_ascii_case(&host) || host.ends_with(&format!(".{}", h.to_lowercase())));
        if !host_ok {
            return Err(DownloadError::UntrustedSource(format!(
                "Host '{host}' is not on approved catalog host allowlist"
            )));
        }
    }
    Ok(host)
}

/// Resolve and validate a curated catalog ID strictly against `curated_catalog()`.
pub fn resolve_approved_catalog_entry(id: &str) -> Result<IsoEntry, DownloadError> {
    let entry = curated_catalog_effective()
        .into_iter()
        .find(|e| e.id == id)
        .ok_or_else(|| {
            DownloadError::UntrustedSource(format!("Catalog ID '{id}' is not in approved ISO catalog"))
        })?;
    validate_download_url(&entry.url, None)?;
    validate_safe_filename(&entry.filename)?;
    if let Some(su) = &entry.sha256_url {
        validate_download_url(su, None)?;
    }
    Ok(entry)
}

struct PartCleanupGuard(Option<PathBuf>);
impl Drop for PartCleanupGuard {
    fn drop(&mut self) {
        if let Some(p) = self.0.take() {
            let _ = std::fs::remove_file(&p);
        }
    }
}

fn build_hardened_http_client(timeout: Duration) -> Result<reqwest::Client, reqwest::Error> {
    let policy = reqwest::redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 6 {
            return attempt.error("Too many HTTP redirects");
        }
        if attempt.url().scheme() != "https" {
            return attempt.error("Blocked redirect to non-HTTPS URL");
        }
        if let Some(h) = attempt.url().host_str() {
            let hl = h.to_lowercase();
            if hl == "localhost"
                || hl == "::1"
                || hl == "[::1]"
                || hl.starts_with("127.")
                || hl.starts_with("169.254.")
            {
                return attempt.error("Blocked redirect to internal host");
            }
        }
        attempt.follow()
    });
    reqwest::Client::builder()
        .user_agent("BootLoom/0.1 (Linux; UEFI-Multiboot)")
        .connect_timeout(timeout)
        .redirect(policy)
        .build()
}

pub async fn download_and_verify<F>(
    id: &str,
    url: &str,
    dest_path: &Path,
    expected_sha256: Option<&str>,
    mut on_progress: F,
) -> Result<String, DownloadError>
where
    F: FnMut(DownloadProgress),
{
    validate_download_url(url, None)?;
    let dest_name = dest_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| DownloadError::UnsafeFilename("Missing target filename".into()))?;
    let safe_name = validate_safe_filename(dest_name)?;
    let parent_dir = dest_path
        .parent()
        .ok_or_else(|| DownloadError::UnsafeFilename("Missing parent directory".into()))?;
    tokio::fs::create_dir_all(parent_dir).await?;

    let client = build_hardened_http_client(Duration::from_secs(20))?;
    let res = client.get(url).send().await?.error_for_status()?;
    let total_bytes = res.content_length().unwrap_or(0);

    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let part_path = parent_dir.join(format!(".{safe_name}.bootloom.part.{}.{seq}", std::process::id()));
    let mut cleanup = PartCleanupGuard(Some(part_path.clone()));

    let file = tokio::fs::File::create(&part_path).await?;
    let mut writer = BufWriter::with_capacity(4 * 1024 * 1024, file);
    let mut hasher = Sha256::new();
    let mut downloaded: u64 = 0;
    let start = Instant::now();
    let mut last_emit: Option<Instant> = None;

    let mut stream = res.bytes_stream();
    while let Some(chunk) = stream.next().await {
        let bytes = chunk?;
        writer.write_all(&bytes).await?;
        hasher.update(&bytes);
        downloaded += bytes.len() as u64;

        let now = Instant::now();
        let should_emit = last_emit
            .map(|t| now.duration_since(t) >= Duration::from_millis(120))
            .unwrap_or(true);
        if should_emit {
            let elapsed = start.elapsed().as_secs_f64().max(0.001);
            on_progress(DownloadProgress {
                id: id.to_string(),
                downloaded_bytes: downloaded,
                total_bytes,
                speed_mbps: (downloaded as f64 / (1024.0 * 1024.0)) / elapsed,
                verified: None,
                trust: None,
            });
            last_emit = Some(now);
        }
    }

    let final_total = if total_bytes > 0 { total_bytes } else { downloaded };
    let elapsed = start.elapsed().as_secs_f64().max(0.001);
    let final_speed = (downloaded as f64 / (1024.0 * 1024.0)) / elapsed;
    on_progress(DownloadProgress {
        id: id.to_string(),
        downloaded_bytes: downloaded,
        total_bytes: final_total,
        speed_mbps: final_speed,
        verified: None,
        trust: None,
    });

    writer.flush().await?;
    let raw_file = writer.into_inner();
    raw_file.sync_all().await?;
    drop(raw_file);

    let actual_hex = hex::encode(hasher.finalize());
    if let Some(expected) = expected_sha256 {
        let exp_clean = expected.trim().to_lowercase();
        if actual_hex != exp_clean {
            return Err(DownloadError::ChecksumMismatch {
                expected: exp_clean,
                actual: actual_hex,
            });
        }
    }

    tokio::fs::rename(&part_path, dest_path).await?;
    cleanup.0 = None; // Atomic rename succeeded; do not delete final file

    on_progress(DownloadProgress {
        id: id.to_string(),
        downloaded_bytes: downloaded,
        total_bytes: downloaded,
        speed_mbps: final_speed,
        verified: Some(expected_sha256.is_some()),
        trust: None,
    });

    Ok(actual_hex)
}

/// Download a curated catalog ISO using server-authoritative URL, approved host allowlist,
/// atomic `.part` swap, and honest signature-trust vs checksum-integrity classification.
pub async fn download_catalog_iso_verified<F>(
    id: &str,
    dest_dir: &Path,
    claimed_url: Option<&str>,
    claimed_filename: Option<&str>,
    mut on_progress: F,
) -> Result<CatalogDownloadResult, DownloadError>
where
    F: FnMut(DownloadProgress),
{
    if dest_dir.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(DownloadError::UnsafeFilename(
            "Destination directory may not contain '..' traversal".into(),
        ));
    }
    let entry = resolve_approved_catalog_entry(id)?;
    let approved_host = validate_download_url(&entry.url, None)?;
    validate_download_url(&entry.url, Some(&[approved_host.as_str()]))?;

    if let Some(u) = claimed_url.filter(|s| !s.trim().is_empty()) {
        if u != entry.url {
            return Err(DownloadError::UntrustedSource(format!(
                "Caller URL does not match curated entry for '{id}'"
            )));
        }
    }
    let safe_filename = validate_safe_filename(&entry.filename)?;
    if let Some(f) = claimed_filename.filter(|s| !s.trim().is_empty()) {
        let safe_claimed = validate_safe_filename(f)?;
        if safe_claimed != safe_filename {
            return Err(DownloadError::UnsafeFilename(format!(
                "Caller filename '{f}' does not match catalog filename '{safe_filename}'"
            )));
        }
    }

    tokio::fs::create_dir_all(dest_dir).await?;
    let canon_dir = std::fs::canonicalize(dest_dir)?;
    let dest = canon_dir.join(&safe_filename);

    let sha_gpg = if let Some(sha_url) = &entry.sha256_url {
        let sha_host = validate_download_url(sha_url, None)?;
        validate_download_url(sha_url, Some(&[sha_host.as_str()]))?;
        resolve_expected_sha256_with_gpg(sha_url, &safe_filename)
            .await
            .map_err(|e| {
                if e.contains("BADSIG") {
                    DownloadError::SignatureInvalid(e)
                } else {
                    DownloadError::UntrustedSource(e)
                }
            })?
    } else {
        None
    };

    let expected_sha = sha_gpg.as_ref().map(|(h, _)| h.clone());
    let gpg_ok = sha_gpg.as_ref().and_then(|(_, g)| *g) == Some(true);

    let outcome = match (expected_sha.is_some(), gpg_ok) {
        (true, true) => VerificationOutcome::GpgAndChecksumVerified,
        (true, false) => VerificationOutcome::ChecksumOnlyUnsigned,
        (false, _) => VerificationOutcome::Unverified,
    };

    let lower_fn = safe_filename.to_ascii_lowercase();
    let needs_extract = lower_fn.ends_with(".zip")
        || lower_fn.ends_with(".bz2")
        || lower_fn.ends_with(".xz");

    let mut last_bytes = 0u64;
    let mut last_speed = 0.0f64;
    let actual_sha = download_and_verify(&entry.id, &entry.url, &dest, expected_sha.as_deref(), |mut prog| {
        last_bytes = prog.downloaded_bytes.max(prog.total_bytes);
        last_speed = prog.speed_mbps;
        if prog.verified.is_some() {
            if needs_extract {
                // Hold off emitting 100% completion until compressed archive extraction finishes cleanly
                prog.verified = None;
                prog.trust = None;
                on_progress(prog);
                return;
            }
            prog.trust = Some(outcome);
            prog.verified = Some(matches!(
                outcome,
                VerificationOutcome::GpgAndChecksumVerified | VerificationOutcome::ChecksumOnlyUnsigned
            ));
        }
        on_progress(prog);
    })
    .await?;

    let (final_path, extracted) = maybe_extract_compressed_image(&dest)?;
    if needs_extract {
        on_progress(DownloadProgress {
            id: entry.id.clone(),
            downloaded_bytes: last_bytes,
            total_bytes: last_bytes,
            speed_mbps: last_speed,
            verified: Some(matches!(
                outcome,
                VerificationOutcome::GpgAndChecksumVerified | VerificationOutcome::ChecksumOnlyUnsigned
            )),
            trust: Some(outcome),
        });
    }

    let extract_note = if extracted { " + auto-extracted boot image" } else { "" };
    let summary = match outcome {
        VerificationOutcome::GpgAndChecksumVerified => {
            format!("ISO downloaded, GPG signature & SHA-256 verified (authentic publisher){extract_note}")
        }
        VerificationOutcome::ChecksumOnlyUnsigned => {
            format!("ISO downloaded & SHA-256 checksum verified (UNSIGNED: no trusted GPG signature){extract_note}")
        }
        VerificationOutcome::Unverified => {
            format!("ISO downloaded (UNVERIFIED: no official checksum published){extract_note}")
        }
    };

    Ok(CatalogDownloadResult {
        dest_path: final_path,
        sha256: actual_sha,
        verification: outcome,
        summary,
    })
}

/// Automatically decompress `.zip`, `.bz2`, or `.xz` downloaded images to raw `.iso`/`.img` atomically.
pub fn maybe_extract_compressed_image(archive_path: &Path) -> Result<(PathBuf, bool), DownloadError> {
    let fname = archive_path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or_else(|| DownloadError::UnsafeFilename("Missing archive filename".into()))?;
    let lower = fname.to_ascii_lowercase();
    let parent = archive_path
        .parent()
        .ok_or_else(|| DownloadError::UnsafeFilename("Missing archive directory".into()))?;

    if lower.ends_with(".zip") {
        let f = std::fs::File::open(archive_path)?;
        let mut zip = zip::ZipArchive::new(f)
            .map_err(|e| DownloadError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e)))?;

        let mut picked_idx = None;
        for i in 0..zip.len() {
            if let Ok(entry) = zip.by_index(i) {
                if !entry.is_file() {
                    continue;
                }
                let elower = entry.name().to_ascii_lowercase();
                if elower.ends_with(".iso") || elower.ends_with(".img") || elower.ends_with(".vhd") {
                    picked_idx = Some(i);
                    break;
                }
            }
        }
        let idx = picked_idx.ok_or_else(|| {
            DownloadError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!("No bootable .iso/.img found inside {fname}"),
            ))
        })?;

        let mut entry = zip.by_index(idx).map_err(|e| {
            DownloadError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e))
        })?;
        let raw_leaf = Path::new(entry.name())
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("extracted.iso");
        let safe_out = validate_safe_filename(raw_leaf)?;
        let final_out = parent.join(&safe_out);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let part_out = parent.join(format!(".{safe_out}.bootloom.part.{}.{seq}", std::process::id()));
        let mut cleanup = PartCleanupGuard(Some(part_out.clone()));

        {
            let mut out_file = std::fs::File::create(&part_out)?;
            std::io::copy(&mut entry, &mut out_file)?;
            out_file.sync_all()?;
        }
        std::fs::rename(&part_out, &final_out)?;
        cleanup.0 = None;
        let _ = std::fs::remove_file(archive_path);
        return Ok((final_out, true));
    }

    if lower.ends_with(".bz2") || lower.ends_with(".xz") {
        let is_bz2 = lower.ends_with(".bz2");
        let stripped = fname
            .strip_suffix(if is_bz2 { ".bz2" } else { ".xz" })
            .or_else(|| fname.strip_suffix(if is_bz2 { ".BZ2" } else { ".XZ" }))
            .unwrap_or("extracted.iso");
        let safe_out = validate_safe_filename(stripped)?;
        let final_out = parent.join(&safe_out);
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let part_out = parent.join(format!(".{safe_out}.bootloom.part.{}.{seq}", std::process::id()));
        let mut cleanup = PartCleanupGuard(Some(part_out.clone()));

        {
            let in_file = std::fs::File::open(archive_path)?;
            let mut buf_in = std::io::BufReader::new(in_file);
            let mut out_file = std::io::BufWriter::with_capacity(4 * 1024 * 1024, std::fs::File::create(&part_out)?);
            if is_bz2 {
                let mut decoder = bzip2_rs::DecoderReader::new(buf_in);
                std::io::copy(&mut decoder, &mut out_file)?;
            } else {
                lzma_rs::xz_decompress(&mut buf_in, &mut out_file).map_err(|e| {
                    DownloadError::Io(std::io::Error::new(std::io::ErrorKind::InvalidData, e.to_string()))
                })?;
            }
            use std::io::Write;
            out_file.flush()?;
            out_file.into_inner().map_err(|e| e.into_error())?.sync_all()?;
        }
        std::fs::rename(&part_out, &final_out)?;
        cleanup.0 = None;
        let _ = std::fs::remove_file(archive_path);
        return Ok((final_out, true));
    }

    Ok((archive_path.to_path_buf(), false))
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Extract the expected SHA-256 digest from GNU sums, BSD sums, clearsigned sums, bare single `.sha256`, or JSON manifests.
pub fn parse_sha256_from_body(body: &str, filename: &str, single_file_hint: bool) -> Option<String> {
    let trimmed = body.trim();
    if is_sha256_hex(trimmed) {
        return Some(trimmed.to_ascii_lowercase());
    }

    // Handle JSON checksum feeds (e.g. tails.net latest.json)
    if trimmed.starts_with('{') || trimmed.starts_with('[') {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(trimmed) {
            if let Some(found) = find_sha256_in_json(&val, filename) {
                return Some(found);
            }
        }
    }

    let needle = filename.trim();
    for line in body.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with("-----") {
            continue;
        }
        if !l.contains(needle) {
            continue;
        }
        if let Some((_, rhs)) = l.split_once('=') {
            let candidate = rhs.trim().to_ascii_lowercase();
            if is_sha256_hex(&candidate) {
                return Some(candidate);
            }
        }
        if let Some(tok) = l.split_whitespace().next() {
            let candidate = tok.trim().to_ascii_lowercase();
            if is_sha256_hex(&candidate) {
                return Some(candidate);
            }
        }
    }

    // Per-ISO single `.sha256` files (e.g. openSUSE Snapshot or NixOS date-stamped filenames)
    if single_file_hint {
        let mut hashes = Vec::new();
        for line in body.lines() {
            let l = line.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with("-----") {
                continue;
            }
            if let Some((_, rhs)) = l.split_once('=') {
                let candidate = rhs.trim().to_ascii_lowercase();
                if is_sha256_hex(&candidate) {
                    hashes.push(candidate);
                    continue;
                }
            }
            if let Some(tok) = l.split_whitespace().next() {
                let candidate = tok.trim().to_ascii_lowercase();
                if is_sha256_hex(&candidate) {
                    hashes.push(candidate);
                }
            }
        }
        if hashes.len() == 1 {
            return hashes.into_iter().next();
        }
    }

    None
}

fn find_sha256_in_json(val: &serde_json::Value, filename: &str) -> Option<String> {
    match val {
        serde_json::Value::Object(map) => {
            if let Some(s) = map.get("sha256").and_then(|v| v.as_str()) {
                let low = s.trim().to_ascii_lowercase();
                if is_sha256_hex(&low) {
                    let url_match = map
                        .get("url")
                        .and_then(|u| u.as_str())
                        .map(|u| u.contains(filename) || filename.is_empty())
                        .unwrap_or(true);
                    if url_match {
                        return Some(low);
                    }
                }
            }
            for child in map.values() {
                if let Some(hit) = find_sha256_in_json(child, filename) {
                    return Some(hit);
                }
            }
            None
        }
        serde_json::Value::Array(arr) => {
            for child in arr {
                if let Some(hit) = find_sha256_in_json(child, filename) {
                    return Some(hit);
                }
            }
            None
        }
        _ => None,
    }
}

/// Fetch an official SHA256SUMS / sha256sums.txt / CHECKSUM.SHA256 file and extract the expected digest for `filename`.
pub async fn resolve_expected_sha256(sha256_url: &str, filename: &str) -> Option<String> {
    resolve_expected_sha256_with_gpg(sha256_url, filename)
        .await
        .ok()
        .flatten()
        .map(|(h, _)| h)
}

/// Fetch `sha256_url`, verify inline clearsigned or detached `.gpg`/`.asc` signature when `gpg` & trusted keys exist,
/// and return `(expected_sha256, gpg_verified_opt)`. Fails loudly on GPG BADSIG tampering.
pub async fn resolve_expected_sha256_with_gpg(
    sha256_url: &str,
    filename: &str,
) -> Result<Option<(String, Option<bool>)>, String> {
    validate_download_url(sha256_url, None).map_err(|e| e.to_string())?;
    let client = build_hardened_http_client(Duration::from_secs(12)).map_err(|e| e.to_string())?;
    let Ok(res) = client.get(sha256_url).send().await else {
        return Ok(None);
    };
    if !res.status().is_success() {
        return Ok(None);
    }
    let Ok(body) = res.text().await else {
        return Ok(None);
    };

    let gpg_status = verify_gpg_for_sums(&client, sha256_url, &body).await?;
    let single_hint = sha256_url.to_ascii_lowercase().ends_with(".sha256");
    if let Some(hash) = parse_sha256_from_body(&body, filename, single_hint) {
        return Ok(Some((hash, gpg_status)));
    }
    Ok(None)
}

fn run_gpg_verify(args: &[std::ffi::OsString]) -> Result<Option<bool>, String> {
    let mut cmd = std::process::Command::new("gpg");
    cmd.args(["--batch", "--status-fd", "1"]);
    // Include common Linux system distro keyrings when available (read-only) so official ISOs verify cleanly
    for kr in [
        "/usr/share/keyrings/ubuntu-archive-keyring.gpg",
        "/usr/share/keyrings/debian-archive-keyring.gpg",
        "/usr/share/keyrings/kali-archive-keyring.gpg",
    ] {
        if Path::new(kr).is_file() {
            cmd.args(["--keyring", kr]);
        }
    }
    cmd.arg("--verify");
    cmd.args(args);
    if let Ok(o) = cmd.output() {
        let stdout = String::from_utf8_lossy(&o.stdout);
        if stdout.contains("BADSIG") || stdout.contains("REVKEYSIG") {
            return Err("GPG signature INVALID (BADSIG/REVKEYSIG)!".to_string());
        }
        if o.status.success() && stdout.contains("GOODSIG") && stdout.contains("VALIDSIG") {
            return Ok(Some(true));
        }
    }
    Ok(None)
}

async fn verify_gpg_for_sums(
    client: &reqwest::Client,
    sha256_url: &str,
    sums_body: &str,
) -> Result<Option<bool>, String> {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();

    if sums_body.contains("-----BEGIN PGP SIGNED MESSAGE-----") {
        let clear_p = std::env::temp_dir().join(format!("bootloom_clear_{pid}_{seq}.asc"));
        let _ = std::fs::write(&clear_p, sums_body.as_bytes());
        let res = run_gpg_verify(&[clear_p.as_os_str().to_os_string()]);
        let _ = std::fs::remove_file(&clear_p);
        return res;
    }

    for ext in [".gpg", ".asc"] {
        let sig_url = format!("{sha256_url}{ext}");
        let Ok(sig_res) = client.get(&sig_url).send().await else {
            continue;
        };
        if !sig_res.status().is_success() {
            continue;
        }
        let Ok(sig_bytes) = sig_res.bytes().await else {
            continue;
        };
        let data_p = std::env::temp_dir().join(format!("bootloom_sums_{pid}_{seq}.txt"));
        let sig_p = std::env::temp_dir().join(format!("bootloom_sums_{pid}_{seq}{ext}"));
        let _ = std::fs::write(&data_p, sums_body.as_bytes());
        let _ = std::fs::write(&sig_p, &sig_bytes);

        let res = run_gpg_verify(&[
            sig_p.as_os_str().to_os_string(),
            data_p.as_os_str().to_os_string(),
        ]);
        let _ = std::fs::remove_file(&data_p);
        let _ = std::fs::remove_file(&sig_p);
        return res.map_err(|e| format!("{e} ({sig_url})"));
    }
    Ok(None)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FileHashes {
    pub size_bytes: u64,
    pub md5: String,
    pub sha1: String,
    pub sha256: String,
    pub sha512: String,
}

struct Md5State {
    state: [u32; 4],
    count: u64,
    buf: [u8; 64],
}

impl Md5State {
    fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476],
            count: 0,
            buf: [0; 64],
        }
    }
    fn transform(&mut self, block: &[u8; 64]) {
        const S: [u32; 64] = [
            7,12,17,22,7,12,17,22,7,12,17,22,7,12,17,22,
            5,9,14,20,5,9,14,20,5,9,14,20,5,9,14,20,
            4,11,16,23,4,11,16,23,4,11,16,23,4,11,16,23,
            6,10,15,21,6,10,15,21,6,10,15,21,6,10,15,21,
        ];
        const K: [u32; 64] = [
            0xd76aa478,0xe8c7b756,0x242070db,0xc1bdceee,0xf57c0faf,0x4787c62a,0xa8304613,0xfd469501,
            0x698098d8,0x8b44f7af,0xffff5bb1,0x895cd7be,0x6b901122,0xfd987193,0xa679438e,0x49b40821,
            0xf61e2562,0xc040b340,0x265e5a51,0xe9b6c7aa,0xd62f105d,0x02441453,0xd8a1e681,0xe7d3fbc8,
            0x21e1cde6,0xc33707d6,0xf4d50d87,0x455a14ed,0xa9e3e905,0xfcefa3f8,0x676f02d9,0x8d2a4c8a,
            0xfffa3942,0x8771f681,0x6d9d6122,0xfde5380c,0xa4beea44,0x4bdecfa9,0xf6bb4b60,0xbebfbc70,
            0x289b7ec6,0xeaa127fa,0xd4ef3085,0x04881d05,0xd9d4d039,0xe6db99e5,0x1fa27cf8,0xc4ac5665,
            0xf4292244,0x432aff97,0xab9423a7,0xfc93a039,0x655b59c3,0x8f0ccc92,0xffeff47d,0x85845dd1,
            0x6fa87e4f,0xfe2ce6e0,0xa3014314,0x4e0811a1,0xf7537e82,0xbd3af235,0x2ad7d2bb,0xeb86d391,
        ];
        let mut m = [0u32; 16];
        for i in 0..16 {
            m[i] = u32::from_le_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        let (mut a, mut b, mut c, mut d) = (self.state[0], self.state[1], self.state[2], self.state[3]);
        for i in 0..64 {
            let (f, g) = match i {
                0..=15 => ((b & c) | ((!b) & d), i),
                16..=31 => ((d & b) | ((!d) & c), (5 * i + 1) % 16),
                32..=47 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | (!d)), (7 * i) % 16),
            };
            let temp = d;
            d = c;
            c = b;
            b = b.wrapping_add(a.wrapping_add(f).wrapping_add(K[i]).wrapping_add(m[g]).rotate_left(S[i]));
            a = temp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
    }
    fn update(&mut self, input: &[u8]) {
        for &byte in input {
            let idx = (self.count % 64) as usize;
            self.buf[idx] = byte;
            self.count += 1;
            if self.count.is_multiple_of(64) {
                let block = self.buf;
                self.transform(&block);
            }
        }
    }
    fn finalize(mut self) -> String {
        let bit_len = self.count.wrapping_mul(8);
        self.update(&[0x80]);
        while (self.count % 64) != 56 {
            self.update(&[0x00]);
        }
        self.update(&bit_len.to_le_bytes());
        let mut out = [0u8; 16];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
        }
        hex::encode(out)
    }
}

struct Sha1State {
    state: [u32; 5],
    count: u64,
    buf: [u8; 64],
}

impl Sha1State {
    fn new() -> Self {
        Self {
            state: [0x6745_2301, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476, 0xc3d2_e1f0],
            count: 0,
            buf: [0; 64],
        }
    }
    fn transform(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 80];
        for i in 0..16 {
            w[i] = u32::from_be_bytes(block[i * 4..i * 4 + 4].try_into().unwrap());
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let (mut a, mut b, mut c, mut d, mut e) =
            (self.state[0], self.state[1], self.state[2], self.state[3], self.state[4]);
        for (i, word) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | ((!b) & d), 0x5a82_7999),
                20..=39 => (b ^ c ^ d, 0x6ed9_eba1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1b_bcdc),
                _ => (b ^ c ^ d, 0xca62_c1d6),
            };
            let tmp = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*word);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = tmp;
        }
        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
    }
    fn update(&mut self, input: &[u8]) {
        for &byte in input {
            let idx = (self.count % 64) as usize;
            self.buf[idx] = byte;
            self.count += 1;
            if self.count.is_multiple_of(64) {
                let block = self.buf;
                self.transform(&block);
            }
        }
    }
    fn finalize(mut self) -> String {
        let bit_len = self.count.wrapping_mul(8);
        self.update(&[0x80]);
        while (self.count % 64) != 56 {
            self.update(&[0x00]);
        }
        self.update(&bit_len.to_be_bytes());
        let mut out = [0u8; 20];
        for (i, w) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&w.to_be_bytes());
        }
        hex::encode(out)
    }
}

/// Compute MD5, SHA-1, SHA-256, and SHA-512 of any file in a single streaming pass.
pub fn compute_file_hashes<F>(path: &Path, mut on_progress: F) -> Result<FileHashes, String>
where
    F: FnMut(u8),
{
    use std::io::Read;
    let mut f = std::fs::File::open(path).map_err(|e| format!("Failed to open file: {e}"))?;
    let total = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut md5 = Md5State::new();
    let mut sha1 = Sha1State::new();
    let mut sha256 = Sha256::new();
    let mut sha512 = Sha512::new();
    let mut buf = vec![0u8; 4 * 1024 * 1024];
    let mut done = 0u64;
    let mut last_pct = 0u8;

    loop {
        let n = f.read(&mut buf).map_err(|e| format!("Read error: {e}"))?;
        if n == 0 {
            break;
        }
        let chunk = &buf[..n];
        md5.update(chunk);
        sha1.update(chunk);
        sha256.update(chunk);
        sha512.update(chunk);
        done += n as u64;
        if let Some(pct_u64) = (done * 99).checked_div(total) {
            let pct = pct_u64.clamp(1, 99) as u8;
            if pct != last_pct {
                on_progress(pct);
                last_pct = pct;
            }
        }
    }
    on_progress(100);
    Ok(FileHashes {
        size_bytes: done,
        md5: md5.finalize(),
        sha1: sha1.finalize(),
        sha256: hex::encode(sha256.finalize()),
        sha512: hex::encode(sha512.finalize()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::curated_catalog;

    #[test]
    fn test_compute_file_hashes_rfc_vector() {
        let p = std::env::temp_dir().join(format!("bootloom_hash_test_{}.bin", std::process::id()));
        std::fs::write(&p, b"abc").unwrap();
        let h = compute_file_hashes(&p, |_| {}).unwrap();
        assert_eq!(h.size_bytes, 3);
        assert_eq!(h.md5, "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(h.sha1, "a9993e364706816aba3e25717850c26c9cd0d89d");
        assert_eq!(
            h.sha256,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            h.sha512,
            "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
        );
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn test_catalog_validation_url_allowlist_and_safe_filenames() {
        assert!(validate_safe_filename("ubuntu-26.04.1-desktop-amd64.iso").is_ok());
        assert!(validate_safe_filename("../../etc/passwd").is_err());
        assert!(validate_safe_filename("foo/bar.iso").is_err());
        assert!(validate_safe_filename("foo\\bar.iso").is_err());
        assert!(validate_safe_filename(".hidden.iso").is_err());

        assert!(validate_download_url("https://releases.ubuntu.com/26.04/ubuntu.iso", Some(&["releases.ubuntu.com"])).is_ok());
        assert!(validate_download_url("http://releases.ubuntu.com/ubuntu.iso", None).is_err());
        assert!(validate_download_url("https://127.0.0.1/payload.iso", None).is_err());
        assert!(validate_download_url("https://evil.example.com/payload.iso", Some(&["releases.ubuntu.com"])).is_err());

        for entry in curated_catalog() {
            assert!(
                resolve_approved_catalog_entry(&entry.id).is_ok(),
                "Catalog entry {} failed validation",
                entry.id
            );
        }
        assert!(resolve_approved_catalog_entry("non-existent-evil-id").is_err());
    }

    #[test]
    fn test_parse_sha256_formats_bare_bsd_gnu_json() {
        let hex64 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
        assert_eq!(parse_sha256_from_body(hex64, "anything.iso", true).as_deref(), Some(hex64));
        assert_eq!(
            parse_sha256_from_body("SHA256 (Fedora-Workstation-Live-45-1.4.x86_64.iso) = bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb", "Fedora-Workstation-Live-45-1.4.x86_64.iso", false).as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert_eq!(
            parse_sha256_from_body("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc  Snapshot2026.iso", "Current.iso", true).as_deref(),
            Some("cccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccccc")
        );
        let json_body = r#"{"target-files":[{"url":"https://tails.net/tails-amd64-7.19.1.iso","sha256":"dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd"}]}"#;
        assert_eq!(
            parse_sha256_from_body(json_body, "tails-amd64-7.19.1.iso", false).as_deref(),
            Some("dddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddddd")
        );
    }

    #[test]
    fn test_extract_zip_and_bz2_compressed_isos() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("bootloom_extract_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Test .zip auto-extraction
        let zip_path = dir.join("memtest.iso.zip");
        {
            let f = std::fs::File::create(&zip_path).unwrap();
            let mut zw = zip::ZipWriter::new(f);
            let opts = zip::write::SimpleFileOptions::default();
            zw.start_file("nested/mt86plus_64.iso", opts).unwrap();
            zw.write_all(b"ISO_PAYLOAD_ZIP").unwrap();
            zw.finish().unwrap();
        }
        let (out_zip, did_zip) = maybe_extract_compressed_image(&zip_path).unwrap();
        assert!(did_zip);
        assert!(!zip_path.exists());
        assert_eq!(out_zip.file_name().unwrap().to_str().unwrap(), "mt86plus_64.iso");
        assert_eq!(std::fs::read(&out_zip).unwrap(), b"ISO_PAYLOAD_ZIP");

        // Test .bz2 auto-extraction via real bzip2 stream
        const SAMPLE_BZ2: &[u8] = b"BZh91AY&SY\x0f\xb8Z\xe9\x00\x00\x02\x8e\x00\x10\x004$\xc80\xa0\x001\x03@\xd0(\xd1\xe93j?\xd0\x90\xc4K\x1e\x0b\xb9\"\x9c(H\x07\xdc-t\x80";
        let bz2_path = dir.join("dfly.iso.bz2");
        std::fs::write(&bz2_path, SAMPLE_BZ2).unwrap();
        let (out_bz2, did_bz2) = maybe_extract_compressed_image(&bz2_path).unwrap();
        assert!(did_bz2);
        assert!(!bz2_path.exists());
        assert_eq!(out_bz2.file_name().unwrap().to_str().unwrap(), "dfly.iso");
        assert_eq!(std::fs::read(&out_bz2).unwrap(), b"ISO_PAYLOAD_BZ2");

        // Test .xz auto-extraction via real XZ stream
        const SAMPLE_XZ: &[u8] = b"\xfd7zXZ\x00\x00\x04\xe6\xd6\xb4F\x02\x00!\x01\x16\x00\x00\x00t/\xe5\xa3\x01\x00\rISO_PAYLOAD_XZ\x00\x00\x00\x1b\x91\xc5#6\x1d}\xfb\x00\x01&\x0e\x08\x1b\xe0\x04\x1f\xb6\xf3}\x01\x00\x00\x00\x00\x04YZ";
        let xz_path = dir.join("nixos-test.iso.xz");
        std::fs::write(&xz_path, SAMPLE_XZ).unwrap();
        let (out_xz, did_xz) = maybe_extract_compressed_image(&xz_path).unwrap();
        assert!(did_xz);
        assert!(!xz_path.exists());
        assert_eq!(out_xz.file_name().unwrap().to_str().unwrap(), "nixos-test.iso");
        assert_eq!(std::fs::read(&out_xz).unwrap(), b"ISO_PAYLOAD_XZ");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
