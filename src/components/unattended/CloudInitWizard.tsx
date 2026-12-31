import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";

export function CloudInitWizard({
  usbRoot,
  onStatus,
}: {
  usbRoot: string;
  onStatus: (msg: string) => void;
}) {
  const [ciPrefix, setCiPrefix] = useState("");
  const [ciIndex, setCiIndex] = useState(1);
  const [ciIp, setCiIp] = useState("");
  const [ciGw, setCiGw] = useState("");
  const [ciKey, setCiKey] = useState("");

  return (
    <div className="panel" style={{ maxWidth: "100%", display: "flex", flexDirection: "column", gap: 10 }}>
      <h3 style={{ fontSize: 15 }}>Cloud-Init Homelab Node Provisioner</h3>
      <div style={{ display: "grid", gridTemplateColumns: "1fr 90px 1fr 1fr", gap: 8 }}>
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
        />
        <input
          type="text"
          value={ciIp}
          onChange={(e) => setCiIp(e.target.value)}
          placeholder="Static IP CIDR (e.g. 192.168.1.50/24)"
        />
        <input
          type="text"
          value={ciGw}
          onChange={(e) => setCiGw(e.target.value)}
          placeholder="Gateway IP (e.g. 192.168.1.1)"
        />
      </div>
      <input
        type="text"
        value={ciKey}
        onChange={(e) => setCiKey(e.target.value)}
        placeholder="Paste SSH authorized public key (ssh-ed25519 ...)"
      />
      <button
        className="btn-accent"
        style={{ alignSelf: "flex-end" }}
        onClick={async () => {
          if (!usbRoot) {
            onStatus("Mount or select a USB drive to export Cloud-Init seed files.");
            return;
          }
          if (!ciPrefix.trim()) {
            onStatus("Enter a hostname prefix first.");
            return;
          }
          try {
            const msg = await invoke<string>("save_cloudinit_to_usb", {
              usbRoot,
              cfg: {
                hostname_prefix: ciPrefix.trim(),
                node_index: ciIndex,
                static_ip_cidr: ciIp.trim(),
                gateway: ciGw.trim(),
                ssh_authorized_key: ciKey.trim(),
              },
            });
            onStatus(msg);
          } catch (e) {
            onStatus(`Error: ${e}`);
          }
        }}
      >
        Export Seeds + Bootable cidata.iso
      </button>
    </div>
  );
}
