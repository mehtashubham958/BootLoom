import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { FlashVerifyReport } from "../../types";

export function VerifyFlashCard({
  usbRoot,
  onTransferBusy,
  onStatus,
}: {
  usbRoot: string;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  onStatus: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [verifyMb, setVerifyMb] = useState(512);
  const [isVerifying, setIsVerifying] = useState(false);
  const [verifyReport, setVerifyReport] = useState<FlashVerifyReport | null>(null);

  return (
    <div className="panel" style={{ maxWidth: "100%", display: "flex", flexDirection: "column", gap: 10 }}>
      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 12, flexWrap: "wrap" }}>
        <div>
          <h3 style={{ fontSize: 14 }}>{t("verifyTitle")}</h3>
          <div className="mono">{t("verifyDesc")}</div>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <select
            value={verifyMb}
            onChange={(e) => setVerifyMb(Number(e.target.value))}
            disabled={isVerifying}
            style={{ width: 175 }}
          >
            <option value={256}>256 MB (Fast Check)</option>
            <option value={512}>512 MB (Standard)</option>
            <option value={2048}>2 GB (Deep Test)</option>
            <option value={4096}>4 GB (Extended)</option>
          </select>
          <button
            className="btn-accent"
            disabled={isVerifying || !usbRoot}
            onClick={async () => {
              if (!usbRoot) {
                onStatus("Mount or select a USB drive before running verification.");
                return;
              }
              setIsVerifying(true);
              setVerifyReport(null);
              onTransferBusy(true, 2);
              try {
                const rep = await invoke<FlashVerifyReport>("verify_usb_drive", {
                  usbRoot,
                  sizeMb: verifyMb,
                });
                setVerifyReport(rep);
                onTransferBusy(false, 100);
                onStatus(rep.summary);
              } catch (e) {
                onTransferBusy(false, 0);
                onStatus(`Verify error: ${e}`);
              } finally {
                setIsVerifying(false);
              }
            }}
          >
            {isVerifying ? t("btnVerifying") : t("btnRunVerify")}
          </button>
        </div>
      </div>
      {verifyReport && (
        <div className={verifyReport.passed ? "info-banner" : "danger-banner"}>
          <strong>{verifyReport.passed ? "GENUINE FLASH PASSED:" : "COUNTERFEIT / CORRUPT FLASH:"}</strong>{" "}
          {verifyReport.summary}
        </div>
      )}
    </div>
  );
}
