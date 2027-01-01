use std::io::SeekFrom;
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncSeekExt, AsyncWriteExt};
use tokio::net::{TcpListener, UdpSocket};
use tokio::sync::{mpsc::UnboundedSender, oneshot, Semaphore};

const MAX_HTTP_CONNS: usize = 64;
const MAX_HTTP_HEADER_BYTES: usize = 8192;
const HTTP_READ_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_TFTP_SESSIONS: usize = 16;
const TFTP_ACK_TIMEOUT: Duration = Duration::from_secs(2);
const TFTP_MAX_RETRIES: usize = 3;

fn emit_log(log_tx: &Option<UnboundedSender<String>>, msg: String) {
    if let Some(tx) = log_tx {
        let _ = tx.send(msg);
    }
}

/// Escape `&`, `<`, `>`, `"`, `'` for safe HTML output.
pub fn html_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn url_encode_segment(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode_strict(input: &str) -> Result<String, &'static str> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("Incomplete percent encoding");
            }
            let hex_str = std::str::from_utf8(&bytes[i + 1..i + 3]).map_err(|_| "Invalid hex")?;
            let val = u8::from_str_radix(hex_str, 16).map_err(|_| "Invalid hex byte")?;
            if val == 0 {
                return Err("NUL byte not permitted");
            }
            out.push(val);
            i += 3;
        } else if bytes[i] == 0 {
            return Err("NUL byte not permitted");
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).map_err(|_| "Invalid UTF-8 path")
}

/// Strictly resolve `raw_req_path` inside `root_dir`:
/// - Rejects traversal (`..`), NUL, backslashes, hidden dotfiles, and invalid encodings.
/// - Disallows symlinks anywhere along the resolved path.
/// - Enforces canonical path containment within canonicalized `root_dir`.
pub fn resolve_contained_file(root_dir: &Path, raw_req_path: &str) -> Result<PathBuf, &'static str> {
    let canon_root = std::fs::canonicalize(root_dir).map_err(|_| "Invalid root directory")?;
    let stripped = raw_req_path
        .split('?')
        .next()
        .unwrap_or("")
        .split('#')
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    let decoded = percent_decode_strict(stripped)?;
    if decoded.is_empty() || decoded.contains('\\') || decoded.bytes().any(|b| b < 0x20) {
        return Err("Invalid request path");
    }

    let mut cur = canon_root.clone();
    for comp in Path::new(&decoded).components() {
        match comp {
            Component::Normal(seg) => {
                let seg_str = seg.to_str().ok_or("Non-UTF8 segment")?;
                if seg_str.is_empty() || seg_str.starts_with('.') || seg_str.contains("..") {
                    return Err("Forbidden path segment");
                }
                cur.push(seg);
                let sym_meta =
                    std::fs::symlink_metadata(&cur).map_err(|_| "Path does not exist")?;
                if sym_meta.file_type().is_symlink() {
                    return Err("Symlinks are forbidden");
                }
            }
            _ => return Err("Path traversal rejected"),
        }
    }

    let canon_target = std::fs::canonicalize(&cur).map_err(|_| "Path not found")?;
    if !canon_target.starts_with(&canon_root) {
        return Err("Canonical path escaped root");
    }
    if !canon_target.is_file() {
        return Err("Target is not a regular file");
    }
    Ok(canon_target)
}

fn is_allowed_netboot_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
        return false;
    };
    let lower = name.to_ascii_lowercase();
    if lower == "bootloom-vault.img" {
        return false;
    }
    lower.ends_with(".iso")
        || lower.ends_with(".img")
        || lower.ends_with(".wim")
        || lower.ends_with(".vhd")
        || lower.ends_with(".vhdx")
        || lower.ends_with(".efi")
        || lower == "ipxe.krn"
        || lower == "wimboot"
        || lower == "boot.ipxe"
}

fn resolve_contained_bootable_file(root_dir: &Path, raw_req_path: &str) -> Result<PathBuf, &'static str> {
    let p = resolve_contained_file(root_dir, raw_req_path)?;
    if !is_allowed_netboot_file(&p) {
        return Err("Forbidden file type for LAN netboot");
    }
    Ok(p)
}

fn list_bootable_files_rec(root: &Path, dir: &Path, depth: usize, out: &mut Vec<String>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        let Ok(meta) = std::fs::symlink_metadata(&p) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if meta.is_dir() {
            if name.eq_ignore_ascii_case("ventoy")
                || name.eq_ignore_ascii_case("bootloom-apps")
                || name.eq_ignore_ascii_case("bootloom-diag")
                || name.eq_ignore_ascii_case("bootloom-cloudinit")
            {
                continue;
            }
            list_bootable_files_rec(root, &p, depth + 1, out);
            continue;
        }
        if !meta.is_file()
            || name.eq_ignore_ascii_case("bootloom-vault.img")
            || name.eq_ignore_ascii_case("bootloom-vault.vhd")
            || name.eq_ignore_ascii_case("bootloom-vault.dmg")
        {
            continue;
        }
        let lower = name.to_lowercase();
        if lower.ends_with(".iso")
            || lower.ends_with(".img")
            || lower.ends_with(".wim")
            || lower.ends_with(".vhd")
        {
            if let Ok(rel) = p.strip_prefix(root) {
                let rel_str = rel
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(rel_str);
            }
        }
    }
}

fn list_bootable_files(dir: &Path) -> Vec<String> {
    let mut isos = Vec::new();
    list_bootable_files_rec(dir, dir, 0, &mut isos);
    isos.sort();
    isos
}

struct HttpRequestHead {
    method: String,
    target: String,
    range_hdr: Option<String>,
    host_hdr: Option<String>,
}

fn sanitize_host_header(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.len() > 128
        || !trimmed
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b':' | b'-' | b'[' | b']'))
    {
        return None;
    }
    Some(trimmed.to_string())
}

/// Parse single RFC 7233 `Range: bytes=...` header against a file of `total_len` bytes.
/// Returns `Ok(Some((start, end_inclusive)))`, `Ok(None)` if not a single byte range, or `Err("416")` if unsatisfiable.
pub fn parse_http_byte_range(header: &str, total_len: u64) -> Result<Option<(u64, u64)>, &'static str> {
    let trimmed = header.trim();
    let Some(spec) = trimmed.strip_prefix("bytes=").or_else(|| {
        trimmed
            .get(..6)
            .filter(|p| p.eq_ignore_ascii_case("bytes="))
            .map(|_| &trimmed[6..])
    }) else {
        return Ok(None);
    };
    let spec = spec.trim();
    if spec.contains(',') || spec.is_empty() {
        return Ok(None);
    }
    if total_len == 0 {
        return Err("416");
    }
    let Some((start_s, end_s)) = spec.split_once('-') else {
        return Ok(None);
    };
    let start_s = start_s.trim();
    let end_s = end_s.trim();
    if start_s.is_empty() {
        let Ok(suffix) = end_s.parse::<u64>() else {
            return Ok(None);
        };
        if suffix == 0 {
            return Err("416");
        }
        let start = total_len.saturating_sub(suffix);
        return Ok(Some((start, total_len - 1)));
    }
    let Ok(start) = start_s.parse::<u64>() else {
        return Ok(None);
    };
    if start >= total_len {
        return Err("416");
    }
    let end = if end_s.is_empty() {
        total_len - 1
    } else {
        let Ok(e) = end_s.parse::<u64>() else {
            return Ok(None);
        };
        if e < start {
            return Err("416");
        }
        e.min(total_len - 1)
    };
    Ok(Some((start, end)))
}

fn build_ipxe_menu(dir: &Path, port: u16, host_hdr: Option<&str>) -> String {
    let isos = list_bootable_files(dir);
    let base_url = match host_hdr.and_then(sanitize_host_header) {
        Some(h) if h.starts_with('[') => {
            if let Some(after) = h.split_once("]:").map(|(_, p)| p) {
                if !after.is_empty() {
                    format!("http://{h}")
                } else {
                    format!("http://{}{port}", h)
                }
            } else {
                format!("http://{h}:{port}")
            }
        }
        Some(h) if h.matches(':').count() > 1 => format!("http://[{h}]:{port}"),
        Some(h) if h.contains(':') => format!("http://{h}"),
        Some(h) => format!("http://{h}:{port}"),
        None => format!("http://${{next-server}}:{port}"),
    };
    let mut script = String::from(
        "#!ipxe\nisset ${ip} || dhcp || echo DHCP skipped\nmenu BootLoom LAN Netboot (HTTP Range Enabled)\n",
    );
    for (i, name) in isos.iter().enumerate() {
        let safe_label = name.replace(['\r', '\n'], "_");
        script.push_str(&format!("item iso_{i} {safe_label}\n"));
    }
    script.push_str("item shell iPXE Shell\nchoose target && goto ${target}\n\n");
    for (i, name) in isos.iter().enumerate() {
        let encoded = name
            .split('/')
            .map(url_encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        if name.to_ascii_lowercase().ends_with(".wim") {
            script.push_str(&format!(
                ":iso_{i}\nkernel {base_url}/wimboot\ninitrd {base_url}/{encoded} boot.wim\nboot || goto shell\n\n"
            ));
        } else {
            script.push_str(&format!(
                ":iso_{i}\nsanboot --no-describe {base_url}/{encoded} || goto shell\n\n"
            ));
        }
    }
    script.push_str(":shell\nshell\n");
    script
}

fn build_html_index(dir: &Path, port: u16) -> String {
    let isos = list_bootable_files(dir);
    let mut items = String::new();
    for name in &isos {
        let href = name
            .split('/')
            .map(url_encode_segment)
            .collect::<Vec<_>>()
            .join("/");
        let text = html_escape(name);
        items.push_str(&format!("<li><a href=\"/{href}\">{text}</a></li>\n"));
    }
    if items.is_empty() {
        items.push_str("<li>No .iso/.img/.wim/.vhd files found in this folder.</li>");
    }
    let dir_escaped = html_escape(&dir.display().to_string());
    format!(
        "<!doctype html><html><body style=\"font-family:sans-serif;background:#111;color:#eee;padding:24px\"><h2>BootLoom LAN Netboot Server (Port {port})</h2><p>Directory: <code>{dir_escaped}</code></p><p><a href=\"/boot.ipxe\" style=\"color:#10b981\">/boot.ipxe</a></p><ul>{items}</ul></body></html>"
    )
}

pub async fn bind_netboot_listener(port: u16) -> Result<TcpListener, String> {
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    TcpListener::bind(addr)
        .await
        .map_err(|e| format!("Failed to bind 0.0.0.0:{port}: {e}"))
}

pub async fn bind_tftp_socket(port: u16) -> Result<UdpSocket, String> {
    let addr = SocketAddr::from(([0, 0, 0, 0], port));
    UdpSocket::bind(addr)
        .await
        .map_err(|e| format!("Failed to bind TFTP UDP :{port}: {e}"))
}

pub async fn serve_netboot(
    listener: TcpListener,
    iso_dir: PathBuf,
    port: u16,
    shutdown: oneshot::Receiver<()>,
) {
    serve_netboot_with_logs(listener, iso_dir, port, None, shutdown).await;
}

async fn read_bounded_http_request(
    socket: &mut tokio::net::TcpStream,
) -> Result<HttpRequestHead, &'static str> {
    let mut raw = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    let deadline = tokio::time::Instant::now() + HTTP_READ_TIMEOUT;

    loop {
        if raw.len() >= MAX_HTTP_HEADER_BYTES {
            return Err("413");
        }
        let n = tokio::time::timeout_at(deadline, socket.read(&mut chunk))
            .await
            .map_err(|_| "408")?
            .map_err(|_| "400")?;
        if n == 0 {
            return Err("400");
        }
        raw.extend_from_slice(&chunk[..n]);
        if raw.len() > MAX_HTTP_HEADER_BYTES {
            return Err("413");
        }
        if raw.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }

    let req = String::from_utf8_lossy(&raw);
    let mut lines = req.lines();
    let line = lines.next().ok_or("400")?;
    let mut parts = line.split_whitespace();
    let method = parts.next().ok_or("400")?.to_string();
    let target = parts.next().ok_or("400")?.to_string();

    let mut range_hdr = None;
    let mut host_hdr = None;
    for hline in lines {
        if hline.is_empty() {
            break;
        }
        if let Some((k, v)) = hline.split_once(':') {
            if k.trim().eq_ignore_ascii_case("Range") {
                range_hdr = Some(v.trim().to_string());
            } else if k.trim().eq_ignore_ascii_case("Host") {
                host_hdr = sanitize_host_header(v);
            }
        }
    }

    Ok(HttpRequestHead {
        method,
        target,
        range_hdr,
        host_hdr,
    })
}

async fn send_http_text(
    socket: &mut tokio::net::TcpStream,
    status: &str,
    content_type: &str,
    body: &str,
    head_only: bool,
) {
    let hdr = format!(
        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nContent-Type: {content_type}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = socket.write_all(hdr.as_bytes()).await;
    if !head_only {
        let _ = socket.write_all(body.as_bytes()).await;
    }
}

pub async fn serve_netboot_with_logs(
    listener: TcpListener,
    iso_dir: PathBuf,
    port: u16,
    log_tx: Option<UnboundedSender<String>>,
    shutdown: oneshot::Receiver<()>,
) {
    serve_netboot_with_assets(listener, iso_dir, port, None, log_tx, shutdown).await;
}

/// Serve LAN HTTP + iPXE (`/boot.ipxe`, `Range` 206, plus bundled `ipxe.krn`, `ipxe.efi`, `wimboot` when `assets_dir` is set).
pub async fn serve_netboot_with_assets(
    listener: TcpListener,
    iso_dir: PathBuf,
    port: u16,
    assets_dir: Option<PathBuf>,
    log_tx: Option<UnboundedSender<String>>,
    mut shutdown: oneshot::Receiver<()>,
) {
    let sem = Arc::new(Semaphore::new(MAX_HTTP_CONNS));
    emit_log(
        &log_tx,
        format!(
            "[HTTP] Listening on 0.0.0.0:{port} -> {} (max {MAX_HTTP_CONNS} connections)",
            iso_dir.display()
        ),
    );
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                emit_log(&log_tx, "[HTTP] Stopped".to_string());
                break;
            }
            accepted = listener.accept() => {
                let Ok((mut socket, peer)) = accepted else {
                    break;
                };
                let Ok(permit) = sem.clone().try_acquire_owned() else {
                    emit_log(&log_tx, format!("[HTTP] {} 503 connection limit reached", peer.ip()));
                    tokio::spawn(async move {
                        send_http_text(&mut socket, "503 Service Unavailable", "text/plain", "Server busy", false).await;
                    });
                    continue;
                };
                let dir = iso_dir.clone();
                let adir = assets_dir.clone();
                let logs = log_tx.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let head = match read_bounded_http_request(&mut socket).await {
                        Ok(v) => v,
                        Err("413") => {
                            send_http_text(&mut socket, "413 Payload Too Large", "text/plain", "Headers too large", false).await;
                            return;
                        }
                        Err("408") => {
                            send_http_text(&mut socket, "408 Request Timeout", "text/plain", "Timeout", false).await;
                            return;
                        }
                        Err(_) => return,
                    };
                    let method = head.method;
                    let raw_target = head.target;
                    if method != "GET" && method != "HEAD" {
                        send_http_text(&mut socket, "405 Method Not Allowed", "text/plain", "Method Not Allowed", false).await;
                        return;
                    }
                    let head_only = method == "HEAD";
                    let path = raw_target.split('?').next().unwrap_or("/");
                    emit_log(&logs, format!("[HTTP] {} {method} {path}", peer.ip()));

                    if path == "/boot.ipxe" {
                        let body = build_ipxe_menu(&dir, port, head.host_hdr.as_deref());
                        send_http_text(&mut socket, "200 OK", "text/plain; charset=utf-8", &body, head_only).await;
                    } else if path == "/" {
                        let body = build_html_index(&dir, port);
                        send_http_text(&mut socket, "200 OK", "text/html; charset=utf-8", &body, head_only).await;
                    } else {
                        let clean_leaf = path.trim_start_matches('/');
                        let resolved = if matches!(clean_leaf, "ipxe.krn" | "ipxe.efi" | "wimboot") {
                            resolve_contained_bootable_file(&dir, path).or_else(|_| {
                                adir.as_deref()
                                    .ok_or("Not found")
                                    .and_then(|base| resolve_contained_file(base, clean_leaf))
                            })
                        } else {
                            resolve_contained_bootable_file(&dir, path)
                        };
                        let resolved = match resolved {
                            Ok(p) => p,
                            Err(reason) => {
                                emit_log(&logs, format!("[HTTP] {} 403/404 {path} ({reason})", peer.ip()));
                                let status = if reason.contains("Symlink") || reason.contains("traversal") || reason.contains("Forbidden") || reason.contains("escaped") {
                                    "403 Forbidden"
                                } else {
                                    "404 Not Found"
                                };
                                send_http_text(&mut socket, status, "text/plain", status, head_only).await;
                                return;
                            }
                        };

                        if let Ok(mut f) = tokio::fs::File::open(&resolved).await {
                            let len = f.metadata().await.map(|m| m.len()).unwrap_or(0);
                            if let Some(rhdr) = head.range_hdr.as_deref() {
                                match parse_http_byte_range(rhdr, len) {
                                    Ok(Some((start, end))) => {
                                        let span = (end - start) + 1;
                                        let hdr = format!(
                                            "HTTP/1.1 206 Partial Content\r\nAccept-Ranges: bytes\r\nContent-Range: bytes {start}-{end}/{len}\r\nContent-Length: {span}\r\nContent-Type: application/octet-stream\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
                                        );
                                        if f.seek(SeekFrom::Start(start)).await.is_ok()
                                            && socket.write_all(hdr.as_bytes()).await.is_ok()
                                            && !head_only
                                        {
                                            let mut limited = f.take(span);
                                            let _ = tokio::io::copy(&mut limited, &mut socket).await;
                                        }
                                        return;
                                    }
                                    Err("416") => {
                                        let hdr = format!(
                                            "HTTP/1.1 416 Range Not Satisfiable\r\nAccept-Ranges: bytes\r\nContent-Range: bytes */{len}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                        );
                                        let _ = socket.write_all(hdr.as_bytes()).await;
                                        return;
                                    }
                                    _ => {}
                                }
                            }
                            let hdr = format!(
                                "HTTP/1.1 200 OK\r\nAccept-Ranges: bytes\r\nContent-Length: {len}\r\nContent-Type: application/octet-stream\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n"
                            );
                            if socket.write_all(hdr.as_bytes()).await.is_ok() && !head_only {
                                let _ = tokio::io::copy(&mut f, &mut socket).await;
                            }
                            return;
                        }
                        send_http_text(&mut socket, "404 Not Found", "text/plain", "Not Found", head_only).await;
                    }
                });
            }
        }
    }
}

enum TftpSource {
    Memory(Vec<u8>),
    StreamFile { path: PathBuf, len: u64 },
}

async fn wait_tftp_ack(sess: &UdpSocket, expected_block: u16) -> bool {
    let mut ack_buf = [0u8; 64];
    let deadline = tokio::time::Instant::now() + TFTP_ACK_TIMEOUT;
    loop {
        let now = tokio::time::Instant::now();
        if now >= deadline {
            return false;
        }
        let rem = deadline - now;
        match tokio::time::timeout(rem, sess.recv(&mut ack_buf)).await {
            Ok(Ok(n)) if n >= 4 && ack_buf[0] == 0 && ack_buf[1] == 4 => {
                let blk = u16::from_be_bytes([ack_buf[2], ack_buf[3]]);
                if blk == expected_block {
                    return true;
                }
                // Ignore stale/duplicate ACKs and keep waiting within the timeout window
            }
            Ok(Ok(n)) if n >= 4 && ack_buf[0] == 0 && ack_buf[1] == 5 => {
                // TFTP ERROR packet — fail fast instead of spinning until timeout
                return false;
            }
            Ok(Ok(_)) => continue,
            _ => return false,
        }
    }
}

/// Embedded read-only RFC 1350 TFTP server (with RFC 2348 `blksize` streaming & session cap) for PXE/iPXE LAN clients.
pub async fn serve_tftp_with_logs(
    socket: UdpSocket,
    iso_dir: PathBuf,
    http_port: u16,
    fallback_ipxe_krn: Option<PathBuf>,
    log_tx: Option<UnboundedSender<String>>,
    mut shutdown: oneshot::Receiver<()>,
) {
    let mut rx_buf = [0u8; 1024];
    let mut consecutive_errs: u32 = 0;
    let sem = Arc::new(Semaphore::new(MAX_TFTP_SESSIONS));
    emit_log(
        &log_tx,
        format!(
            "[TFTP] Listening UDP for PXE/iPXE requests ({}, max {MAX_TFTP_SESSIONS} streams)",
            iso_dir.display()
        ),
    );
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                emit_log(&log_tx, "[TFTP] Stopped".to_string());
                break;
            }
            res = socket.recv_from(&mut rx_buf) => {
                let (n, peer) = match res {
                    Ok(v) => {
                        consecutive_errs = 0;
                        v
                    }
                    Err(e) => {
                        consecutive_errs += 1;
                        if consecutive_errs >= 16 || matches!(e.raw_os_error(), Some(9 | 88)) {
                            emit_log(&log_tx, format!("[TFTP] Fatal socket error: {e}"));
                            break;
                        }
                        tokio::time::sleep(Duration::from_millis(20)).await;
                        continue;
                    }
                };
                if n < 4 || rx_buf[0] != 0 || rx_buf[1] != 1 {
                    continue;
                }
                let mut fields: Vec<String> = rx_buf[2..n]
                    .split(|b| *b == 0)
                    .map(|s| String::from_utf8_lossy(s).into_owned())
                    .collect();
                while fields.last().is_some_and(|s| s.is_empty()) {
                    fields.pop();
                }
                let Some(req_file) = fields.first().filter(|s| !s.is_empty()) else {
                    continue;
                };

                let Ok(permit) = sem.clone().try_acquire_owned() else {
                    emit_log(&log_tx, format!("[TFTP] {} 503 max concurrent streams", peer.ip()));
                    continue;
                };

                let mut blksize: usize = 512;
                let mut negotiated_blksize = false;
                let mut requested_tsize = false;
                for pair in fields.iter().skip(2).collect::<Vec<_>>().chunks(2) {
                    if pair.len() == 2 {
                        if pair[0].eq_ignore_ascii_case("blksize") {
                            if let Ok(bs) = pair[1].parse::<usize>() {
                                blksize = bs.clamp(512, 1468);
                                negotiated_blksize = true;
                            }
                        } else if pair[0].eq_ignore_ascii_case("tsize") && pair[1] == "0" {
                            requested_tsize = true;
                        }
                    }
                }

                let clean_req = req_file.trim_start_matches('/').to_string();
                let source: Option<TftpSource> = if clean_req == "boot.ipxe" {
                    Some(TftpSource::Memory(
                        build_ipxe_menu(&iso_dir, http_port, None).into_bytes(),
                    ))
                } else if let Ok(contained) = resolve_contained_bootable_file(&iso_dir, &clean_req) {
                    std::fs::metadata(&contained)
                        .ok()
                        .map(|m| TftpSource::StreamFile { path: contained, len: m.len() })
                } else if matches!(clean_req.as_str(), "ipxe.krn" | "ipxe.efi" | "wimboot") {
                    let cand = if clean_req == "ipxe.krn" {
                        fallback_ipxe_krn.clone()
                    } else {
                        fallback_ipxe_krn
                            .as_ref()
                            .and_then(|p| p.parent())
                            .map(|dir| dir.join(&clean_req))
                    };
                    cand.as_ref().and_then(|p| {
                        let meta = std::fs::symlink_metadata(p).ok()?;
                        if meta.file_type().is_symlink() || !meta.is_file() {
                            return None;
                        }
                        Some(TftpSource::StreamFile { path: p.clone(), len: meta.len() })
                    })
                } else {
                    None
                };

                let logs = log_tx.clone();
                let fname = clean_req;
                tokio::spawn(async move {
                    let _permit = permit;
                    let Ok(sess) = UdpSocket::bind("0.0.0.0:0").await else {
                        return;
                    };
                    if sess.connect(peer).await.is_err() {
                        return;
                    }
                    let Some(src) = source else {
                        emit_log(&logs, format!("[TFTP] {} RRQ /{fname} -> rejected/not found", peer.ip()));
                        let mut err = vec![0u8, 5, 0, 1];
                        err.extend_from_slice(b"File not found\0");
                        let _ = sess.send(&err).await;
                        return;
                    };

                    let total_len = match &src {
                        TftpSource::Memory(b) => b.len() as u64,
                        TftpSource::StreamFile { len, .. } => *len,
                    };
                    emit_log(&logs, format!("[TFTP] {} RRQ /{fname} (streaming {total_len} bytes, blk={blksize})", peer.ip()));

                    if negotiated_blksize || requested_tsize {
                        let mut oack = vec![0u8, 6];
                        if negotiated_blksize {
                            oack.extend_from_slice(format!("blksize\0{blksize}\0").as_bytes());
                        }
                        if requested_tsize {
                            oack.extend_from_slice(format!("tsize\0{total_len}\0").as_bytes());
                        }
                        if sess.send(&oack).await.is_err() || !wait_tftp_ack(&sess, 0).await {
                            return;
                        }
                    }

                    match src {
                        TftpSource::Memory(data) => {
                            let mut offset = 0usize;
                            let mut block: u16 = 1;
                            loop {
                                let end = (offset + blksize).min(data.len());
                                let slice = &data[offset..end];
                                let mut pkt = Vec::with_capacity(4 + slice.len());
                                pkt.extend_from_slice(&[0u8, 3]);
                                pkt.extend_from_slice(&block.to_be_bytes());
                                pkt.extend_from_slice(slice);

                                let mut acked = false;
                                for _ in 0..TFTP_MAX_RETRIES {
                                    if sess.send(&pkt).await.is_err() {
                                        return;
                                    }
                                    if wait_tftp_ack(&sess, block).await {
                                        acked = true;
                                        break;
                                    }
                                }
                                if !acked || slice.len() < blksize {
                                    break;
                                }
                                offset = end;
                                block = block.wrapping_add(1);
                            }
                        }
                        TftpSource::StreamFile { path, .. } => {
                            let Ok(mut f) = tokio::fs::File::open(&path).await else {
                                return;
                            };
                            let mut block_buf = vec![0u8; blksize];
                            let mut block: u16 = 1;
                            loop {
                                let mut filled = 0usize;
                                while filled < blksize {
                                    match f.read(&mut block_buf[filled..]).await {
                                        Ok(0) => break,
                                        Ok(r) => filled += r,
                                        Err(_) => return,
                                    }
                                }

                                let mut pkt = Vec::with_capacity(4 + filled);
                                pkt.extend_from_slice(&[0u8, 3]);
                                pkt.extend_from_slice(&block.to_be_bytes());
                                pkt.extend_from_slice(&block_buf[..filled]);

                                let mut acked = false;
                                for _ in 0..TFTP_MAX_RETRIES {
                                    if sess.send(&pkt).await.is_err() {
                                        return;
                                    }
                                    if wait_tftp_ack(&sess, block).await {
                                        acked = true;
                                        break;
                                    }
                                }
                                if !acked || filled < blksize {
                                    break;
                                }
                                block = block.wrapping_add(1);
                            }
                        }
                    }
                });
            }
        }
    }
}

/// Lightweight LAN HTTP server for iPXE / Netboot ISO serving (CLI blocking mode).
pub async fn start_netboot_server(iso_dir: PathBuf, port: u16) -> Result<(), String> {
    let listener = bind_netboot_listener(port).await?;
    let (_tx, rx) = oneshot::channel();
    serve_netboot(listener, iso_dir, port, rx).await;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mktemp_dir(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("bootloom_netboot_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn test_resolve_contained_file_blocks_traversal_and_symlinks() {
        let base = mktemp_dir("contain");
        let iso_dir = base.join("isos");
        let outside = base.join("secret.txt");
        std::fs::create_dir_all(&iso_dir).unwrap();
        std::fs::write(&outside, b"secret-host-data").unwrap();
        std::fs::write(iso_dir.join("valid.iso"), b"iso-data").unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&outside, iso_dir.join("escape.iso")).unwrap();
            assert!(resolve_contained_file(&iso_dir, "/escape.iso").is_err());
        }

        assert!(resolve_contained_file(&iso_dir, "/valid.iso").is_ok());
        assert!(resolve_contained_file(&iso_dir, "/../secret.txt").is_err());
        assert!(resolve_contained_file(&iso_dir, "/%2e%2e/secret.txt").is_err());
        assert!(resolve_contained_file(&iso_dir, "/%00valid.iso").is_err());

        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn test_html_index_escapes_xss_filenames() {
        let base = mktemp_dir("xss");
        let evil = base.join("<img src=x onerror=alert(1)>.iso");
        std::fs::write(&evil, b"iso").unwrap();
        let html = build_html_index(&base, 8080);
        assert!(!html.contains("<img "));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;.iso"));
        assert_eq!(
            html_escape("<script>\"'&</script>"),
            "&lt;script&gt;&quot;&#39;&amp;&lt;/script&gt;"
        );
        let _ = std::fs::remove_dir_all(&base);
    }

    #[tokio::test]
    async fn test_http_server_containment_and_tftp_streaming() {
        let base = mktemp_dir("stream");
        let iso_dir = base.join("isos");
        let outside = base.join("host_secret.txt");
        std::fs::create_dir_all(&iso_dir).unwrap();
        std::fs::write(&outside, b"TOP_SECRET").unwrap();

        // 1300-byte payload (>2 TFTP 512B blocks) to test chunked file streaming
        let payload: Vec<u8> = (0..1300u32).map(|i| (i % 251) as u8).collect();
        std::fs::write(iso_dir.join("mini.iso"), &payload).unwrap();

        // HTTP containment + 403/404 test
        let tcp_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let http_port = tcp_listener.local_addr().unwrap().port();
        let (http_stop_tx, http_stop_rx) = oneshot::channel();
        let http_dir = iso_dir.clone();
        tokio::spawn(async move {
            serve_netboot_with_logs(tcp_listener, http_dir, http_port, None, http_stop_rx).await;
        });

        let mut cli = tokio::net::TcpStream::connect(("127.0.0.1", http_port)).await.unwrap();
        cli.write_all(b"GET /%2e%2e/host_secret.txt HTTP/1.1\r\nHost: localhost\r\n\r\n").await.unwrap();
        let mut resp = String::new();
        cli.read_to_string(&mut resp).await.unwrap();
        assert!(resp.starts_with("HTTP/1.1 403"));
        assert!(!resp.contains("TOP_SECRET"));

        // HTTP Range 206 Partial Content test (used by iPXE sanboot)
        let mut cli_rng = tokio::net::TcpStream::connect(("127.0.0.1", http_port)).await.unwrap();
        cli_rng
            .write_all(b"GET /mini.iso HTTP/1.1\r\nHost: 192.168.1.5:8080\r\nRange: bytes=10-25\r\n\r\n")
            .await
            .unwrap();
        let mut rng_buf = Vec::new();
        cli_rng.read_to_end(&mut rng_buf).await.unwrap();
        let split_pos = rng_buf.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let hdr_str = String::from_utf8_lossy(&rng_buf[..split_pos]);
        assert!(hdr_str.starts_with("HTTP/1.1 206 Partial Content"));
        assert!(hdr_str.contains("Content-Range: bytes 10-25/1300"));
        assert_eq!(&rng_buf[split_pos + 4..], &payload[10..=25]);

        // Unsatisfiable range returns 416
        let mut cli_416 = tokio::net::TcpStream::connect(("127.0.0.1", http_port)).await.unwrap();
        cli_416
            .write_all(b"GET /mini.iso HTTP/1.1\r\nHost: localhost\r\nRange: bytes=5000-\r\n\r\n")
            .await
            .unwrap();
        let mut resp_416 = String::new();
        cli_416.read_to_string(&mut resp_416).await.unwrap();
        assert!(resp_416.starts_with("HTTP/1.1 416"));

        let _ = http_stop_tx.send(());

        // TFTP streaming test over localhost UDP
        let tftp_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let tftp_addr = tftp_sock.local_addr().unwrap();
        let (tftp_stop_tx, tftp_stop_rx) = oneshot::channel();
        let tftp_dir = iso_dir.clone();
        tokio::spawn(async move {
            serve_tftp_with_logs(tftp_sock, tftp_dir, http_port, None, None, tftp_stop_rx).await;
        });

        let client_sock = UdpSocket::bind("127.0.0.1:0").await.unwrap();
        let mut rrq = vec![0u8, 1];
        rrq.extend_from_slice(b"mini.iso\0octet\0");
        client_sock.send_to(&rrq, tftp_addr).await.unwrap();

        let mut received = Vec::new();
        let mut buf = [0u8; 600];
        loop {
            let (n, srv_peer) = tokio::time::timeout(Duration::from_secs(3), client_sock.recv_from(&mut buf))
                .await
                .unwrap()
                .unwrap();
            assert_eq!(buf[1], 3); // DATA opcode
            let blk = u16::from_be_bytes([buf[2], buf[3]]);
            let chunk = &buf[4..n];
            received.extend_from_slice(chunk);
            let ack = [0u8, 4, blk.to_be_bytes()[0], blk.to_be_bytes()[1]];
            client_sock.send_to(&ack, srv_peer).await.unwrap();
            if chunk.len() < 512 {
                break;
            }
        }
        assert_eq!(received, payload);
        let _ = tftp_stop_tx.send(());

        let _ = std::fs::remove_dir_all(&base);
    }
}
