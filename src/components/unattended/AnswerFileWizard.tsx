import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n";

interface TimezoneOption {
  id: string;
  label: string;
  win: string;
  linux: string;
}

const TIMEZONES: TimezoneOption[] = [
  { id: "utc", label: "UTC (Coordinated Universal Time)", win: "UTC", linux: "UTC" },
  { id: "ist", label: "India — IST (Asia/Kolkata, UTC+05:30)", win: "India Standard Time", linux: "Asia/Kolkata" },
  { id: "est", label: "US Eastern — EST/EDT (America/New_York)", win: "Eastern Standard Time", linux: "America/New_York" },
  { id: "cst", label: "US Central — CST/CDT (America/Chicago)", win: "Central Standard Time", linux: "America/Chicago" },
  { id: "mst", label: "US Mountain — MST/MDT (America/Denver)", win: "Mountain Standard Time", linux: "America/Denver" },
  { id: "pst", label: "US Pacific — PST/PDT (America/Los_Angeles)", win: "Pacific Standard Time", linux: "America/Los_Angeles" },
  { id: "gmt", label: "UK — GMT/BST (Europe/London)", win: "GMT Standard Time", linux: "Europe/London" },
  { id: "cet", label: "Central Europe — CET (Europe/Berlin)", win: "W. Europe Standard Time", linux: "Europe/Berlin" },
  { id: "fr", label: "France — CET (Europe/Paris)", win: "Romance Standard Time", linux: "Europe/Paris" },
  { id: "sgt", label: "Singapore — SGT (Asia/Singapore, UTC+08:00)", win: "Singapore Standard Time", linux: "Asia/Singapore" },
  { id: "cst_cn", label: "China — CST (Asia/Shanghai, UTC+08:00)", win: "China Standard Time", linux: "Asia/Shanghai" },
  { id: "jst", label: "Japan — JST (Asia/Tokyo, UTC+09:00)", win: "Tokyo Standard Time", linux: "Asia/Tokyo" },
  { id: "aest", label: "Australia East — AEST (Australia/Sydney)", win: "AUS Eastern Standard Time", linux: "Australia/Sydney" },
  { id: "brt", label: "Brazil — BRT (America/Sao_Paulo)", win: "E. South America Standard Time", linux: "America/Sao_Paulo" },
];

interface Props {
  mode: "windows" | "ubuntu" | "kickstart";
  usbRoot: string;
  usbIsos: string[];
  selectedAppCount: number;
  bypassTpmSb: boolean;
  setBypassTpmSb: (v: boolean) => void;
  disableBitlocker: boolean;
  setDisableBitlocker: (v: boolean) => void;
  bypassNro: boolean;
  setBypassNro: (v: boolean) => void;
  disableTelemetryBloat: boolean;
  setDisableTelemetryBloat: (v: boolean) => void;
  winUser: string;
  setWinUser: (v: string) => void;
  winPass: string;
  setWinPass: (v: string) => void;
  onStatus: (msg: string) => void;
}

export function AnswerFileWizard({
  mode,
  usbRoot,
  usbIsos,
  selectedAppCount,
  bypassTpmSb,
  setBypassTpmSb,
  disableBitlocker,
  setDisableBitlocker,
  bypassNro,
  setBypassNro,
  disableTelemetryBloat,
  setDisableTelemetryBloat,
  winUser,
  setWinUser,
  winPass,
  setWinPass,
  onStatus,
}: Props) {
  const { t } = useI18n();
  const [hostname, setHostname] = useState("");
  const [tzId, setTzId] = useState("");
  const [wifiSsid, setWifiSsid] = useState("");
  const [wifiPass, setWifiPass] = useState("");
  const [runPostInstall, setRunPostInstall] = useState(false);
  const [isoRelPath, setIsoRelPath] = useState("");
  const [generated, setGenerated] = useState("");

  async function generateAnswerFile(kind: "windows" | "ubuntu" | "kickstart") {
    const selectedTz = TIMEZONES.find((tz) => tz.id === tzId);
    const timezone = selectedTz ? (kind === "windows" ? selectedTz.win : selectedTz.linux) : "";
    const out = await invoke<string>("generate_unattended", {
      kind,
      params: {
        username: winUser,
        password: winPass,
        hostname,
        timezone,
        wifi_ssid: wifiSsid.trim() || null,
        wifi_password: wifiPass || null,
        win11_bypass_tpm_ram_sb: bypassTpmSb,
        win11_bypass_nro: bypassNro,
        disable_bitlocker: disableBitlocker,
        disable_telemetry_bloat: disableTelemetryBloat,
        run_post_install_ps1: runPostInstall && selectedAppCount > 0,
      },
    });
    setGenerated(out);
    return out;
  }

  return (
    <div className="panel" style={{ maxWidth: "100%" }}>
      <h3 style={{ fontSize: 15, marginBottom: 10 }}>
        {mode === "windows"
          ? "Windows 11 Customizer & Unattended (autounattend.xml)"
          : mode === "ubuntu"
          ? "Ubuntu Subiquity Autoinstall (user-data)"
          : "Fedora / RHEL Kickstart (ks.cfg)"}
      </h3>

      {mode === "windows" && (
        <>
          <label className="check-row">
            <input
              type="checkbox"
              checked={bypassTpmSb}
              onChange={(e) => setBypassTpmSb(e.target.checked)}
            />
            Remove requirement for 4GB+ RAM, Secure Boot and TPM 2.0
          </label>
          <label className="check-row">
            <input
              type="checkbox"
              checked={disableBitlocker}
              onChange={(e) => setDisableBitlocker(e.target.checked)}
            />
            Disable BitLocker automatic device encryption
          </label>
          <label className="check-row">
            <input
              type="checkbox"
              checked={bypassNro}
              onChange={(e) => setBypassNro(e.target.checked)}
            />
            Remove requirement for an online Microsoft account (OOBE\BYPASSNRO)
          </label>
          <label className="check-row">
            <input
              type="checkbox"
              checked={disableTelemetryBloat}
              onChange={(e) => setDisableTelemetryBloat(e.target.checked)}
            />
            Disable Windows Telemetry, Consumer App Bloat &amp; OneDrive auto-setup
          </label>
          <label className="check-row">
            <input
              type="checkbox"
              checked={runPostInstall}
              onChange={(e) => setRunPostInstall(e.target.checked)}
            />
            Auto-run /BootLoom-Apps/post-install.ps1 on first login ({selectedAppCount} apps queued)
          </label>
        </>
      )}

      {(mode === "ubuntu" || mode === "kickstart") && (
        <label className="check-row">
          <input
            type="checkbox"
            checked={runPostInstall}
            onChange={(e) => setRunPostInstall(e.target.checked)}
          />
          Auto-run /BootLoom-Apps/setup.sh in target system after install ({selectedAppCount} apps queued)
        </label>
      )}

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr 1fr 1.35fr", gap: 8, marginTop: 12 }}>
        <input
          type="text"
          value={winUser}
          onChange={(e) => setWinUser(e.target.value)}
          placeholder="Local Username (optional)"
        />
        <input
          type="password"
          value={winPass}
          onChange={(e) => setWinPass(e.target.value)}
          placeholder="Password (optional)"
        />
        <input
          type="text"
          value={hostname}
          onChange={(e) => setHostname(e.target.value)}
          placeholder="Hostname (optional)"
        />
        <select value={tzId} onChange={(e) => setTzId(e.target.value)}>
          <option value="">-- Select Timezone --</option>
          {TIMEZONES.map((tz) => (
            <option key={tz.id} value={tz.id}>
              {tz.label}
            </option>
          ))}
        </select>
      </div>

      <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: 8, marginTop: 8 }}>
        <input
          type="text"
          value={wifiSsid}
          onChange={(e) => setWifiSsid(e.target.value)}
          placeholder="Wi-Fi SSID (optional)"
        />
        <input
          type="password"
          value={wifiPass}
          onChange={(e) => setWifiPass(e.target.value)}
          placeholder="Wi-Fi Password (optional)"
        />
      </div>

      <div style={{ display: "flex", gap: 8, marginTop: 10, alignItems: "center" }}>
        {usbIsos.length > 0 ? (
          <select value={isoRelPath} onChange={(e) => setIsoRelPath(e.target.value)} style={{ flex: 1 }}>
            <option value="">-- Optional: link to ISO in ventoy.json --</option>
            {usbIsos.map((iso) => (
              <option key={iso} value={iso}>{iso}</option>
            ))}
          </select>
        ) : (
          <input
            type="text"
            value={isoRelPath}
            onChange={(e) => setIsoRelPath(e.target.value)}
            placeholder="Optional ISO path on USB (e.g. /Win11_24H2_Enterprise_Eval_x64.iso)"
            style={{ flex: 1 }}
          />
        )}
        <button className="btn-primary" onClick={() => generateAnswerFile(mode)}>
          {t("btnGeneratePreview")}
        </button>
        <button
          className="btn-accent"
          onClick={async () => {
            if (!usbRoot) {
              onStatus("Mount or select a USB drive before saving unattended config.");
              return;
            }
            try {
              const content = await generateAnswerFile(mode);
              const msg = await invoke<string>("save_unattended_to_usb", {
                usbRoot,
                kind: mode,
                content,
                isoRelPath: isoRelPath.trim() || null,
              });
              onStatus(msg);
            } catch (e) {
              onStatus(`Error: ${e}`);
            }
          }}
        >
          {t("btnSaveVentoyDir")}
        </button>
      </div>

      {generated && (
        <pre
          className="mono"
          style={{
            marginTop: 12,
            padding: 12,
            background: "var(--bg)",
            border: "1px solid var(--border)",
            borderRadius: 6,
            maxHeight: 220,
            overflow: "auto",
          }}
        >
          {generated}
        </pre>
      )}
    </div>
  );
}
