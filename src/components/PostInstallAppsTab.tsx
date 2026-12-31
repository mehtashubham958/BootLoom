import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../i18n";
import type {
  AppCatalogEntry,
  DriveInfo,
  LivePackageResult,
  SelectedLivePkg,
} from "../types";

type AppCatFilter = "all" | AppCatalogEntry["category"];
type SearchSource = "winget" | "pacman" | "aur" | "apt" | "dnf" | "flatpak";
type LinuxPmType = "auto" | "pacman" | "apt" | "dnf" | "flatpak";

const CATEGORY_LABELS: { id: AppCatFilter; label: string }[] = [
  { id: "all", label: "All" },
  { id: "devtools", label: "Dev Tools" },
  { id: "browsers", label: "Browsers" },
  { id: "utilities", label: "Utilities" },
  { id: "security", label: "Security & Net" },
  { id: "media", label: "Media & Docs" },
  { id: "runtimes", label: "Runtimes & CLI" },
];

interface Props {
  appCatalog: AppCatalogEntry[];
  selectedAppIds: string[];
  setSelectedAppIds: React.Dispatch<React.SetStateAction<string[]>>;
  selectedLivePkgs: SelectedLivePkg[];
  setSelectedLivePkgs: React.Dispatch<React.SetStateAction<SelectedLivePkg[]>>;
  linuxPm: LinuxPmType;
  setLinuxPm: React.Dispatch<React.SetStateAction<LinuxPmType>>;
  selectedDrive: DriveInfo | null;
  onStatus: (msg: string) => void;
}

export function PostInstallAppsTab({
  appCatalog,
  selectedAppIds,
  setSelectedAppIds,
  selectedLivePkgs,
  setSelectedLivePkgs,
  linuxPm,
  setLinuxPm,
  selectedDrive,
  onStatus,
}: Props) {
  const { t } = useI18n();
  const [browseMode, setBrowseMode] = useState<"curated" | "live">("curated");
  const [catFilter, setCatFilter] = useState<AppCatFilter>("all");
  const [search, setSearch] = useState("");

  // Live online repo search state
  const [liveSource, setLiveSource] = useState<SearchSource>("winget");
  const [liveQuery, setLiveQuery] = useState("");
  const [liveResults, setLiveResults] = useState<LivePackageResult[]>([]);
  const [isSearchingLive, setIsSearchingLive] = useState(false);
  const searchSeqRef = useRef(0);

  const [extraCmds, setExtraCmds] = useState("");
  const [previewMode, setPreviewMode] = useState<"ps1" | "sh">("ps1");
  const [ps1Preview, setPs1Preview] = useState("");
  const [shPreview, setShPreview] = useState("");

  useEffect(() => {
    invoke<[string, string]>("generate_post_install_scripts", {
      appIds: selectedAppIds,
      livePkgs: selectedLivePkgs,
      linuxPm,
      extraCmds,
    })
      .then(([ps1, sh]) => {
        setPs1Preview(ps1);
        setShPreview(sh);
      })
      .catch(() => {});
  }, [selectedAppIds, selectedLivePkgs, linuxPm, extraCmds]);

  const filtered = appCatalog.filter((app) => {
    if (catFilter !== "all" && app.category !== catFilter) return false;
    const q = search.trim().toLowerCase();
    if (!q) return true;
    return (
      app.name.toLowerCase().includes(q) ||
      app.description.toLowerCase().includes(q) ||
      (app.winget_id || "").toLowerCase().includes(q) ||
      (app.linux_apt || "").toLowerCase().includes(q) ||
      (app.linux_pacman || "").toLowerCase().includes(q)
    );
  });

  function toggleApp(id: string) {
    setSelectedAppIds((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id]
    );
  }

  function isLiveAdded(pkg: LivePackageResult) {
    return selectedLivePkgs.some((p) => p.id === pkg.id && p.source === pkg.source);
  }

  function toggleLivePkg(pkg: LivePackageResult) {
    setSelectedLivePkgs((prev) =>
      prev.some((p) => p.id === pkg.id && p.source === pkg.source)
        ? prev.filter((p) => !(p.id === pkg.id && p.source === pkg.source))
        : [...prev, { id: pkg.id, source: pkg.source }]
    );
  }

  async function runLiveSearch(queryText: string, source: SearchSource) {
    const seq = ++searchSeqRef.current;
    setIsSearchingLive(true);
    try {
      const res = await invoke<LivePackageResult[]>("search_packages", {
        query: queryText,
        manager: source,
      });
      if (seq !== searchSeqRef.current) return;
      setLiveResults(res);
      onStatus(`Found ${res.length} live ${source} package(s) for "${queryText}"`);
    } catch (e) {
      if (seq !== searchSeqRef.current) return;
      onStatus(`Package search error: ${e}`);
    } finally {
      if (seq === searchSeqRef.current) setIsSearchingLive(false);
    }
  }

  useEffect(() => {
    if (browseMode !== "live") return;
    const q = liveQuery.trim();
    if (q.length < 2) {
      searchSeqRef.current++;
      setLiveResults([]);
      setIsSearchingLive(false);
      return;
    }
    const timer = setTimeout(() => {
      runLiveSearch(q, liveSource);
    }, 320);
    return () => clearTimeout(timer);
  }, [browseMode, liveQuery, liveSource]);

  const totalSelected = selectedAppIds.length + selectedLivePkgs.length;

  return (
    <div className="tab-container">
      <div className="tab-toolbar">
        <div className="segmented-nav">
          <button
            className={browseMode === "curated" ? "active" : ""}
            onClick={() => setBrowseMode("curated")}
          >
            {t("appsCurated")} ({appCatalog.length})
          </button>
          <button
            className={browseMode === "live" ? "active" : ""}
            onClick={() => setBrowseMode("live")}
          >
            {t("appsLiveSearch")}
          </button>
        </div>

        <div style={{ display: "flex", gap: 8, alignItems: "center" }}>
          <button
            className="btn-secondary"
            onClick={() =>
              setSelectedAppIds(appCatalog.filter((a) => a.popular).map((a) => a.id))
            }
          >
            {t("btnPopular")}
          </button>
          <button
            className="btn-secondary"
            onClick={() => {
              setSelectedAppIds([]);
              setSelectedLivePkgs([]);
            }}
          >
            {t("btnClear")} ({totalSelected})
          </button>
        </div>
      </div>

      {browseMode === "curated" ? (
        <div className="tab-toolbar" style={{ marginTop: -4 }}>
          <div className="segmented-nav" style={{ flexWrap: "wrap" }}>
            {CATEGORY_LABELS.map((c) => {
              const count =
                c.id === "all"
                  ? appCatalog.length
                  : appCatalog.filter((a) => a.category === c.id).length;
              return (
                <button
                  key={c.id}
                  className={catFilter === c.id ? "active" : ""}
                  onClick={() => setCatFilter(c.id)}
                >
                  {c.label} ({count})
                </button>
              );
            })}
          </div>
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder={t("appsFilterPlaceholder")}
            style={{ width: 195 }}
          />
        </div>
      ) : (
        <div className="tab-toolbar" style={{ marginTop: -4 }}>
          <select
            value={liveSource}
            onChange={(e) => setLiveSource(e.target.value as SearchSource)}
            style={{ width: 220 }}
          >
            <option value="winget">Windows — winget (winget.run)</option>
            <option value="pacman">Linux — Arch / CachyOS (pacman)</option>
            <option value="aur">Linux — AUR (paru / yay)</option>
            <option value="apt">Linux — Ubuntu / Debian (apt)</option>
            <option value="dnf">Linux — Fedora / RHEL (dnf)</option>
            <option value="flatpak">Linux — Universal (Flatpak / Flathub)</option>
          </select>
          <input
            type="text"
            value={liveQuery}
            onChange={(e) => setLiveQuery(e.target.value)}
            placeholder={`Type to search live ${liveSource} packages (min 2 chars)...`}
            style={{ flex: 1 }}
          />
          {isSearchingLive && (
            <span className="mono" style={{ minWidth: 85 }}>Searching...</span>
          )}
          {liveQuery && (
            <button
              className="btn-secondary"
              onClick={() => setLiveQuery("")}
            >
              Clear
            </button>
          )}
        </div>
      )}

      <div className="split-catalog">
        <div className="panel" style={{ maxHeight: "56vh", overflowY: "auto" }}>
          {browseMode === "curated" ? (
            <>
              {filtered.map((app) => {
                const checked = selectedAppIds.includes(app.id);
                return (
                  <label key={app.id} className={`list-row app-row ${checked ? "selected" : ""}`}>
                    <div style={{ display: "flex", alignItems: "flex-start", gap: 12 }}>
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() => toggleApp(app.id)}
                        style={{ marginTop: 3, accentColor: "var(--green)", width: 15, height: 15 }}
                      />
                      <div>
                        <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                          <strong>{app.name}</strong>
                          <span className="tag-chip">{app.category}</span>
                          {app.popular && <span className="tag-chip tag-green">Popular</span>}
                        </div>
                        <div className="mono" style={{ marginTop: 3 }}>
                          {app.description}
                        </div>
                        <div className="mono" style={{ marginTop: 3, opacity: 0.75, fontSize: 10 }}>
                          {app.winget_id ? `winget: ${app.winget_id}` : "Windows: N/A"} •{" "}
                          {app.linux_pacman || app.linux_apt
                            ? `linux: ${app.linux_pacman || app.linux_apt}`
                            : "Linux: N/A"}
                        </div>
                      </div>
                    </div>
                  </label>
                );
              })}
              {filtered.length === 0 && (
                <div className="mono" style={{ padding: 16 }}>
                  No matching curated apps — switch to Live Package Search to query online repos.
                </div>
              )}
            </>
          ) : (
            <>
              {liveResults.map((pkg) => {
                const added = isLiveAdded(pkg);
                return (
                  <div
                    key={`${pkg.source}:${pkg.id}`}
                    className={`list-row app-row ${added ? "selected" : ""}`}
                    onClick={() => toggleLivePkg(pkg)}
                  >
                    <div>
                      <div style={{ display: "flex", alignItems: "center", gap: 8, flexWrap: "wrap" }}>
                        <strong>{pkg.name}</strong>
                        <span className="tag-chip">{pkg.source}</span>
                        <span className="mono">{pkg.version}</span>
                      </div>
                      <div className="mono" style={{ marginTop: 2 }}>
                        {pkg.description || "Package from live repository"}
                      </div>
                      <div className="mono" style={{ marginTop: 2, opacity: 0.75, fontSize: 10 }}>
                        ID: {pkg.id}
                      </div>
                    </div>
                    <button
                      className={added ? "btn-secondary" : "btn-primary"}
                      onClick={(e) => {
                        e.stopPropagation();
                        toggleLivePkg(pkg);
                      }}
                    >
                      {added ? "Added ✓" : "+ Add"}
                    </button>
                  </div>
                );
              })}
              {liveResults.length === 0 && (
                <div className="mono" style={{ padding: 16 }}>
                  Select Windows (`winget`) or your Linux distro (`pacman`, `aur`, `apt`, `dnf`, `flatpak`) above and search any app live.
                </div>
              )}
            </>
          )}
        </div>

        <div className="panel" style={{ display: "flex", flexDirection: "column", gap: 9 }}>
          <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center", gap: 8 }}>
            <strong style={{ fontSize: 13 }}>
              Generated Scripts ({totalSelected} selected)
            </strong>
            <div className="seg-toggle" style={{ width: 150 }}>
              <button
                type="button"
                className={previewMode === "ps1" ? "active" : ""}
                onClick={() => setPreviewMode("ps1")}
              >
                Windows .ps1
              </button>
              <button
                type="button"
                className={previewMode === "sh" ? "active" : ""}
                onClick={() => setPreviewMode("sh")}
              >
                Linux .sh
              </button>
            </div>
          </div>

          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Linux Target Package Manager</span>
            <select
              value={linuxPm}
              onChange={(e) => setLinuxPm(e.target.value as LinuxPmType)}
            >
              <option value="auto">Auto-detect distro (pacman / apt / dnf)</option>
              <option value="pacman">Arch / CachyOS (pacman + paru/yay)</option>
              <option value="apt">Ubuntu / Debian (apt-get)</option>
              <option value="dnf">Fedora / RHEL (dnf)</option>
              <option value="flatpak">Universal (flatpak install flathub)</option>
            </select>
          </div>

          {selectedLivePkgs.length > 0 && (
            <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }}>
              {selectedLivePkgs.map((p) => (
                <button
                  key={`${p.source}:${p.id}`}
                  className="tag-chip tag-green"
                  style={{ cursor: "pointer" }}
                  title="Click to remove"
                  onClick={() =>
                    setSelectedLivePkgs((prev) =>
                      prev.filter((x) => !(x.id === p.id && x.source === p.source))
                    )
                  }
                >
                  {p.source}:{p.id} ×
                </button>
              ))}
            </div>
          )}

          <input
            type="text"
            value={extraCmds}
            onChange={(e) => setExtraCmds(e.target.value)}
            placeholder="Optional custom command / dotfiles line..."
          />

          <pre
            className="mono"
            style={{
              background: "var(--bg)",
              border: "1px solid var(--border)",
              borderRadius: 6,
              padding: 10,
              height: 220,
              overflow: "auto",
              whiteSpace: "pre-wrap",
              wordBreak: "break-word",
            }}
          >
            {previewMode === "ps1" ? ps1Preview : shPreview}
          </pre>

          <button
            className="btn-accent"
            onClick={async () => {
              const usbRoot = selectedDrive?.mountpoints[0];
              if (!usbRoot) {
                onStatus("Mount or select a USB drive to save post-install scripts.");
                return;
              }
              try {
                const msg = await invoke<string>("save_post_install_scripts", {
                  usbRoot,
                  ps1: ps1Preview,
                  sh: shPreview,
                });
                onStatus(msg);
              } catch (e) {
                onStatus(`Error: ${e}`);
              }
            }}
          >
            {t("appsSaveUsb")}
          </button>
        </div>
      </div>
    </div>
  );
}
