import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { BootLoomProfile, SelectedLivePkg } from "../../types";

interface CachedArtifact {
  name: string;
  size_bytes: number;
}

export function ProfilesVaultCard({
  usbRoot,
  selectedAppIds,
  selectedLivePkgs,
  linuxPm,
  onApplyProfile,
  onTransferBusy,
  onStatus,
}: {
  usbRoot: string;
  selectedAppIds: string[];
  selectedLivePkgs: SelectedLivePkg[];
  linuxPm: string;
  onApplyProfile: (profile: BootLoomProfile) => void;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [vaultItems, setVaultItems] = useState<CachedArtifact[]>([]);
  const [isProvisioning, setIsProvisioning] = useState(false);

  async function refreshVault() {
    if (!usbRoot) {
      setVaultItems([]);
      return;
    }
    try {
      const items = await invoke<CachedArtifact[]>("list_offline_vault", { usbRoot });
      setVaultItems(items);
    } catch {
      setVaultItems([]);
    }
  }

  useEffect(() => {
    void refreshVault();
  }, [usbRoot]);

  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <h3 style={{ fontSize: 14 }}>{t("profilesTitle")}</h3>
      <div style={{ display: "flex", gap: 6 }}>
        <button
          className="btn-secondary"
          style={{ flex: 1 }}
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Select a mounted USB drive first.");
              return;
            }
            const config = await invoke("load_bootloom_config", { mountRoot: usbRoot }).catch(() => ({
              menu_alias: [],
              persistence: [],
              auto_install: [],
            }));
            const out = await invoke<string>("export_usb_profile", {
              usbRoot,
              profile: {
                name: "BootLoom Sysadmin Blueprint",
                version: "1.0",
                iso_ids: [],
                persistence_mb: null,
                app_ids: selectedAppIds,
                live_pkgs: selectedLivePkgs,
                linux_pm: linuxPm,
                config,
              },
            }).catch((e) => `Error: ${e}`);
            onStatus(out);
          }}
        >
          Export JSON+YAML
        </button>
        <button
          className="btn-secondary"
          style={{ flex: 1 }}
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Select a mounted USB drive first.");
              return;
            }
            try {
              const prof = await invoke<BootLoomProfile>("import_usb_profile", { usbRoot });
              onApplyProfile(prof);
              onStatus(`Loaded blueprint "${prof.name}" (${prof.iso_ids.length} ISOs, ${prof.app_ids.length} apps)`);
            } catch (e) {
              onStatus(`Error: ${e}`);
            }
          }}
        >
          Load Apps
        </button>
        <button
          className="btn-accent"
          style={{ flex: 1.35 }}
          disabled={isProvisioning || !usbRoot}
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Select a mounted USB drive first.");
              return;
            }
            setIsProvisioning(true);
            onTransferBusy(true, 3);
            try {
              const [prof, msg] = await invoke<[BootLoomProfile, string]>("provision_usb_profile", {
                usbRoot,
              });
              onApplyProfile(prof);
              onTransferBusy(false, 100);
              onStatus(msg);
            } catch (e) {
              onTransferBusy(false, 0);
              onStatus(`Provision error: ${e}`);
            } finally {
              setIsProvisioning(false);
            }
          }}
        >
          {isProvisioning ? "Provisioning..." : "Auto-Provision USB"}
        </button>
      </div>

      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", marginTop: 2 }}>
        <span className="mono">/BootLoom-Vault ({vaultItems.length} cached files)</span>
        <button
          className="btn-secondary"
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Mount a USB drive first.");
              return;
            }
            const picked = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
            if (!picked) return;
            const msg = await invoke<string>("add_to_offline_vault", {
              srcPath: picked[0],
              usbRoot,
            }).catch((e) => `Error: ${e}`);
            onStatus(msg);
            void refreshVault();
          }}
        >
          Add Artifact
        </button>
      </div>
      <div className="mono" style={{ background: "var(--bg)", padding: 8, borderRadius: 6, height: 80, overflowY: "auto" }}>
        {vaultItems.length === 0
          ? "No offline installers cached in /BootLoom-Vault."
          : vaultItems.map((v) => `${v.name} (${(v.size_bytes / 1e6).toFixed(1)} MB)`).join("\n")}
      </div>
    </div>
  );
}

export function VirtualLinkCard({
  usbRoot,
  onTransferBusy,
  onStatus,
}: {
  usbRoot: string;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [vlnkSrc, setVlnkSrc] = useState("");
  const [isCreatingVlnk, setIsCreatingVlnk] = useState(false);

  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
      <h3 style={{ fontSize: 14 }}>Virtual Links (.vlnk — Local Disk Boot)</h3>
      <div className="mono">
        Create a lightweight <code>.vlnk.iso</code> pointer on USB to boot huge local ISOs/VHDs directly from internal storage (ext4/NTFS/exFAT partitions; not LVM/Btrfs).
      </div>
      <div style={{ display: "flex", gap: 6 }}>
        <input
          type="text"
          value={vlnkSrc}
          onChange={(e) => setVlnkSrc(e.target.value)}
          placeholder="Pick local .iso / .img / .wim / .vhd on PC..."
          style={{ flex: 1 }}
        />
        <button
          className="btn-secondary"
          onClick={async () => {
            const res = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
            if (res) setVlnkSrc(res[0]);
          }}
        >
          Browse
        </button>
      </div>
      <button
        className="btn-accent"
        disabled={isCreatingVlnk || !usbRoot || !vlnkSrc.trim()}
        onClick={async () => {
          if (!usbRoot) {
            onStatus("Select a mounted USB drive first.");
            return;
          }
          setIsCreatingVlnk(true);
          onTransferBusy(true, 0, true);
          try {
            const out = await invoke<string>("create_vlnk_cmd", {
              localImage: vlnkSrc.trim(),
              usbRoot,
            });
            onTransferBusy(false, 100);
            onStatus(out);
          } catch (e) {
            onTransferBusy(false, 0);
            onStatus(`Virtual Link error: ${e}`);
          } finally {
            setIsCreatingVlnk(false);
          }
        }}
      >
        {isCreatingVlnk ? t("workingBtn") : "Create .vlnk Shortcut on USB"}
      </button>
    </div>
  );
}
