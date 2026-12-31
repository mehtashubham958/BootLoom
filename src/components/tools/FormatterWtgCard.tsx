import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DriveInfo, UefiMediaCheckReport } from "../../types";

export function FormatterWtgCard({
  selectedDrive,
  usbRoot,
  onTransferBusy,
  onStatus,
}: {
  selectedDrive: DriveInfo | null;
  usbRoot: string;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [fmtFs, setFmtFs] = useState<"fat32" | "exfat" | "ext4" | "ext3" | "ext2" | "ntfs" | "refs" | "udf">("exfat");
  const [fmtScheme, setFmtScheme] = useState<"gpt" | "mbr">("gpt");
  const [fmtLabel, setFmtLabel] = useState("BootLoom");
  const [confirmFormat, setConfirmFormat] = useState(false);
  const [isFormatting, setIsFormatting] = useState(false);
  const [efiMount, setEfiMount] = useState("");
  const [uefiReport, setUefiReport] = useState<UefiMediaCheckReport | null>(null);
  const [backupDest, setBackupDest] = useState("/tmp/bootloom-drive-backup.vhd");
  const [backupAsVhd, setBackupAsVhd] = useState(true);
  const [isBackingUp, setIsBackingUp] = useState(false);
  const [wtgSrc, setWtgSrc] = useState("");
  const [wtgIndex, setWtgIndex] = useState(1);
  const [wimEditions, setWimEditions] = useState<[number, string][]>([]);
  const [isInspectingWim, setIsInspectingWim] = useState(false);
  const [isDeployingWtg, setIsDeployingWtg] = useState(false);

  return (
    <div className="panel" style={{ maxWidth: "100%", display: "flex", flexDirection: "column", gap: 10 }}>
      <div>
        <h3 style={{ fontSize: 14 }}>{t("rufusFormatTitle")}</h3>
        <div className="mono">{t("rufusFormatDesc")}</div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "130px 100px 1fr auto", gap: 8, alignItems: "center" }}>
        <select value={fmtFs} onChange={(e) => setFmtFs(e.target.value as typeof fmtFs)} disabled={isFormatting}>
          <option value="exfat">exFAT</option>
          <option value="fat32">FAT32</option>
          <option value="ext4">ext4</option>
          <option value="ext3">ext3</option>
          <option value="ext2">ext2</option>
          <option value="ntfs">NTFS</option>
          <option value="refs">ReFS (Win)</option>
          <option value="udf">UDF</option>
        </select>
        <select value={fmtScheme} onChange={(e) => setFmtScheme(e.target.value as typeof fmtScheme)} disabled={isFormatting}>
          <option value="gpt">GPT</option>
          <option value="mbr">MBR</option>
        </select>
        <input
          type="text"
          value={fmtLabel}
          onChange={(e) => setFmtLabel(e.target.value)}
          placeholder="Volume Label (e.g. BootLoom)"
          disabled={isFormatting}
        />
        {!confirmFormat ? (
          <button
            className="btn-danger"
            disabled={isFormatting || !selectedDrive}
            onClick={() => setConfirmFormat(true)}
          >
            {t("btnFormatUsb")}
          </button>
        ) : (
          <div style={{ display: "flex", gap: 6 }}>
            <button
              className="btn-danger"
              disabled={isFormatting || !selectedDrive}
              onClick={async () => {
                if (!selectedDrive) return;
                setConfirmFormat(false);
                setIsFormatting(true);
                onTransferBusy(true, 0, true);
                try {
                  const out = await invoke<string>("format_usb_rufus", {
                    deviceId: selectedDrive.id,
                    fs: fmtFs,
                    scheme: fmtScheme,
                    label: fmtLabel,
                  });
                  onTransferBusy(false, 100);
                  onStatus(out);
                } catch (e) {
                  onTransferBusy(false, 0);
                  onStatus(`Format error: ${e}`);
                } finally {
                  setIsFormatting(false);
                }
              }}
            >
              Wipe &amp; Format {selectedDrive?.id}
            </button>
            <button className="btn-secondary" onClick={() => setConfirmFormat(false)}>
              {t("btnCancel")}
            </button>
          </div>
        )}
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr auto 1fr auto auto", gap: 8, alignItems: "center" }}>
        <input
          type="text"
          value={efiMount}
          onChange={(e) => setEfiMount(e.target.value)}
          placeholder="Optional ESP/VTOYEFI mount path"
        />
        <button
          className="btn-secondary"
          disabled={!usbRoot}
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Select a mounted USB drive first.");
              return;
            }
            const rep = await invoke<UefiMediaCheckReport>("validate_uefi_media_cmd", {
              usbRoot,
              efiMount: efiMount.trim() || null,
            });
            setUefiReport(rep);
            onStatus(rep.summary);
          }}
        >
          {t("btnValidateUefi")}
        </button>
        <input
          type="text"
          value={backupDest}
          onChange={(e) => setBackupDest(e.target.value)}
          placeholder="/tmp/bootloom-drive-backup.vhd"
        />
        <label className="check-row" style={{ whiteSpace: "nowrap", fontSize: 12 }}>
          <input
            type="checkbox"
            checked={backupAsVhd}
            onChange={(e) => {
              const v = e.target.checked;
              setBackupAsVhd(v);
              setBackupDest((prev) =>
                v ? prev.replace(/\.img$/i, ".vhd") : prev.replace(/\.vhd$/i, ".img")
              );
            }}
          />
          Fixed VHD
        </label>
        <button
          className="btn-accent"
          disabled={isBackingUp || !selectedDrive}
          onClick={async () => {
            if (!selectedDrive) return;
            setIsBackingUp(true);
            onTransferBusy(true, 2);
            try {
              const out = await invoke<string>("backup_drive_image_cmd", {
                sourcePath: selectedDrive.id,
                destImage: backupDest,
                asVhd: backupAsVhd,
              });
              onTransferBusy(false, 100);
              onStatus(out);
            } catch (e) {
              onTransferBusy(false, 0);
              onStatus(`Backup error: ${e}`);
            } finally {
              setIsBackingUp(false);
            }
          }}
        >
          {isBackingUp ? t("workingBtn") : t("btnBackupImage")}
        </button>
      </div>

      {uefiReport && (
        <div className={uefiReport.passed ? "info-banner" : "danger-banner"}>
          <strong>{uefiReport.summary}</strong> ({uefiReport.fstype})
          {uefiReport.efi_binaries.length > 0 && (
            <div className="mono" style={{ marginTop: 4 }}>
              EFI: {uefiReport.efi_binaries.join(" | ")}
            </div>
          )}
          {uefiReport.warnings.length > 0 && (
            <div className="mono" style={{ marginTop: 4 }}>
              {uefiReport.warnings.join(" • ")}
            </div>
          )}
        </div>
      )}

      <div
        style={{
          display: "grid",
          gridTemplateColumns: wimEditions.length > 0 ? "1fr auto auto 190px auto" : "1fr auto auto 95px auto",
          gap: 8,
          alignItems: "center",
          paddingTop: 4,
          borderTop: "1px solid var(--border)",
        }}
      >
        <input
          type="text"
          value={wtgSrc}
          onChange={(e) => {
            setWtgSrc(e.target.value);
            setWimEditions([]);
          }}
          placeholder="Windows To Go (Win Host): Windows .iso or install.wim path..."
        />
        <button
          className="btn-secondary"
          onClick={async () => {
            const res = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
            if (res) {
              setWtgSrc(res[0]);
              setWimEditions([]);
            }
          }}
        >
          Browse
        </button>
        <button
          className="btn-secondary"
          disabled={isInspectingWim || !wtgSrc.trim()}
          onClick={async () => {
            setIsInspectingWim(true);
            try {
              const eds = await invoke<[number, string][]>("list_wim_editions_cmd", {
                isoOrWim: wtgSrc.trim(),
              });
              setWimEditions(eds);
              if (eds.length > 0) setWtgIndex(eds[0][0]);
              onStatus(`Detected ${eds.length} Windows edition(s)`);
            } catch (e) {
              onStatus(`Inspect WIM: ${e}`);
            } finally {
              setIsInspectingWim(false);
            }
          }}
          title="List Windows editions in ISO/WIM (Windows DISM or wimlib)"
        >
          {isInspectingWim ? "..." : "Editions"}
        </button>
        {wimEditions.length > 0 ? (
          <select value={wtgIndex} onChange={(e) => setWtgIndex(Number(e.target.value))}>
            {wimEditions.map(([idx, name]) => (
              <option key={idx} value={idx}>
                [{idx}] {name}
              </option>
            ))}
          </select>
        ) : (
          <input
            type="number"
            min={1}
            value={wtgIndex}
            onChange={(e) => setWtgIndex(Number(e.target.value) || 1)}
            title="WIM Edition Index (default 1)"
          />
        )}
        <button
          className="btn-danger"
          disabled={isDeployingWtg || !selectedDrive || !wtgSrc.trim()}
          onClick={async () => {
            if (!selectedDrive) return;
            setIsDeployingWtg(true);
            onTransferBusy(true, 0, true);
            try {
              const out = await invoke<string>("deploy_wtg_cmd", {
                deviceId: selectedDrive.id,
                isoOrWim: wtgSrc.trim(),
                imageIndex: wtgIndex,
                label: fmtLabel || "WinToGo",
              });
              onTransferBusy(false, 100);
              onStatus(out);
            } catch (e) {
              onTransferBusy(false, 0);
              onStatus(`WinToGo error: ${e}`);
            } finally {
              setIsDeployingWtg(false);
            }
          }}
        >
          {isDeployingWtg ? t("workingBtn") : "Deploy WinToGo"}
        </button>
      </div>
    </div>
  );
}
