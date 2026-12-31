import type { DriveInfo, IsoEntry } from "../types";
import {
  InstallBootLoomModal,
  LocalIsoPromptModal,
  NetbootLogsModal,
} from "./modals/InstallNetbootLocalModals";
import { PersistenceModal } from "./modals/PersistenceModal";
import {
  QemuInstallModal,
  ThemeStudioModal,
  VaultModal,
} from "./modals/ThemeVaultQemuModals";

interface Props {
  selectedDrive: DriveInfo | null;
  selectedIso: IsoEntry | null;
  isBusy: boolean;
  setIsBusy: (v: boolean) => void;
  setStatusMsg: (msg: string) => void;
  setTaskPct: (pct: number) => void;
  refreshDrives: () => void;

  localIsoPrompt: IsoEntry | null;
  setLocalIsoPrompt: (v: IsoEntry | null) => void;
  onCopyIso: (iso: IsoEntry) => void;

  showNetbootLogs: boolean;
  setShowNetbootLogs: (v: boolean) => void;
  netbootPort: number;
  netbootTftpPort: number;
  netbootLogs: string[];
  setNetbootLogs: (v: string[]) => void;

  showThemeModal: boolean;
  setShowThemeModal: (v: boolean) => void;

  showPersistModal: boolean;
  setShowPersistModal: (v: boolean) => void;
  persistSizeMb: number;
  setPersistSizeMb: (v: number) => void;
  persistMaxMb: number;
  usbTotalMb: number;
  usbFreeMb: number;
  usbFsType: string;
  usbIsos: string[];
  persistIsoPath: string;
  setPersistIsoPath: (v: string) => void;
  isCreatingPersist: boolean;
  setIsCreatingPersist: (v: boolean) => void;

  showVaultModal: boolean;
  setShowVaultModal: (v: boolean) => void;
  isCreatingVault: boolean;
  setIsCreatingVault: (v: boolean) => void;

  showQemuModal: boolean;
  setShowQemuModal: (v: boolean) => void;
  qemuInstallCmd: string;
  qemuUefi: boolean;
  setQemuReady: (v: boolean) => void;
  isInstallingQemu: boolean;
  setIsInstallingQemu: (v: boolean) => void;

  showInstallModal: boolean;
  setShowInstallModal: (v: boolean) => void;
  nonDestructiveInstall: boolean;
  setNonDestructiveInstall: (v: boolean) => void;
}

export function AppModals(props: Props) {
  return (
    <>
      {props.localIsoPrompt && (
        <LocalIsoPromptModal
          localIsoPrompt={props.localIsoPrompt}
          selectedDrive={props.selectedDrive}
          isBusy={props.isBusy}
          onClose={() => props.setLocalIsoPrompt(null)}
          onCopyIso={props.onCopyIso}
        />
      )}

      {props.showNetbootLogs && (
        <NetbootLogsModal
          netbootPort={props.netbootPort}
          netbootTftpPort={props.netbootTftpPort}
          netbootLogs={props.netbootLogs}
          setNetbootLogs={props.setNetbootLogs}
          onClose={() => props.setShowNetbootLogs(false)}
        />
      )}

      {props.showThemeModal && (
        <ThemeStudioModal
          selectedDrive={props.selectedDrive}
          onClose={() => props.setShowThemeModal(false)}
          setStatusMsg={props.setStatusMsg}
        />
      )}

      {props.showPersistModal && (
        <PersistenceModal
          selectedDrive={props.selectedDrive}
          usbTotalMb={props.usbTotalMb}
          usbFreeMb={props.usbFreeMb}
          usbFsType={props.usbFsType}
          usbIsos={props.usbIsos}
          persistSizeMb={props.persistSizeMb}
          setPersistSizeMb={props.setPersistSizeMb}
          persistMaxMb={props.persistMaxMb}
          persistIsoPath={props.persistIsoPath}
          setPersistIsoPath={props.setPersistIsoPath}
          isCreatingPersist={props.isCreatingPersist}
          setIsCreatingPersist={props.setIsCreatingPersist}
          setShowPersistModal={props.setShowPersistModal}
          setStatusMsg={props.setStatusMsg}
          setTaskPct={props.setTaskPct}
        />
      )}

      {props.showVaultModal && (
        <VaultModal
          selectedDrive={props.selectedDrive}
          isCreatingVault={props.isCreatingVault}
          setIsCreatingVault={props.setIsCreatingVault}
          setShowVaultModal={props.setShowVaultModal}
          setStatusMsg={props.setStatusMsg}
          setTaskPct={props.setTaskPct}
        />
      )}

      {props.showQemuModal && (
        <QemuInstallModal
          selectedDrive={props.selectedDrive}
          selectedIso={props.selectedIso}
          qemuInstallCmd={props.qemuInstallCmd}
          qemuUefi={props.qemuUefi}
          setQemuReady={props.setQemuReady}
          isInstallingQemu={props.isInstallingQemu}
          setIsInstallingQemu={props.setIsInstallingQemu}
          setShowQemuModal={props.setShowQemuModal}
          setStatusMsg={props.setStatusMsg}
          setTaskPct={props.setTaskPct}
        />
      )}

      {props.showInstallModal && props.selectedDrive && (
        <InstallBootLoomModal
          selectedDrive={props.selectedDrive}
          nonDestructiveInstall={props.nonDestructiveInstall}
          setNonDestructiveInstall={props.setNonDestructiveInstall}
          setShowInstallModal={props.setShowInstallModal}
          setIsBusy={props.setIsBusy}
          setStatusMsg={props.setStatusMsg}
          setTaskPct={props.setTaskPct}
          refreshDrives={props.refreshDrives}
        />
      )}
    </>
  );
}
