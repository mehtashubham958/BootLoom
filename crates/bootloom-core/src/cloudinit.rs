use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HomelabNodeConfig {
    pub hostname_prefix: String,
    pub node_index: u32,
    pub static_ip_cidr: String,
    pub gateway: String,
    pub ssh_authorized_key: String,
}

fn sanitize_yaml_token(raw: &str, fallback: &str) -> String {
    let s: String = raw
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .collect();
    if s.is_empty() { fallback.to_string() } else { s }
}

fn yaml_single_quote(s: &str) -> String {
    let clean: String = s.chars().filter(|c| *c != '\0' && *c != '\r' && *c != '\n').collect();
    format!("'{}'", clean.replace('\'', "''"))
}

impl HomelabNodeConfig {
    pub fn hostname(&self) -> String {
        let clean: String = self
            .hostname_prefix
            .trim()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
            .take(48)
            .collect();
        let trimmed = clean.trim_matches('-');
        let prefix = if trimmed.is_empty() { "node" } else { trimmed };
        format!("{prefix}-{:02}", self.node_index)
    }

    pub fn render_meta_data(&self) -> String {
        let host = self.hostname();
        format!("instance-id: {host}\nlocal-hostname: {host}\n")
    }

    pub fn render_user_data(&self) -> String {
        let host = self.hostname();
        let key_clean = sanitize_yaml_token(&self.ssh_authorized_key, "");
        if key_clean.is_empty() {
            format!("#cloud-config\nhostname: {}\n", yaml_single_quote(&host))
        } else {
            format!(
                "#cloud-config\nhostname: {}\nssh_authorized_keys:\n  - {}\n",
                yaml_single_quote(&host),
                yaml_single_quote(&key_clean)
            )
        }
    }

    pub fn render_network_config(&self) -> String {
        let cidr = sanitize_yaml_token(&self.static_ip_cidr, "192.168.1.50/24");
        let gw = sanitize_yaml_token(&self.gateway, "192.168.1.1");
        format!(
            "version: 2\nethernets:\n  eth0:\n    addresses: [{}]\n    routes:\n      - to: default\n        via: {}\n    nameservers:\n      addresses: [1.1.1.1, 8.8.8.8]\n",
            yaml_single_quote(&cidr),
            yaml_single_quote(&gw)
        )
    }

    /// Write seed files to `seed_dir` and build a bootable `cidata.iso` image at `iso_out`.
    pub fn build_cidata_iso(&self, seed_dir: &Path, iso_out: &Path) -> Result<(), String> {
        std::fs::create_dir_all(seed_dir).map_err(|e| e.to_string())?;
        let meta = self.render_meta_data();
        let user = self.render_user_data();
        let net = self.render_network_config();
        std::fs::write(seed_dir.join("meta-data"), &meta).map_err(|e| e.to_string())?;
        std::fs::write(seed_dir.join("user-data"), &user).map_err(|e| e.to_string())?;
        std::fs::write(seed_dir.join("network-config"), &net).map_err(|e| e.to_string())?;

        if let Some(parent) = iso_out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }

        // Fast-path: use xorriso / genisoimage / mkisofs when installed
        for bin in ["xorriso", "genisoimage", "mkisofs"] {
            let mut cmd = Command::new(bin);
            if bin == "xorriso" {
                cmd.args(["-as", "mkisofs"]);
            }
            cmd.args(["-output"])
                .arg(iso_out)
                .args(["-volid", "cidata", "-joliet", "-rock"])
                .arg(seed_dir);
            if let Ok(out) = cmd.output() {
                if out.status.success() && iso_out.is_file() {
                    return Ok(());
                }
            }
        }

        // Pure-Rust ECMA-119 + Joliet UCS-2BE fallback (works everywhere with zero external tools)
        let bytes = render_minimal_cidata_iso(&[
            ("meta-data", "META_DATA", meta.as_bytes()),
            ("user-data", "USER_DATA", user.as_bytes()),
            ("network-config", "NETWORK_CFG", net.as_bytes()),
        ]);
        std::fs::write(iso_out, bytes).map_err(|e| e.to_string())
    }
}

fn push_both_endian_u32(buf: &mut [u8], offset: usize, val: u32) {
    buf[offset..offset + 4].copy_from_slice(&val.to_le_bytes());
    buf[offset + 4..offset + 8].copy_from_slice(&val.to_be_bytes());
}

fn push_both_endian_u16(buf: &mut [u8], offset: usize, val: u16) {
    buf[offset..offset + 2].copy_from_slice(&val.to_le_bytes());
    buf[offset + 2..offset + 4].copy_from_slice(&val.to_be_bytes());
}

fn encode_ucs2_be(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() * 2);
    for u in s.encode_utf16() {
        out.extend_from_slice(&u.to_be_bytes());
    }
    out
}

fn padded_ascii(s: &str, len: usize) -> Vec<u8> {
    let mut b = vec![b' '; len];
    let bytes = s.as_bytes();
    let n = bytes.len().min(len);
    b[..n].copy_from_slice(&bytes[..n]);
    b
}

fn padded_ucs2_be(s: &str, len: usize) -> Vec<u8> {
    let mut b = Vec::with_capacity(len);
    let raw = encode_ucs2_be(s);
    b.extend_from_slice(&raw[..raw.len().min(len)]);
    while b.len() < len {
        b.extend_from_slice(&[0x00, 0x20]);
    }
    b.truncate(len);
    b
}

fn make_dir_record(name_bytes: &[u8], lba: u32, size: u32, is_dir: bool) -> Vec<u8> {
    let id_len = name_bytes.len();
    let pad = usize::from(id_len.is_multiple_of(2));
    let rec_len = 33 + id_len + pad;
    let mut r = vec![0u8; rec_len];
    r[0] = rec_len as u8;
    push_both_endian_u32(&mut r, 2, lba);
    push_both_endian_u32(&mut r, 10, size);
    r[18] = 126; // Year - 1900 (2026)
    r[19] = 12;
    r[20] = 30;
    r[25] = if is_dir { 0x02 } else { 0x00 };
    push_both_endian_u16(&mut r, 28, 1);
    r[32] = id_len as u8;
    r[33..33 + id_len].copy_from_slice(name_bytes);
    r
}

fn render_minimal_cidata_iso(files: &[(&str, &str, &[u8])]) -> Vec<u8> {
    const SEC: usize = 2048;
    let pvd_lba = 16u32;
    let svd_lba = 17u32;
    let term_lba = 18u32;
    let iso_root_lba = 19u32;
    let joliet_root_lba = 20u32;

    let mut next_lba = 21u32;
    let mut extents = Vec::with_capacity(files.len());
    for (jname, iso_name, data) in files {
        let lba = next_lba;
        let secs = data.len().max(1).div_ceil(SEC) as u32;
        next_lba += secs;
        extents.push((*jname, *iso_name, *data, lba));
    }
    let total_sectors = next_lba;

    // Build Root Directory sectors (ISO-9660 & Joliet)
    let mut iso_dir = vec![0u8; SEC];
    let mut pos = 0usize;
    for rec in [
        make_dir_record(&[0x00], iso_root_lba, SEC as u32, true),
        make_dir_record(&[0x01], iso_root_lba, SEC as u32, true),
    ] {
        iso_dir[pos..pos + rec.len()].copy_from_slice(&rec);
        pos += rec.len();
    }
    for &(_, iso_name, data, lba) in &extents {
        let rec_name = format!("{iso_name};1");
        let rec = make_dir_record(rec_name.as_bytes(), lba, data.len() as u32, false);
        iso_dir[pos..pos + rec.len()].copy_from_slice(&rec);
        pos += rec.len();
    }

    let mut joliet_dir = vec![0u8; SEC];
    pos = 0;
    for rec in [
        make_dir_record(&[0x00], joliet_root_lba, SEC as u32, true),
        make_dir_record(&[0x01], joliet_root_lba, SEC as u32, true),
    ] {
        joliet_dir[pos..pos + rec.len()].copy_from_slice(&rec);
        pos += rec.len();
    }
    for &(jname, _, data, lba) in &extents {
        let ucs = encode_ucs2_be(jname);
        let rec = make_dir_record(&ucs, lba, data.len() as u32, false);
        joliet_dir[pos..pos + rec.len()].copy_from_slice(&rec);
        pos += rec.len();
    }

    let mut image = vec![0u8; total_sectors as usize * SEC];

    // Sector 16: Primary Volume Descriptor (PVD)
    let pvd = &mut image[pvd_lba as usize * SEC..(pvd_lba as usize + 1) * SEC];
    pvd[0] = 0x01;
    pvd[1..6].copy_from_slice(b"CD001");
    pvd[6] = 0x01;
    pvd[8..40].copy_from_slice(&padded_ascii("LINUX", 32));
    pvd[40..72].copy_from_slice(&padded_ascii("cidata", 32));
    push_both_endian_u32(pvd, 80, total_sectors);
    push_both_endian_u16(pvd, 120, 1);
    push_both_endian_u16(pvd, 124, 1);
    push_both_endian_u16(pvd, 128, SEC as u16);
    let iso_root_rec = make_dir_record(&[0x00], iso_root_lba, SEC as u32, true);
    pvd[156..156 + iso_root_rec.len()].copy_from_slice(&iso_root_rec);
    pvd[881] = 0x01;

    // Sector 17: Supplementary Volume Descriptor (Joliet SVD)
    let svd = &mut image[svd_lba as usize * SEC..(svd_lba as usize + 1) * SEC];
    svd[0] = 0x02;
    svd[1..6].copy_from_slice(b"CD001");
    svd[6] = 0x01;
    svd[8..40].copy_from_slice(&padded_ucs2_be("LINUX", 32));
    svd[40..72].copy_from_slice(&padded_ucs2_be("cidata", 32));
    push_both_endian_u32(svd, 80, total_sectors);
    svd[88..91].copy_from_slice(&[0x25, 0x2F, 0x45]); // Joliet Level 3 UCS-2BE
    push_both_endian_u16(svd, 120, 1);
    push_both_endian_u16(svd, 124, 1);
    push_both_endian_u16(svd, 128, SEC as u16);
    let joliet_root_rec = make_dir_record(&[0x00], joliet_root_lba, SEC as u32, true);
    svd[156..156 + joliet_root_rec.len()].copy_from_slice(&joliet_root_rec);
    svd[881] = 0x01;

    // Sector 18: Volume Descriptor Terminator
    let term = &mut image[term_lba as usize * SEC..(term_lba as usize + 1) * SEC];
    term[0] = 0xFF;
    term[1..6].copy_from_slice(b"CD001");
    term[6] = 0x01;

    // Directory & File data sectors
    image[iso_root_lba as usize * SEC..(iso_root_lba as usize + 1) * SEC].copy_from_slice(&iso_dir);
    image[joliet_root_lba as usize * SEC..(joliet_root_lba as usize + 1) * SEC].copy_from_slice(&joliet_dir);
    for &(_, _, data, lba) in &extents {
        let start = lba as usize * SEC;
        image[start..start + data.len()].copy_from_slice(data);
    }

    image
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cidata_iso_structure() {
        let dir = std::env::temp_dir().join(format!("bootloom_cidata_{}", std::process::id()));
        let iso = std::env::temp_dir().join(format!("bootloom_cidata_{}.iso", std::process::id()));
        let cfg = HomelabNodeConfig {
            hostname_prefix: "node".into(),
            node_index: 1,
            static_ip_cidr: "10.0.0.10/24".into(),
            gateway: "10.0.0.1".into(),
            ssh_authorized_key: "ssh-ed25519 AAAA".into(),
        };
        cfg.build_cidata_iso(&dir, &iso).unwrap();
        let data = std::fs::read(&iso).unwrap();
        assert!(data.len() >= 21 * 2048);
        assert_eq!(&data[16 * 2048 + 1..16 * 2048 + 6], b"CD001");
        assert!(data[16 * 2048 + 40..16 * 2048 + 46] == *b"cidata");
        assert_eq!(&data[17 * 2048 + 88..17 * 2048 + 91], &[0x25, 0x2F, 0x45]);
        let net = cfg.render_network_config();
        assert!(net.contains("routes:"));
        assert!(net.contains("via: '10.0.0.1'"));
        assert!(!net.contains("gateway4:"));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_file(&iso);
    }
}
