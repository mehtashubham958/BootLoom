import { useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";

type RolePresetId = "custom" | "proxmox" | "k3s" | "tailscale" | "nas";

const ROLE_PRESETS: Record<
  Exclude<RolePresetId, "custom">,
  { label: string; prefix: string; packages: string[]; runcmd: string[]; note: string }
> = {
  proxmox: {
    label: "Proxmox Node",
    prefix: "pve",
    packages: ["curl", "vim", "htop", "lm-sensors", "open-iscsi"],
    runcmd: ["systemctl enable --now ssh"],
    note: "Hypervisor-ready base with monitoring & iSCSI tools.",
  },
  k3s: {
    label: "k3s / Docker",
    prefix: "k3s",
    packages: ["curl", "ca-certificates", "apt-transport-https", "jq", "htop"],
    runcmd: ["curl -sfL https://get.k3s.io | sh -"],
    note: "Lightweight Kubernetes & container host.",
  },
  tailscale: {
    label: "Tailscale Jumpbox",
    prefix: "vpn",
    packages: ["curl", "ufw", "fail2ban", "unattended-upgrades"],
    runcmd: ["curl -fsSL https://tailscale.com/install.sh | sh", "ufw allow OpenSSH && ufw --force enable"],
    note: "Hardened SSH jumpbox with UFW, fail2ban & Tailscale.",
  },
  nas: {
    label: "NAS / Backup",
    prefix: "nas",
    packages: ["samba", "nfs-kernel-server", "smartmontools", "rsync", "htop"],
    runcmd: ["systemctl enable --now smartd"],
    note: "SMB/NFS file server with SMART health monitoring.",
  },
};

function incrementIpv4Cidr(cidr: string, offset: number): string {
  const trimmed = cidr.trim();
  if (!trimmed) return "";
  const [ipPart, maskPart] = trimmed.split("/");
  const octets = ipPart.split(".").map((n) => Number(n));
  if (octets.length !== 4 || octets.some((n) => !Number.isInteger(n) || n < 0 || n > 255)) {
    return trimmed;
  }
  const nextLast = octets[3] + offset;
  if (nextLast < 1 || nextLast > 254) return trimmed;
  const nextIp = `${octets[0]}.${octets[1]}.${octets[2]}.${nextLast}`;
  return maskPart ? `${nextIp}/${maskPart}` : nextIp;
}

export function CloudInitWizard({
  usbRoot,
  onStatus,
}: {
  usbRoot: string;
  onStatus: (msg: string) => void;
}) {
  const [ciPrefix, setCiPrefix] = useState("node");
  const [ciIndex, setCiIndex] = useState(1);
  const [nodeCount, setNodeCount] = useState(1);
  const [ciIp, setCiIp] = useState("");
  const [ciGw, setCiGw] = useState("");
  const [dnsServers, setDnsServers] = useState("1.1.1.1, 8.8.8.8");
  const [searchDomain, setSearchDomain] = useState("home.arpa");
  const [vlanTag, setVlanTag] = useState("");
  const [timezone, setTimezone] = useState("UTC");
  const [ciKey, setCiKey] = useState("");
  const [ghUser, setGhUser] = useState("");
  const [fetchingKeys, setFetchingKeys] = useState(false);
  const [preset, setPreset] = useState<RolePresetId>("custom");
  const [showPreview, setShowPreview] = useState(true);
  const [busy, setBusy] = useState(false);

  const activePreset = preset !== "custom" ? ROLE_PRESETS[preset] : null;

  const warnings = useMemo(() => {
    const list: string[] = [];
    if (!ciPrefix.trim()) list.push("Hostname prefix is required.");
    if (ciIp.trim() && !/^\d{1,3}(\.\d{1,3}){3}(\/\d{1,2})?$/.test(ciIp.trim())) {
      list.push("Static IP CIDR looks invalid (expected e.g. 192.168.1.50/24).");
    }
    if (vlanTag.trim() && !/^\d+$/.test(vlanTag.trim())) {
      list.push("VLAN tag must be numeric (1–4094).");
    }
    if (!ciKey.trim()) list.push("No SSH key set — password login will be required.");
    return list;
  }, [ciPrefix, ciIp, vlanTag, ciKey]);

  const yamlPreview = useMemo(() => {
    const pad = String(ciIndex).padStart(2, "0");
    const hostname = `${ciPrefix.trim() || "node"}-${pad}`;
    const pkgs = activePreset ? activePreset.packages : ["curl", "vim"];
    const cmds = activePreset ? activePreset.runcmd : [];
    const dnsList = dnsServers
      .split(",")
      .map((s) => s.trim())
      .filter(Boolean);

    const userDataLines = [
      "#cloud-config",
      `hostname: ${hostname}`,
      `timezone: ${timezone.trim() || "UTC"}`,
      `package_update: true`,
      `packages: [${pkgs.join(", ")}]`,
      ...(ciKey.trim()
        ? ["ssh_authorized_keys:", `  - ${JSON.stringify(ciKey.trim())}`]
        : []),
      ...(cmds.length > 0 ? ["runcmd:", ...cmds.map((c) => `  - ${c}`)] : []),
    ];

    const netLines = ["version: 2", "ethernets:", "  eth0:"];
    if (ciIp.trim()) {
      netLines.push("    dhcp4: false", "    addresses:", `      - ${ciIp.trim()}`);
      if (ciGw.trim()) {
        netLines.push("    routes:", "      - to: default", `        via: ${ciGw.trim()}`);
      }
      if (dnsList.length > 0) {
        netLines.push("    nameservers:", `      addresses: [${dnsList.join(", ")}]`);
        if (searchDomain.trim()) {
          netLines.push(`      search: [${searchDomain.trim()}]`);
        }
      }
    } else {
      netLines.push("    dhcp4: true");
    }
    if (vlanTag.trim()) {
      netLines.push(
        "vlans:",
        `  vlan${vlanTag.trim()}:`,
        `    id: ${vlanTag.trim()}`,
        "    link: eth0"
      );
    }

    return `# --- user-data ---\n${userDataLines.join("\n")}\n\n# --- network-config ---\n${netLines.join("\n")}`;
  }, [ciPrefix, ciIndex, ciIp, ciGw, dnsServers, searchDomain, vlanTag, timezone, ciKey, activePreset]);

  async function fetchGithubKeys() {
    const user = ghUser.trim().replace(/^@/, "");
    if (!user) {
      onStatus("Enter a GitHub username first.");
      return;
    }
    setFetchingKeys(true);
    try {
      const resp = await fetch(`https://github.com/${encodeURIComponent(user)}.keys`);
      if (!resp.ok) {
        onStatus(`GitHub returned HTTP ${resp.status} for ${user}.keys`);
        return;
      }
      const text = (await resp.text()).trim();
      const firstKey = text.split("\n").map((l) => l.trim()).find(Boolean);
      if (!firstKey) {
        onStatus(`No public SSH keys found for GitHub user "${user}".`);
        return;
      }
      setCiKey(firstKey);
      onStatus(`Imported SSH key from github.com/${user}.keys`);
    } catch (e) {
      onStatus(`Failed to fetch GitHub keys: ${e}`);
    } finally {
      setFetchingKeys(false);
    }
  }

  async function handleExport() {
    if (!usbRoot) {
      onStatus("Mount or select a USB drive to export Cloud-Init seed files.");
      return;
    }
    if (!ciPrefix.trim()) {
      onStatus("Enter a hostname prefix first.");
      return;
    }
    const count = Math.max(1, Math.min(20, nodeCount));
    setBusy(true);
    try {
      const results: string[] = [];
      for (let i = 0; i < count; i++) {
        const idx = ciIndex + i;
        const ip = ciIp.trim() ? incrementIpv4Cidr(ciIp, i) : "";
        const msg = await invoke<string>("save_cloudinit_to_usb", {
          usbRoot,
          cfg: {
            hostname_prefix: ciPrefix.trim(),
            node_index: idx,
            static_ip_cidr: ip,
            gateway: ciGw.trim(),
            ssh_authorized_key: ciKey.trim(),
          },
        });
        results.push(msg);
      }
      onStatus(
        count === 1
          ? results[0]
          : `Exported ${count} Cloud-Init node seeds (${ciPrefix.trim()}-${String(ciIndex).padStart(2, "0")} .. ${ciPrefix.trim()}-${String(ciIndex + count - 1).padStart(2, "0")}).`
      );
    } catch (e) {
      onStatus(`Error: ${e}`);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="panel" style={{ maxWidth: "100%", display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", flexWrap: "wrap", gap: 8 }}>
        <h3 style={{ fontSize: 15, margin: 0 }}>Cloud-Init Homelab Node Provisioner</h3>
        <div style={{ display: "flex", gap: 6, flexWrap: "wrap" }}>
          {(Object.keys(ROLE_PRESETS) as Exclude<RolePresetId, "custom">[]).map((id) => (
            <button
              key={id}
              type="button"
              className={preset === id ? "btn-accent" : "btn-ghost"}
              style={{ fontSize: 11, padding: "4px 10px" }}
              onClick={() => {
                setPreset(id);
                setCiPrefix(ROLE_PRESETS[id].prefix);
              }}
              title={ROLE_PRESETS[id].note}
            >
              {ROLE_PRESETS[id].label}
            </button>
          ))}
        </div>
      </div>

      {activePreset && (
        <div style={{ fontSize: 11, color: "var(--text-muted)" }}>
          Preset: <strong>{activePreset.label}</strong> — {activePreset.note}
        </div>
      )}

      <div style={{ display: "grid", gridTemplateColumns: "1fr 80px 80px 1fr 1fr", gap: 8 }}>
        <input
          type="text"
          value={ciPrefix}
          onChange={(e) => setCiPrefix(e.target.value)}
          placeholder="Hostname prefix (e.g. node)"
        />
        <input
          type="number"
          min={1}
          value={ciIndex}
          onChange={(e) => setCiIndex(Number(e.target.value) || 1)}
          title="Starting node index"
        />
        <input
          type="number"
          min={1}
          max={20}
          value={nodeCount}
          onChange={(e) => setNodeCount(Math.max(1, Math.min(20, Number(e.target.value) || 1)))}
          title="Number of nodes to batch-generate (1–20)"
        />
        <input
          type="text"
          value={ciIp}
          onChange={(e) => setCiIp(e.target.value)}
          placeholder="Start IP CIDR (e.g. 192.168.1.50/24)"
        />
        <input
          type="text"
          value={ciGw}
          onChange={(e) => setCiGw(e.target.value)}
          placeholder="Gateway IP (e.g. 192.168.1.1)"
        />
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 90px 140px", gap: 8 }}>
        <input
          type="text"
          value={dnsServers}
          onChange={(e) => setDnsServers(e.target.value)}
          placeholder="DNS servers (e.g. 1.1.1.1, 8.8.8.8)"
        />
        <input
          type="text"
          value={searchDomain}
          onChange={(e) => setSearchDomain(e.target.value)}
          placeholder="Search domain (e.g. home.arpa)"
        />
        <input
          type="text"
          value={vlanTag}
          onChange={(e) => setVlanTag(e.target.value)}
          placeholder="VLAN tag"
        />
        <input
          type="text"
          value={timezone}
          onChange={(e) => setTimezone(e.target.value)}
          placeholder="Timezone (UTC)"
        />
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 180px auto", gap: 8 }}>
        <input
          type="text"
          value={ciKey}
          onChange={(e) => setCiKey(e.target.value)}
          placeholder="Paste SSH authorized public key (ssh-ed25519 ...)"
        />
        <input
          type="text"
          value={ghUser}
          onChange={(e) => setGhUser(e.target.value)}
          placeholder="GitHub username"
        />
        <button
          type="button"
          className="btn-ghost"
          disabled={fetchingKeys}
          onClick={fetchGithubKeys}
        >
          {fetchingKeys ? "Fetching…" : "Fetch GitHub Keys"}
        </button>
      </div>

      {warnings.length > 0 && (
        <div style={{ fontSize: 11, color: "#f59e0b", display: "flex", flexDirection: "column", gap: 2 }}>
          {warnings.map((w) => (
            <span key={w}>⚠ {w}</span>
          ))}
        </div>
      )}

      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
        <button
          type="button"
          className="btn-ghost"
          style={{ fontSize: 12 }}
          onClick={() => setShowPreview((v) => !v)}
        >
          {showPreview ? "Hide YAML Preview" : "Show YAML Preview"}
        </button>
        <button className="btn-accent" disabled={busy} onClick={handleExport}>
          {busy
            ? "Exporting…"
            : nodeCount > 1
              ? `Export ${nodeCount} Nodes + cidata.iso`
              : "Export Seeds + Bootable cidata.iso"}
        </button>
      </div>

      {showPreview && (
        <pre
          className="mono"
          style={{
            margin: 0,
            padding: 10,
            borderRadius: 8,
            background: "var(--bg)",
            border: "1px solid var(--border)",
            fontSize: 11,
            maxHeight: 220,
            overflow: "auto",
            whiteSpace: "pre-wrap",
          }}
        >
          {yamlPreview}
        </pre>
      )}
    </div>
  );
}
