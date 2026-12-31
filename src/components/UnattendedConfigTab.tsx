import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../i18n";
import type { BootLoomConfig, DriveInfo } from "../types";
import { AnswerFileWizard } from "./unattended/AnswerFileWizard";
import { CloudInitWizard } from "./unattended/CloudInitWizard";
import { VentoyJsonEditor } from "./unattended/VentoyJsonEditor";

type SubMode = "windows" | "ubuntu" | "kickstart" | "ventoy" | "cloudinit";

interface Props {
  selectedDrive: DriveInfo | null;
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

export function UnattendedConfigTab({
  selectedDrive,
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
  const [mode, setMode] = useState<SubMode>("windows");
  const [usbIsos, setUsbIsos] = useState<string[]>([]);
  const [vConfig, setVConfig] = useState<BootLoomConfig>({
    menu_alias: [],
    persistence: [],
    auto_install: [],
    theme: null,
    password: null,
    control: null,
  });
  const [menuMode, setMenuMode] = useState<"0" | "1">("0");
  const [timeoutSec, setTimeoutSec] = useState("");
  const [defaultImg, setDefaultImg] = useState("");
  const [bootPwd, setBootPwd] = useState("");
  const [isoPwd, setIsoPwd] = useState("");
  const [maskPwd, setMaskPwd] = useState(true);
  const [kbdLayout, setKbdLayout] = useState("");
  const [vtoyWin11Bypass, setVtoyWin11Bypass] = useState(false);
  const [vtoyWin11Nro, setVtoyWin11Nro] = useState(false);

  const usbRoot = selectedDrive?.mountpoints[0] || "";

  useEffect(() => {
    if (!usbRoot) return;
    invoke<string[]>("list_usb_isos", { usbRoot })
      .then(setUsbIsos)
      .catch(() => {});
    invoke<BootLoomConfig>("load_bootloom_config", { mountRoot: usbRoot })
      .then((cfg) => {
        setVConfig(cfg);
        setBootPwd(cfg.password?.bootpwd || "");
        setIsoPwd(cfg.password?.isopwd || "");
        const ctrlObj: Record<string, unknown> = Array.isArray(cfg.control)
          ? Object.assign({}, ...cfg.control)
          : cfg.control || {};
        if (ctrlObj.VTOY_DEFAULT_MENU_MODE !== undefined) {
          setMenuMode(String(ctrlObj.VTOY_DEFAULT_MENU_MODE) === "1" ? "1" : "0");
        }
        setTimeoutSec(ctrlObj.VTOY_MENU_TIMEOUT ? String(ctrlObj.VTOY_MENU_TIMEOUT) : "");
        setDefaultImg(ctrlObj.VTOY_DEFAULT_IMAGE ? String(ctrlObj.VTOY_DEFAULT_IMAGE) : "");
        setKbdLayout(
          ctrlObj.VTOY_DEFAULT_KBD_LAYOUT ? String(ctrlObj.VTOY_DEFAULT_KBD_LAYOUT) : ""
        );
        setMaskPwd(String(ctrlObj.VTOY_SHOW_PASSWORD_ASTERISK ?? "1") !== "0");
        setVtoyWin11Bypass(String(ctrlObj.VTOY_WIN11_BYPASS_CHECK ?? "0") === "1");
        setVtoyWin11Nro(String(ctrlObj.VTOY_WIN11_BYPASS_NRO ?? "0") === "1");
      })
      .catch(() => {});
  }, [usbRoot, mode]);

  return (
    <div className="tab-container">
      <div className="segmented-nav" style={{ alignSelf: "flex-start" }}>
        <button className={mode === "windows" ? "active" : ""} onClick={() => setMode("windows")}>
          {t("tabWinBypass")}
        </button>
        <button className={mode === "ubuntu" ? "active" : ""} onClick={() => setMode("ubuntu")}>
          {t("tabUbuntuAuto")}
        </button>
        <button className={mode === "kickstart" ? "active" : ""} onClick={() => setMode("kickstart")}>
          {t("tabKickstart")}
        </button>
        <button className={mode === "ventoy" ? "active" : ""} onClick={() => setMode("ventoy")}>
          {t("tabVentoyJson")}
        </button>
        <button className={mode === "cloudinit" ? "active" : ""} onClick={() => setMode("cloudinit")}>
          {t("tabCloudInit")}
        </button>
      </div>

      {(mode === "windows" || mode === "ubuntu" || mode === "kickstart") && (
        <AnswerFileWizard
          mode={mode}
          usbRoot={usbRoot}
          usbIsos={usbIsos}
          selectedAppCount={selectedAppCount}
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
          onStatus={onStatus}
        />
      )}

      {mode === "ventoy" && (
        <VentoyJsonEditor
          usbRoot={usbRoot}
          usbIsos={usbIsos}
          vConfig={vConfig}
          setVConfig={setVConfig}
          menuMode={menuMode}
          setMenuMode={setMenuMode}
          timeoutSec={timeoutSec}
          setTimeoutSec={setTimeoutSec}
          defaultImg={defaultImg}
          setDefaultImg={setDefaultImg}
          bootPwd={bootPwd}
          setBootPwd={setBootPwd}
          isoPwd={isoPwd}
          setIsoPwd={setIsoPwd}
          maskPwd={maskPwd}
          setMaskPwd={setMaskPwd}
          kbdLayout={kbdLayout}
          setKbdLayout={setKbdLayout}
          vtoyWin11Bypass={vtoyWin11Bypass}
          setVtoyWin11Bypass={setVtoyWin11Bypass}
          vtoyWin11Nro={vtoyWin11Nro}
          setVtoyWin11Nro={setVtoyWin11Nro}
          onStatus={onStatus}
        />
      )}

      {mode === "cloudinit" && <CloudInitWizard usbRoot={usbRoot} onStatus={onStatus} />}
    </div>
  );
}
