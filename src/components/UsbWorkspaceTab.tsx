import { invoke } from "@tauri-apps/api/core";
import brandLogoUrl from "../assets/brand-logo.png";
import { useI18n } from "../i18n";
import { detectCategoryFromFilename, type DriveInfo, type IsoEntry, type TabId } from "../types";
import {
  IconBolt,
  IconDisc,
  IconGlobe,
  IconLayers,
  IconLock,
  IconMonitor,
  IconPackage,
  IconPalette,
  IconUsb,
} from "./Icons";

interface Props {
  drives: DriveInfo[];
  selectedDrive: DriveInfo | null;
  setSelectedDrive: (d: DriveInfo | null) => void;
  selectedIso: IsoEntry | null;
  setSelectedIso: (iso: IsoEntry | null) => void;
  isDraggingIso?: boolean;
  setTab: (tab: TabId) => void;
  refreshDrives: () => void;
  setLocalIsoPrompt: (iso: IsoEntry | null) => void;
  isBusy: boolean;
  setShowInstallModal: (v: boolean) => void;
  setNonDestructiveInstall: (v: boolean) => void;
  isCreatingPersist: boolean;
  onOpenPersistModal: () => void;
  isCreatingVault: boolean;
  setShowVaultModal: (v: boolean) => void;
  setShowThemeModal: (v: boolean) => void;
  netbootDir: string;
  setNetbootDir: (v: string) => void;
  netbootPort: number;
  setNetbootPort: (v: number) => void;
  netbootTftpPort: number;
  setNetbootTftpPort: (v: number) => void;
  netbootRunning: boolean;
  setNetbootRunning: (v: boolean) => void;
  netbootLogsCount: number;
  setShowNetbootLogs: (v: boolean) => void;
  isPackingDrivers: boolean;
  setIsPackingDrivers: (v: boolean) => void;
  qemuReady: boolean | null;
  setQemuReady: (v: boolean | null) => void;
  qemuUefi: boolean;
  setQemuUefi: (v: boolean) => void;
  isInstallingQemu: boolean;
  setShowQemuModal: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
}

export function UsbWorkspaceTab({
  drives,
  selectedDrive,
  setSelectedDrive,
  selectedIso,
  setSelectedIso,
  isDraggingIso,
  setTab,
  refreshDrives,
  setLocalIsoPrompt,
  isBusy,
  setShowInstallModal,
  setNonDestructiveInstall,
  isCreatingPersist,
  onOpenPersistModal,
  isCreatingVault,
  setShowVaultModal,
  setShowThemeModal,
  netbootDir,
  setNetbootDir,
  netbootPort,
  setNetbootPort,
  netbootTftpPort,
  setNetbootTftpPort,
  netbootRunning,
  setNetbootRunning,
  netbootLogsCount,
  setShowNetbootLogs,
  isPackingDrivers,
  setIsPackingDrivers,
  qemuReady,
  setQemuReady,
  qemuUefi,
  setQemuUefi,
  isInstallingQemu,
  setShowQemuModal,
  setStatusMsg,
  setTaskPct,
}: Props) {
  const { t } = useI18n();

  return (
    <div className="workspace">
      <div className="hero-strip">
        <div className="hero-brand">
          <img className="hero-logo" src={brandLogoUrl} alt="BootLoom UEFI Multiboot Utility" />
          <div className="hero-copy">
            <span className="hero-tagline">{t("heroTagline")}</span>
            <span className="hero-sub">{t("heroSub")}</span>
          </div>
        </div>
        <div className="hero-pills">
          <span className="feature-pill">GPT + MBR</span>
          <span className="feature-pill">UEFI Secure Boot</span>
          <span className="feature-pill">exFAT &gt;4GB</span>
          <span className="feature-pill">iPXE Netboot</span>
        </div>
      </div>

      {/* Row 1: 3-Step Core Provisioning */}
      <div className="pipeline-grid">
        <div className={`step-card ${isDraggingIso ? "drop-highlight" : ""}`}>
          <div className="step-top">
            <div className="step-label">
              <span className="step-num">01</span>
              <span className="step-title">{t("stepSourceTitle")}</span>
            </div>
            <div className="icon-box"><IconDisc /></div>
          </div>
          <div className="step-body">
            <div
              className="step-main-text"
              title={
                isDraggingIso
                  ? undefined
                  : selectedIso
                  ? selectedIso.name
                  : t("noImageSelected")
              }
            >
              {isDraggingIso
                ? "Drop .iso / .img / .wim / .vhd here..."
                : selectedIso
                ? selectedIso.name
                : t("noImageSelected")}
            </div>
            <div
              className="step-sub-text"
              title={
                selectedIso
                  ? `${selectedIso.version} • ~${selectedIso.size_hint_gb} GB`
                  : `${t("pickCatalogOrLocal")} • Drag & drop supported`
              }
            >
              {selectedIso
                ? `${selectedIso.version} • ~${selectedIso.size_hint_gb} GB`
                : `${t("pickCatalogOrLocal")} • Drag & drop supported`}
            </div>
          </div>
          <div className="btn-pair">
            <button className="btn-primary" onClick={() => setTab("catalog")}>
              {t("btnCatalog")}
            </button>
            <button
              className="btn-secondary"
              onClick={async () => {
                try {
                  const res = await invoke<[string, number] | null>("pick_iso_file");
                  if (res) {
                    const [fullPath, size] = res;
                    const name = fullPath.split(/[\\/]/).pop() || fullPath;
                    const entry: IsoEntry = {
                      id: fullPath,
                      name,
                      version: "Local",
                      category: detectCategoryFromFilename(name),
                      filename: name,
                      description: fullPath,
                      url: fullPath,
                      size_hint_gb: +(size / 1e9).toFixed(2),
                    };
                    setSelectedIso(entry);
                    if (selectedDrive?.mountpoints[0]) {
                      setLocalIsoPrompt(entry);
                    }
                  }
                } catch (e) {
                  setStatusMsg(`Error: ${e}`);
                }
              }}
            >
              {t("btnLoadIso")}
            </button>
          </div>
        </div>

        <div className="step-card">
          <div className="step-top">
            <div className="step-label">
              <span className="step-num">02</span>
              <span className="step-title">{t("stepTargetTitle")}</span>
            </div>
            <div className="icon-box"><IconUsb /></div>
          </div>
          <div className="step-body">
            <select
              aria-label="Target USB Drive"
              title={
                selectedDrive
                  ? `${selectedDrive.model} (${selectedDrive.id} • ${(selectedDrive.size_bytes / 1e9).toFixed(1)} GB)`
                  : undefined
              }
              value={selectedDrive?.id || ""}
              onChange={(e) => setSelectedDrive(drives.find((d) => d.id === e.target.value) || null)}
            >
              {drives.length === 0 ? (
                <option value="">{t("noRemovableUsb")}</option>
              ) : (
                <>
                  {!selectedDrive && <option value="">{t("selectUsbDrive")}</option>}
                  {drives.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.model} ({d.id} • {(d.size_bytes / 1e9).toFixed(1)} GB)
                    </option>
                  ))}
                </>
              )}
            </select>
            <div
              className="step-sub-text"
              title={
                selectedDrive
                  ? `${selectedDrive.id} • ${(selectedDrive.size_bytes / 1e9).toFixed(1)} GB${selectedDrive.mountpoints[0] ? ` • ${selectedDrive.mountpoints[0]}` : ""}`
                  : t("internalProtected")
              }
            >
              {selectedDrive
                ? `${selectedDrive.id} • ${(selectedDrive.size_bytes / 1e9).toFixed(1)} GB${selectedDrive.mountpoints[0] ? ` • ${selectedDrive.mountpoints[0]}` : ""}`
                : t("internalProtected")}
            </div>
          </div>
          <button className="btn-secondary" style={{ width: "100%" }} onClick={refreshDrives}>
            {selectedDrive ? t("btnRefreshDrives") : t("btnScanUsb")}
          </button>
        </div>

        <div className="step-card">
          <div className="step-top">
            <div className="step-label">
              <span className="step-num">03</span>
              <span className="step-title">{t("stepProvisionTitle")}</span>
            </div>
            <div className="icon-box"><IconBolt /></div>
          </div>
          <div className="step-body">
            <div
              className="step-main-text"
              title={
                isBusy
                  ? t("opInProgress")
                  : selectedDrive?.bootloom_installed
                  ? selectedDrive.bootloom_version
                    ? `${t("installedLabel")} • v${selectedDrive.bootloom_version}`
                    : t("bootloomInstalled")
                  : t("bootloomMultiboot")
              }
            >
              {isBusy
                ? t("opInProgress")
                : selectedDrive?.bootloom_installed
                ? selectedDrive.bootloom_version
                  ? `${t("installedLabel")} • v${selectedDrive.bootloom_version}`
                  : t("bootloomInstalled")
                : t("bootloomMultiboot")}
            </div>
            <div
              className="step-sub-text"
              title={
                selectedDrive?.bootloom_installed
                  ? t("bootloaderActive")
                  : t("installBootloaderSub")
              }
            >
              {selectedDrive?.bootloom_installed
                ? t("bootloaderActive")
                : t("installBootloaderSub")}
            </div>
          </div>
          <button
            className="btn-accent"
            style={{ width: "100%" }}
            disabled={!selectedDrive || isBusy}
            onClick={() => {
              if (!selectedDrive) return;
              setNonDestructiveInstall(Boolean(selectedDrive.bootloom_installed));
              setShowInstallModal(true);
            }}
          >
            {isBusy
              ? t("workingBtn")
              : selectedDrive?.bootloom_installed
              ? t("reinstallBtn")
              : t("installBtn")}
          </button>
        </div>
      </div>

      {/* Row 2: 3 Equal Feature Tiles */}
      <div className="tools-row-3">
        <div className="tool-tile">
          <div className="tool-head">
            <div>
              <div className="tool-title">{t("persistTitle")}</div>
              <div className="tool-desc">{t("persistDesc")}</div>
            </div>
            <div className="icon-box"><IconLayers /></div>
          </div>
          <button
            className="btn-secondary"
            style={{ width: "100%" }}
            disabled={isCreatingPersist}
            onClick={onOpenPersistModal}
          >
            {isCreatingPersist ? t("persistCreating") : t("persistBtn")}
          </button>
        </div>

        <div className="tool-tile">
          <div className="tool-head">
            <div>
              <div className="tool-title">{t("vaultTitle")}</div>
              <div className="tool-desc">{t("vaultDesc")}</div>
            </div>
            <div className="icon-box"><IconLock /></div>
          </div>
          <button
            className="btn-secondary"
            style={{ width: "100%" }}
            disabled={isCreatingVault}
            onClick={() => setShowVaultModal(true)}
          >
            {isCreatingVault ? t("vaultCreating") : t("vaultBtn")}
          </button>
        </div>

        <div className="tool-tile">
          <div className="tool-head">
            <div>
              <div className="tool-title">ISO Checksum Calculator</div>
              <div className="tool-desc">Verify MD5, SHA-1, SHA-256 &amp; SHA-512 hashes for any ISO or file.</div>
            </div>
            <div className="icon-box"><IconPalette /></div>
          </div>
          <button
            className="btn-secondary"
            style={{ width: "100%" }}
            onClick={() => setStatusMsg("Open Sysadmin Tools → ISO / File Checksum Calculator to hash local files.")}
          >
            Open Checksum Tool
          </button>
        </div>
      </div>

      {/* Row 3: Netboot Server + Firmware + QEMU Test Boot */}
      <div className="tools-row-bottom">
        <div className="netboot-card">
          <div className="tool-head">
            <div>
              <div className="tool-title" style={{ display: "flex", alignItems: "center", gap: 8 }}>
                <span className={`status-dot ${netbootRunning ? "online" : ""}`} />
                {t("netbootTitle")}
              </div>
              <div className="tool-desc">
                {netbootRunning
                  ? `Active on http://0.0.0.0:${netbootPort}/boot.ipxe`
                  : t("netbootDescIdle")}
              </div>
            </div>
            <div className="icon-box"><IconGlobe /></div>
          </div>

          <div style={{ display: "flex", gap: 6 }}>
            <input
              type="text"
              value={netbootDir}
              onChange={(e) => setNetbootDir(e.target.value)}
              placeholder="ISO folder path"
              disabled={netbootRunning}
              style={{ flex: 1, minWidth: 0 }}
            />
            <button
              className="btn-secondary"
              disabled={netbootRunning}
              onClick={async () => {
                try {
                  const picked = await invoke<string | null>("pick_directory", { initialDir: netbootDir });
                  if (picked) setNetbootDir(picked);
                } catch (e) {
                  setStatusMsg(`Error: ${e}`);
                }
              }}
            >
              {t("btnBrowse")}
            </button>
            {selectedDrive?.mountpoints[0] && (
              <button
                className="btn-secondary"
                disabled={netbootRunning}
                onClick={() => setNetbootDir(selectedDrive.mountpoints[0])}
              >
                USB
              </button>
            )}
          </div>

          <div style={{ display: "grid", gridTemplateColumns: "minmax(0, 74px) minmax(0, 74px) minmax(0, 1fr) auto", gap: 6 }}>
            <input
              type="number"
              value={netbootPort}
              onChange={(e) => setNetbootPort(Number(e.target.value) || 8080)}
              disabled={netbootRunning}
              title="HTTP Port"
              style={{ width: "100%", minWidth: 0 }}
            />
            <input
              type="number"
              value={netbootTftpPort}
              onChange={(e) => setNetbootTftpPort(Number(e.target.value) || 0)}
              disabled={netbootRunning}
              title="TFTP UDP Port (0 = off)"
              style={{ width: "100%", minWidth: 0 }}
            />
            {netbootRunning ? (
              <button
                className="btn-danger"
                onClick={async () => {
                  try {
                    const msg = await invoke<string>("stop_netboot");
                    setNetbootRunning(false);
                    setStatusMsg(msg);
                  } catch (e) {
                    setStatusMsg(`Error: ${e}`);
                  }
                }}
              >
                {t("btnStop")}
              </button>
            ) : (
              <button
                className="btn-accent"
                onClick={async () => {
                  try {
                    const msg = await invoke<string>("launch_netboot", {
                      isoDir: netbootDir,
                      port: netbootPort,
                      tftpPort: netbootTftpPort > 0 ? netbootTftpPort : null,
                    });
                    setNetbootRunning(true);
                    setStatusMsg(msg);
                  } catch (e) {
                    setStatusMsg(`Error: ${e}`);
                  }
                }}
              >
                {t("btnStart")}
              </button>
            )}
            <button className="btn-secondary" onClick={() => setShowNetbootLogs(true)}>
              {t("btnLogs")} ({netbootLogsCount})
            </button>
          </div>
        </div>

        <div className="tool-tile">
          <div className="tool-head">
            <div>
              <div className="tool-title">{t("firmwareTitle")}</div>
              <div className="tool-desc">{t("firmwareDesc")}</div>
            </div>
            <div className="icon-box"><IconPackage /></div>
          </div>
          <button
            className="btn-secondary"
            style={{ width: "100%" }}
            disabled={isPackingDrivers}
            onClick={async () => {
              const targetRoot = selectedDrive?.mountpoints[0];
              if (!targetRoot) {
                setStatusMsg("Mount or select a USB drive before packing host drivers.");
                return;
              }
              setIsPackingDrivers(true);
              setStatusMsg(`Packing host firmware to ${targetRoot}/BootLoom-Drivers...`);
              try {
                setStatusMsg(await invoke<string>("pack_drivers", { usbRoot: targetRoot }));
                setTaskPct(100);
              } catch (e) {
                setTaskPct(0);
                setStatusMsg(`Error: ${e}`);
              } finally {
                setIsPackingDrivers(false);
              }
            }}
          >
            {isPackingDrivers ? t("firmwarePacking") : t("firmwareBtn")}
          </button>
        </div>

        <div className="tool-tile">
          <div className="tool-head">
            <div>
              <div className="tool-title">{t("qemuTitle")}</div>
              <div className="tool-desc">
                {qemuReady === false ? t("qemuNeedInstall") : t("qemuDesc")}
              </div>
            </div>
            <div className="icon-box"><IconMonitor /></div>
          </div>
          <div style={{ display: "grid", gridTemplateColumns: "92px minmax(0, 1fr)", gap: 6, alignItems: "center" }}>
            <div className="seg-toggle">
              <button type="button" className={qemuUefi ? "active" : ""} onClick={() => setQemuUefi(true)}>
                UEFI
              </button>
              <button type="button" className={!qemuUefi ? "active" : ""} onClick={() => setQemuUefi(false)}>
                BIOS
              </button>
            </div>
            <button
              className="btn-secondary"
              style={{ width: "100%", minWidth: 0, overflow: "hidden", textOverflow: "ellipsis", padding: "8px 10px" }}
              disabled={isInstallingQemu}
              onClick={async () => {
                const localIso = selectedIso && !selectedIso.url.startsWith("http") ? selectedIso.url : "";
                const target = selectedDrive?.id || localIso;
                if (!target) {
                  setStatusMsg("Select a USB drive or load a local ISO to test boot.");
                  return;
                }
                if (qemuReady === false) {
                  setShowQemuModal(true);
                  return;
                }
                try {
                  setStatusMsg(
                    await invoke<string>("test_boot_qemu", {
                      target,
                      memoryMb: 2048,
                      useKvm: true,
                      useUefi: qemuUefi,
                    })
                  );
                } catch (e) {
                  const msg = String(e);
                  if (msg.includes("QEMU not found")) {
                    setQemuReady(false);
                    setShowQemuModal(true);
                  } else {
                    setStatusMsg(msg);
                  }
                }
              }}
            >
              {isInstallingQemu ? t("qemuInstalling") : t("qemuBtn")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
