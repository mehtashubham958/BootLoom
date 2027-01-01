import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DriveInfo } from "../../types";
import { IconLayers } from "../Icons";

interface Props {
  selectedDrive: DriveInfo | null;
  usbTotalMb: number;
  usbFreeMb: number;
  usbFsType: string;
  usbIsos: string[];
  persistSizeMb: number;
  setPersistSizeMb: (v: number) => void;
  persistMaxMb: number;
  persistIsoPath: string;
  setPersistIsoPath: (v: string) => void;
  isCreatingPersist: boolean;
  setIsCreatingPersist: (v: boolean) => void;
  setShowPersistModal: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
}

export function PersistenceModal({
  selectedDrive,
  usbTotalMb,
  usbFreeMb,
  usbFsType,
  usbIsos,
  persistSizeMb,
  setPersistSizeMb,
  persistMaxMb,
  persistIsoPath,
  setPersistIsoPath,
  isCreatingPersist,
  setIsCreatingPersist,
  setShowPersistModal,
  setStatusMsg,
  setTaskPct,
}: Props) {
  const { t } = useI18n();
  const [persistPreset, setPersistPreset] = useState<"ubuntu" | "debian" | "custom">("ubuntu");
  const [persistMode, setPersistMode] = useState<"create" | "resize">("create");
  const [persistFileName, setPersistFileName] = useState("persistence.dat");
  const [persistPassphrase, setPersistPassphrase] = useState("");
  const [resizeDatPath, setResizeDatPath] = useState("");
  const [resizeDeltaMb, setResizeDeltaMb] = useState(1024);
  const [resizePassphrase, setResizePassphrase] = useState("");

  const usbMount = selectedDrive?.mountpoints[0] || "";
  const isFat32 = /fat|vfat|msdos/i.test(usbFsType);

  return (
    <div className="modal-backdrop" onClick={() => !isCreatingPersist && setShowPersistModal(false)}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-title" style={{ justifyContent: "space-between" }}>
          <span style={{ display: "flex", alignItems: "center", gap: 10 }}>
            <IconLayers />
            <span>{t("modalPersistTitle")}</span>
          </span>
          <div className="seg-toggle" style={{ width: 170 }}>
            <button
              type="button"
              className={persistMode === "create" ? "active" : ""}
              onClick={() => setPersistMode("create")}
            >
              Create New
            </button>
            <button
              type="button"
              className={persistMode === "resize" ? "active" : ""}
              onClick={() => setPersistMode("resize")}
            >
              Resize .dat
            </button>
          </div>
        </div>

        {persistMode === "create" ? (
          <>
            <div className="info-banner">
              Saves installed packages, Wi-Fi networks, and files across live Linux USB reboots.
              <strong> Encrypted persistence (LUKS2) is Linux-only</strong> — on Windows, leave the
              passphrase blank for unencrypted persistence, or use <strong>Sysadmin Vault (BitLocker .vhd)</strong> for encrypted storage.
            </div>

            {isFat32 && (
              <div className="danger-banner">
                Target USB uses <strong>FAT32</strong> ({usbFsType}): single files are capped at{" "}
                <strong>&lt; 4 GB (3840 MB)</strong>. Format USB as exFAT/ext4 for larger overlays.
              </div>
            )}

            {!usbMount && (
              <div className="danger-banner">
                Mount a USB drive first before creating a persistent overlay.
              </div>
            )}

            <div className="slider-box">
              <div className="slider-header">
                <span style={{ fontSize: 12, fontWeight: 600 }}>
                  Persistence Size: {(persistSizeMb / 1024).toFixed(2)} GB{" "}
                  <span className="mono">({persistSizeMb} MB)</span>
                </span>
                <span className="mono">
                  {usbTotalMb > 0
                    ? `${(Math.max(0, usbFreeMb - persistSizeMb) / 1024).toFixed(1)} GB left of ${(usbTotalMb / 1024).toFixed(1)} GB`
                    : `Max ${(persistMaxMb / 1024).toFixed(1)} GB`}
                </span>
              </div>

              <div className="storage-bar">
                {usbTotalMb > 0 && (
                  <>
                    <div
                      className="storage-used"
                      style={{ width: `${Math.min(100, ((usbTotalMb - usbFreeMb) / usbTotalMb) * 100)}%` }}
                      title="Existing files on USB"
                    />
                    <div
                      className="storage-alloc"
                      style={{ width: `${Math.min(100, (persistSizeMb / usbTotalMb) * 100)}%` }}
                      title="Selected persistence size"
                    />
                  </>
                )}
              </div>

              <input
                type="range"
                className="persist-slider"
                min={256}
                max={persistMaxMb}
                step={256}
                value={persistSizeMb}
                onChange={(e) => setPersistSizeMb(Number(e.target.value))}
              />

              <div className="preset-row">
                {[1024, 2048, 3840, 8192, 16384].map((mb) => (
                  <button
                    key={mb}
                    type="button"
                    className={`preset-pill ${persistSizeMb === mb ? "active" : ""}`}
                    disabled={mb > persistMaxMb}
                    onClick={() => setPersistSizeMb(mb)}
                  >
                    {mb === 3840 ? "3.75 GB" : `${mb / 1024} GB`}
                  </button>
                ))}
              </div>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <span className="mono">Distro Preset</span>
              <select
                value={persistPreset}
                onChange={(e) => {
                  const v = e.target.value as "ubuntu" | "debian" | "custom";
                  setPersistPreset(v);
                  setPersistFileName(v === "ubuntu" ? "ubuntu-persistence.dat" : "persistence.dat");
                }}
              >
                <option value="ubuntu">Ubuntu / Mint (casper-rw)</option>
                <option value="debian">Debian / Kali (persistence)</option>
                <option value="custom">Custom (ext4)</option>
              </select>
            </div>

            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <span className="mono">Link to ISO on USB (optional, updates ventoy.json)</span>
              {usbIsos.length > 0 ? (
                <select value={persistIsoPath} onChange={(e) => setPersistIsoPath(e.target.value)}>
                  <option value="">-- Don&apos;t link yet --</option>
                  {usbIsos.map((iso) => (
                    <option key={iso} value={iso}>{iso}</option>
                  ))}
                </select>
              ) : (
                <input
                  type="text"
                  value={persistIsoPath}
                  onChange={(e) => setPersistIsoPath(e.target.value)}
                  placeholder="/ubuntu-26.04.1-desktop-amd64.iso (optional)"
                />
              )}
            </div>

            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <span className="mono">Output Filename</span>
                <input
                  type="text"
                  value={persistFileName}
                  onChange={(e) => setPersistFileName(e.target.value)}
                />
              </div>
              <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
                <span className="mono">LUKS2 Passphrase (optional)</span>
                <input
                  type="password"
                  value={persistPassphrase}
                  onChange={(e) => setPersistPassphrase(e.target.value)}
                  placeholder="Leave blank for unencrypted"
                />
              </div>
            </div>

            <div className="modal-actions">
              <button className="btn-secondary" onClick={() => setShowPersistModal(false)}>
                {t("btnCancel")}
              </button>
              <button
                className="btn-accent"
                disabled={!usbMount}
                onClick={async () => {
                  if (!usbMount) return;
                  const label = persistPreset === "ubuntu" ? "casper-rw" : "persistence";
                  const conf = persistPreset === "debian" ? "persistence.conf" : "";
                  setShowPersistModal(false);
                  setIsCreatingPersist(true);
                  setStatusMsg(`Creating ${persistSizeMb} MB persistence at ${usbMount}/${persistFileName}...`);
                  try {
                    const out = await invoke<string>("create_encrypted_persistence", {
                      usbRoot: usbMount,
                      outFilename: persistFileName,
                      sizeMb: persistSizeMb,
                      label,
                      fsType: "ext4",
                      passphrase: persistPassphrase.trim() || null,
                      isoRelPath: persistIsoPath.trim() || null,
                      persistenceConf: conf || null,
                    });
                    setTaskPct(100);
                    setStatusMsg(out);
                  } catch (e) {
                    setTaskPct(0);
                    setStatusMsg(`Error: ${e}`);
                  } finally {
                    setIsCreatingPersist(false);
                  }
                }}
              >
                Create Persistence
              </button>
            </div>
          </>
        ) : (
          <>
            <div className="info-banner">
              Grow (or shrink ext2/3/4 with negative MB) an existing <code>.dat</code> persistence file non-destructively via <strong>ExtendPersistentImg.sh</strong>.
            </div>
            <div style={{ display: "flex", gap: 6 }}>
              <input
                type="text"
                value={resizeDatPath}
                onChange={(e) => setResizeDatPath(e.target.value)}
                placeholder={usbMount ? `${usbMount}/persistence.dat` : "/path/to/persistence.dat"}
                style={{ flex: 1 }}
              />
              <button
                className="btn-secondary"
                onClick={async () => {
                  const res = await invoke<[string, number] | null>("pick_iso_file", {
                    mode: "dat",
                  }).catch(() => null);
                  if (res) setResizeDatPath(res[0]);
                }}
              >
                Browse
              </button>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr auto", gap: 8, alignItems: "center" }}>
              <div className="preset-row">
                {[-512, 512, 1024, 2048, 4096].map((mb) => (
                  <button
                    key={mb}
                    type="button"
                    className={`preset-pill ${resizeDeltaMb === mb ? "active" : ""}`}
                    onClick={() => setResizeDeltaMb(mb)}
                  >
                    {mb > 0 ? `+${mb} MB` : `${mb} MB`}
                  </button>
                ))}
              </div>
              <input
                type="number"
                step={256}
                value={resizeDeltaMb}
                onChange={(e) => setResizeDeltaMb(Number(e.target.value) || 0)}
                style={{ width: 96 }}
                title="Delta MB"
              />
            </div>
            <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
              <span className="mono">LUKS2 Passphrase (only if .dat is encrypted)</span>
              <input
                type="password"
                value={resizePassphrase}
                onChange={(e) => setResizePassphrase(e.target.value)}
                placeholder="Leave blank for unencrypted ext2/3/4/xfs .dat"
              />
            </div>
            <div className="modal-actions">
              <button className="btn-secondary" onClick={() => setShowPersistModal(false)}>
                {t("btnCancel")}
              </button>
              <button
                className="btn-accent"
                disabled={!resizeDatPath.trim() || resizeDeltaMb === 0}
                onClick={async () => {
                  const datPath = resizeDatPath.trim();
                  const deltaMb = resizeDeltaMb;
                  const pass = resizePassphrase;
                  setShowPersistModal(false);
                  setResizePassphrase("");
                  setIsCreatingPersist(true);
                  try {
                    const out = await invoke<string>("resize_persistence_cmd", {
                      datPath,
                      deltaMb,
                      passphrase: pass || null,
                    });
                    setTaskPct(100);
                    setStatusMsg(out);
                  } catch (e) {
                    setTaskPct(0);
                    setStatusMsg(`Resize error: ${e}`);
                  } finally {
                    setIsCreatingPersist(false);
                  }
                }}
              >
                Resize Persistence (.dat)
              </button>
            </div>
          </>
        )}
      </div>
    </div>
  );
}
