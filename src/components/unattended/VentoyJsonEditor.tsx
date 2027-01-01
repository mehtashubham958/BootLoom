import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";
import type { BootLoomConfig } from "../../types";

interface Props {
  usbRoot: string;
  usbIsos: string[];
  vConfig: BootLoomConfig;
  setVConfig: React.Dispatch<React.SetStateAction<BootLoomConfig>>;
  menuMode: "0" | "1";
  setMenuMode: (v: "0" | "1") => void;
  timeoutSec: string;
  setTimeoutSec: (v: string) => void;
  defaultImg: string;
  setDefaultImg: (v: string) => void;
  bootPwd: string;
  setBootPwd: (v: string) => void;
  isoPwd: string;
  setIsoPwd: (v: string) => void;
  maskPwd: boolean;
  setMaskPwd: (v: boolean) => void;
  kbdLayout: string;
  setKbdLayout: (v: string) => void;
  vtoyWin11Bypass: boolean;
  setVtoyWin11Bypass: (v: boolean) => void;
  vtoyWin11Nro: boolean;
  setVtoyWin11Nro: (v: boolean) => void;
  onStatus: (msg: string) => void;
}

function RemoveChip({ label, onRemove }: { label: string; onRemove: () => void }) {
  return (
    <span
      className="mono"
      style={{
        display: "inline-flex",
        alignItems: "center",
        gap: 6,
        padding: "3px 8px",
        borderRadius: 6,
        background: "var(--bg)",
        border: "1px solid var(--border)",
        fontSize: 11,
      }}
    >
      <span>{label}</span>
      <button
        type="button"
        onClick={onRemove}
        title="Remove entry"
        style={{
          border: "none",
          background: "transparent",
          color: "var(--text-muted)",
          cursor: "pointer",
          padding: 0,
          fontWeight: 700,
        }}
      >
        ×
      </button>
    </span>
  );
}

export function VentoyJsonEditor({
  usbRoot,
  usbIsos,
  vConfig,
  setVConfig,
  menuMode,
  setMenuMode,
  timeoutSec,
  setTimeoutSec,
  defaultImg,
  setDefaultImg,
  bootPwd,
  setBootPwd,
  isoPwd,
  setIsoPwd,
  maskPwd,
  setMaskPwd,
  kbdLayout,
  setKbdLayout,
  vtoyWin11Bypass,
  setVtoyWin11Bypass,
  vtoyWin11Nro,
  setVtoyWin11Nro,
  onStatus,
}: Props) {
  const { t } = useI18n();
  const [showMokGuide, setShowMokGuide] = useState(false);
  const [aliasImg, setAliasImg] = useState("");
  const [aliasLabel, setAliasLabel] = useState("");
  const [tipImg, setTipImg] = useState("");
  const [tipText, setTipText] = useState("");
  const [injImg, setInjImg] = useState("");
  const [injArchive, setInjArchive] = useState("");
  const [confIso, setConfIso] = useState("");
  const [confOrg, setConfOrg] = useState("");
  const [confNew, setConfNew] = useState("");
  const [classKey, setClassKey] = useState("");
  const [className, setClassName] = useState("");
  const [blacklistImg, setBlacklistImg] = useState("");
  const [allowlistImg, setAllowlistImg] = useState("");
  const [dudImg, setDudImg] = useState("");
  const [dudPath, setDudPath] = useState("");

  function buildUpdatedVentoyConfig(): BootLoomConfig {
    const ctrl: Record<string, string> = {
      VTOY_DEFAULT_MENU_MODE: menuMode,
      VTOY_SHOW_PASSWORD_ASTERISK: maskPwd ? "1" : "0",
    };
    if (timeoutSec.trim() !== "") ctrl.VTOY_MENU_TIMEOUT = timeoutSec.trim();
    if (defaultImg.trim() !== "") ctrl.VTOY_DEFAULT_IMAGE = defaultImg.trim();
    if (kbdLayout.trim() !== "") ctrl.VTOY_DEFAULT_KBD_LAYOUT = kbdLayout.trim().toUpperCase();
    if (vtoyWin11Bypass) ctrl.VTOY_WIN11_BYPASS_CHECK = "1";
    if (vtoyWin11Nro) ctrl.VTOY_WIN11_BYPASS_NRO = "1";

    const pwd: { bootpwd?: string; isopwd?: string } = {};
    if (bootPwd.trim() !== "") pwd.bootpwd = bootPwd.trim();
    if (isoPwd.trim() !== "") pwd.isopwd = isoPwd.trim();

    return {
      ...vConfig,
      password: Object.keys(pwd).length > 0 ? pwd : null,
      control: [ctrl],
    };
  }

  const previewConfig = buildUpdatedVentoyConfig();

  return (
    <div className="panel" style={{ maxWidth: "100%", display: "flex", flexDirection: "column", gap: 12 }}>
      <datalist id="bootloom-usb-isos">
        {usbIsos.map((iso) => (
          <option key={iso} value={iso} />
        ))}
      </datalist>

      <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
        <h3 style={{ fontSize: 15 }}>Full ventoy.json Controls</h3>
        <button className="btn-secondary" onClick={() => setShowMokGuide((v) => !v)}>
          {showMokGuide ? t("btnHideMokGuide") : t("btnMokGuide")}
        </button>
      </div>

      {showMokGuide && (
        <div className="info-banner" style={{ lineHeight: 1.55 }}>
          <strong>UEFI Secure Boot MOK Enrollment Guide:</strong> If a Secure Boot PC displays{" "}
          <code>Verification failed: (0x1A) Security Violation</code> on first boot:
          <br />
          1. Press <strong>Enter</strong> on <em>OK</em> → select <strong>Enroll key from disk</strong>.
          <br />
          2. Pick the <strong>VTOYEFI</strong> partition → choose{" "}
          <strong>ENROLL_THIS_KEY_IN_MOKMANAGER.cer</strong>.
          <br />
          3. Select <strong>Continue</strong> → <strong>Yes</strong> → <strong>Reboot</strong>. (Done once per PC!)
        </div>
      )}

      {/* Boot Menu Password & Global Settings */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr 130px", gap: 8 }}>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="mono">Boot Password (bootpwd)</span>
          <input
            type="password"
            value={bootPwd}
            onChange={(e) => setBootPwd(e.target.value)}
            placeholder="Blank = unlocked"
          />
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="mono">All ISOs Password (isopwd)</span>
          <input
            type="password"
            value={isoPwd}
            onChange={(e) => setIsoPwd(e.target.value)}
            placeholder="Blank = none"
          />
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="mono">Menu Layout Style</span>
          <select value={menuMode} onChange={(e) => setMenuMode(e.target.value as "0" | "1")}>
            <option value="0">ListView (0)</option>
            <option value="1">TreeView (1)</option>
          </select>
        </div>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="mono">Timeout (sec)</span>
          <input
            type="number"
            min={0}
            value={timeoutSec}
            onChange={(e) => setTimeoutSec(e.target.value)}
            placeholder="None"
          />
        </div>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1.4fr 1fr 1fr", gap: 8, alignItems: "center" }}>
        <div style={{ display: "flex", flexDirection: "column", gap: 4 }}>
          <span className="mono">Default Auto-Boot OS (VTOY_DEFAULT_IMAGE)</span>
          <input
            type="text"
            list="bootloom-usb-isos"
            value={defaultImg}
            onChange={(e) => setDefaultImg(e.target.value)}
            placeholder="Optional (e.g. /ubuntu-26.04.1-desktop-amd64.iso)"
          />
        </div>
        <label className="check-row" style={{ marginTop: 14 }}>
          <input type="checkbox" checked={maskPwd} onChange={(e) => setMaskPwd(e.target.checked)} />
          Show * for passwords
        </label>
        <label className="check-row" style={{ marginTop: 14 }}>
          <input
            type="checkbox"
            checked={vtoyWin11Bypass}
            onChange={(e) => setVtoyWin11Bypass(e.target.checked)}
          />
          VTOY Win11 HW Bypass
        </label>
      </div>

      <label className="check-row" style={{ marginTop: -4 }}>
        <input
          type="checkbox"
          checked={vtoyWin11Nro}
          onChange={(e) => setVtoyWin11Nro(e.target.checked)}
        />
        VTOY_WIN11_BYPASS_NRO (auto-enable local Windows account OOBE bypass at boot)
      </label>

      {/* Menu Aliases */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={aliasImg}
          onChange={(e) => setAliasImg(e.target.value)}
          placeholder="Alias ISO path (e.g. /gparted-live-1.6.0-10-amd64.iso)"
        />
        <input
          type="text"
          value={aliasLabel}
          onChange={(e) => setAliasLabel(e.target.value)}
          placeholder="Friendly Menu Alias (e.g. GParted Rescue)"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!aliasImg || !aliasLabel) return;
            setVConfig((prev) => ({
              ...prev,
              menu_alias: [
                ...prev.menu_alias.filter((a) => a.image !== aliasImg),
                { image: aliasImg, alias: aliasLabel },
              ],
            }));
            setAliasLabel("");
          }}
        >
          Add Alias
        </button>
      </div>

      {/* Menu Tips */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={tipImg}
          onChange={(e) => setTipImg(e.target.value)}
          placeholder="Menu Tip ISO (e.g. /ubuntu.iso)"
        />
        <input
          type="text"
          value={tipText}
          onChange={(e) => setTipText(e.target.value)}
          placeholder="Boot tip text (menu_tip)"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!tipImg || !tipText) return;
            setVConfig((prev) => ({
              ...prev,
              menu_tip: {
                left: prev.menu_tip?.left || "5%",
                top: prev.menu_tip?.top || "90%",
                tips: [
                  ...(prev.menu_tip?.tips || []).filter((x) => x.image !== tipImg),
                  { image: tipImg, tip: tipText },
                ],
              },
            }));
            setTipText("");
          }}
        >
          Add Tip
        </button>
      </div>

      {/* Runtime Injection & DUD (Driver Update Disk) */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={injImg}
          onChange={(e) => setInjImg(e.target.value)}
          placeholder="Injection ISO (e.g. /win11.iso)"
        />
        <input
          type="text"
          value={injArchive}
          onChange={(e) => setInjArchive(e.target.value)}
          placeholder="Injection archive (/ventoy/drivers.tar.gz)"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!injImg || !injArchive) return;
            setVConfig((prev) => ({
              ...prev,
              injection: [
                ...(prev.injection || []).filter((x) => x.image !== injImg),
                { image: injImg, archive: injArchive },
              ],
            }));
            setInjArchive("");
          }}
        >
          Add Injection
        </button>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto", gap: 8 }}>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={dudImg}
          onChange={(e) => setDudImg(e.target.value)}
          placeholder="DUD Driver ISO (e.g. /Rocky-9.iso)"
        />
        <input
          type="text"
          value={dudPath}
          onChange={(e) => setDudPath(e.target.value)}
          placeholder="DUD image path (/ventoy/nvme.dd.iso)"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!dudImg || !dudPath) return;
            setVConfig((prev) => {
              const existing = (prev.dud || []).find((x) => x.image === dudImg);
              const nextPaths = existing ? [...new Set([...existing.dud, dudPath])] : [dudPath];
              return {
                ...prev,
                dud: [
                  ...(prev.dud || []).filter((x) => x.image !== dudImg),
                  { image: dudImg, dud: nextPaths },
                ],
              };
            });
            setDudPath("");
          }}
        >
          Add DUD
        </button>
      </div>

      {/* Config Replace */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr auto", gap: 8 }}>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={confIso}
          onChange={(e) => setConfIso(e.target.value)}
          placeholder="conf_replace ISO"
        />
        <input
          type="text"
          value={confOrg}
          onChange={(e) => setConfOrg(e.target.value)}
          placeholder="Original cfg (/boot/grub/grub.cfg)"
        />
        <input
          type="text"
          value={confNew}
          onChange={(e) => setConfNew(e.target.value)}
          placeholder="Replacement (/ventoy/custom.cfg)"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!confIso || !confOrg || !confNew) return;
            setVConfig((prev) => ({
              ...prev,
              conf_replace: [
                ...(prev.conf_replace || []).filter(
                  (x) => !(x.iso === confIso && x.org === confOrg)
                ),
                { iso: confIso, org: confOrg, new: confNew },
              ],
            }));
            setConfNew("");
          }}
        >
          Add Replace
        </button>
      </div>

      {/* Menu Class, Blacklist, Allowlist & KBD */}
      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr auto 1fr auto 1fr auto 100px", gap: 6 }}>
        <input
          type="text"
          value={classKey}
          onChange={(e) => setClassKey(e.target.value)}
          placeholder="menu_class key"
        />
        <input
          type="text"
          value={className}
          onChange={(e) => setClassName(e.target.value)}
          placeholder="Icon class"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!classKey || !className) return;
            setVConfig((prev) => ({
              ...prev,
              menu_class: [
                ...(prev.menu_class || []).filter((x) => x.key !== classKey),
                { key: classKey, class: className },
              ],
            }));
            setClassName("");
          }}
        >
          +Class
        </button>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={blacklistImg}
          onChange={(e) => setBlacklistImg(e.target.value)}
          placeholder="Blacklist ISO"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!blacklistImg) return;
            setVConfig((prev) => ({
              ...prev,
              image_blacklist: [
                ...(prev.image_blacklist || []).filter((x) => x !== blacklistImg),
                blacklistImg,
              ],
            }));
            setBlacklistImg("");
          }}
        >
          Hide ISO
        </button>
        <input
          type="text"
          list="bootloom-usb-isos"
          value={allowlistImg}
          onChange={(e) => setAllowlistImg(e.target.value)}
          placeholder="Allowlist ISO"
        />
        <button
          className="btn-secondary"
          onClick={() => {
            if (!allowlistImg) return;
            setVConfig((prev) => ({
              ...prev,
              image_list: [
                ...(prev.image_list || []).filter((x) => x !== allowlistImg),
                allowlistImg,
              ],
            }));
            setAllowlistImg("");
          }}
        >
          +Allow
        </button>
        <input
          type="text"
          value={kbdLayout}
          onChange={(e) => setKbdLayout(e.target.value)}
          placeholder="KBD (US)"
        />
      </div>

      {/* Removable Chips Summary */}
      <div style={{ display: "flex", flexWrap: "wrap", gap: 6 }}>
        {(vConfig.menu_alias || []).map((a) => (
          <RemoveChip
            key={`alias:${a.image}`}
            label={`alias: ${a.image} -> ${a.alias}`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                menu_alias: prev.menu_alias.filter((x) => x.image !== a.image),
              }))
            }
          />
        ))}
        {(vConfig.menu_tip?.tips || []).map((tp) => (
          <RemoveChip
            key={`tip:${tp.image}`}
            label={`tip: ${tp.image}`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                menu_tip: prev.menu_tip
                  ? {
                      ...prev.menu_tip,
                      tips: prev.menu_tip.tips.filter((x) => x.image !== tp.image),
                    }
                  : null,
              }))
            }
          />
        ))}
        {(vConfig.injection || []).map((inj) => (
          <RemoveChip
            key={`inj:${inj.image}`}
            label={`inj: ${inj.image} (${inj.archive})`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                injection: (prev.injection || []).filter((x) => x.image !== inj.image),
              }))
            }
          />
        ))}
        {(vConfig.dud || []).map((d) => (
          <RemoveChip
            key={`dud:${d.image}`}
            label={`dud: ${d.image} (${d.dud.length})`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                dud: (prev.dud || []).filter((x) => x.image !== d.image),
              }))
            }
          />
        ))}
        {(vConfig.conf_replace || []).map((cr) => (
          <RemoveChip
            key={`cr:${cr.iso}:${cr.org}`}
            label={`replace: ${cr.iso} (${cr.org})`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                conf_replace: (prev.conf_replace || []).filter(
                  (x) => !(x.iso === cr.iso && x.org === cr.org)
                ),
              }))
            }
          />
        ))}
        {(vConfig.menu_class || []).map((mc, i) => (
          <RemoveChip
            key={`cls:${mc.key || mc.dir || i}`}
            label={`class: ${mc.key || mc.dir}=${mc.class}`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                menu_class: (prev.menu_class || []).filter((_, idx) => idx !== i),
              }))
            }
          />
        ))}
        {(vConfig.image_blacklist || []).map((blk) => (
          <RemoveChip
            key={`blk:${blk}`}
            label={`hide: ${blk}`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                image_blacklist: (prev.image_blacklist || []).filter((x) => x !== blk),
              }))
            }
          />
        ))}
        {(vConfig.image_list || []).map((alw) => (
          <RemoveChip
            key={`alw:${alw}`}
            label={`allow: ${alw}`}
            onRemove={() =>
              setVConfig((prev) => ({
                ...prev,
                image_list: (prev.image_list || []).filter((x) => x !== alw),
              }))
            }
          />
        ))}
      </div>

      <pre
        className="mono"
        style={{
          padding: 12,
          background: "var(--bg)",
          border: "1px solid var(--border)",
          borderRadius: 6,
          maxHeight: 165,
          overflow: "auto",
        }}
      >
        {JSON.stringify(previewConfig, null, 2)}
      </pre>

      <div style={{ display: "flex", justifyContent: "flex-end", gap: 8 }}>
        <button
          className="btn-accent"
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Mount or select a USB drive to save ventoy.json.");
              return;
            }
            try {
              const cfg = buildUpdatedVentoyConfig();
              await invoke("save_bootloom_config", { mountRoot: usbRoot, config: cfg });
              setVConfig(cfg);
              onStatus(`Saved full ventoy.json config to ${usbRoot}/ventoy/ventoy.json`);
            } catch (e) {
              onStatus(`Error: ${e}`);
            }
          }}
        >
          {t("btnSaveFullVentoyJson")}
        </button>
      </div>
    </div>
  );
}
