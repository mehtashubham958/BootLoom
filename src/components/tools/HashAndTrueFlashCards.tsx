import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { DriveInfo, FileHashes } from "../../types";

export function HashAndTrueFlashCards({
  selectedDrive,
  onTransferBusy,
  onStatus,
}: {
  selectedDrive: DriveInfo | null;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [hashPath, setHashPath] = useState("");
  const [expectedHash, setExpectedHash] = useState("");
  const [hashes, setHashes] = useState<FileHashes | null>(null);
  const [isHashing, setIsHashing] = useState(false);
  const [tfImage, setTfImage] = useState("");
  const [tfFullDisk, setTfFullDisk] = useState(false);
  const [isTrueFlashing, setIsTrueFlashing] = useState(false);

  return (
    <>
      {/* Card 5: Multi-Hash Calculator */}
      <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <h3 style={{ fontSize: 14 }}>{t("hashTitle")}</h3>
        <div style={{ display: "flex", gap: 6 }}>
          <input
            type="text"
            value={hashPath}
            onChange={(e) => setHashPath(e.target.value)}
            placeholder="Pick ISO / IMG to compute hashes..."
            style={{ flex: 1, minWidth: 0 }}
          />
          <button
            className="btn-secondary"
            onClick={async () => {
              const res = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
              if (res) setHashPath(res[0]);
            }}
          >
            Browse
          </button>
          <button
            className="btn-accent"
            disabled={isHashing || !hashPath.trim()}
            onClick={async () => {
              setIsHashing(true);
              onTransferBusy(true, 2);
              try {
                const res = await invoke<FileHashes>("compute_hashes_cmd", { filePath: hashPath });
                setHashes(res);
                onTransferBusy(false, 100);
                onStatus(`Computed MD5, SHA-1, SHA-256 & SHA-512 (${(res.size_bytes / 1e6).toFixed(1)} MB)`);
              } catch (e) {
                onTransferBusy(false, 0);
                onStatus(`Hash error: ${e}`);
              } finally {
                setIsHashing(false);
              }
            }}
          >
            {isHashing ? t("workingBtn") : t("btnComputeHash")}
          </button>
        </div>
        <input
          type="text"
          value={expectedHash}
          onChange={(e) => setExpectedHash(e.target.value)}
          placeholder="Paste expected MD5 / SHA-1 / SHA-256 / SHA-512 to compare..."
          style={{ width: "100%", minWidth: 0 }}
        />
        {hashes ? (
          <>
            <pre
              className="mono"
              style={{
                background: "var(--bg)",
                padding: 8,
                borderRadius: 6,
                height: 92,
                overflow: "auto",
                userSelect: "text",
                margin: 0,
              }}
            >
              {`MD5   : ${hashes.md5}\nSHA1  : ${hashes.sha1}\nSHA256: ${hashes.sha256}\nSHA512: ${hashes.sha512}`}
            </pre>
            {expectedHash.trim() && (() => {
              const target = expectedHash.trim().toLowerCase();
              const matched =
                target === hashes.md5.toLowerCase()
                  ? "MD5"
                  : target === hashes.sha1.toLowerCase()
                    ? "SHA-1"
                    : target === hashes.sha256.toLowerCase()
                      ? "SHA-256"
                      : target === hashes.sha512.toLowerCase()
                        ? "SHA-512"
                        : null;
              return (
                <div
                  style={{
                    fontSize: 12,
                    fontWeight: 600,
                    padding: "6px 10px",
                    borderRadius: 6,
                    background: matched ? "rgba(16, 185, 129, 0.14)" : "rgba(239, 68, 68, 0.14)",
                    color: matched ? "#10b981" : "#ef4444",
                    border: `1px solid ${matched ? "rgba(16, 185, 129, 0.35)" : "rgba(239, 68, 68, 0.35)"}`,
                  }}
                >
                  {matched ? `MATCH — Verified against ${matched}` : "MISMATCH — Hash does not match MD5, SHA-1, SHA-256, or SHA-512"}
                </div>
              );
            })()}
          </>
        ) : (
          <div className="mono">Computes MD5, SHA-1, SHA-256 &amp; SHA-512 in a single 4 MB pass.</div>
        )}
      </div>

      {/* Card 6: True Flash Scratch Partition / Raw Image Mode */}
      <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
        <h3 style={{ fontSize: 14 }}>{t("trueFlashTitle")}</h3>
        <div className="mono">
          Writes raw `.iso`/`.img` into a tail GPT scratch partition (`BootLoomTrueFlash`) or raw USB disk.
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <input
            type="text"
            value={tfImage}
            onChange={(e) => setTfImage(e.target.value)}
            placeholder="Pick raw ISO / IMG (e.g. Fedora Atomic / BSD)..."
            style={{ flex: 1, minWidth: 0 }}
          />
          <button
            className="btn-secondary"
            onClick={async () => {
              const res = await invoke<[string, number] | null>("pick_iso_file").catch(() => null);
              if (res) setTfImage(res[0]);
            }}
          >
            Browse
          </button>
        </div>
        <label className="check-row" style={{ fontSize: 12 }}>
          <input
            type="checkbox"
            checked={tfFullDisk}
            onChange={(e) => setTfFullDisk(e.target.checked)}
          />
          Raw Full-Disk Write (WIPES selected USB if no tail free space exists)
        </label>
        <div style={{ display: "flex", gap: 6 }}>
          <button
            className="btn-danger"
            style={{ flex: 1, minWidth: 0 }}
            disabled={isTrueFlashing || !selectedDrive || !tfImage.trim()}
            onClick={async () => {
              if (!selectedDrive) return;
              setIsTrueFlashing(true);
              onTransferBusy(true, 0, true);
              try {
                const msg = await invoke<string>("run_true_flash", {
                  deviceId: selectedDrive.id,
                  imagePath: tfImage,
                  rawFullDisk: tfFullDisk,
                });
                onTransferBusy(false, 100);
                onStatus(msg);
              } catch (e) {
                onTransferBusy(false, 0);
                onStatus(`True Flash error: ${e}`);
              } finally {
                setIsTrueFlashing(false);
              }
            }}
          >
            {isTrueFlashing ? t("workingBtn") : t("btnTrueFlashWrite")}
          </button>
          <button
            className="btn-secondary"
            disabled={!selectedDrive}
            onClick={async () => {
              if (!selectedDrive) return;
              try {
                const msg = await invoke<string>("reclaim_true_flash_cmd", {
                  deviceId: selectedDrive.id,
                });
                onStatus(msg);
              } catch (e) {
                onStatus(`Reclaim error: ${e}`);
              }
            }}
          >
            {t("btnReclaimScratch")}
          </button>
        </div>
      </div>
    </>
  );
}
