import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import iconUrl from "../src-tauri/icons/icon.png";
import { useI18n } from "./i18n";
import {
  detectCategoryFromFilename,
  type AppCatalogEntry,
  type BootLoomProfile,
  type DownloadProgress,
  type DriveInfo,
  type IsoEntry,
  type IsoUpdateCandidate,
  type SelectedLivePkg,
  type TabId,
} from "./types";
import { AppModals } from "./components/AppModals";
import { CatalogTab } from "./components/CatalogTab";
import { IconGithub, IconMoon, IconSun } from "./components/Icons";
import { LanguagePicker } from "./components/LanguagePicker";
import { PostInstallAppsTab } from "./components/PostInstallAppsTab";
import { SysadminToolsTab } from "./components/SysadminToolsTab";
import { UnattendedConfigTab } from "./components/UnattendedConfigTab";
import { UsbWorkspaceTab } from "./components/UsbWorkspaceTab";

export function App() {
  const { t } = useI18n();
  const [themeMode, setThemeMode] = useState<"dark" | "light">(() => {
    try {
      return localStorage.getItem("bootloom_theme") === "light" ? "light" : "dark";
    } catch {
      return "dark";
    }
  });
  const [tab, setTab] = useState<TabId>("usb");
  const [drives, setDrives] = useState<DriveInfo[]>([]);
  const [selectedDrive, setSelectedDrive] = useState<DriveInfo | null>(null);
  const [catalog, setCatalog] = useState<IsoEntry[]>([]);
  const [selectedIso, setSelectedIso] = useState<IsoEntry | null>(null);
  const [outdatedIsos, setOutdatedIsos] = useState<IsoUpdateCandidate[]>([]);
  const [isDraggingIso, setIsDraggingIso] = useState(false);

  // Post-Install App Catalog state
  const [appCatalog, setAppCatalog] = useState<AppCatalogEntry[]>([]);
  const [selectedAppIds, setSelectedAppIds] = useState<string[]>([]);
  const [selectedLivePkgs, setSelectedLivePkgs] = useState<SelectedLivePkg[]>([]);
  const [linuxPm, setLinuxPm] = useState<"auto" | "pacman" | "apt" | "dnf" | "flatpak">("auto");

  // Windows 11 Bypass & Unattended state (never pre-filled)
  const [bypassTpmSb, setBypassTpmSb] = useState(false);
  const [disableBitlocker, setDisableBitlocker] = useState(false);
  const [bypassNro, setBypassNro] = useState(false);
  const [disableTelemetryBloat, setDisableTelemetryBloat] = useState(false);
  const [winUser, setWinUser] = useState("");
  const [winPass, setWinPass] = useState("");

  // Modal & Background Task state
  const [showThemeModal, setShowThemeModal] = useState(false);
  const [localIsoPrompt, setLocalIsoPrompt] = useState<IsoEntry | null>(null);
  const [statusMsg, setStatusMsg] = useState("Ready — select or drop an ISO, or pick a USB drive");
  const [taskPct, setTaskPct] = useState<number>(0);
  const [isIndeterminate, setIsIndeterminate] = useState(false);
  const [isBusy, setIsBusy] = useState(false);
  const isIsoTransferRef = useRef(false);
  const lastTrustSummaryRef = useRef<string | null>(null);
  const selectedDriveRef = useRef<DriveInfo | null>(null);
  selectedDriveRef.current = selectedDrive;

  const [isPackingDrivers, setIsPackingDrivers] = useState(false);
  const [netbootDir, setNetbootDir] = useState("/tmp/BootLoom-ISOs");
  const [netbootPort, setNetbootPort] = useState(8080);
  const [netbootTftpPort, setNetbootTftpPort] = useState(6969);
  const [netbootRunning, setNetbootRunning] = useState(false);
  const [netbootLogs, setNetbootLogs] = useState<string[]>([]);
  const [showNetbootLogs, setShowNetbootLogs] = useState(false);

  const [showInstallModal, setShowInstallModal] = useState(false);
  const [nonDestructiveInstall, setNonDestructiveInstall] = useState(false);

  const [qemuReady, setQemuReady] = useState<boolean | null>(null);
  const [qemuInstallCmd, setQemuInstallCmd] = useState("");
  const [qemuUefi, setQemuUefi] = useState(true);
  const [showQemuModal, setShowQemuModal] = useState(false);
  const [isInstallingQemu, setIsInstallingQemu] = useState(false);

  const [showPersistModal, setShowPersistModal] = useState(false);
  const [persistSizeMb, setPersistSizeMb] = useState(2048);
  const [persistMaxMb, setPersistMaxMb] = useState(16384);
  const [usbTotalMb, setUsbTotalMb] = useState(0);
  const [usbFreeMb, setUsbFreeMb] = useState(0);
  const [usbFsType, setUsbFsType] = useState("");
  const [persistIsoPath, setPersistIsoPath] = useState("");
  const [usbIsos, setUsbIsos] = useState<string[]>([]);
  const [isCreatingPersist, setIsCreatingPersist] = useState(false);

  const [showVaultModal, setShowVaultModal] = useState(false);
  const [isCreatingVault, setIsCreatingVault] = useState(false);

  async function refreshDrives() {
    try {
      const list = await invoke<DriveInfo[]>("list_removable_drives");
      setDrives(list);
      if (list.length > 0) {
        setSelectedDrive((prev) => list.find((d) => d.id === prev?.id) || list[0]);
      } else {
        setSelectedDrive(null);
      }
    } catch {
      setDrives([]);
      setSelectedDrive(null);
    }
  }

  useEffect(() => {
    refreshDrives();
    invoke<IsoEntry[]>("get_iso_catalog").then(setCatalog).catch(() => {});
    invoke<AppCatalogEntry[]>("get_app_catalog").then(setAppCatalog).catch(() => {});
    invoke<[boolean, boolean, string]>("check_qemu_status")
      .then(([hasQemu, , cmd]) => {
        setQemuReady(hasQemu);
        setQemuInstallCmd(cmd);
      })
      .catch(() => {});

    const unlistenIso = listen<DownloadProgress>("iso-progress", (e) => {
      const { downloaded_bytes, total_bytes, speed_mbps, verified, trust, phase } = e.payload;
      if (phase) {
        setTaskPct(97);
        setStatusMsg(phase);
        return;
      }
      if (verified !== null && verified !== undefined) {
        if (trust === "gpg_and_checksum_verified") {
          lastTrustSummaryRef.current = "GPG Signature + SHA-256 Verified";
        } else if (trust === "checksum_only_unsigned") {
          lastTrustSummaryRef.current = "SHA-256 Verified (UNSIGNED: no GPG publisher trust)";
        } else if (trust === "unverified") {
          lastTrustSummaryRef.current = "UNVERIFIED (no upstream checksum)";
        }
        setTaskPct(100);
        return;
      }
      if (total_bytes > 0) {
        if (downloaded_bytes >= total_bytes) {
          setTaskPct(96);
          setStatusMsg(`Syncing & verifying ISO on USB (${(downloaded_bytes / (1024 * 1024)).toFixed(1)} MB)...`);
        } else {
          const pct = Math.max(1, Math.min(95, Math.round((downloaded_bytes / total_bytes) * 95)));
          setTaskPct(pct);
          setStatusMsg(
            `Downloading ISO: ${(downloaded_bytes / (1024 * 1024)).toFixed(1)} / ${(total_bytes / (1024 * 1024)).toFixed(1)} MB (${speed_mbps.toFixed(1)} MB/s)`
          );
        }
      } else {
        const approx = Math.min(88, Math.round(10 + 78 * (1 - Math.exp(-downloaded_bytes / (400 * 1024 * 1024)))));
        setTaskPct(approx);
        setStatusMsg(`Downloading ISO: ${(downloaded_bytes / (1024 * 1024)).toFixed(1)} MB (${speed_mbps.toFixed(1)} MB/s)`);
      }
    });

    const unlistenTask = listen<{ pct: number; label: string; indeterminate?: boolean }>(
      "task-progress",
      (e) => {
        const indet = Boolean(e.payload.indeterminate);
        setIsIndeterminate(indet);
        if (indet) {
          setTaskPct(0);
        } else {
          const clamped = Math.max(0, Math.min(100, e.payload.pct));
          setTaskPct((prev) => {
            if (clamped === 0) return 0;
            if (isIsoTransferRef.current || clamped <= 20) return clamped;
            return Math.max(prev, clamped);
          });
        }
        if (e.payload.label) setStatusMsg(e.payload.label);
      }
    );

    const unlistenNetboot = listen<string>("netboot-log", (e) => {
      const ts = new Date().toLocaleTimeString([], { hour12: false });
      setNetbootLogs((prev) => [...prev.slice(-119), `[${ts}] ${e.payload}`]);
    });

    const unlistenDrop = getCurrentWebview().onDragDropEvent((event) => {
      if (event.payload.type === "enter" || event.payload.type === "over") {
        setIsDraggingIso(true);
      } else if (event.payload.type === "leave") {
        setIsDraggingIso(false);
      } else if (event.payload.type === "drop") {
        setIsDraggingIso(false);
        const picked = event.payload.paths.find((p) =>
          /\.(iso|img|wim|vhd|vhdx)$/i.test(p)
        );
        if (picked) {
          const name = picked.split(/[\\/]/).pop() || picked;
          const entry: IsoEntry = {
            id: picked,
            name,
            version: "Local Drop",
            category: detectCategoryFromFilename(name),
            filename: name,
            description: picked,
            url: picked,
            size_hint_gb: 0,
          };
          setSelectedIso(entry);
          setStatusMsg(`Loaded dropped image: ${name} (${entry.category})`);
          if (selectedDriveRef.current?.mountpoints[0]) {
            setLocalIsoPrompt(entry);
          }
        }
      }
    });

    return () => {
      unlistenIso.then((fn) => fn());
      unlistenTask.then((fn) => fn());
      unlistenNetboot.then((fn) => fn());
      unlistenDrop.then((fn) => fn());
    };
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = themeMode;
    try {
      localStorage.setItem("bootloom_theme", themeMode);
    } catch {
      // ignore storage quota
    }
  }, [themeMode]);

  useEffect(() => {
    const usbRoot = selectedDrive?.mountpoints[0];
    if (!usbRoot) {
      setOutdatedIsos([]);
      return;
    }
    let cancelled = false;
    const runWatchdog = (notifyUser: boolean) => {
      invoke<IsoUpdateCandidate[]>("check_outdated_iso_pairs", { usbRoot })
        .then((updates) => {
          if (cancelled) return;
          setOutdatedIsos(updates);
          if (updates.length > 0) {
            setStatusMsg(`Watchdog: ${updates.length} ISO update(s) available for your USB drive`);
            if (notifyUser && typeof Notification !== "undefined" && Notification.permission === "granted") {
              new Notification("BootLoom ISO Updates Available", {
                body: `${updates.length} outdated ISO(s) on ${usbRoot} can be updated in 1 click.`,
              });
            }
          }
        })
        .catch(() => {});
    };
    runWatchdog(false);
    const timer = setInterval(() => runWatchdog(true), 30 * 60 * 1000);
    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [selectedDrive?.mountpoints[0]]);

  const anyTaskActive = isBusy || isPackingDrivers || isInstallingQemu || isCreatingPersist || isCreatingVault || isIndeterminate;

  async function handleCopyIso(targetIso?: IsoEntry) {
    const iso = targetIso || selectedIso;
    if (!iso) return;
    if (targetIso) setSelectedIso(targetIso);
    const isRemote = iso.url.startsWith("http://") || iso.url.startsWith("https://");
    const usbMount = selectedDrive?.mountpoints[0] || null;
    isIsoTransferRef.current = true;
    lastTrustSummaryRef.current = null;
    setIsIndeterminate(false);
    setIsBusy(true);
    setTaskPct(1);
    setStatusMsg(
      isRemote
        ? `Downloading & copying ${iso.name} to ${usbMount || "BootLoom-ISOs"}...`
        : `Copying ${iso.name} to ${usbMount || "BootLoom-ISOs"}...`
    );
    try {
      let path: string;
      if (isRemote) {
        const cleanTail = iso.url.split("/").pop()?.split("?")[0] || "";
        const filename = iso.filename || (cleanTail.includes(".") ? cleanTail : `${iso.id}.iso`);
        path = await invoke<string>("download_iso", {
          id: iso.id,
          url: iso.url,
          filename,
          destDir: usbMount,
        });
      } else {
        if (!usbMount) throw new Error("Mount or select a USB drive before copying a local ISO.");
        path = await invoke<string>("copy_local_iso", {
          srcPath: iso.url,
          destDir: usbMount,
        });
      }
      setIsIndeterminate(false);
      setTaskPct(100);
      const badge = lastTrustSummaryRef.current ? ` — ${lastTrustSummaryRef.current}` : "";
      setStatusMsg(`Copied to USB: ${path}${badge}`);
      void refreshDrives();
      if (usbMount) {
        invoke<IsoUpdateCandidate[]>("check_outdated_iso_pairs", { usbRoot: usbMount })
          .then(setOutdatedIsos)
          .catch(() => {});
      }
    } catch (e) {
      setIsIndeterminate(false);
      setTaskPct(0);
      setStatusMsg(`Error: ${e}`);
    } finally {
      isIsoTransferRef.current = false;
      setIsBusy(false);
    }
  }

  async function openPersistModal() {
    const mount = selectedDrive?.mountpoints[0];
    const rawTotalMb = selectedDrive ? Math.floor(selectedDrive.size_bytes / (1024 * 1024)) : 32768;
    let totalMb = rawTotalMb;
    let freeMb = rawTotalMb;
    let fsType = "";
    if (mount) {
      const list = await invoke<string[]>("list_usb_isos", { usbRoot: mount }).catch(() => []);
      setUsbIsos(list);
      if (list.length > 0 && !persistIsoPath) setPersistIsoPath(list[0]);
      const [fMb, tMb] = await invoke<[number, number]>("get_drive_space", { mountPath: mount }).catch(() => [0, 0]);
      if (tMb > 0) {
        totalMb = tMb;
        freeMb = fMb;
      }
      fsType = await invoke<string>("get_mount_fstype", { mountPath: mount }).catch(() => "");
    } else {
      setUsbIsos([]);
    }
    const freeSafe = Math.max(256, Math.floor(Math.max(0, freeMb - 128) / 256) * 256);
    const isFat32 = /fat|vfat|msdos/i.test(fsType);
    const cap = isFat32 ? Math.min(freeSafe, 3840) : freeSafe;
    setUsbTotalMb(totalMb);
    setUsbFreeMb(freeMb);
    setUsbFsType(fsType);
    setPersistMaxMb(cap);
    setPersistSizeMb((prev) => Math.min(Math.max(256, prev), cap));
    setShowPersistModal(true);
  }

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand-group">
          <img className="brand-icon" src={iconUrl} alt="BootLoom" />
          <div className="brand-text-col">
            <div className="brand-title-row">
              <span className="brand-name">BootLoom</span>
              <span className="brand-tag">UEFI MULTIBOOT</span>
            </div>
            <div className="brand-author-row">
              <span>{t("byAuthor")}</span>
              <a
                className="github-link"
                href="https://github.com/mehtashubham958"
                target="_blank"
                rel="noreferrer"
                title="GitHub: https://github.com/mehtashubham958"
                onClick={(e) => {
                  e.preventDefault();
                  invoke("open_external_url", { url: "https://github.com/mehtashubham958" }).catch(() => {});
                }}
              >
                <IconGithub />
              </a>
            </div>
          </div>
        </div>

        <nav className="segmented-nav">
          <button className={tab === "usb" ? "active" : ""} onClick={() => setTab("usb")}>
            {t("navUsb")}
          </button>
          <button className={tab === "catalog" ? "active" : ""} onClick={() => setTab("catalog")}>
            {t("navCatalog")}{outdatedIsos.length > 0 ? ` (${outdatedIsos.length}↑)` : ""}
          </button>
          <button className={tab === "apps" ? "active" : ""} onClick={() => setTab("apps")}>
            {t("navApps")}
            {selectedAppIds.length + selectedLivePkgs.length > 0
              ? ` (${selectedAppIds.length + selectedLivePkgs.length})`
              : ""}
          </button>
          <button className={tab === "unattended" ? "active" : ""} onClick={() => setTab("unattended")}>
            {t("navUnattended")}
          </button>
          <button className={tab === "tools" ? "active" : ""} onClick={() => setTab("tools")}>
            {t("navTools")}
          </button>
        </nav>

        <div className="header-right">
          <button
            type="button"
            className="theme-btn"
            onClick={() => setThemeMode((m) => (m === "dark" ? "light" : "dark"))}
            title={themeMode === "dark" ? "Switch to Light Theme" : "Switch to Dark Theme"}
            aria-label="Toggle Color Theme"
          >
            {themeMode === "dark" ? <IconSun /> : <IconMoon />}
          </button>
          <LanguagePicker />
          <div className="drive-badge">
            <span className={`status-dot ${selectedDrive ? "online" : ""}`} />
            <span>
              {selectedDrive
                ? `${selectedDrive.id} (${(selectedDrive.size_bytes / 1e9).toFixed(1)} GB)`
                : t("noUsb")}
            </span>
          </div>
        </div>
      </header>

      <main className="stage">
        {tab === "usb" && (
          <UsbWorkspaceTab
            drives={drives}
            selectedDrive={selectedDrive}
            setSelectedDrive={setSelectedDrive}
            selectedIso={selectedIso}
            setSelectedIso={setSelectedIso}
            isDraggingIso={isDraggingIso}
            setTab={setTab}
            refreshDrives={refreshDrives}
            setLocalIsoPrompt={setLocalIsoPrompt}
            isBusy={isBusy}
            setShowInstallModal={setShowInstallModal}
            setNonDestructiveInstall={setNonDestructiveInstall}
            isCreatingPersist={isCreatingPersist}
            onOpenPersistModal={openPersistModal}
            isCreatingVault={isCreatingVault}
            setShowVaultModal={setShowVaultModal}
            setShowThemeModal={setShowThemeModal}
            netbootDir={netbootDir}
            setNetbootDir={setNetbootDir}
            netbootPort={netbootPort}
            setNetbootPort={setNetbootPort}
            netbootTftpPort={netbootTftpPort}
            setNetbootTftpPort={setNetbootTftpPort}
            netbootRunning={netbootRunning}
            setNetbootRunning={setNetbootRunning}
            netbootLogsCount={netbootLogs.length}
            setShowNetbootLogs={setShowNetbootLogs}
            isPackingDrivers={isPackingDrivers}
            setIsPackingDrivers={setIsPackingDrivers}
            qemuReady={qemuReady}
            setQemuReady={setQemuReady}
            qemuUefi={qemuUefi}
            setQemuUefi={setQemuUefi}
            isInstallingQemu={isInstallingQemu}
            setShowQemuModal={setShowQemuModal}
            setStatusMsg={setStatusMsg}
            setTaskPct={setTaskPct}
          />
        )}

        {tab === "catalog" && (
          <CatalogTab
            catalog={catalog}
            onUpdateCatalog={setCatalog}
            selectedIso={selectedIso}
            selectedDrive={selectedDrive}
            outdatedIsos={outdatedIsos}
            setOutdatedIsos={setOutdatedIsos}
            isBusy={isBusy}
            onDownloadAndCopy={(entry) => handleCopyIso(entry)}
            onTransferBusy={(active, pct, indet) => {
              isIsoTransferRef.current = active;
              setIsBusy(active);
              setIsIndeterminate(Boolean(indet));
              if (pct !== undefined) setTaskPct(pct);
            }}
            setStatusMsg={setStatusMsg}
          />
        )}

        {tab === "apps" && (
          <PostInstallAppsTab
            appCatalog={appCatalog}
            selectedAppIds={selectedAppIds}
            setSelectedAppIds={setSelectedAppIds}
            selectedLivePkgs={selectedLivePkgs}
            setSelectedLivePkgs={setSelectedLivePkgs}
            linuxPm={linuxPm}
            setLinuxPm={setLinuxPm}
            selectedDrive={selectedDrive}
            onStatus={setStatusMsg}
          />
        )}

        {tab === "unattended" && (
          <UnattendedConfigTab
            selectedDrive={selectedDrive}
            selectedAppCount={selectedAppIds.length + selectedLivePkgs.length}
            bypassTpmSb={bypassTpmSb}
            setBypassTpmSb={setBypassTpmSb}
            disableBitlocker={disableBitlocker}
            setDisableBitlocker={setDisableBitlocker}
            bypassNro={bypassNro}
            setBypassNro={setBypassNro}
            disableTelemetryBloat={disableTelemetryBloat}
            setDisableTelemetryBloat={setDisableTelemetryBloat}
            winUser={winUser}
            setWinUser={setWinUser}
            winPass={winPass}
            setWinPass={setWinPass}
            onStatus={setStatusMsg}
          />
        )}

        {tab === "tools" && (
          <SysadminToolsTab
            drives={drives}
            selectedDrive={selectedDrive}
            selectedAppIds={selectedAppIds}
            selectedLivePkgs={selectedLivePkgs}
            linuxPm={linuxPm}
            onApplyProfile={(prof: BootLoomProfile) => {
              setSelectedAppIds(prof.app_ids || []);
              setSelectedLivePkgs(prof.live_pkgs || []);
              if (
                prof.linux_pm === "auto" ||
                prof.linux_pm === "pacman" ||
                prof.linux_pm === "apt" ||
                prof.linux_pm === "dnf" ||
                prof.linux_pm === "flatpak"
              ) {
                setLinuxPm(prof.linux_pm);
              }
            }}
            onTransferBusy={(active, pct, indet) => {
              isIsoTransferRef.current = active;
              setIsBusy(active);
              setIsIndeterminate(Boolean(indet));
              if (pct !== undefined) setTaskPct(pct);
            }}
            onStatus={setStatusMsg}
          />
        )}

        <div className="global-footer-wrap">
          <div className="status-footer">
            <span className="mono">{statusMsg}</span>
            {(anyTaskActive || taskPct > 0) && (
              <div className="progress-wrap">
                <div className="progress-track">
                  <div
                    className={`progress-fill ${isIndeterminate ? "indeterminate" : ""}`}
                    style={isIndeterminate ? undefined : { width: `${taskPct}%` }}
                  />
                </div>
                <span className="progress-pct">{isIndeterminate ? "..." : `${taskPct}%`}</span>
                <button
                  type="button"
                  className="btn-secondary"
                  style={{ padding: "2px 8px", fontSize: 11, minHeight: "unset" }}
                  onClick={() => {
                    setIsBusy(false);
                    setTaskPct(0);
                    setStatusMsg("Task cancelled.");
                  }}
                >
                  Cancel
                </button>
              </div>
            )}
          </div>
        </div>
      </main>

      <AppModals
        selectedDrive={selectedDrive}
        selectedIso={selectedIso}
        isBusy={isBusy}
        setIsBusy={setIsBusy}
        setStatusMsg={setStatusMsg}
        setTaskPct={setTaskPct}
        refreshDrives={refreshDrives}
        localIsoPrompt={localIsoPrompt}
        setLocalIsoPrompt={setLocalIsoPrompt}
        onCopyIso={(entry) => handleCopyIso(entry)}
        showNetbootLogs={showNetbootLogs}
        setShowNetbootLogs={setShowNetbootLogs}
        netbootPort={netbootPort}
        netbootTftpPort={netbootTftpPort}
        netbootLogs={netbootLogs}
        setNetbootLogs={setNetbootLogs}
        showThemeModal={showThemeModal}
        setShowThemeModal={setShowThemeModal}
        showPersistModal={showPersistModal}
        setShowPersistModal={setShowPersistModal}
        persistSizeMb={persistSizeMb}
        setPersistSizeMb={setPersistSizeMb}
        persistMaxMb={persistMaxMb}
        usbTotalMb={usbTotalMb}
        usbFreeMb={usbFreeMb}
        usbFsType={usbFsType}
        usbIsos={usbIsos}
        persistIsoPath={persistIsoPath}
        setPersistIsoPath={setPersistIsoPath}
        isCreatingPersist={isCreatingPersist}
        setIsCreatingPersist={setIsCreatingPersist}
        showVaultModal={showVaultModal}
        setShowVaultModal={setShowVaultModal}
        isCreatingVault={isCreatingVault}
        setIsCreatingVault={setIsCreatingVault}
        showQemuModal={showQemuModal}
        setShowQemuModal={setShowQemuModal}
        qemuInstallCmd={qemuInstallCmd}
        qemuUefi={qemuUefi}
        setQemuReady={setQemuReady}
        isInstallingQemu={isInstallingQemu}
        setIsInstallingQemu={setIsInstallingQemu}
        showInstallModal={showInstallModal}
        setShowInstallModal={setShowInstallModal}
        nonDestructiveInstall={nonDestructiveInstall}
        setNonDestructiveInstall={setNonDestructiveInstall}
      />
    </div>
  );
}

export default App;
