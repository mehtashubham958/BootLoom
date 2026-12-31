import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../i18n";
import type { DriveInfo, IsoEntry, IsoUpdateCandidate } from "../types";

interface Props {
  catalog: IsoEntry[];
  onUpdateCatalog: (next: IsoEntry[]) => void;
  selectedIso: IsoEntry | null;
  selectedDrive: DriveInfo | null;
  outdatedIsos: IsoUpdateCandidate[];
  setOutdatedIsos: React.Dispatch<React.SetStateAction<IsoUpdateCandidate[]>>;
  isBusy: boolean;
  onDownloadAndCopy: (entry: IsoEntry) => void;
  onTransferBusy: (active: boolean, pct?: number, indeterminate?: boolean) => void;
  setStatusMsg: (msg: string) => void;
}

export function CatalogTab({
  catalog,
  onUpdateCatalog,
  selectedIso,
  selectedDrive,
  outdatedIsos,
  setOutdatedIsos,
  isBusy,
  onDownloadAndCopy,
  onTransferBusy,
  setStatusMsg,
}: Props) {
  const { t } = useI18n();
  const [isoCatTab, setIsoCatTab] = useState<"linux" | "windows" | "rescue" | "bsd">("linux");
  const [isoSearch, setIsoSearch] = useState("");
  const [feedUrl, setFeedUrl] = useState(() => {
    try {
      return localStorage.getItem("bootloom_catalog_feed_url") || "";
    } catch {
      return "";
    }
  });
  const [showFeedBar, setShowFeedBar] = useState(false);

  return (
    <div className="tab-container">
      <div className="tab-toolbar">
        <div className="segmented-nav">
          <button className={isoCatTab === "linux" ? "active" : ""} onClick={() => setIsoCatTab("linux")}>
            {t("catLinux")} ({catalog.filter((c) => c.category === "linux").length})
          </button>
          <button className={isoCatTab === "windows" ? "active" : ""} onClick={() => setIsoCatTab("windows")}>
            {t("catWindows")} ({catalog.filter((c) => c.category === "windows").length})
          </button>
          <button className={isoCatTab === "rescue" ? "active" : ""} onClick={() => setIsoCatTab("rescue")}>
            {t("catRescue")} ({catalog.filter((c) => c.category === "rescue").length})
          </button>
          <button className={isoCatTab === "bsd" ? "active" : ""} onClick={() => setIsoCatTab("bsd")}>
            {t("catBsd")} ({catalog.filter((c) => c.category === "bsd").length})
          </button>
        </div>
        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <input
            type="text"
            value={isoSearch}
            onChange={(e) => setIsoSearch(e.target.value)}
            placeholder={t("searchIsos")}
            style={{ width: 200 }}
          />
          <button
            className="btn-secondary"
            onClick={async () => {
              const usbRoot = selectedDrive?.mountpoints[0];
              if (!usbRoot) {
                setStatusMsg("Select a mounted USB drive to check for ISO updates.");
                return;
              }
              const updates = await invoke<IsoUpdateCandidate[]>("check_outdated_iso_pairs", { usbRoot }).catch(
                () => []
              );
              setOutdatedIsos(updates);
              setStatusMsg(
                updates.length > 0
                  ? `Found ${updates.length} newer ISO release(s) for files on USB`
                  : "All tracked USB ISOs are up to date"
              );
            }}
          >
            {t("checkUsbUpdates")}
          </button>
          <button
            className="btn-secondary"
            onClick={() => setShowFeedBar((v) => !v)}
            title="Sync catalog from a remote HTTPS JSON feed"
          >
            Feed
          </button>
        </div>
      </div>

      {showFeedBar && (
        <div className="panel" style={{ maxWidth: "100%", padding: 12, display: "flex", gap: 8, alignItems: "center" }}>
          <input
            type="text"
            value={feedUrl}
            onChange={(e) => setFeedUrl(e.target.value)}
            placeholder="https://.../bootloom-catalog.json"
            style={{ flex: 1 }}
          />
          <button
            className="btn-accent"
            disabled={!feedUrl.trim().startsWith("https://")}
            onClick={async () => {
              try {
                const trimmed = feedUrl.trim();
                const merged = await invoke<IsoEntry[]>("refresh_catalog_cmd", {
                  feedUrl: trimmed,
                });
                try {
                  localStorage.setItem("bootloom_catalog_feed_url", trimmed);
                } catch {
                  // ignore storage errors
                }
                onUpdateCatalog(merged);
                setShowFeedBar(false);
                setStatusMsg(`Updated catalog from remote feed (${merged.length} entries)`);
              } catch (e) {
                setStatusMsg(`Feed error: ${e}`);
              }
            }}
          >
            Sync Feed
          </button>
        </div>
      )}

      {outdatedIsos.length > 0 && (
        <div className="info-banner" style={{ display: "flex", flexDirection: "column", gap: 8 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
            <strong>{outdatedIsos.length} ISO Update(s) Available on USB:</strong>
            <div style={{ display: "flex", gap: 6 }}>
              {outdatedIsos.length > 1 && (
                <button
                  className="btn-accent"
                  disabled={isBusy}
                  onClick={async () => {
                    const usbRoot = selectedDrive?.mountpoints[0];
                    if (!usbRoot) return;
                    onTransferBusy(true, 1);
                    try {
                      for (const cand of outdatedIsos) {
                        onTransferBusy(true, 1);
                        const msg = await invoke<string>("update_usb_iso", {
                          usbRoot,
                          oldFilename: cand.local_filename,
                          entry: cand.latest,
                        });
                        setStatusMsg(msg);
                      }
                      onTransferBusy(false, 100);
                      setOutdatedIsos([]);
                    } catch (e) {
                      onTransferBusy(false, 0);
                      setStatusMsg(`Update error: ${e}`);
                    }
                  }}
                >
                  Update All ({outdatedIsos.length})
                </button>
              )}
              <button className="btn-secondary" onClick={() => setOutdatedIsos([])}>
                Dismiss
              </button>
            </div>
          </div>
          {outdatedIsos.map((cand) => (
            <div
              key={cand.latest.id}
              style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}
            >
              <span className="mono" style={{ color: "inherit" }}>
                {cand.local_filename} → <strong>{cand.latest.name} {cand.latest.version}</strong> (
                {cand.latest.filename})
              </span>
              <button
                className="btn-accent"
                disabled={isBusy}
                onClick={async () => {
                  const usbRoot = selectedDrive?.mountpoints[0];
                  if (!usbRoot) return;
                  onTransferBusy(true, 1);
                  try {
                    const msg = await invoke<string>("update_usb_iso", {
                      usbRoot,
                      oldFilename: cand.local_filename,
                      entry: cand.latest,
                    });
                    onTransferBusy(false, 100);
                    setOutdatedIsos((prev) => prev.filter((x) => x.latest.id !== cand.latest.id));
                    setStatusMsg(msg);
                  } catch (e) {
                    onTransferBusy(false, 0);
                    setStatusMsg(`Update error: ${e}`);
                  }
                }}
              >
                1-Click Update
              </button>
            </div>
          ))}
        </div>
      )}

      {isoCatTab === "windows" && (
        <div className="info-banner" style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 10 }}>
          <span>{t("winRetailBanner")}</span>
          <div style={{ display: "flex", gap: 6 }}>
            <button
              className="btn-secondary"
              onClick={() => invoke("open_external_url", { url: "https://www.microsoft.com/software-download/windows11" })}
            >
              Microsoft Win 11 Retail
            </button>
            <button
              className="btn-secondary"
              onClick={() => invoke("open_external_url", { url: "https://www.microsoft.com/software-download/windows10" })}
            >
              Microsoft Win 10 Retail
            </button>
          </div>
        </div>
      )}

      <div className="panel" style={{ maxHeight: "62vh", overflowY: "auto", maxWidth: "100%" }}>
        {catalog
          .filter((c) => {
            if (c.category !== isoCatTab) return false;
            const q = isoSearch.trim().toLowerCase();
            if (!q) return true;
            return (
              c.name.toLowerCase().includes(q) ||
              c.version.toLowerCase().includes(q) ||
              c.description.toLowerCase().includes(q) ||
              c.filename.toLowerCase().includes(q)
            );
          })
          .map((entry) => (
            <div key={entry.id} className="list-row">
              <div>
                <strong>{entry.name}</strong>{" "}
                <span className="mono">{entry.version} • ~{entry.size_hint_gb} GB</span>
                <div className="mono" style={{ marginTop: 2 }}>{entry.description}</div>
                <div className="mono" style={{ marginTop: 2, opacity: 0.72, fontSize: 10 }}>
                  {entry.filename}
                </div>
              </div>
              <button
                className="btn-accent"
                disabled={isBusy}
                onClick={() => onDownloadAndCopy(entry)}
              >
                {isBusy && selectedIso?.id === entry.id ? t("copyingBtn") : t("downloadAndCopy")}
              </button>
            </div>
          ))}
      </div>
    </div>
  );
}
