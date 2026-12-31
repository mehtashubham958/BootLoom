import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DriveInfo, IsoEntry } from "../../types";
import { IconDisc, IconGlobe, IconWarn } from "../Icons";

export function LocalIsoPromptModal({
  localIsoPrompt,
  selectedDrive,
  isBusy,
  onClose,
  onCopyIso,
}: {
  localIsoPrompt: IsoEntry;
  selectedDrive: DriveInfo | null;
  isBusy: boolean;
  onClose: () => void;
  onCopyIso: (iso: IsoEntry) => void;
}) {
  const { t } = useI18n();
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" style={{ maxWidth: 440 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          <IconDisc />
          <span>{t("modalLocalIsoTitle")}</span>
        </div>
        <div className="drive-summary">
          <strong>{localIsoPrompt.name}</strong>
          <span className="mono">
            Target USB: {selectedDrive?.model} ({selectedDrive?.mountpoints[0]})
          </span>
        </div>
        <div className="modal-actions">
          <button className="btn-secondary" onClick={onClose}>
            Load Only (QEMU)
          </button>
          <button
            className="btn-accent"
            disabled={isBusy}
            onClick={() => {
              onClose();
              onCopyIso(localIsoPrompt);
            }}
          >
            Copy ISO to USB
          </button>
        </div>
      </div>
    </div>
  );
}

export function NetbootLogsModal({
  netbootPort,
  netbootTftpPort,
  netbootLogs,
  setNetbootLogs,
  onClose,
}: {
  netbootPort: number;
  netbootTftpPort: number;
  netbootLogs: string[];
  setNetbootLogs: (v: string[]) => void;
  onClose: () => void;
}) {
  const { t } = useI18n();
  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" style={{ maxWidth: 620 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          <IconGlobe />
          <span>LAN Netboot HTTP &amp; TFTP Live Client Logs</span>
        </div>
        <div className="mono">
          Endpoint: http://0.0.0.0:{netbootPort}/boot.ipxe
          {netbootTftpPort > 0 ? ` • TFTP UDP :${netbootTftpPort}` : ""}
        </div>
        <pre
          className="mono"
          style={{
            background: "var(--bg)",
            border: "1px solid var(--border)",
            borderRadius: 6,
            padding: 10,
            height: 260,
            overflowY: "auto",
            whiteSpace: "pre-wrap",
          }}
        >
          {netbootLogs.length === 0
            ? "No client requests yet. Start server and PXE/iPXE boot a LAN machine."
            : netbootLogs.join("\n")}
        </pre>
        <div className="modal-actions">
          <button className="btn-secondary" onClick={() => setNetbootLogs([])}>
            Clear Logs
          </button>
          <button className="btn-accent" onClick={onClose}>
            {t("btnClose")}
          </button>
        </div>
      </div>
    </div>
  );
}

export function InstallBootLoomModal({
  selectedDrive,
  nonDestructiveInstall,
  setNonDestructiveInstall,
  setShowInstallModal,
  setIsBusy,
  setStatusMsg,
  setTaskPct,
  refreshDrives,
}: {
  selectedDrive: DriveInfo;
  nonDestructiveInstall: boolean;
  setNonDestructiveInstall: (v: boolean) => void;
  setShowInstallModal: (v: boolean) => void;
  setIsBusy: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
  refreshDrives: () => void;
}) {
  const { t } = useI18n();
  const [useGpt, setUseGpt] = useState(true);
  const [secureBoot, setSecureBoot] = useState(true);

  return (
    <div className="modal-backdrop" onClick={() => setShowInstallModal(false)}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          {!nonDestructiveInstall && <IconWarn />}
          <span>{nonDestructiveInstall ? t("modalUpgradeTitle") : t("modalInstallTitle")}</span>
        </div>

        <div className="drive-summary">
          <strong>{selectedDrive.model}</strong>
          <span className="mono">
            Device: {selectedDrive.id} • Size: {(selectedDrive.size_bytes / 1e9).toFixed(1)} GB
          </span>
          <span className="mono">
            Mounted:{" "}
            {selectedDrive.mountpoints.length > 0
              ? selectedDrive.mountpoints.join(", ")
              : "Not mounted"}
          </span>
        </div>

        {nonDestructiveInstall ? (
          <div className="info-banner">
            <strong>Non-Destructive Upgrade:</strong> BootLoom will update its EFI/BIOS boot files
            on <strong>{selectedDrive.id}</strong> while keeping your existing partitions, ISOs, and
            data intact.
          </div>
        ) : (
          <div className="danger-banner">
            <strong>WARNING — DATA WILL BE DESTROYED:</strong> Installing BootLoom will repartition
            and <strong>format {selectedDrive.id}</strong> (exFAT data partition + EFI boot
            partition). <strong>All existing files and partitions on this drive will be permanently
            erased!</strong>
          </div>
        )}

        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <label className="check-row">
            <input
              type="checkbox"
              checked={nonDestructiveInstall}
              onChange={(e) => setNonDestructiveInstall(e.target.checked)}
            />
            Non-destructive upgrade (preserve existing ISOs &amp; data)
          </label>
          {!nonDestructiveInstall && (
            <>
              <label className="check-row">
                <input
                  type="checkbox"
                  checked={useGpt}
                  onChange={(e) => setUseGpt(e.target.checked)}
                />
                Use GPT partition table (recommended for UEFI &amp; &gt;2TB drives)
              </label>
              <label className="check-row">
                <input
                  type="checkbox"
                  checked={secureBoot}
                  onChange={(e) => setSecureBoot(e.target.checked)}
                />
                Enable UEFI Secure Boot support
              </label>
            </>
          )}
        </div>

        <div className="modal-actions">
          <button className="btn-secondary" onClick={() => setShowInstallModal(false)}>
            {t("btnCancel")}
          </button>
          <button
            className={nonDestructiveInstall ? "btn-accent" : "btn-danger"}
            onClick={async () => {
              const target = selectedDrive;
              const upgrade = nonDestructiveInstall;
              setShowInstallModal(false);
              setIsBusy(true);
              setStatusMsg(
                upgrade
                  ? `Upgrading BootLoom on ${target.id}...`
                  : `Formatting & installing BootLoom on ${target.id}...`
              );
              try {
                const msg = await invoke<string>("install_bootloom", {
                  deviceId: target.id,
                  nonDestructive: upgrade,
                  useGpt,
                  secureBoot,
                });
                setTaskPct(100);
                setStatusMsg(msg);
                refreshDrives();
              } catch (e) {
                setTaskPct(0);
                setStatusMsg(`Error: ${e}`);
              } finally {
                setIsBusy(false);
              }
            }}
          >
            {nonDestructiveInstall ? "Upgrade BootLoom" : "Format Drive & Install"}
          </button>
        </div>
      </div>
    </div>
  );
}
