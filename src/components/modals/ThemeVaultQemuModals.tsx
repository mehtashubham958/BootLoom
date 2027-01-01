import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import brandLogoUrl from "../../assets/brand-logo.png";
import { useI18n } from "../../i18n";
import type { DriveInfo, IsoEntry } from "../../types";
import { IconLock, IconMonitor, IconPalette } from "../Icons";

export function ThemeStudioModal({
  selectedDrive,
  onClose,
  setStatusMsg,
}: {
  selectedDrive: DriveInfo | null;
  onClose: () => void;
  setStatusMsg: (msg: string) => void;
}) {
  const { t } = useI18n();
  const [themeTitle, setThemeTitle] = useState("BootLoom Multi-Boot");
  const [themeBg, setThemeBg] = useState("#0b0f17");
  const [themeItem, setThemeItem] = useState("#94a3b8");
  const [themeSel, setThemeSel] = useState("#10b981");
  const usbMount = selectedDrive?.mountpoints[0] || "";

  return (
    <div className="modal-backdrop" onClick={onClose}>
      <div className="modal-card" style={{ maxWidth: 560 }} onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          <IconPalette />
          <span>{t("modalThemeTitle")}</span>
        </div>

        <div className="grub-preview" style={{ background: themeBg }}>
          <div style={{ display: "flex", alignItems: "center", gap: 10, marginBottom: 4 }}>
            <img src={brandLogoUrl} alt="" style={{ height: 32, width: "auto" }} />
            <span style={{ color: themeSel, fontWeight: 700, fontSize: 13 }}>{themeTitle}</span>
          </div>
          <div
            style={{
              padding: "5px 8px",
              borderRadius: 4,
              background: "rgba(255,255,255,0.06)",
              color: themeSel,
              borderLeft: `3px solid ${themeSel}`,
            }}
          >
            &gt; Ubuntu Desktop 26.04.1 LTS (Live / Install)
          </div>
          <div style={{ padding: "4px 8px", color: themeItem }}>
            &nbsp; Windows 11 Enterprise Eval (Bypass + AutoInstall)
          </div>
          <div style={{ padding: "4px 8px", color: themeItem }}>&nbsp; GParted Live 1.6.0-10</div>
          <div style={{ padding: "4px 8px", color: themeItem, opacity: 0.7 }}>
            &nbsp; [F6] BootLoom LAN Netboot &amp; Recovery Menu
          </div>
        </div>

        <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Boot Menu Title</span>
            <input type="text" value={themeTitle} onChange={(e) => setThemeTitle(e.target.value)} />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Background Hex</span>
            <input type="text" value={themeBg} onChange={(e) => setThemeBg(e.target.value)} />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Inactive Item Color</span>
            <input type="text" value={themeItem} onChange={(e) => setThemeItem(e.target.value)} />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Highlight Accent Color</span>
            <input type="text" value={themeSel} onChange={(e) => setThemeSel(e.target.value)} />
          </div>
        </div>

        <div className="modal-actions">
          <button className="btn-secondary" onClick={onClose}>
            {t("btnCancel")}
          </button>
          <button
            className="btn-accent"
            disabled={!usbMount}
            onClick={async () => {
              if (!usbMount) return;
              onClose();
              try {
                const out = await invoke<string>("save_custom_grub_theme", {
                  usbRoot: usbMount,
                  config: {
                    title_text: themeTitle,
                    desktop_color: themeBg,
                    item_color: themeItem,
                    selected_item_color: themeSel,
                  },
                });
                setStatusMsg(out);
              } catch (e) {
                setStatusMsg(`Error: ${e}`);
              }
            }}
          >
            Export Custom Theme to USB
          </button>
        </div>
      </div>
    </div>
  );
}

export function VaultModal({
  selectedDrive,
  isCreatingVault,
  setIsCreatingVault,
  setShowVaultModal,
  setStatusMsg,
  setTaskPct,
}: {
  selectedDrive: DriveInfo | null;
  isCreatingVault: boolean;
  setIsCreatingVault: (v: boolean) => void;
  setShowVaultModal: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
}) {
  const { t } = useI18n();
  const [vaultSizeMb, setVaultSizeMb] = useState(512);
  const [vaultPassphrase, setVaultPassphrase] = useState("");
  const usbMount = selectedDrive?.mountpoints[0] || "";

  return (
    <div className="modal-backdrop" onClick={() => !isCreatingVault && setShowVaultModal(false)}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          <IconLock />
          <span>{t("modalVaultTitle")}</span>
        </div>

        <div className="info-banner">
          Creates an encrypted vault container on your USB drive (<strong>LUKS2 + ext4</strong>{" "}
          <code>bootloom-vault.img</code> on Linux, <strong>BitLocker VHD</strong> on Windows Pro,
          or <strong>AES-256 DMG</strong> on macOS) to store SSH keys, BitLocker keys, and secrets.{" "}
          <strong>Note:</strong> This is encrypted storage—it is not a bootable OS.
        </div>

        {!usbMount && (
          <div className="danger-banner">
            Mount a USB drive first before creating an encrypted vault container.
          </div>
        )}

        <div style={{ display: "grid", gridTemplateColumns: "110px 1fr", gap: 8 }}>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Size (MB)</span>
            <input
              type="number"
              min={16}
              step={64}
              value={vaultSizeMb}
              onChange={(e) => setVaultSizeMb(Number(e.target.value) || 512)}
            />
          </div>
          <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
            <span className="mono">Vault Passphrase</span>
            <input
              type="password"
              value={vaultPassphrase}
              onChange={(e) => setVaultPassphrase(e.target.value)}
              placeholder="Enter strong passphrase (min 8 chars)"
            />
          </div>
        </div>

        <div className="modal-actions">
          <button className="btn-secondary" onClick={() => setShowVaultModal(false)}>
            {t("btnCancel")}
          </button>
          <button
            className="btn-accent"
            disabled={!usbMount || vaultPassphrase.length < 8}
            onClick={async () => {
              if (!usbMount) return;
              const dest = `${usbMount}/bootloom-vault.img`;
              const pass = vaultPassphrase;
              setShowVaultModal(false);
              setVaultPassphrase("");
              setIsCreatingVault(true);
              setStatusMsg(`Creating ${vaultSizeMb} MB encrypted vault at ${dest}...`);
              try {
                const out = await invoke<string>("create_vault", {
                  destPath: dest,
                  sizeMb: vaultSizeMb,
                  passphrase: pass,
                });
                setTaskPct(100);
                setStatusMsg(out);
              } catch (e) {
                setTaskPct(0);
                setStatusMsg(`Error: ${e}`);
              } finally {
                setIsCreatingVault(false);
              }
            }}
          >
            Create Encrypted Vault
          </button>
        </div>
      </div>
    </div>
  );
}

export function QemuInstallModal({
  selectedDrive,
  selectedIso,
  qemuInstallCmd,
  qemuUefi,
  setQemuReady,
  isInstallingQemu,
  setIsInstallingQemu,
  setShowQemuModal,
  setStatusMsg,
  setTaskPct,
}: {
  selectedDrive: DriveInfo | null;
  selectedIso: IsoEntry | null;
  qemuInstallCmd: string;
  qemuUefi: boolean;
  setQemuReady: (v: boolean) => void;
  isInstallingQemu: boolean;
  setIsInstallingQemu: (v: boolean) => void;
  setShowQemuModal: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
}) {
  const { t } = useI18n();

  return (
    <div className="modal-backdrop" onClick={() => !isInstallingQemu && setShowQemuModal(false)}>
      <div className="modal-card" onClick={(e) => e.stopPropagation()}>
        <div className="modal-title">
          <IconMonitor />
          <span>{t("modalQemuTitle")}</span>
        </div>

        <div className="info-banner">
          QEMU is required to boot-test your USB drive or ISO inside a sandboxed virtual machine
          without rebooting your PC.
        </div>

        <div className="drive-summary">
          <span style={{ fontSize: 12, fontWeight: 600 }}>Installer Command</span>
          <span className="mono" style={{ wordBreak: "break-all" }}>
            {qemuInstallCmd || "Install QEMU via system package manager"}
          </span>
        </div>

        <div className="modal-actions">
          <button
            className="btn-secondary"
            disabled={isInstallingQemu}
            onClick={() => setShowQemuModal(false)}
          >
            {t("btnCancel")}
          </button>
          <button
            className="btn-accent"
            disabled={isInstallingQemu}
            onClick={async () => {
              setShowQemuModal(false);
              setIsInstallingQemu(true);
              setStatusMsg("Downloading & installing QEMU + UEFI firmware...");
              try {
                const installOut = await invoke<string>("install_qemu");
                const [hasQemu] = await invoke<[boolean, boolean, string]>("check_qemu_status");
                setQemuReady(hasQemu);
                const localIso = selectedIso && !selectedIso.url.startsWith("http") ? selectedIso.url : "";
                const target = selectedDrive?.id || localIso;
                if (target) {
                  const vmOut = await invoke<string>("test_boot_qemu", {
                    target,
                    memoryMb: 2048,
                    useKvm: true,
                    useUefi: qemuUefi,
                  });
                  setStatusMsg(`${installOut} — ${vmOut}`);
                } else {
                  setStatusMsg(installOut);
                }
                setTaskPct(100);
              } catch (e) {
                setTaskPct(0);
                setStatusMsg(`QEMU install error: ${e}`);
              } finally {
                setIsInstallingQemu(false);
              }
            }}
          >
            Install QEMU &amp; Run Test
          </button>
        </div>
      </div>
    </div>
  );
}
