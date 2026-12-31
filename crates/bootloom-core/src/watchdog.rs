use crate::catalog::{
    catalog_product_stem, curated_catalog_effective, effective_iso_filename, IsoEntry,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IsoUpdateCandidate {
    pub local_filename: String,
    pub latest: IsoEntry,
}

fn extract_digits_version(s: &str) -> String {
    // Prefer the first dotted version or release token (e.g. "24H2 (26100)" -> "24h2", "26.04.1 LTS" -> "26.04.1")
    for tok in s.split(|c: char| c.is_whitespace() || c == '(' || c == ')') {
        let t = tok.trim_start_matches('v').trim_matches('.');
        if !t.is_empty() && t.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            return t.to_ascii_lowercase();
        }
    }
    s.chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect::<String>()
        .trim_matches('.')
        .to_string()
}

fn find_matching_local<'a>(entry: &IsoEntry, local_filenames: &'a [String]) -> Option<&'a String> {
    let raw_expected = if entry.filename.is_empty() {
        entry.url.split('/').next_back().unwrap_or("")
    } else {
        entry.filename.as_str()
    };
    if raw_expected.is_empty() {
        return None;
    }
    let effective_expected = effective_iso_filename(raw_expected);
    if local_filenames
        .iter()
        .any(|f| f == raw_expected || f.eq_ignore_ascii_case(&effective_expected))
    {
        return None;
    }

    let expected_ver = extract_digits_version(&entry.version);
    let stem = catalog_product_stem(raw_expected);
    let stem_under = stem.replace('-', "_");
    let wants_server = entry.id.contains("server");
    let wants_kde = entry.id.contains("kde");
    let wants_netinst = entry.id.contains("netinst");
    let wants_live = entry.id.contains("live");
    let wants_ltsc = entry.id.contains("ltsc");
    let is_special = entry.id == "freedos" || entry.id == "memtest86plus" || entry.id == "dragonflybsd";
    if stem.len() < 4 && !is_special {
        return None;
    }

    local_filenames.iter().find(|f| {
        let fl = f.to_ascii_lowercase();
        let is_current_ver = !expected_ver.is_empty() && fl.contains(&expected_ver);
        if is_current_ver {
            return false;
        }
        // Keep distinct LTS / major tracks separate so updating Ubuntu 26.04 or FreeBSD 15 never deletes 24.04 or 14.x
        if entry.id == "ubuntu-26.04" && fl.contains("24.04") {
            return false;
        }
        if entry.id == "ubuntu-24.04" && fl.contains("26.04") {
            return false;
        }
        if entry.id == "freebsd-15" && fl.contains("freebsd-14.") {
            return false;
        }
        if entry.id == "freebsd-14" && fl.contains("freebsd-15.") {
            return false;
        }
        if (entry.id == "ubuntu-26.04" || entry.id == "ubuntu-24.04") && fl.contains("server") {
            return false;
        }
        if entry.id == "fedora-ws" && fl.contains("kde") {
            return false;
        }
        if entry.id == "debian-live" && fl.contains("netinst") {
            return false;
        }
        if entry.id == "debian-netinst" && fl.contains("live") {
            return false;
        }
        if entry.id == "win11-ent-eval" && fl.contains("ltsc") {
            return false;
        }
        if entry.id == "win11-ltsc-eval" && !fl.contains("ltsc") {
            return false;
        }
        let stem_hit = fl.starts_with(&stem)
            || fl.starts_with(&stem_under)
            || (entry.id == "memtest86plus" && fl.starts_with("mt86plus"))
            || (entry.id == "freedos" && (fl.starts_with("fd1") || fl.starts_with("freedos")))
            || (entry.id == "dragonflybsd" && fl.starts_with("dfly-"));
        stem_hit
            && (!wants_server || fl.contains("server"))
            && (!wants_kde || fl.contains("kde"))
            && (!wants_netinst || fl.contains("netinst"))
            && (!wants_live || fl.contains("live"))
            && (!wants_ltsc || fl.contains("ltsc"))
    })
}

/// Compare local ISO filenames against the effective (including synced remote feed) catalog to find outdated ISOs on USB.
pub fn find_outdated_isos(local_filenames: &[String]) -> Vec<IsoEntry> {
    curated_catalog_effective()
        .into_iter()
        .filter(|entry| find_matching_local(entry, local_filenames).is_some())
        .collect()
}

/// Compare local ISO filenames against effective catalog and return `(old_local_filename, latest_entry)` pairs.
pub fn find_outdated_iso_pairs(local_filenames: &[String]) -> Vec<IsoUpdateCandidate> {
    curated_catalog_effective()
        .into_iter()
        .filter_map(|entry| {
            find_matching_local(&entry, local_filenames).map(|local_filename| IsoUpdateCandidate {
                local_filename: local_filename.clone(),
                latest: entry,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_outdated_iso_pairs() {
        let local = vec![
            "gparted-live-1.5.0-amd64.iso".to_string(),
            "dfly-x86_64-6.4.2_REL.iso".to_string(),
            "mt86plus_7.20_x86_64.iso".to_string(),
            "OPNsense-25.7-dvd-amd64.iso".to_string(),
        ];
        let pairs = find_outdated_iso_pairs(&local);
        assert!(pairs.iter().any(|p| p.latest.id == "gparted-live"));
        assert!(pairs.iter().any(|p| p.latest.id == "memtest86plus"));
        assert!(pairs.iter().any(|p| p.latest.id == "opnsense"));
        assert!(
            !pairs.iter().any(|p| p.latest.id == "dragonflybsd"),
            "Current extracted dfly-x86_64-6.4.2_REL.iso must not be marked outdated"
        );
    }
}
