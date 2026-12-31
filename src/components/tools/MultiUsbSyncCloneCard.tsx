import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DriveInfo } from "../../types";

export function MultiUsbSyncCloneCard({
  drives,
  usbRoot,
  onTransferBusy,
  onStatus,
}: {
  drives: DriveInfo[];
  usbRoot: string;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [syncSrc, setSyncSrc] = useState("");
  const [syncTargets, setSyncTargets] = useState<string[]>([]);
  const [isSyncing, setIsSyncing] = useState(false);
  const [isCloningUsb, setIsCloningUsb] = useState(false);

  const mountedDrives = drives.filter((d) => d.mountpoints.length > 0);
  const mountedKey = mountedDrives.map((d) => d.mountpoints[0]).join("|");

  useEffect(() => {
    setSyncTargets(mountedDrives.map((d) => d.mountpoints[0]));
  }, [mountedKey]);

  return (
    <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 10 }}>
      <h3 style={{ fontSize: 14 }}>{t("syncTitle")}</h3>
      <div className="mono">
        Copy an ISO or clone all data/configs across BootLoom USB drives (targets should have BootLoom bootloader installed).
      </div>
      <div style={{ display: "flex", gap: 6 }}>
        <input
          type="text"
          value={syncSrc}
          onChange={(e) => setSyncSrc(e.target.value)}
          placeholder="Choose ISO file..."
          style={{ flex: 1 }}
        />
        <button
          className="btn-secondary"
          onClick={async () => {
            const res = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
            if (res) setSyncSrc(res[0]);
          }}
        >
          Browse
        </button>
      </div>
      <div style={{ display: "flex", flexDirection: "column", gap: 4, maxHeight: 74, overflowY: "auto" }}>
        {mountedDrives.length === 0 ? (
          <span className="mono">Plug in &amp; mount BootLoom USB drives to sync.</span>
        ) : (
          mountedDrives.map((d) => {
            const mnt = d.mountpoints[0];
            const checked = syncTargets.includes(mnt);
            return (
              <label key={d.id} className="check-row" style={{ padding: "2px 0", fontSize: 12 }}>
                <input
                  type="checkbox"
                  checked={checked}
                  onChange={() =>
                    setSyncTargets((prev) =>
                      checked ? prev.filter((x) => x !== mnt) : [...prev, mnt]
                    )
                  }
                />
                {d.model} ({mnt}) {d.bootloom_installed ? "• BootLoom OK" : "• No Bootloader"}
              </label>
            );
          })
        )}
      </div>
      <div style={{ display: "flex", gap: 6 }}>
        <button
          className="btn-accent"
          style={{ flex: 1 }}
          disabled={isSyncing || !syncSrc || syncTargets.length === 0}
          onClick={async () => {
            setIsSyncing(true);
            onTransferBusy(true, 0, true);
            onStatus(`Syncing ISO to ${syncTargets.length} USB drives...`);
            try {
              const res = await invoke<[string, string][]>("sync_iso_multi_usb", {
                srcPath: syncSrc,
                targetMounts: syncTargets,
              });
              onTransferBusy(false, 100);
              onStatus(res.map(([m, s]) => `${m}: ${s}`).join(" | "));
            } catch (e) {
              onTransferBusy(false, 0);
              onStatus(`Error: ${e}`);
            } finally {
              setIsSyncing(false);
            }
          }}
        >
          {isSyncing ? "Syncing..." : `Copy ISO (${syncTargets.length})`}
        </button>
        <button
          className="btn-secondary"
          style={{ flex: 1 }}
          disabled={isCloningUsb || !usbRoot || syncTargets.filter((t) => t !== usbRoot).length === 0}
          onClick={async () => {
            if (!usbRoot) return;
            const dests = syncTargets.filter((t) => t !== usbRoot);
            setIsCloningUsb(true);
            onTransferBusy(true, 1);
            try {
              const res = await invoke<[string, string][]>("clone_master_usb_cmd", {
                masterRoot: usbRoot,
                targetMounts: dests,
              });
              onTransferBusy(false, 100);
              onStatus(res.map(([m, s]) => `${m}: ${s}`).join(" | "));
            } catch (e) {
              onTransferBusy(false, 0);
              onStatus(`Clone error: ${e}`);
            } finally {
              setIsCloningUsb(false);
            }
          }}
          title="Clone all ISOs, ventoy/, persistence & BootLoom files from active USB"
        >
          {isCloningUsb ? "Cloning..." : "Clone Master USB"}
        </button>
      </div>
    </div>
  );
}
